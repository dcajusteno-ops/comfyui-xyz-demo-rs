//! 主题壁纸存储（`/xyz/theme/wallpaper`，对齐 `internal/api/theme.go` / `server/theme.ts`）：
//!
//! - `GET    /xyz/theme/wallpaper`         → `{ success, files: string[] }`
//! - `POST   /xyz/theme/wallpaper`         → multipart 字段 image → `{ success, ref }`
//! - `GET    /xyz/theme/wallpaper/<ref>`   → 图片本体（Range / HEAD）
//! - `DELETE /xyz/theme/wallpaper/<ref>`   → `{ success }`
//!
//! 文件名 = 内容 sha256 + MIME 白名单推导的扩展名：天然去重、防路径穿越、不信任客户端文件名。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use axum::body::Body;
use axum::extract::{FromRequest, Multipart, Request};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::response::Response;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::storage::{http_date, send_json};

pub const WALLPAPER_ROUTE_PREFIX: &str = "/xyz/theme/wallpaper";
pub const THEME_MAX_WALLPAPER_BYTES: usize = 20 * 1024 * 1024;

const WALLPAPER_EXTS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "avif"];

pub struct ThemeStore {
    root: PathBuf,
    in_memory: bool,
    mem: Mutex<HashMap<String, MemoryWallpaper>>,
}

struct MemoryWallpaper {
    data: Vec<u8>,
}

impl ThemeStore {
    pub fn new(root: PathBuf, in_memory: bool) -> Self {
        Self {
            root,
            in_memory,
            mem: Mutex::new(HashMap::new()),
        }
    }

    fn dir(&self) -> PathBuf {
        self.root.join("data").join("theme").join("wallpapers")
    }

    pub async fn handle(&self, req: Request) -> Response {
        let path = req.uri().path().to_owned();
        let rest = path
            .strip_prefix(WALLPAPER_ROUTE_PREFIX)
            .unwrap_or("")
            .to_owned();
        let method = req.method().clone();

        if rest.is_empty() || rest == "/" {
            return match method {
                Method::GET => send_json(200, &json!({"success": true, "files": self.list()})),
                Method::POST => self.upload(req).await,
                _ => method_not_allowed(),
            };
        }

        let reference = rest.strip_prefix('/').unwrap_or(&rest).to_owned();
        if !is_valid_wallpaper_ref(&reference) {
            return send_json(
                400,
                &json!({"success": false, "error": "invalid wallpaper ref"}),
            );
        }

        match method {
            Method::GET | Method::HEAD => self.serve(&reference, req),
            Method::DELETE => {
                self.remove(&reference);
                send_json(200, &json!({"success": true}))
            }
            _ => method_not_allowed(),
        }
    }

