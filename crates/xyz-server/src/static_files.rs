//! 内嵌 dist 静态资源（对齐 `internal/api/static.go` + Go `http.FileServerFS` 语义）：
//! `/assets/*` → 一年 immutable；`/data/*` → no-cache + 内容 SHA256 前 16 位强 ETag（命中 304）；
//! 其余 → no-cache。支持 GET/HEAD、单段/多段 Range、`/index.html` 与目录斜杠 301 重定向、
//! 目录列表（无 index.html 时，格式对齐 Go `dirList`）。
//! 错误响应（404/416）按 Go `serveError` 去掉 Cache-Control / ETag。

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::Request;
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::response::Response;
use include_dir::{include_dir, Dir};
use sha2::{Digest, Sha256};

static DIST: Dir<'static> = include_dir!("$CARGO_MANIFEST_DIR/../../assets/dist");

/// 读取内嵌 dist 文件（路径不含前导 `/`）。
pub fn embedded_file(path: &str) -> Option<&'static [u8]> {
    DIST.get_file(path).map(|f| f.contents())
}

pub async fn serve(req: Request) -> Response {
    let method = req.method().clone();
    let decoded = percent_decode(req.uri().path());
    let query = req
        .uri()
        .query()
        .map(|q| format!("?{q}"))
        .unwrap_or_default();
    let clean = clean_path(&decoded);

    // 1) 缓存头：对齐 staticHandler，先按 clean 路径设置（成功响应带，错误响应由 serve_error 去掉）
    let mut base_headers: Vec<(String, String)> = Vec::new();
    let mut etag: Option<String> = None;
    if clean.starts_with("/assets/") {
        base_headers.push((
            "cache-control".into(),
            "public, max-age=31536000, immutable".into(),
        ));
    } else if clean.starts_with("/data/") {
        base_headers.push(("cache-control".into(), "no-cache".into()));
        let name = clean.trim_start_matches('/');
        if let Some(bytes) = embedded_file(name) {
            let tag = etag_for(name, bytes);
            base_headers.push(("etag".into(), tag.clone()));
            etag = Some(tag);
        }
    } else {
        base_headers.push(("cache-control".into(), "no-cache".into()));
    }

    // 2) 对齐 FileServer：.../index.html → 301 ./
    if decoded.ends_with("/index.html") {
        return redirect("./", &query, &base_headers);
    }

    let name = clean.trim_start_matches('/').to_owned();
    let ends_with_slash = decoded.ends_with('/');
    let dir = if name.is_empty() {
        Some(&DIST)
    } else {
        DIST.get_dir(&name)
    };

    if let Some(dir) = dir {
        if !ends_with_slash {
            let base = name.rsplit('/').next().unwrap_or("");
            return redirect(&format!("{base}/"), &query, &base_headers);
        }
        let index = if name.is_empty() {
            "index.html".to_owned()
        } else {
            format!("{name}/index.html")
        };
        if let Some(bytes) = embedded_file(&index) {
            return serve_file(
                &method,
                &index,
                bytes,
                &base_headers,
                etag.as_deref(),
                req.headers(),
            );
        }
        // 目录无 index.html → 目录列表（对齐 Go dirList）
        let listing = dir_list(dir);
        let mut headers = base_headers.clone();
        headers.push(("content-type".into(), "text/html; charset=utf-8".into()));
        headers.push(("content-length".into(), listing.len().to_string()));
        let body = if method == Method::HEAD {
            Body::empty()
        } else {
            Body::from(listing)
        };
        return build_response(StatusCode::OK, &headers, body);
    }

    match embedded_file(&name) {
        Some(bytes) => serve_file(
            &method,
            &name,
            bytes,
            &base_headers,
            etag.as_deref(),
            req.headers(),
        ),
        None => not_found(),
    }
}

