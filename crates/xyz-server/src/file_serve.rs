//! 对齐 Go `http.ServeContent` 的文件服务子集（`/xyz/images/file` 与 `/xyz/images/example-images/file/*` 共用）：
//! `Last-Modified` / `If-Match` / `If-Unmodified-Since` / `If-None-Match` / `If-Modified-Since` / `If-Range` /
//! 单段与多段 Range（`multipart/byteranges`）/ 416（清缓存头）/ HEAD；正文流式读盘。

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::{Body, Bytes};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::Response;
use serde_json::json;

use crate::static_files;
use crate::storage::{http_date, send_json};

/// 基础头（`Content-Type`、可选 `ETag`、`Cache-Control`、`X-Content-Type-Options`）由调用方设置；
/// 本函数补齐 `Last-Modified` / `Accept-Ranges` / `Content-Length` / `Content-Range` 并处理条件请求与 Range。
pub async fn serve_content(
    method: &Method,
    mut file: tokio::fs::File,
    size: u64,
    mtime: Option<SystemTime>,
    mut headers: HeaderMap,
    req_headers: &HeaderMap,
) -> Response {
    let etag = headers
        .get("etag")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let part_content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_owned();

    if let Some(mtime) = mtime {
        if !is_zero_time(mtime) {
            if let Ok(value) = HeaderValue::from_str(&http_date(mtime)) {
                headers.insert(header::LAST_MODIFIED, value);
            }
        }
    }

    // checkPreconditions（RFC 7232 §6）
    if let Some(im) = header_str(req_headers, header::IF_MATCH) {
        if !if_match_ok(im, &etag) {
            return build_response(StatusCode::PRECONDITION_FAILED, &headers, Body::empty());
        }
    } else if let Some(ius) = header_str(req_headers, header::IF_UNMODIFIED_SINCE) {
        if let (Some(t), Some(m)) = (parse_http_date(ius), mtime) {
            if unix_secs(m) > unix_secs(t) {
                return build_response(StatusCode::PRECONDITION_FAILED, &headers, Body::empty());
            }
        }
    }
    let mut none_match_none = true;
    if let Some(inm) = header_str(req_headers, header::IF_NONE_MATCH) {
        none_match_none = false;
        if static_files::if_none_match_matches(inm, &etag) {
            if method == Method::GET || method == Method::HEAD {
                return not_modified(&mut headers);
            }
            return build_response(StatusCode::PRECONDITION_FAILED, &headers, Body::empty());
        }
    }
    if none_match_none {
        if let Some(ims) = header_str(req_headers, header::IF_MODIFIED_SINCE) {
            if let (Some(t), Some(m)) = (parse_http_date(ims), mtime) {
                if unix_secs(m) <= unix_secs(t) {
                    return not_modified(&mut headers);
                }
            }
        }
    }
    let mut range_header = header_str(req_headers, header::RANGE);
    if let (Some(_), Some(ir)) = (range_header, header_str(req_headers, header::IF_RANGE)) {
        if !if_range_ok(ir, &etag, mtime) {
            range_header = None;
        }
    }

    if let Some(range) = range_header {
        match static_files::parse_range(range, size as usize) {
            Err(static_files::RangeError::Invalid) => {
                return range_error(&headers, size, "invalid range", false);
            }
            Err(static_files::RangeError::NoOverlap) => {
                if size != 0 {
                    return range_error(&headers, size, "invalid range: failed to overlap", true);
                }
            }
            Ok(ranges) => {
                let sum: u64 = ranges.iter().map(|(s, e)| (e - s + 1) as u64).sum();
                if sum <= size && ranges.len() == 1 {
                    let (start, end) = ranges[0];
                    let len = (end - start + 1) as u64;
                    if let Ok(value) = HeaderValue::from_str(&format!("bytes {start}-{end}/{size}"))
                    {
                        headers.insert(header::CONTENT_RANGE, value);
                    }
                    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                    if let Ok(value) = HeaderValue::from_str(&len.to_string()) {
                        headers.insert(header::CONTENT_LENGTH, value);
                    }
                    let body = if *method == Method::HEAD {
                        Body::empty()
                    } else {
                        file_range_body(file, start as u64, len)
                    };
                    return build_response(StatusCode::PARTIAL_CONTENT, &headers, body);
                }
                if sum <= size && ranges.len() > 1 {
                    let boundary = static_files::multipart_boundary();
                    let multipart = match multipart_file_body(
                        &mut file,
                        &ranges,
                        size as usize,
                        &part_content_type,
                        &boundary,
                    )
                    .await
                    {
                        Ok(bytes) => bytes,
                        Err(err) => {
                            return send_json(
                                500,
                                &json!({"success": false, "error": err.to_string()}),
                            );
                        }
                    };
                    if let Ok(value) =
                        HeaderValue::from_str(&format!("multipart/byteranges; boundary={boundary}"))
                    {
                        headers.insert(header::CONTENT_TYPE, value);
                    }
                    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                    if let Ok(value) = HeaderValue::from_str(&multipart.len().to_string()) {
                        headers.insert(header::CONTENT_LENGTH, value);
                    }
                    let body = if *method == Method::HEAD {
                        Body::empty()
                    } else {
                        Body::from(multipart)
                    };
                    return build_response(StatusCode::PARTIAL_CONTENT, &headers, body);
                }
            }
        }
    }

    headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    if let Ok(value) = HeaderValue::from_str(&size.to_string()) {
        headers.insert(header::CONTENT_LENGTH, value);
    }
    let body = if *method == Method::HEAD {
        Body::empty()
    } else {
        file_range_body(file, 0, size)
    };
    build_response(StatusCode::OK, &headers, body)
}

