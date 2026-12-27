//! 示例图领域逻辑（对齐 `internal/media/{exampleimages.go,ssrf.go}` / `server/exampleImages.ts`）：
//! SSRF 私网判定与 URL 白名单、模型类型/哈希归一化、远端媒体提取、文件名/排序/安全路径解析。
//! 网络与磁盘 I/O 在 `xyz-server::media`。

use std::net::IpAddr;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::gopath;

pub const SUPPORTED_IMAGE_EXTS: &[&str] =
    &[".jpg", ".jpeg", ".png", ".webp", ".gif", ".bmp", ".avif"];
pub const SUPPORTED_VIDEO_EXTS: &[&str] = &[".mp4", ".webm", ".mov", ".m4v"];

pub fn is_supported_image_ext(ext: &str) -> bool {
    SUPPORTED_IMAGE_EXTS.contains(&ext)
}

pub fn is_supported_video_ext(ext: &str) -> bool {
    SUPPORTED_VIDEO_EXTS.contains(&ext)
}

pub fn is_supported_ext(ext: &str) -> bool {
    is_supported_image_ext(ext) || is_supported_video_ext(ext)
}

pub fn mime_by_ext(ext: &str) -> Option<&'static str> {
    match ext {
        ".jpg" | ".jpeg" => Some("image/jpeg"),
        ".png" => Some("image/png"),
        ".webp" => Some("image/webp"),
        ".gif" => Some("image/gif"),
        ".bmp" => Some("image/bmp"),
        ".avif" => Some("image/avif"),
        ".mp4" => Some("video/mp4"),
        ".webm" => Some("video/webm"),
        ".mov" => Some("video/quicktime"),
        ".m4v" => Some("video/mp4"),
        _ => None,
    }
}

pub fn ext_by_content_type(content_type: &str) -> Option<&'static str> {
    match content_type {
        "image/jpeg" => Some(".jpeg"),
        "image/jpg" => Some(".jpg"),
        "image/png" => Some(".png"),
        "image/webp" => Some(".webp"),
        "image/gif" => Some(".gif"),
        "image/bmp" => Some(".bmp"),
        "image/avif" => Some(".avif"),
        "video/mp4" => Some(".mp4"),
        "video/webm" => Some(".webm"),
        "video/quicktime" => Some(".mov"),
        "video/x-m4v" => Some(".m4v"),
        _ => None,
    }
}

/// 对齐 `ExampleProgress`（字段顺序与 Go 结构体一致）。
#[derive(Debug, Clone, Serialize)]
pub struct ExampleProgress {
    pub total: usize,
    pub completed: usize,
    pub current_model: String,
    pub status: String,
    pub errors: Vec<String>,
    pub last_error: Option<String>,
    pub start_time: Option<f64>,
    pub end_time: Option<f64>,
    pub processed_models: Vec<String>,
    pub refreshed_models: Vec<String>,
    pub failed_models: Vec<String>,
    pub reprocessed_models: Vec<String>,
}

/// 对齐 Go `makeProgress`。
pub fn make_progress(total: usize, status: &str, now_ms: f64) -> ExampleProgress {
    ExampleProgress {
        total,
        completed: 0,
        current_model: String::new(),
        status: status.to_owned(),
        errors: Vec::new(),
        last_error: None,
        start_time: if status != "idle" { Some(now_ms) } else { None },
        end_time: None,
        processed_models: Vec::new(),
        refreshed_models: Vec::new(),
        failed_models: Vec::new(),
        reprocessed_models: Vec::new(),
    }
}

/// 对齐 `LocalExampleFile`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LocalExampleFile {
    pub name: String,
    pub path: String,
    pub extension: String,
    pub is_video: bool,
    #[serde(rename = "type")]
    pub kind: String,
    pub source: String,
}