fn serve_file(
    method: &Method,
    name: &str,
    bytes: &'static [u8],
    base_headers: &[(String, String)],
    etag: Option<&str>,
    req_headers: &HeaderMap,
) -> Response {
    // If-None-Match（弱比较、逗号列表、*）→ 304（不带 Content-Type / Content-Length）
    if let Some(tag) = etag {
        if let Some(inm) = req_headers
            .get(header::IF_NONE_MATCH)
            .and_then(|v| v.to_str().ok())
        {
            if if_none_match_matches(inm, tag) {
                return build_response(StatusCode::NOT_MODIFIED, base_headers, Body::empty());
            }
        }
    }

    let total = bytes.len();
    let is_head = method == Method::HEAD;
    let content_type = content_type_for(name);

    if let Some(range_header) = req_headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        // 空文件忽略 Range 回 200（对齐 Go serveContent）
        if total > 0 {
            match parse_range(range_header, total) {
                Err(RangeError::Invalid) => {
                    return range_not_satisfiable("invalid range", total);
                }
                Err(RangeError::NoOverlap) => {
                    return range_not_satisfiable("invalid range: failed to overlap", total);
                }
                Ok(ranges) if ranges.len() == 1 => {
                    let (start, end) = ranges[0];
                    let mut headers = base_headers.to_vec();
                    headers.push(("content-type".into(), content_type.into()));
                    headers.push(("accept-ranges".into(), "bytes".into()));
                    headers.push((
                        "content-range".into(),
                        format!("bytes {start}-{end}/{total}"),
                    ));
                    headers.push(("content-length".into(), (end - start + 1).to_string()));
                    let body = if is_head {
                        Body::empty()
                    } else {
                        Body::from(bytes[start..=end].to_vec())
                    };
                    return build_response(StatusCode::PARTIAL_CONTENT, &headers, body);
                }
                Ok(ranges) if ranges.len() > 1 => {
                    // 对齐 Go：合计长度超过文件本身 → 忽略 Range 回 200 全量
                    let sum: usize = ranges.iter().map(|(s, e)| e - s + 1).sum();
                    if sum <= total {
                        let boundary = multipart_boundary();
                        let body = multipart_body(&ranges, bytes, total, content_type, &boundary);
                        let mut headers = base_headers.to_vec();
                        headers.push((
                            "content-type".into(),
                            format!("multipart/byteranges; boundary={boundary}"),
                        ));
                        headers.push(("accept-ranges".into(), "bytes".into()));
                        headers.push(("content-length".into(), body.len().to_string()));
                        let body = if is_head {
                            Body::empty()
                        } else {
                            Body::from(body)
                        };
                        return build_response(StatusCode::PARTIAL_CONTENT, &headers, body);
                    }
                }
                Ok(_) => {}
            }
        }
    }

    let mut headers = base_headers.to_vec();
    headers.push(("content-type".into(), content_type.into()));
    headers.push(("accept-ranges".into(), "bytes".into()));
    headers.push(("content-length".into(), total.to_string()));
    let body = if is_head {
        Body::empty()
    } else {
        Body::from(bytes.to_vec())
    };
    build_response(StatusCode::OK, &headers, body)
}

fn etag_for(name: &str, bytes: &[u8]) -> String {
    static CACHE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    if let Some(tag) = map.get(name) {
        return tag.clone();
    }
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    let tag = format!("\"{hex}\"");
    map.insert(name.to_owned(), tag.clone());
    tag
}

/// 对齐 Go `checkIfNoneMatch`：逗号分隔、`*`、弱比较（忽略 `W/` 前缀）。
pub(crate) fn if_none_match_matches(header_value: &str, etag: &str) -> bool {
    let etag_cmp = etag.strip_prefix("W/").unwrap_or(etag);
    for raw in header_value.split(',') {
        let candidate = raw.trim();
        if candidate == "*" {
            return true;
        }
        let candidate = candidate.strip_prefix("W/").unwrap_or(candidate);
        if !candidate.is_empty() && candidate == etag_cmp {
            return true;
        }
    }
    false
}

fn build_response(status: StatusCode, headers: &[(String, String)], body: Body) -> Response {
    let mut builder = Response::builder().status(status);
    for (k, v) in headers {
        builder = builder.header(k.as_str(), v.as_str());
    }
    builder.body(body).expect("valid response")
}

/// 对齐 Go `serveError`：错误响应去掉 Cache-Control / ETag，`text/plain; charset=utf-8` + nosniff。
fn serve_error(status: StatusCode, text: &str, extra: &[(String, String)]) -> Response {
    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header("x-content-type-options", "nosniff");
    for (k, v) in extra {
        builder = builder.header(k.as_str(), v.as_str());
    }
    builder
        .body(Body::from(format!("{text}\n")))
        .expect("valid response")
}

fn not_found() -> Response {
    serve_error(StatusCode::NOT_FOUND, "404 page not found", &[])
}

fn range_not_satisfiable(message: &str, total: usize) -> Response {
    serve_error(
        StatusCode::RANGE_NOT_SATISFIABLE,
        message,
        &[("content-range".into(), format!("bytes */{total}"))],
    )
}