    fn list(&self) -> Vec<String> {
        if self.in_memory {
            let mem = self.mem.lock().unwrap_or_else(|e| e.into_inner());
            let mut out: Vec<String> = mem.keys().cloned().collect();
            out.sort();
            return out;
        }
        let Ok(entries) = fs::read_dir(self.dir()) else {
            return Vec::new();
        };
        let mut out: Vec<String> = entries
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| is_valid_wallpaper_ref(name))
            .collect();
        out.sort();
        out
    }

    async fn upload(&self, req: Request) -> Response {
        let content_type = req
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned();
        if !content_type.starts_with("multipart/form-data") {
            return send_json(
                400,
                &json!({"success": false, "error": "请求必须为 multipart/form-data"}),
            );
        }
        let mut multipart = match Multipart::from_request(req, &()).await {
            Ok(multipart) => multipart,
            Err(_) => {
                return send_json(
                    400,
                    &json!({"success": false, "error": "请求必须为 multipart/form-data"}),
                );
            }
        };

        // 先找 Content-Type 以 image/ 开头的段；退而求其次找 name=image（对齐 TS 的挑选顺序）
        let mut picked: Option<(String, Vec<u8>)> = None;
        let mut fallback: Option<(String, Vec<u8>)> = None;
        loop {
            let field = match multipart.next_field().await {
                Ok(Some(field)) => field,
                Ok(None) => break,
                Err(_) => {
                    return send_json(
                        400,
                        &json!({"success": false, "error": "multipart 解析失败"}),
                    );
                }
            };
            let name = field.name().map(str::to_owned);
            let mime = part_mime(field.content_type().unwrap_or(""));
            if mime.starts_with("image/") {
                match read_field_limited(field, THEME_MAX_WALLPAPER_BYTES).await {
                    Ok(data) => picked = Some((mime, data)),
                    Err(err) => {
                        return send_json(500, &json!({"success": false, "error": err}));
                    }
                }
                break;
            }
            if fallback.is_none() && name.as_deref() == Some("image") {
                match read_field_limited(field, THEME_MAX_WALLPAPER_BYTES).await {
                    Ok(data) => fallback = Some((mime, data)),
                    Err(err) => {
                        return send_json(500, &json!({"success": false, "error": err}));
                    }
                }
            }
        }
        let Some((mime, data)) = picked.or(fallback) else {
            return send_json(
                400,
                &json!({"success": false, "error": "缺少图片字段（image）"}),
            );
        };

        // 扩展名只认 MIME 白名单，不信任客户端文件名
        let Some(ext) = ext_by_mime(&mime) else {
            return send_json(
                415,
                &json!({"success": false, "error": format!("不支持的图片类型：{mime}")}),
            );
        };
        if data.is_empty() || data.len() > THEME_MAX_WALLPAPER_BYTES {
            return send_json(
                413,
                &json!({"success": false, "error": "图片大小需在 1B ~ 20MB 之间"}),
            );
        }

        let mut hasher = Sha256::new();
        hasher.update(&data);
        let digest = hasher.finalize();
        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        let reference = format!("{hex}.{ext}");

        if self.in_memory {
            let mut mem = self.mem.lock().unwrap_or_else(|e| e.into_inner());
            mem.insert(reference.clone(), MemoryWallpaper { data });
        } else {
            let dir = self.dir();
            if let Err(err) = fs::create_dir_all(&dir) {
                return send_json(500, &json!({"success": false, "error": err.to_string()}));
            }
            // 同一份内容重复上传 → 同一个 ref，直接复用（内容哈希命名天然幂等）
            if let Err(err) = fs::write(dir.join(&reference), &data) {
                return send_json(500, &json!({"success": false, "error": err.to_string()}));
            }
        }
        send_json(200, &json!({"success": true, "ref": reference}))
    }

    fn serve(&self, reference: &str, req: Request) -> Response {
        let ext = reference.rsplit('.').next().unwrap_or("");
        let mime = mime_by_ext(ext).unwrap_or("application/octet-stream");
        let cache_control = "private, max-age=31536000, immutable";

        let (data, modified): (Vec<u8>, Option<SystemTime>) = if self.in_memory {
            let mem = self.mem.lock().unwrap_or_else(|e| e.into_inner());
            match mem.get(reference) {
                Some(hit) => (hit.data.clone(), None),
                None => return wallpaper_not_found(cache_control),
            }
        } else {
            let path = self.dir().join(reference);
            let Ok(bytes) = fs::read(&path) else {
                return wallpaper_not_found(cache_control);
            };
            let modified = fs::metadata(&path).ok().and_then(|m| m.modified().ok());
            (bytes, modified)
        };

        serve_content(
            req.method(),
            &data,
            mime,
            cache_control,
            modified,
            req.headers(),
        )
    }

    fn remove(&self, reference: &str) {
        if self.in_memory {
            let mut mem = self.mem.lock().unwrap_or_else(|e| e.into_inner());
            mem.remove(reference);
            return;
        }
        let _ = fs::remove_file(self.dir().join(reference));
    }
}

fn method_not_allowed() -> Response {
    send_json(
        405,
        &json!({"success": false, "error": "Method Not Allowed"}),
    )
}

/// 404 保留 `Cache-Control`（对齐 Go：先设头再 SendJSON 覆盖 Content-Type）。
fn wallpaper_not_found(cache_control: &str) -> Response {
    let mut resp = send_json(
        404,
        &json!({"success": false, "error": "wallpaper not found"}),
    );
    if let Ok(value) = cache_control.parse() {
        resp.headers_mut().insert(header::CACHE_CONTROL, value);
    }
    resp
}

async fn read_field_limited(
    mut field: axum::extract::multipart::Field<'_>,
    max: usize,
) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    loop {
        match field.chunk().await {
            Ok(Some(chunk)) => {
                data.extend_from_slice(&chunk);
                if data.len() > max {
                    break;
                }
            }
            Ok(None) => break,
            Err(err) => return Err(err.to_string()),
        }
    }
    Ok(data)
}

/// 去掉 `image/png; charset=x` 这类参数并统一小写。
fn part_mime(raw: &str) -> String {
    raw.split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

fn ext_by_mime(mime: &str) -> Option<&'static str> {
    match mime {
        "image/png" => Some("png"),
        "image/jpeg" | "image/jpg" => Some("jpg"),
        "image/webp" => Some("webp"),
        "image/gif" => Some("gif"),
        "image/avif" => Some("avif"),
        _ => None,
    }
}

fn mime_by_ext(ext: &str) -> Option<&'static str> {
    match ext {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "avif" => Some("image/avif"),
        _ => None,
    }
}