/// 对齐 `DownloadMedia`。
#[derive(Debug, Clone, Serialize)]
pub struct DownloadMedia {
    pub url: String,
    pub index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    pub source: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

/// 对齐 `DownloadResult`（`files`/`errors` 为 None 时序列化为 `null`，与 Go nil 切片一致）。
#[derive(Debug, Clone, Serialize)]
pub struct DownloadResult {
    pub hash: String,
    pub ok: bool,
    pub files: Option<Vec<LocalExampleFile>>,
    pub downloaded: usize,
    pub skipped: usize,
    pub errors: Option<Vec<String>>,
    pub no_media: bool,
}

/// 对齐 `LoraItem`（宽松对象）。
#[derive(Debug, Clone, Default, Serialize)]
pub struct LoraItem {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model_type: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sha256: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub file_path: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub file_name: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub civitai: Option<Map<String, Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    #[serde(skip)]
    pub raw: Map<String, Value>,
}

// ---- SSRF ----

/// 对齐 `isPrivateIp`：
/// IPv6（`::`/`::1`/`fe80` link-local/`fc`/`fd` unique local/`::ffff:` 映射 IPv4）与 IPv4 私网段。
/// 注意：非法 IPv4（段数不对/超范围）按私有处理（fail-closed）。
pub fn is_private_ip(ip: &str) -> bool {
    if ip.contains(':') {
        let lower = ip.to_lowercase();
        if lower == "::" || lower == "::1" {
            return true;
        }
        if lower.starts_with("fe80") {
            return true;
        }
        if lower.starts_with("fc") || lower.starts_with("fd") {
            return true;
        }
        if let Some(mapped) = ipv4_mapped(&lower) {
            return is_private_ip(mapped);
        }
        return false;
    }
    let parts: Vec<&str> = ip.split('.').collect();
    if parts.len() != 4 {
        return true;
    }
    let mut nums = [0i32; 4];
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() || part.len() > 3 {
            return true;
        }
        let mut n = 0i32;
        for c in part.chars() {
            if !c.is_ascii_digit() {
                return true;
            }
            n = n * 10 + (c as i32 - '0' as i32);
        }
        if n > 255 {
            return true;
        }
        nums[i] = n;
    }
    let (a, b) = (nums[0], nums[1]);
    if a == 0 || a == 10 || a == 127 {
        return true;
    }
    if a == 169 && b == 254 {
        return true;
    }
    if a == 172 && (16..=31).contains(&b) {
        return true;
    }
    if a == 192 && b == 168 {
        return true;
    }
    if a == 100 && (64..=127).contains(&b) {
        return true;
    }
    false
}

/// 对齐 `^::ffff:(\d{1,3}(?:\.\d{1,3}){3})$`。
fn ipv4_mapped(lower: &str) -> Option<&str> {
    let rest = lower.strip_prefix("::ffff:")?;
    let parts: Vec<&str> = rest.split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    for part in &parts {
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
    }
    Some(rest)
}

/// 对齐 `isAllowedMediaUrl`：
/// 仅 http/https；拒绝 localhost/.localhost/.local/.internal 主机名；
/// IP 字面量必须非私网；域名放行（下载前再做 DNS 复查）。
pub fn is_allowed_media_url(raw: &str) -> bool {
    let Some(parsed) = parse_http_url(raw) else {
        return false;
    };
    if parsed.scheme != "http" && parsed.scheme != "https" {
        return false;
    }
    let host = parsed.host.to_lowercase();
    if host.is_empty() {
        return false;
    }
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
    {
        return false;
    }
    if host.parse::<IpAddr>().is_err() {
        return true;
    }
    !is_private_ip(&host)
}

pub struct ParsedHttpUrl {
    pub scheme: String,
    pub host: String,
    pub path: String,
}

/// 轻量 URL 解析（只取 scheme / hostname / path，语义对齐 Go `url.Parse` 的常用部分）。
pub fn parse_http_url(raw: &str) -> Option<ParsedHttpUrl> {
    if raw.chars().any(|c| c.is_control()) {
        return None;
    }
    let (scheme, rest) = raw.split_once("://")?;
    let scheme = scheme.to_lowercase();
    if scheme.is_empty()
        || !scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        return None;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    if authority.is_empty() {
        return None;
    }
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    let host = if let Some(inner) = host_port.strip_prefix('[') {
        let close = inner.find(']')?;
        let after = &inner[close + 1..];
        if !after.is_empty() {
            let port = after.strip_prefix(':')?;
            if !port.is_empty() && !port.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
        }
        inner[..close].to_owned()
    } else if let Some((name, port)) = host_port.rsplit_once(':') {
        if !port.is_empty() && !port.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        name.to_owned()
    } else {
        host_port.to_owned()
    };
    if host.is_empty() {
        return None;
    }
    let path_part = &rest[end..];
    let path_end = path_part.find(['?', '#']).unwrap_or(path_part.len());
    let path = percent_decode_path(&path_part[..path_end]).unwrap_or_default();
    Some(ParsedHttpUrl { scheme, host, path })
}

