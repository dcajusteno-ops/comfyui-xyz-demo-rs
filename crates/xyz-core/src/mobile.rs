//! 手机联动领域逻辑（对齐 `internal/mobile/{helpers.go,sync.go,gen.go}` / `server/mobile{Sync,Gen}.ts`）：
//! 常量、LAN IP 选择、极简 multipart 解析、history 文本提取、WD14 / 文生图工作流构造、
//! 生图参数清洗（clamp/默认值/seed）、ISO 时间格式化。网络与队列状态在 `xyz-server::mobile`。

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::{Map, Number, Value};

use crate::exampleimages::percent_decode_path;

pub const MAX_TASKS: usize = 50;
pub const MAX_IMAGE_BYTES: usize = 20 * 1024 * 1024;
pub const MAX_QUEUE: usize = 10;
pub const HEARTBEAT_MS: u64 = 20_000;
pub const PAGE_HASH: &str = "#/mobile-tag";

pub const GEN_MAX_QUEUE: usize = 5;
pub const GEN_MAX_TASKS: usize = 40;
pub const GEN_MAX_PROMPT_CHARS: usize = 4000;
pub const GEN_POLL_SECONDS: u64 = 300;

// ---- LAN IP ----

fn is_ipv4_like(value: &str) -> bool {
    let parts: Vec<&str> = value.split('.').collect();
    parts.len() == 4
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 3 && p.bytes().all(|b| b.is_ascii_digit()))
}

fn is_excluded_ipv4(value: &str) -> bool {
    value.starts_with("127.")
        || value.starts_with("169.254.")
        || value.starts_with("0.")
        || value.starts_with("255.")
}

fn is_preferred_ipv4(value: &str) -> bool {
    if value.starts_with("10.") || value.starts_with("192.168.") {
        return true;
    }
    if let Some(rest) = value.strip_prefix("172.") {
        if let Some(second) = rest.split('.').next() {
            if let Ok(n) = second.parse::<u8>() {
                return (16..=31).contains(&n);
            }
        }
    }
    false
}

/// 对齐 `PickLanIP`：过滤非法/回环/链路本地，优先 10./192.168./172.16-31.，否则取第一个候选。
pub fn pick_lan_ip(addresses: &[String]) -> String {
    let candidates: Vec<&String> = addresses
        .iter()
        .filter(|a| is_ipv4_like(a) && !is_excluded_ipv4(a))
        .collect();
    if candidates.is_empty() {
        return String::new();
    }
    for candidate in &candidates {
        if is_preferred_ipv4(candidate) {
            return (*candidate).clone();
        }
    }
    candidates[0].clone()
}

// ---- multipart 解析 ----

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultipartPart {
    pub name: String,
    pub filename: String,
    pub content_type: String,
    pub data: Vec<u8>,
}

fn find_subslice(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > haystack.len() || needle.is_empty() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|pos| pos + from)
}

fn decode_filename(raw: &str) -> String {
    if raw.contains('%') {
        if let Some(decoded) = percent_decode_path(raw) {
            return decoded;
        }
    }
    raw.to_owned()
}