fn unix_secs(time: SystemTime) -> i64 {
    match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => {
            let d = e.duration();
            let mut secs = d.as_secs() as i64;
            if d.subsec_nanos() > 0 {
                secs += 1;
            }
            -secs
        }
    }
}

fn is_zero_time(time: SystemTime) -> bool {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() == 0)
        .unwrap_or(false)
}

fn header_str(headers: &HeaderMap, name: header::HeaderName) -> Option<&str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

fn build_response(status: StatusCode, headers: &HeaderMap, body: Body) -> Response {
    let mut builder = Response::builder().status(status);
    for (name, value) in headers.iter() {
        builder = builder.header(name.as_str(), value.as_bytes());
    }
    builder.body(body).expect("valid response")
}

fn not_modified(headers: &mut HeaderMap) -> Response {
    headers.remove(header::CONTENT_TYPE);
    headers.remove(header::CONTENT_LENGTH);
    headers.remove(header::CONTENT_ENCODING);
    if headers.contains_key("etag") {
        headers.remove(header::LAST_MODIFIED);
    }
    build_response(StatusCode::NOT_MODIFIED, headers, Body::empty())
}

fn range_error(
    headers: &HeaderMap,
    size: u64,
    message: &str,
    with_content_range: bool,
) -> Response {
    // 对齐 Go `serveError`：416 错误响应清掉 Cache-Control / Content-Encoding / ETag / Last-Modified
    let mut h = headers.clone();
    h.remove(header::CONTENT_LENGTH);
    h.remove(header::CACHE_CONTROL);
    h.remove(header::CONTENT_ENCODING);
    h.remove("etag");
    h.remove(header::LAST_MODIFIED);
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    if with_content_range {
        if let Ok(value) = HeaderValue::from_str(&format!("bytes */{size}")) {
            h.insert(header::CONTENT_RANGE, value);
        }
    }
    build_response(
        StatusCode::RANGE_NOT_SATISFIABLE,
        &h,
        Body::from(format!("{message}\n")),
    )
}

fn if_match_ok(header_value: &str, etag: &str) -> bool {
    for raw in header_value.split(',') {
        let candidate = raw.trim();
        if candidate == "*" {
            return true;
        }
        if candidate == etag && candidate.starts_with('"') {
            return true;
        }
    }
    false
}