/// 对齐 Go `url.PathUnescape`：`%XX` 解码，`+` 保持原样；非法转义返回 None。
pub fn percent_decode_path(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_val(bytes[i + 1])?;
            let lo = hex_val(bytes[i + 2])?;
            out.push(hi * 16 + lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Some(String::from_utf8_lossy(&out).into_owned())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// 对齐 Go `url.PathEscape`（path segment：保留 unreserved 与 `:@&=+$`，转义 `/ ; , ?` 等）。
pub fn path_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        let keep = b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'-' | b'_' | b'.' | b'~' | b':' | b'@' | b'&' | b'=' | b'+' | b'$'
            );
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// 对齐 Go `url.QueryEscape`（空格 → `+`，unreserved `A-Za-z0-9-_.~` 保留）。
pub fn query_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

// ---- 归一化 ----

/// 对齐 `normalizeModelTypes(values ...any)`。
pub fn normalize_model_types(values: &[Option<&Value>]) -> Vec<String> {
    let mut raw: Vec<&Value> = Vec::new();
    for value in values {
        let Some(value) = value else {
            continue;
        };
        if let Some(arr) = value.as_array() {
            raw.extend(arr.iter());
        } else {
            raw.push(value);
        }
    }
    let default_value = Value::String("lora".to_owned());
    if raw.is_empty() {
        raw.push(&default_value);
    }
    let mut out: Vec<String> = Vec::new();
    for value in raw {
        let text = value.as_str().unwrap_or("");
        let mt = normalize_model_type(text);
        if !mt.is_empty() {
            out.push(mt);
        }
    }
    if out.is_empty() {
        out.push("loras".to_owned());
    }
    out
}

pub fn normalize_model_type(value: &str) -> String {
    match value.trim().to_lowercase().as_str() {
        "embedding" | "embeddings" => "embeddings".to_owned(),
        "lora" | "loras" => "loras".to_owned(),
        _ => String::new(),
    }
}

/// 对齐 `normalizeHash(values ...any)`：取第一个合法 64 位小写十六进制串。
pub fn normalize_hash(values: &[Option<&Value>]) -> String {
    for value in values {
        let Some(Value::String(s)) = value else {
            continue;
        };
        let s = s.trim().to_lowercase();
        if is_hash(&s) {
            return s;
        }
    }
    String::new()
}

pub fn normalize_hash_str(value: &str) -> String {
    let s = value.trim().to_lowercase();
    if is_hash(&s) {
        s
    } else {
        String::new()
    }
}

fn is_hash(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn normalize_content_type(value: &str) -> String {
    let value = match value.find(';') {
        Some(i) => &value[..i],
        None => value,
    };
    value.trim().to_lowercase()
}

pub fn extension_from_url(raw: &str) -> String {
    let Some(parsed) = parse_http_url(raw) else {
        return String::new();
    };
    let ext = gopath::ext(&parsed.path).to_lowercase();
    if is_supported_ext(&ext) {
        ext
    } else {
        String::new()
    }
}

pub fn is_video_media(media: &DownloadMedia) -> bool {
    if media
        .kind
        .as_deref()
        .map(|t| t.eq_ignore_ascii_case("video"))
        .unwrap_or(false)
    {
        return true;
    }
    is_supported_video_ext(&extension_from_url(&media.url))
}

pub fn file_stem(file_name: &str) -> String {
    let ext = gopath::ext(file_name);
    let stem = &file_name[..file_name.len() - ext.len()];
    stem.to_lowercase()
}

pub fn media_stem_candidates(media: &DownloadMedia) -> Vec<String> {
    let image_stem = format!("image_{}", media.index);
    if media.source == "custom" {
        if let Some(id) = &media.id {
            let text = match id {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => String::new(),
            };
            return vec![safe_name_part(&text), image_stem];
        }
    }
    vec![image_stem]
}

pub fn safe_name_part(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            out.push(c);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "item".to_owned()
    } else {
        trimmed.to_owned()
    }
}

pub fn media_sort_value(name: &str) -> i64 {
    let stem = file_stem(name);
    if let Some(rest) = stem.strip_prefix("image_") {
        if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
            return rest.parse::<i64>().unwrap_or(0);
        }
    }
    if stem.starts_with("custom_") && stem.len() > "custom_".len() {
        return 100_000;
    }
    200_000
}

