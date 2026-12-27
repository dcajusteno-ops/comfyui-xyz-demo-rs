//! Danbooru 图片同源代理（`/xyz/anima/image`，对齐 `internal/api/anima_image.go` / `server/animaImage.ts`）。
//!
//! 浏览器直连 cdn.donmai.us 会带 `Sec-Fetch-Site: cross-site`，被 Cloudflare 热链保护回 403；
//! 服务端请求不带该头，可以正常取图；只放行 `donmai.us` 域，避免 SSRF。

use axum::body::Body;
use axum::extract::Request;
use axum::http::{header, Method, StatusCode};
use axum::response::Response;
use serde_json::json;

use crate::query::query_get;
use crate::storage::send_json;

pub const ANIMA_IMAGE_ROUTE: &str = "/xyz/anima/image";
const MAX_ANIMA_IMAGE_BYTES: usize = 20 << 20;
/// Cloudflare 对 UA 敏感：Mozilla / Go 默认 UA 会被 403，插件同款 UA 实测 200。
const ANIMA_IMAGE_USER_AGENT: &str =
    "Anima-Tools-Danbooru/1.0 (+https://github.com/nregret/Comfyui-Anima-Tools)";
const ANIMA_IMAGE_ACCEPT: &str = "image/avif,image/webp,image/png,image/jpeg,image/*;q=0.8";

/// 只允许 https 的 `donmai.us` 域（含子域）。
pub fn is_allowed_anima_image_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    let Some(rest) = strip_prefix_ignore_ascii_case(trimmed, "https://") else {
        return false;
    };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.is_empty() {
        return false;
    }
    if authority
        .chars()
        .any(|c| c.is_whitespace() || c.is_control())
    {
        return false;
    }
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    if host_port.starts_with('[') {
        return false;
    }
    let host = host_port
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    host == "donmai.us" || host.ends_with(".donmai.us")
}

fn strip_prefix_ignore_ascii_case<'a>(value: &'a str, prefix: &str) -> Option<&'a str> {
    if value.len() >= prefix.len() && value[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&value[prefix.len()..])
    } else {
        None
    }
}

pub async fn handle(client: &reqwest::Client, req: Request) -> Response {
    if *req.method() != Method::GET {
        return send_json(
            405,
            &json!({"success": false, "error": "Method Not Allowed"}),
        );
    }
    let target = query_get(req.uri(), "url").unwrap_or_default();
    if !is_allowed_anima_image_url(&target) {
        return send_json(
            400,
            &json!({"success": false, "error": "url must be an https image URL on donmai.us"}),
        );
    }

    // 刻意不带 Sec-Fetch-*：那是浏览器才会发、且会触发 CDN 热链拦截的头
    let resp = match client
        .get(&target)
        .header(header::USER_AGENT, ANIMA_IMAGE_USER_AGENT)
        .header(header::ACCEPT, ANIMA_IMAGE_ACCEPT)
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(err) => {
            return send_json(502, &json!({"success": false, "error": err.to_string()}));
        }
    };

    if resp.status() != reqwest::StatusCode::OK {
        return send_json(
            502,
            &json!({
                "success": false,
                "error": format!("Danbooru image HTTP {}", resp.status().as_u16()),
            }),
        );
    }
    // 重定向后的最终地址也必须在白名单内
    if !is_allowed_anima_image_url(resp.url().as_str()) {
        return send_json(
            502,
            &json!({"success": false, "error": "redirected to a non-donmai host"}),
        );
    }

    let content_type = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    if !content_type.to_ascii_lowercase().starts_with("image/") {
        return send_json(
            502,
            &json!({"success": false, "error": "upstream did not return an image"}),
        );
    }
    if resp.content_length().unwrap_or(0) as usize > MAX_ANIMA_IMAGE_BYTES {
        return send_json(
            502,
            &json!({"success": false, "error": "image exceeds 20MB"}),
        );
    }

    let mut data: Vec<u8> = Vec::new();
    let mut resp = resp;
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                data.extend_from_slice(&chunk);
                if data.len() > MAX_ANIMA_IMAGE_BYTES {
                    return send_json(
                        502,
                        &json!({"success": false, "error": "image exceeds 20MB"}),
                    );
                }
            }
            Ok(None) => break,
            Err(err) => {
                return send_json(502, &json!({"success": false, "error": err.to_string()}));
            }
        }
    }

    // URL 带 md5 文件 key，内容不可变；浏览器缓存一天
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CONTENT_LENGTH, data.len().to_string())
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .header("x-content-type-options", "nosniff")
        .body(Body::from(data))
        .expect("valid response")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlist_matches_go() {
        for raw in [
            "https://cdn.donmai.us/sample/65/08/a.jpg",
            "https://danbooru.donmai.us/data/a.jpg",
            "https://media.donmai.us/a.webp",
            "https://donmai.us/a.jpg",
            "HTTPS://CDN.DONMAI.US/a.jpg",
            "https://cdn.donmai.us:443/a.jpg",
        ] {
            assert!(is_allowed_anima_image_url(raw), "expected allowed: {raw}");
        }
        for raw in [
            "http://cdn.donmai.us/a.jpg",
            "https://evil.example/a.jpg",
            "https://cdn.donmai.us.evil.example/a.jpg",
            "https://127.0.0.1/a.jpg",
            "file:///etc/passwd",
            "",
            "https://donmai.us./a.jpg",
            "https://[::1]/a.jpg",
        ] {
            assert!(!is_allowed_anima_image_url(raw), "expected denied: {raw}");
        }
    }
}