/// 对齐 Go `wallpaperRefRe`：`^[0-9a-f]{64}\.(png|jpg|jpeg|webp|gif|avif)$`。
pub fn is_valid_wallpaper_ref(reference: &str) -> bool {
    let Some((hash, ext)) = reference.split_once('.') else {
        return false;
    };
    if hash.len() != 64 || !hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return false;
    }
    WALLPAPER_EXTS.contains(&ext)
}

/// 对齐 Go `http.ServeContent` 的常用子集：HEAD、单段 Range、416、Content-Length、Last-Modified。
/// （多段 Range 忽略并回 200 全量；If-Modified-Since / If-Range 未实现，见 PORT_DIFF_AND_TODO。）
fn serve_content(
    method: &Method,
    data: &[u8],
    mime: &str,
    cache_control: &str,
    modified: Option<SystemTime>,
    req_headers: &HeaderMap,
) -> Response {
    let total = data.len();
    let is_head = method == Method::HEAD;

    if let Some(range_header) = req_headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        if total > 0 {
            match parse_single_range(range_header, total) {
                RangeResult::Single(start, end) => {
                    let mut headers = base_headers(mime, cache_control, modified);
                    headers.push(("accept-ranges".into(), "bytes".into()));
                    headers.push((
                        "content-range".into(),
                        format!("bytes {start}-{end}/{total}"),
                    ));
                    headers.push(("content-length".into(), (end - start + 1).to_string()));
                    let body = if is_head {
                        Body::empty()
                    } else {
                        Body::from(data[start..=end].to_vec())
                    };
                    return build_response(StatusCode::PARTIAL_CONTENT, &headers, body);
                }
                RangeResult::Ignore => {}
                RangeResult::Unsatisfiable(message) => {
                    return serve_error(
                        StatusCode::RANGE_NOT_SATISFIABLE,
                        message,
                        &[("content-range".into(), format!("bytes */{total}"))],
                    );
                }
            }
        }
    }

    let mut headers = base_headers(mime, cache_control, modified);
    headers.push(("accept-ranges".into(), "bytes".into()));
    headers.push(("content-length".into(), total.to_string()));
    let body = if is_head {
        Body::empty()
    } else {
        Body::from(data.to_vec())
    };
    build_response(StatusCode::OK, &headers, body)
}

fn base_headers(
    mime: &str,
    cache_control: &str,
    modified: Option<SystemTime>,
) -> Vec<(String, String)> {
    let mut headers = vec![
        ("content-type".into(), mime.to_owned()),
        ("cache-control".into(), cache_control.to_owned()),
    ];
    if let Some(time) = modified {
        headers.push(("last-modified".into(), http_date(time)));
    }
    headers
}

fn build_response(status: StatusCode, headers: &[(String, String)], body: Body) -> Response {
    let mut builder = Response::builder().status(status);
    for (k, v) in headers {
        builder = builder.header(k.as_str(), v.as_str());
    }
    builder.body(body).expect("valid response")
}

/// 对齐 Go `serveError`：错误响应去掉 Cache-Control / Last-Modified，`text/plain` + nosniff。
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

enum RangeResult {
    Single(usize, usize),
    Ignore,
    Unsatisfiable(&'static str),
}

fn parse_single_range(header_value: &str, total: usize) -> RangeResult {
    let Some(spec) = header_value.trim().strip_prefix("bytes=") else {
        return RangeResult::Unsatisfiable("invalid range");
    };
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut no_overlap = false;
    for part in spec.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((start_s, end_s)) = part.split_once('-') else {
            return RangeResult::Unsatisfiable("invalid range");
        };
        let start_s = start_s.trim();
        let end_s = end_s.trim();
        if start_s.is_empty() {
            let Ok(suffix) = end_s.parse::<usize>() else {
                return RangeResult::Unsatisfiable("invalid range");
            };
            let suffix = suffix.min(total);
            ranges.push((total - suffix, total - 1));
        } else {
            let Ok(start) = start_s.parse::<usize>() else {
                return RangeResult::Unsatisfiable("invalid range");
            };
            if start >= total {
                no_overlap = true;
                continue;
            }
            let end = if end_s.is_empty() {
                total - 1
            } else {
                let Ok(end) = end_s.parse::<usize>() else {
                    return RangeResult::Unsatisfiable("invalid range");
                };
                if start > end {
                    return RangeResult::Unsatisfiable("invalid range");
                }
                end.min(total - 1)
            };
            ranges.push((start, end));
        }
    }
    if no_overlap && ranges.is_empty() {
        return RangeResult::Unsatisfiable("invalid range: failed to overlap");
    }
    if ranges.len() == 1 {
        return RangeResult::Single(ranges[0].0, ranges[0].1);
    }
    RangeResult::Ignore
}

#[allow(dead_code)]
fn _assert_path(_: &Path) {}