/// 对齐 `safeResolve`：Join + Clean 后必须仍在 root 内。
pub fn safe_resolve(root: &str, parts: &[&str]) -> Result<String, String> {
    let mut elems: Vec<&str> = Vec::with_capacity(parts.len() + 1);
    elems.push(root);
    elems.extend_from_slice(parts);
    let resolved = gopath::clean(&gopath::join(&elems));
    if !gopath::is_inside(root, &resolved) {
        return Err("Resolved path is outside the example images root".to_owned());
    }
    Ok(resolved)
}

// ---- 远端媒体提取 ----

pub fn is_http_url(s: &str) -> bool {
    let lower = s.to_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

pub fn first_string(obj: &Map<String, Value>, keys: &[&str]) -> String {
    for key in keys {
        if let Some(Value::String(s)) = obj.get(*key) {
            return s.clone();
        }
    }
    String::new()
}

pub fn normalize_download_item(obj: &Map<String, Value>, fallback_model_type: &str) -> LoraItem {
    let mut mt = normalize_model_type(&first_string(obj, &["model_type", "modelType", "type"]));
    if mt.is_empty() {
        mt = fallback_model_type.to_owned();
    }
    let sha_raw = first_string(obj, &["sha256", "hash", "model_hash"]);
    let sha256 = normalize_hash_str(&sha_raw);
    let mut item = LoraItem {
        model_type: mt,
        sha256,
        file_path: first_string(obj, &["file_path", "filePath"]),
        file_name: first_string(obj, &["file_name", "fileName"]),
        model_name: first_string(obj, &["model_name", "modelName"]),
        civitai: obj.get("civitai").and_then(|v| v.as_object()).cloned(),
        metadata: obj.get("metadata").and_then(|v| v.as_object()).cloned(),
        raw: obj.clone(),
    };
    // 对齐 Go：civitai/metadata 只在是对象时保留（上面已处理）
    item.raw = obj.clone();
    item
}

pub fn dedupe_download_items(items: Vec<LoraItem>) -> Vec<LoraItem> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for item in items {
        let hash = normalize_hash_str(&item.sha256);
        if hash.is_empty() {
            continue;
        }
        let mt = if item.model_type.is_empty() {
            "loras".to_owned()
        } else {
            item.model_type.clone()
        };
        let key = format!("{mt}:{hash}");
        if !seen.insert(key) {
            continue;
        }
        out.push(item);
    }
    out
}

pub fn parse_remote_media(
    obj: &Map<String, Value>,
    index: usize,
    source: &str,
) -> Option<DownloadMedia> {
    let candidates = first_string(
        obj,
        &[
            "url",
            "path",
            "image_url",
            "imageUrl",
            "video_url",
            "videoUrl",
        ],
    );
    if !is_http_url(&candidates) {
        return None;
    }
    // SSRF：payload 里的 metadata/civitai 可自带任意 URL，拒绝私网/回环目标
    if !is_allowed_media_url(&candidates) {
        return None;
    }
    let mut media = DownloadMedia {
        url: candidates,
        index,
        id: None,
        source: source.to_owned(),
        kind: None,
    };
    if let Some(id) = obj.get("id") {
        if id.is_string() || id.is_number() {
            media.id = Some(id.clone());
        }
    }
    if let Some(kind) = obj.get("type").and_then(|v| v.as_str()) {
        if !kind.is_empty() {
            media.kind = Some(kind.to_owned());
        }
    }
    Some(media)
}

pub fn media_from_source(source: &Map<String, Value>) -> Vec<DownloadMedia> {
    let mut media = Vec::new();
    for key in ["images", "customImages"] {
        let Some(arr) = source.get(key).and_then(|v| v.as_array()) else {
            continue;
        };
        for raw in arr {
            let Some(obj) = raw.as_object() else {
                continue;
            };
            let src = if key == "customImages" {
                "custom"
            } else {
                "image"
            };
            if let Some(parsed) = parse_remote_media(obj, media.len(), src) {
                media.push(parsed);
            }
        }
    }
    media
}

pub fn extract_remote_media(
    metadata: Option<&Map<String, Value>>,
    item: &LoraItem,
) -> Vec<DownloadMedia> {
    let mut sources: Vec<&Map<String, Value>> = Vec::new();
    if let Some(metadata) = metadata {
        sources.push(metadata);
    }
    if let Some(metadata) = &item.metadata {
        sources.push(metadata);
    }
    if let Some(civitai) = &item.civitai {
        sources.push(civitai);
    }
    for source in sources {
        let media = media_from_source(source);
        if !media.is_empty() {
            return dedupe_remote_media(media);
        }
    }
    Vec::new()
}