/// 对齐 Go 正则 `name="([^"]*)"`：取第一个 `name="` 到下一个 `"` 之间的内容。
fn regex_attr(line: &str, prefix: &str) -> Option<String> {
    let start = line.find(prefix)? + prefix.len();
    let rest = &line[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

/// 对齐 `ParseMultipart`：极简 multipart/form-data 解析（仅平铺字段）。
pub fn parse_multipart(raw: &[u8], boundary: &str) -> Vec<MultipartPart> {
    let mut parts: Vec<MultipartPart> = Vec::new();
    let delim = format!("--{boundary}");
    let delim_bytes = delim.as_bytes();
    let Some(mut cursor) = find_subslice(raw, delim_bytes, 0) else {
        return parts;
    };
    cursor += delim_bytes.len();
    if cursor + 1 < raw.len() && raw[cursor] == b'-' && raw[cursor + 1] == b'-' {
        return parts;
    }
    cursor += 2;
    let crlfcrlf = [13u8, 10, 13, 10];
    let mut needle = vec![13u8, 10];
    needle.extend_from_slice(delim_bytes);

    while cursor < raw.len() {
        let Some(header_end) = find_subslice(raw, &crlfcrlf, cursor) else {
            break;
        };
        let headers = String::from_utf8_lossy(&raw[cursor..header_end]).into_owned();
        let body_start = header_end + 4;
        let Some(next_delim) = find_subslice(raw, &needle, body_start) else {
            break;
        };
        let mut part = MultipartPart {
            name: String::new(),
            filename: String::new(),
            content_type: String::new(),
            data: raw[body_start..next_delim].to_vec(),
        };
        for line in headers.split("\r\n") {
            if line.starts_with("Content-Disposition:") {
                if let Some(name) = regex_attr(line, "name=\"") {
                    part.name = name;
                }
                if let Some(filename) = regex_attr(line, "filename=\"") {
                    part.filename = decode_filename(&filename);
                }
            }
            if line.starts_with("Content-Type:") {
                if let Some(idx) = line.find(':') {
                    part.content_type = line[idx + 1..].trim().to_owned();
                }
            }
        }
        parts.push(part);
        cursor = next_delim + needle.len();
        if cursor + 1 < raw.len() && raw[cursor] == b'-' && raw[cursor + 1] == b'-' {
            break;
        }
        cursor += 2;
    }
    parts
}

// ---- history 文本提取 ----

fn go_number_text(n: &Number) -> String {
    if let Some(i) = n.as_i64() {
        return i.to_string();
    }
    if let Some(u) = n.as_u64() {
        return u.to_string();
    }
    match n.as_f64() {
        Some(f) => format!("{f}"),
        None => n.to_string(),
    }
}

fn push_history_value(raw: &mut Vec<String>, value: &Value) {
    match value {
        Value::Array(items) => {
            let mut valid: Vec<String> = Vec::new();
            let mut all_single = true;
            for item in items {
                match item {
                    Value::String(s) => {
                        if s.len() != 1 {
                            all_single = false;
                        }
                        valid.push(s.clone());
                    }
                    Value::Number(n) => {
                        valid.push(go_number_text(n));
                        all_single = false;
                    }
                    _ => {}
                }
            }
            if valid.is_empty() {
                return;
            }
            if valid.len() > 1 && all_single {
                raw.push(valid.concat());
            } else {
                raw.extend(valid);
            }
        }
        Value::String(s) => {
            if !s.trim().is_empty() {
                raw.push(s.clone());
            }
        }
        Value::Number(n) => {
            let s = go_number_text(n);
            if !s.trim().is_empty() {
                raw.push(s);
            }
        }
        _ => {}
    }
}

const HISTORY_TEXT_KEYS: [&str; 6] = ["text", "texts", "STRING", "string", "tags", "csv"];

/// 对齐 `ExtractTextsFromHistory`：从 ComfyUI history 提取文本结果（按内容去重、保序）。
/// 未知 promptId 或无 outputs 返回 `None`（对齐 Go nil 切片）。
pub fn extract_texts_from_history(
    history: &Map<String, Value>,
    prompt_id: &str,
) -> Option<Vec<String>> {
    let entry = if !prompt_id.is_empty() {
        history.get(prompt_id).and_then(|v| v.as_object())
    } else {
        history.values().find_map(|v| v.as_object())
    }?;
    let outputs = entry.get("outputs").and_then(|v| v.as_object())?;
    let mut raw: Vec<String> = Vec::new();
    for output in outputs.values() {
        let Some(obj) = output.as_object() else {
            continue;
        };
        for key in HISTORY_TEXT_KEYS {
            if let Some(value) = obj.get(key) {
                push_history_value(&mut raw, value);
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    let mut texts: Vec<String> = Vec::new();
    for text in raw {
        if seen.insert(text.clone()) {
            texts.push(text);
        }
    }
    Some(texts)
}

// ---- 工作流构造 ----

fn meta_node(class_type: &str, inputs: Map<String, Value>, title: &str) -> Value {
    let mut node = Map::new();
    node.insert("class_type".into(), Value::String(class_type.to_owned()));
    node.insert("inputs".into(), Value::Object(inputs));
    let mut meta = Map::new();
    meta.insert("title".into(), Value::String(title.to_owned()));
    node.insert("_meta".into(), Value::Object(meta));
    Value::Object(node)
}

fn pair(node: &str, slot: i64) -> Value {
    Value::Array(vec![Value::String(node.to_owned()), Value::from(slot)])
}

/// 对齐 `BuildWd14Workflow`：params 来自手机上传的 JSON（已与默认值合并），imageName 来自上传结果。
pub fn build_wd14_workflow(params: &Map<String, Value>, image_name: &str) -> Value {
    let mut inputs = Map::new();
    inputs.insert("image".into(), pair("1", 0));
    inputs.insert(
        "model".into(),
        params.get("model").cloned().unwrap_or(Value::Null),
    );
    inputs.insert(
        "threshold".into(),
        params.get("threshold").cloned().unwrap_or(Value::Null),
    );
    inputs.insert(
        "character_threshold".into(),
        params
            .get("characterThreshold")
            .cloned()
            .unwrap_or(Value::Null),
    );
    inputs.insert(
        "replace_underscore".into(),
        params
            .get("replaceUnderscore")
            .cloned()
            .unwrap_or(Value::Null),
    );
    inputs.insert(
        "trailing_comma".into(),
        params.get("trailingComma").cloned().unwrap_or(Value::Null),
    );
    inputs.insert(
        "exclude_tags".into(),
        params.get("excludeTags").cloned().unwrap_or(Value::Null),
    );
    if let Some(device) = params.get("device") {
        if !device.is_null() && device.as_str() != Some("") {
            inputs.insert("device".into(), device.clone());
        }
    }

    let mut wf = Map::new();
    let mut load_inputs = Map::new();
    load_inputs.insert("image".into(), Value::String(image_name.to_owned()));
    wf.insert(
        "1".into(),
        meta_node("LoadImage", load_inputs, "Load Image"),
    );
    wf.insert(
        "2".into(),
        meta_node("WD14Tagger|pysssss", inputs, "WD14 Tagger"),
    );
    let mut preview_inputs = Map::new();
    preview_inputs.insert("images".into(), pair("1", 0));
    wf.insert(
        "3".into(),
        meta_node("PreviewImage", preview_inputs, "Preview Image"),
    );
    let mut save_inputs = Map::new();
    save_inputs.insert("text".into(), pair("2", 0));
    save_inputs.insert("filename_opt".into(), Value::String("tag_temp".into()));
    save_inputs.insert("filename_prefix".into(), Value::String(String::new()));
    save_inputs.insert("folder".into(), Value::String("tagging".into()));
    wf.insert(
        "4".into(),
        meta_node("> Save Text", save_inputs, "Save Tags"),
    );
    Value::Object(wf)
}

/// WD14 默认参数（对齐 `wd14Defaults`）。
pub fn wd14_defaults() -> Map<String, Value> {
    let mut params = Map::new();
    params.insert(
        "model".into(),
        Value::String("wd-v1-4-moat-tagger-v2".into()),
    );
    params.insert("threshold".into(), Value::from(0.35));
    params.insert("characterThreshold".into(), Value::from(0.85));
    params.insert("replaceUnderscore".into(), Value::Bool(true));
    params.insert("trailingComma".into(), Value::Bool(true));
    params.insert("excludeTags".into(), Value::String(String::new()));
    params.insert("device".into(), Value::String("GPU".into()));
    params
}

// ---- 手机生图参数 ----

mod go_float {
    use serde::Serializer;

    pub fn serialize<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
        if value.is_finite() && value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
            serializer.serialize_i64(*value as i64)
        } else {
            serializer.serialize_f64(*value)
        }
    }
}

fn go_number_value(value: f64) -> Value {
    if value.is_finite() && value.fract() == 0.0 && value.abs() < 9_007_199_254_740_992.0 {
        Value::Number(Number::from(value as i64))
    } else {
        Number::from_f64(value)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GenImage {
    pub filename: String,
    pub subfolder: String,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GenParams {
    pub prompt: String,
    pub negative_prompt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkpoint: Option<String>,
    #[serde(serialize_with = "go_float::serialize")]
    pub width: f64,
    #[serde(serialize_with = "go_float::serialize")]
    pub height: f64,
    #[serde(serialize_with = "go_float::serialize")]
    pub steps: f64,
    #[serde(serialize_with = "go_float::serialize")]
    pub cfg: f64,
    #[serde(serialize_with = "go_float::serialize")]
    pub seed: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GenTask {
    pub id: String,
    pub status: String,
    pub params: GenParams,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_id: Option<String>,
    pub images: Vec<GenImage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<String>,
}

pub fn clamp_dim(value: f64) -> f64 {
    let rounded = (value / 64.0).round() * 64.0;
    rounded.clamp(256.0, 2048.0)
}

fn random_seed() -> f64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(nanos);
    hasher.write_u32(std::process::id());
    (hasher.finish() & 0x7fff_ffff) as f64
}

/// 对齐 `sanitizeParams`：提示词校验、数值 clamp、默认值、seed 取整/取模/随机。
pub fn sanitize_gen_params(raw: &Map<String, Value>) -> Result<GenParams, String> {
    let prompt = raw
        .get("prompt")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_owned())
        .unwrap_or_default();
    if prompt.is_empty() {
        return Err("提示词不能为空".to_owned());
    }
    if prompt.len() > GEN_MAX_PROMPT_CHARS {
        return Err(format!("提示词过长（上限 {GEN_MAX_PROMPT_CHARS} 字符）"));
    }
    let num = |key: &str, fallback: f64, min: f64, max: f64| -> f64 {
        let mut value = fallback;
        if let Some(n) = raw.get(key).and_then(|v| v.as_f64()) {
            value = n;
        }
        value.clamp(min, max)
    };
    let mut negative = raw
        .get("negativePrompt")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned();
    if negative.len() > GEN_MAX_PROMPT_CHARS {
        let cut = &negative.as_bytes()[..GEN_MAX_PROMPT_CHARS];
        negative = String::from_utf8_lossy(cut).into_owned();
    }
    let checkpoint = raw
        .get("checkpoint")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let seed = match raw.get("seed").and_then(|v| v.as_f64()) {
        Some(f) if f.is_finite() => {
            let mut seed = f.abs().floor();
            let modulus = 2f64.powi(48);
            seed -= (seed / modulus).floor() * modulus;
            seed
        }
        _ => random_seed(),
    };
    Ok(GenParams {
        prompt,
        negative_prompt: negative,
        checkpoint,
        width: clamp_dim(num("width", 832.0, 256.0, 2048.0)),
        height: clamp_dim(num("height", 1216.0, 256.0, 2048.0)),
        steps: num("steps", 20.0, 1.0, 100.0).round(),
        cfg: num("cfg", 7.0, 0.0, 30.0),
        seed,
    })
}

/// 对齐 `buildText2ImgWorkflow`（只用核心节点）。
pub fn build_text2img_workflow(params: &GenParams, checkpoint: &str) -> Value {
    let mut wf = Map::new();
    let mut ckpt_inputs = Map::new();
    ckpt_inputs.insert("ckpt_name".into(), Value::String(checkpoint.to_owned()));
    wf.insert(
        "1".into(),
        meta_node(
            "CheckpointLoaderSimple",
            ckpt_inputs,
            "手机生图 · Checkpoint",
        ),
    );
    let mut pos_inputs = Map::new();
    pos_inputs.insert("text".into(), Value::String(params.prompt.clone()));
    pos_inputs.insert("clip".into(), pair("1", 1));
    wf.insert(
        "2".into(),
        meta_node("CLIPTextEncode", pos_inputs, "正向提示词"),
    );
    let mut neg_inputs = Map::new();
    neg_inputs.insert("text".into(), Value::String(params.negative_prompt.clone()));
    neg_inputs.insert("clip".into(), pair("1", 1));
    wf.insert(
        "3".into(),
        meta_node("CLIPTextEncode", neg_inputs, "负向提示词"),
    );
    let mut latent_inputs = Map::new();
    latent_inputs.insert("width".into(), go_number_value(params.width));
    latent_inputs.insert("height".into(), go_number_value(params.height));
    latent_inputs.insert("batch_size".into(), Value::from(1));
    wf.insert(
        "4".into(),
        meta_node("EmptyLatentImage", latent_inputs, "空 Latent"),
    );
    let mut sampler_inputs = Map::new();
    sampler_inputs.insert("model".into(), pair("1", 0));
    sampler_inputs.insert("positive".into(), pair("2", 0));
    sampler_inputs.insert("negative".into(), pair("3", 0));
    sampler_inputs.insert("latent_image".into(), pair("4", 0));
    sampler_inputs.insert("seed".into(), go_number_value(params.seed));
    sampler_inputs.insert("steps".into(), go_number_value(params.steps));
    sampler_inputs.insert("cfg".into(), go_number_value(params.cfg));
    sampler_inputs.insert(
        "sampler_name".into(),
        Value::String("euler_ancestral".into()),
    );
    sampler_inputs.insert("scheduler".into(), Value::String("simple".into()));
    sampler_inputs.insert("denoise".into(), Value::from(1));
    wf.insert("5".into(), meta_node("KSampler", sampler_inputs, "采样"));
    let mut vae_inputs = Map::new();
    vae_inputs.insert("samples".into(), pair("5", 0));
    vae_inputs.insert("vae".into(), pair("1", 2));
    wf.insert("6".into(), meta_node("VAEDecode", vae_inputs, "VAE 解码"));
    let mut save_inputs = Map::new();
    save_inputs.insert("images".into(), pair("6", 0));
    save_inputs.insert(
        "filename_prefix".into(),
        Value::String("MobileGen/gen".into()),
    );
    wf.insert("7".into(), meta_node("SaveImage", save_inputs, "保存图像"));
    Value::Object(wf)
}

// ---- 时间 ----

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 对齐 Go `time.Now().UTC().Format("2006-01-02T15:04:05.000Z07:00")`。
pub fn format_iso_utc(time: SystemTime) -> String {
    let dur = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = dur.as_secs() as i64;
    let millis = dur.subsec_millis();
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

pub fn now_iso() -> String {
    format_iso_utc(SystemTime::now())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_multipart_matches_go() {
        let boundary = "----webkitformboundaryABC123";
        let mut body: Vec<u8> = Vec::new();
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(b"Content-Disposition: form-data; name=\"params\"\r\n\r\n");
        body.extend_from_slice(b"{\"model\":\"m1\",\"threshold\":0.5}\r\n");
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            b"Content-Disposition: form-data; name=\"image\"; filename=\"photo%20one.png\"\r\n",
        );
        body.extend_from_slice(b"Content-Type: image/png\r\n\r\n");
        body.extend_from_slice(&[0x89, 0x50, 0x4E, 0x47, 0x00, 0x01]);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let parts = parse_multipart(&body, boundary);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].name, "params");
        assert_eq!(parts[0].data, br#"{"model":"m1","threshold":0.5}"#);
        assert_eq!(parts[1].filename, "photo one.png");
        assert_eq!(parts[1].content_type, "image/png");
        assert_eq!(parts[1].data.len(), 6);

        let empty = format!("--{boundary}--\r\n");
        assert!(parse_multipart(empty.as_bytes(), boundary).is_empty());
    }

    #[test]
    fn extract_texts_matches_go() {
        let history = json!({
            "p1": {"outputs": {
                "10": {"tags": "1girl, solo"},
                "11": {"text": ["1girl, solo", "masterpiece"]}
            }}
        });
        let texts = extract_texts_from_history(history.as_object().unwrap(), "p1").unwrap();
        assert_eq!(texts, vec!["1girl, solo", "masterpiece"]);

        let h2 = json!({"p": {"outputs": {"1": {"text": ["a", "b", "c"]}}}});
        let got = extract_texts_from_history(h2.as_object().unwrap(), "p").unwrap();
        assert_eq!(got, vec!["abc"]);

        assert!(extract_texts_from_history(history.as_object().unwrap(), "nope").is_none());
    }

    #[test]
    fn pick_lan_ip_matches_go() {
        let addrs: Vec<String> = ["127.0.0.1", "169.254.1.1", "192.168.1.46", "10.0.0.2"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(pick_lan_ip(&addrs), "192.168.1.46");
        let addrs: Vec<String> = ["127.0.0.1", "169.254.9.9"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(pick_lan_ip(&addrs), "");
        let addrs: Vec<String> = ["8.8.8.8", "172.20.1.5"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(pick_lan_ip(&addrs), "172.20.1.5");
        let addrs: Vec<String> = ["8.8.8.8", "1.1.1.1"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(pick_lan_ip(&addrs), "8.8.8.8");
    }

    #[test]
    fn build_wd14_workflow_matches_go() {
        let params = json!({"model": "m1", "threshold": 0.35, "characterThreshold": 0.85, "replaceUnderscore": true, "trailingComma": true, "excludeTags": "", "device": "GPU"});
        let wf = build_wd14_workflow(params.as_object().unwrap(), "upload.png");
        let s = serde_json::to_string(&wf).unwrap();
        for want in [
            "LoadImage",
            "WD14Tagger|pysssss",
            "PreviewImage",
            "Save Text",
            "upload.png",
            "tag_temp",
            "GPU",
        ] {
            assert!(s.contains(want), "缺少 {want}: {s}");
        }
        let mut params = params.as_object().unwrap().clone();
        params.insert("device".into(), Value::String(String::new()));
        let wf2 = serde_json::to_string(&build_wd14_workflow(&params, "u.png")).unwrap();
        assert!(!wf2.contains("\"device\""));
    }

    #[test]
    fn sanitize_gen_params_matches_go() {
        let empty = Map::new();
        let err = sanitize_gen_params(&empty).unwrap_err();
        assert!(err.contains("提示词不能为空"), "{err}");

        let raw = json!({
            "prompt": "1girl",
            "width": 9999,
            "height": 100,
            "steps": 5000,
            "cfg": -5,
            "seed": 123456789
        });
        let p = sanitize_gen_params(raw.as_object().unwrap()).unwrap();
        assert_eq!(p.width, 2048.0);
        assert_eq!(p.height, 256.0);
        assert_eq!(p.steps, 100.0);
        assert_eq!(p.cfg, 0.0);
        assert_eq!(p.seed, 123456789.0);

        let raw = json!({"prompt": "x"});
        let p2 = sanitize_gen_params(raw.as_object().unwrap()).unwrap();
        assert_eq!(p2.width, 832.0);
        assert_eq!(p2.height, 1216.0);
        assert_eq!(p2.steps, 20.0);
        assert_eq!(p2.cfg, 7.0);
        assert!(p2.seed >= 0.0 && p2.seed < 2147483648.0);

        // Go 风格数字序列化：整数不带 .0
        let s = serde_json::to_string(&p2).unwrap();
        assert!(
            s.contains("\"width\":832,\"height\":1216,\"steps\":20,\"cfg\":7,"),
            "{s}"
        );
        assert!(s.contains("\"negativePrompt\":\"\""), "{s}");
        assert!(!s.contains("checkpoint"), "{s}");
    }

    #[test]
    fn text2img_workflow_and_iso_time() {
        let params = GenParams {
            prompt: "1girl".into(),
            negative_prompt: "bad".into(),
            checkpoint: None,
            width: 832.0,
            height: 1216.0,
            steps: 20.0,
            cfg: 7.0,
            seed: 42.0,
        };
        let wf = build_text2img_workflow(&params, "model.safetensors");
        let s = serde_json::to_string(&wf).unwrap();
        for want in [
            "CheckpointLoaderSimple",
            "model.safetensors",
            "CLIPTextEncode",
            "EmptyLatentImage",
            "KSampler",
            "VAEDecode",
            "SaveImage",
            "MobileGen/gen",
            "\"width\":832",
            "\"seed\":42",
        ] {
            assert!(s.contains(want), "缺少 {want}: {s}");
        }
        let t = UNIX_EPOCH + std::time::Duration::from_millis(1_760_000_000_123);
        assert_eq!(format_iso_utc(t), "2025-10-09T08:53:20.123Z");
    }
}