fn redirect(location: &str, query: &str, base_headers: &[(String, String)]) -> Response {
    let mut headers = base_headers.to_vec();
    headers.push(("location".into(), format!("{location}{query}")));
    build_response(StatusCode::MOVED_PERMANENTLY, &headers, Body::empty())
}

/// 对齐 Go `dirList`：`<!doctype html>` + viewport + `<pre>` 链接列表（按名称排序）。
fn dir_list(dir: &Dir<'static>) -> String {
    let mut entries: Vec<(String, bool)> = Vec::new();
    for file in dir.files() {
        if let Some(name) = file.path().file_name().and_then(|n| n.to_str()) {
            entries.push((name.to_owned(), false));
        }
    }
    for sub in dir.dirs() {
        if let Some(name) = sub.path().file_name().and_then(|n| n.to_str()) {
            entries.push((name.to_owned(), true));
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = String::from(
        "<!doctype html>\n<meta name=\"viewport\" content=\"width=device-width\">\n<pre>\n",
    );
    for (name, is_dir) in entries {
        let mut display = name;
        if is_dir {
            display.push('/');
        }
        out.push_str(&format!(
            "<a href=\"{}\">{}</a>\n",
            escape_path(&display),
            escape_html(&display)
        ));
    }
    out.push_str("</pre>\n");
    out
}

fn escape_path(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for b in name.bytes() {
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn escape_html(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&#34;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push(hi * 16 + lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// 对齐 Go `path.Clean("/" + p)`：折叠 `.`/`..`/重复斜杠，去掉尾随斜杠（根除外）。
fn clean_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        "/".to_owned()
    } else {
        format!("/{}", parts.join("/"))
    }
}

pub(crate) enum RangeError {
    Invalid,
    NoOverlap,
}

/// 对齐 Go `parseRange`：返回重叠的闭区间列表（可能为空 → 200 全量）。
pub(crate) fn parse_range(
    header_value: &str,
    total: usize,
) -> Result<Vec<(usize, usize)>, RangeError> {
    let Some(spec) = header_value.trim().strip_prefix("bytes=") else {
        return Err(RangeError::Invalid);
    };
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut no_overlap = false;
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((start_s, end_s)) = part.split_once('-') else {
            return Err(RangeError::Invalid);
        };
        let start_s = start_s.trim();
        let end_s = end_s.trim();
        if start_s.is_empty() {
            if end_s.is_empty() || end_s.starts_with('-') {
                return Err(RangeError::Invalid);
            }
            let Ok(suffix) = end_s.parse::<usize>() else {
                return Err(RangeError::Invalid);
            };
            let suffix = suffix.min(total);
            if suffix == 0 {
                // 空文件（或 0 字节后缀）没有可满足的范围：对齐 Go 记 noOverlap
                no_overlap = true;
                continue;
            }
            ranges.push((total - suffix, total - 1));
        } else {
            let Ok(start) = start_s.parse::<usize>() else {
                return Err(RangeError::Invalid);
            };
            if start >= total {
                no_overlap = true;
                continue;
            }
            let end = if end_s.is_empty() {
                total - 1
            } else {
                let Ok(end) = end_s.parse::<usize>() else {
                    return Err(RangeError::Invalid);
                };
                if start > end {
                    return Err(RangeError::Invalid);
                }
                end.min(total - 1)
            };
            ranges.push((start, end));
        }
    }
    if no_overlap && ranges.is_empty() {
        return Err(RangeError::NoOverlap);
    }
    Ok(ranges)
}

pub(crate) fn multipart_boundary() -> String {
    let mut seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ ((std::process::id() as u64) << 32);
    let mut out = String::with_capacity(60);
    for _ in 0..30 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        out.push_str(&format!("{:02x}", (seed & 0xff) as u8));
    }
    out
}

/// 对齐 Go `multipart/byteranges` 输出格式（CRLF、每段 Content-Range + Content-Type）。
fn multipart_body(
    ranges: &[(usize, usize)],
    bytes: &[u8],
    total: usize,
    content_type: &str,
    boundary: &str,
) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, (start, end)) in ranges.iter().enumerate() {
        // 对齐 Go multipart.Writer：第一段前没有 CRLF，后续段前有 CRLF
        if i > 0 {
            out.extend_from_slice(b"\r\n");
        }
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        out.extend_from_slice(format!("Content-Range: bytes {start}-{end}/{total}\r\n").as_bytes());
        out.extend_from_slice(format!("Content-Type: {content_type}\r\n\r\n").as_bytes());
        out.extend_from_slice(&bytes[*start..=*end]);
    }
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    out
}