fn if_range_ok(value: &str, etag: &str, mtime: Option<SystemTime>) -> bool {
    let value = value.trim();
    if value.starts_with('"') || value.starts_with("W/") {
        return value == etag && value.starts_with('"');
    }
    let Some(mtime) = mtime else {
        return false;
    };
    match parse_http_date(value) {
        Some(t) => unix_secs(t) == unix_secs(mtime),
        None => false,
    }
}

fn parse_http_date(value: &str) -> Option<SystemTime> {
    // IMF-fixdate: "Mon, 02 Jan 2006 15:04:05 GMT"
    let value = value.trim();
    let (_, rest) = value.split_once(", ")?;
    let mut parts = rest.split_whitespace();
    let day: u32 = parts.next()?.parse().ok()?;
    let month = match parts.next()? {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year: i64 = parts.next()?.parse().ok()?;
    let time = parts.next()?;
    if parts.next()? != "GMT" {
        return None;
    }
    let mut tp = time.split(':');
    let hh: i64 = tp.next()?.parse().ok()?;
    let mm: i64 = tp.next()?.parse().ok()?;
    let ss: i64 = tp.next()?.parse().ok()?;
    if tp.next().is_some() || hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    let days = days_from_civil(year, month, day);
    let secs = days * 86_400 + hh * 3600 + mm * 60 + ss;
    if secs >= 0 {
        Some(UNIX_EPOCH + Duration::from_secs(secs as u64))
    } else {
        Some(UNIX_EPOCH - Duration::from_secs((-secs) as u64))
    }
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

fn file_range_body(file: tokio::fs::File, start: u64, len: u64) -> Body {
    use futures_util::stream;
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let state = Some((file, start, len));
    let stream = stream::unfold(state, |state| async move {
        let (mut file, start, remaining) = state?;
        if remaining == 0 {
            return None;
        }
        if start > 0 {
            if let Err(err) = file.seek(std::io::SeekFrom::Start(start)).await {
                return Some((Err(err), None));
            }
        }
        let to_read = remaining.min(64 * 1024) as usize;
        let mut buf = vec![0u8; to_read];
        match file.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                let next_remaining = remaining - n as u64;
                let next = if next_remaining == 0 {
                    None
                } else {
                    Some((file, 0, next_remaining))
                };
                Some((Ok::<Bytes, std::io::Error>(Bytes::from(buf)), next))
            }
            Err(err) => Some((Err(err), None)),
        }
    });
    Body::from_stream(stream)
}

async fn multipart_file_body(
    file: &mut tokio::fs::File,
    ranges: &[(usize, usize)],
    total: usize,
    content_type: &str,
    boundary: &str,
) -> std::io::Result<Vec<u8>> {
    use tokio::io::{AsyncReadExt, AsyncSeekExt};
    let mut out = Vec::new();
    for (i, (start, end)) in ranges.iter().enumerate() {
        if i > 0 {
            out.extend_from_slice(b"\r\n");
        }
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        out.extend_from_slice(format!("Content-Range: bytes {start}-{end}/{total}\r\n").as_bytes());
        out.extend_from_slice(format!("Content-Type: {content_type}\r\n\r\n").as_bytes());
        let len = end - start + 1;
        let mut buf = vec![0u8; len];
        file.seek(std::io::SeekFrom::Start(*start as u64)).await?;
        file.read_exact(&mut buf).await?;
        out.extend_from_slice(&buf);
    }
    out.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_date_round_trip() {
        let t = UNIX_EPOCH + Duration::from_secs(1_760_000_000);
        let text = http_date(t);
        assert_eq!(text, "Thu, 09 Oct 2025 08:53:20 GMT");
        assert_eq!(unix_secs(parse_http_date(&text).unwrap()), 1_760_000_000);
        assert!(parse_http_date("garbage").is_none());
    }
}