pub fn dedupe_remote_media(items: Vec<DownloadMedia>) -> Vec<DownloadMedia> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for item in items {
        if !seen.insert(item.url.clone()) {
            continue;
        }
        out.push(item);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_ip_matches_go() {
        let private = [
            "127.0.0.1",
            "10.0.0.1",
            "10.255.255.255",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "0.0.0.0",
            "169.254.1.1",
            "100.64.0.1",
            "100.127.255.255",
            "::",
            "::1",
            "fe80::1",
            "fc00::1",
            "fd12:3456::1",
            "::ffff:192.168.1.1",
            "::ffff:10.0.0.1",
            "999.1.1.1",
            "1.2.3",
            "1.2.3.4.5",
            "abc",
        ];
        for ip in private {
            assert!(is_private_ip(ip), "{ip} 应判为私网/非法");
        }
        let public = [
            "8.8.8.8",
            "1.1.1.1",
            "172.32.0.1",
            "172.15.255.255",
            "192.169.0.1",
            "100.63.255.255",
            "100.128.0.1",
            "::ffff:8.8.8.8",
            "2606:4700::1111",
        ];
        for ip in public {
            assert!(!is_private_ip(ip), "{ip} 不应判为私网");
        }
    }

    #[test]
    fn allowed_media_url_matches_go() {
        let blocked = [
            "",
            "ftp://example.com/a.png",
            "//example.com/a.png",
            "http://localhost/a.png",
            "http://sub.localhost/a.png",
            "http://machine.local/a.png",
            "http://svc.internal/a.png",
            "http://127.0.0.1/a.png",
            "http://[::1]/a.png",
            "http://192.168.1.2/a.png",
            "http://10.0.0.5/a.png",
            "http://172.16.9.9/a.png",
            "http://169.254.169.254/latest",
            "http://[::ffff:10.0.0.1]/a.png",
        ];
        for url in blocked {
            assert!(!is_allowed_media_url(url), "{url} 应被拒绝");
        }
        let allowed = [
            "https://civitai.com/images/x.png",
            "https://image.civitai.com/x/y,width=450/image.png",
            "http://cdn.example.com/a.jpg",
            "https://8.8.8.8/a.png",
        ];
        for url in allowed {
            assert!(is_allowed_media_url(url), "{url} 应被放行");
        }
    }

    #[test]
    fn normalization_and_media_extraction() {
        assert_eq!(normalize_model_type(" LoRA "), "loras");
        assert_eq!(normalize_model_type("embeddings"), "embeddings");
        assert_eq!(normalize_model_type("other"), "");
        let types = normalize_model_types(&[None, None]);
        assert_eq!(types, vec!["loras"]);
        let hash = "a".repeat(64);
        let value = Value::String(hash.clone());
        assert_eq!(normalize_hash(&[Some(&value)]), hash);
        assert_eq!(normalize_hash(&[Some(&Value::String("xyz".into()))]), "");

        let obj = serde_json::json!({
            "url": "https://image.civitai.com/a.png",
            "id": "42",
            "type": "image"
        });
        let media = parse_remote_media(obj.as_object().unwrap(), 0, "custom").unwrap();
        assert_eq!(media.url, "https://image.civitai.com/a.png");
        assert_eq!(media.id, Some(Value::String("42".into())));
        assert_eq!(media_stem_candidates(&media), vec!["42", "image_0"]);
        assert_eq!(media_sort_value("image_12.png"), 12);
        assert_eq!(media_sort_value("custom_42.png"), 100_000);
        assert_eq!(media_sort_value("other.png"), 200_000);
        assert_eq!(file_stem("Image_3.PNG"), "image_3");
        assert_eq!(safe_name_part(" a/b c "), "a_b_c");
        assert_eq!(safe_name_part("___"), "item");
        assert_eq!(extension_from_url("https://x.com/a/b.webp?x=1"), ".webp");
        assert_eq!(path_escape("a b+c&d.png"), "a%20b+c&d.png");
        assert_eq!(query_escape("C:\\a b\\c.png"), "C%3A%5Ca+b%5Cc.png");
        assert!(safe_resolve(r"C:\root", &["..", "evil.png"]).is_err());
        assert_eq!(
            safe_resolve(r"C:\root", &["abc", "image_0.png"]).unwrap(),
            r"C:\root\abc\image_0.png"
        );
    }
}