pub fn content_type_for(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        // Go 版在 Windows 上经注册表得到 application/javascript（内置表是 text/javascript）
        "js" | "mjs" => "application/javascript",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "txt" => "text/plain; charset=utf-8",
        "xml" => "text/xml; charset=utf-8",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        _ => "application/octet-stream",
    }
}

/// 供测试/调试：内嵌 dist 文件数。
pub fn embedded_file_count() -> usize {
    fn count(dir: &Dir<'static>) -> usize {
        dir.files().count() + dir.dirs().map(count).sum::<usize>()
    }
    count(&DIST)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find_file(dir: &Dir<'static>, ext: &str) -> Option<String> {
        for file in dir.files() {
            let is_ext = file
                .path()
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case(ext))
                .unwrap_or(false);
            if is_ext {
                return file
                    .path()
                    .strip_prefix(DIST.path())
                    .ok()
                    .map(|p| p.to_string_lossy().replace('\\', "/"));
            }
        }
        for sub in dir.dirs() {
            if let Some(found) = find_file(sub, ext) {
                return Some(found);
            }
        }
        None
    }

    fn first_file(dir: &str, ext: &str) -> String {
        let d = DIST.get_dir(dir).expect("dist dir");
        find_file(d, ext).expect("dist file")
    }

    async fn request(method: Method, uri: &str, headers: &[(&str, &str)]) -> Response {
        let mut builder = Request::builder().method(method).uri(uri);
        for (k, v) in headers {
            builder = builder.header(*k, *v);
        }
        serve(builder.body(Body::empty()).unwrap()).await
    }

    async fn body_bytes(resp: Response) -> Vec<u8> {
        axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec()
    }

    #[tokio::test]
    async fn static_cache_headers_and_304() {
        let asset = first_file("assets", "js");
        let data = first_file("data", "json");

        // 1. Vite 带 hash 的产物：一年 immutable
        let resp = request(Method::GET, &format!("/{asset}"), &[]).await;
        assert_eq!(resp.status(), StatusCode::OK);
        assert!(resp.headers()["cache-control"]
            .to_str()
            .unwrap()
            .contains("immutable"));
        assert_eq!(
            resp.headers()[header::CONTENT_TYPE],
            "application/javascript"
        );

        // 2. 词库/缩略图：no-cache + ETag
        let resp = request(Method::GET, &format!("/{data}"), &[]).await;
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(resp.headers()["cache-control"], "no-cache");
        let etag = resp.headers()["etag"].to_str().unwrap().to_owned();
        assert!(etag.starts_with('"') && etag.ends_with('"') && etag.len() == 18);
        let full_len = body_bytes(resp).await.len();

        // 3. 带 If-None-Match 再请求：304，且不再回 body / Content-Type / Content-Length
        for inm in [
            etag.clone(),
            format!("W/{etag}"),
            format!("\"other\", {etag}"),
            "*".to_owned(),
        ] {
            let resp = request(Method::GET, &format!("/{data}"), &[("if-none-match", &inm)]).await;
            assert_eq!(resp.status(), StatusCode::NOT_MODIFIED, "inm={inm}");
            assert!(resp.headers().get(header::CONTENT_TYPE).is_none());
            assert!(resp.headers().get(header::CONTENT_LENGTH).is_none());
            assert_eq!(resp.headers()["etag"], etag.as_str());
            assert!(body_bytes(resp).await.is_empty());
        }
        // 不匹配 → 200 全量
        let resp = request(
            Method::GET,
            &format!("/{data}"),
            &[("if-none-match", "\"nope\"")],
        )
        .await;
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(body_bytes(resp).await.len(), full_len);

        // 4. HTML 入口：no-cache
        let resp = request(Method::GET, "/", &[]).await;
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(resp.headers()["cache-control"], "no-cache");
        assert_eq!(
            resp.headers()[header::CONTENT_TYPE],
            "text/html; charset=utf-8"
        );
        let body = body_bytes(resp).await;
        assert!(String::from_utf8_lossy(&body).contains("<div id=\"root\">"));

        // 5. 文件不存在：404，错误响应不带 Cache-Control / ETag（对齐 Go serveError）
        let resp = request(Method::GET, "/data/missing.json", &[]).await;
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        assert!(resp.headers().get("cache-control").is_none());
        assert!(resp.headers().get("etag").is_none());
        assert_eq!(
            String::from_utf8_lossy(&body_bytes(resp).await),
            "404 page not found\n"
        );
        let resp = request(Method::GET, "/assets/missing.js", &[]).await;
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        assert!(resp.headers().get("cache-control").is_none());
    }

    #[tokio::test]
    async fn static_redirects_listing_head_and_range() {
        // /index.html → 301 ./
        let resp = request(Method::GET, "/index.html?x=1", &[]).await;
        assert_eq!(resp.status(), StatusCode::MOVED_PERMANENTLY);
        assert_eq!(resp.headers()["location"], "./?x=1");

        // 目录无尾斜杠 → 301 <base>/
        let resp = request(Method::GET, "/data", &[]).await;
        assert_eq!(resp.status(), StatusCode::MOVED_PERMANENTLY);
        assert_eq!(resp.headers()["location"], "data/");
        // 目录有尾斜杠且无 index.html → 200 目录列表（对齐 Go dirList）
        let resp = request(Method::GET, "/data/", &[]).await;
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers()[header::CONTENT_TYPE],
            "text/html; charset=utf-8"
        );
        assert_eq!(resp.headers()["cache-control"], "no-cache");
        let listing = String::from_utf8_lossy(&body_bytes(resp).await).into_owned();
        assert!(listing.starts_with(
            "<!doctype html>\n<meta name=\"viewport\" content=\"width=device-width\">\n<pre>\n"
        ));
        assert!(listing.contains("<a href=\"anima/\">anima/</a>\n"));
        assert!(listing.ends_with("</pre>\n"));

        // 未知的尾斜杠路径 → 404（对齐 Go FileServer：path.Clean 后 Open 失败）
        let resp = request(Method::GET, "/xyz/example-image-files/", &[]).await;
        assert_eq!(resp.status(), StatusCode::NOT_FOUND);
        assert!(resp.headers().get("cache-control").is_none());
        assert_eq!(
            String::from_utf8_lossy(&body_bytes(resp).await),
            "404 page not found\n"
        );

        // 路径清洗：.. 折叠到根内
        let resp = request(Method::GET, "/data/../index.html", &[]).await;
        assert_eq!(resp.status(), StatusCode::MOVED_PERMANENTLY);
        assert_eq!(resp.headers()["location"], "./");
        let resp = request(Method::GET, "/../", &[]).await;
        assert_eq!(resp.status(), StatusCode::OK);

        // HEAD：无 body，但 Content-Length 是文件大小
        let asset = first_file("assets", "js");
        let size = embedded_file(&asset).unwrap().len();
        let resp = request(Method::HEAD, &format!("/{asset}"), &[]).await;
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(resp.headers()[header::CONTENT_LENGTH], size.to_string());
        assert!(body_bytes(resp).await.is_empty());

        // Range：单段 206
        let resp = request(Method::GET, "/", &[("range", "bytes=0-9")]).await;
        assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(resp.headers()[header::CONTENT_LENGTH], "10");
        assert!(resp.headers()["content-range"]
            .to_str()
            .unwrap()
            .starts_with("bytes 0-9/"));
        assert_eq!(body_bytes(resp).await.len(), 10);

        // 多段范围 → 206 multipart/byteranges
        let resp = request(Method::GET, "/", &[("range", "bytes=0-1,3-4")]).await;
        assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
        let ctype = resp.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .to_owned();
        let boundary = ctype
            .strip_prefix("multipart/byteranges; boundary=")
            .expect("multipart content-type")
            .to_owned();
        let declared: usize = resp.headers()[header::CONTENT_LENGTH]
            .to_str()
            .unwrap()
            .parse()
            .unwrap();
        let body = body_bytes(resp).await;
        assert_eq!(body.len(), declared);
        let text = String::from_utf8_lossy(&body);
        assert!(text.starts_with(&format!("--{boundary}\r\nContent-Range: bytes 0-1/")));
        assert!(text.contains(&format!("\r\n--{boundary}\r\nContent-Range: bytes 3-4/")));
        assert!(text.ends_with(&format!("\r\n--{boundary}--\r\n")));

        // 越界范围 → 416 + Content-Range bytes */total，且不带 Cache-Control
        let full = embedded_file("index.html").unwrap().len();
        let resp = request(Method::GET, "/", &[("range", "bytes=999999999-")]).await;
        assert_eq!(resp.status(), StatusCode::RANGE_NOT_SATISFIABLE);
        assert_eq!(
            resp.headers()["content-range"],
            format!("bytes */{full}").as_str()
        );
        assert!(resp.headers().get("cache-control").is_none());
        assert_eq!(
            String::from_utf8_lossy(&body_bytes(resp).await),
            "invalid range: failed to overlap\n"
        );
    }
}
