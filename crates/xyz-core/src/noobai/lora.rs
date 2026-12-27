//! LoRA 元数据与路径工具（对齐 `internal/noobai/lora.go`）。

use serde::{Deserialize, Serialize};

use crate::exampleimages::query_escape;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CivitaiInfo {
    #[serde(default, rename = "trainedWords")]
    pub trained_words: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LoraListItem {
    #[serde(default)]
    pub model_name: String,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub file_path: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default)]
    pub base_model: String,
    #[serde(default)]
    pub preview_url: String,
    #[serde(default)]
    pub preview_nsfw_level: i64,
    #[serde(default)]
    pub file_size: i64,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub civitai: CivitaiInfo,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LoraListResponse {
    #[serde(default)]
    pub items: Vec<LoraListItem>,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub page: i64,
    #[serde(default)]
    pub total_pages: i64,
}

/// 供前端渲染 LoRA 卡片：`name` 仍是 ComfyUI 的 `lora_name`（写工作流用）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoraMeta {
    pub name: String,
    pub display_name: String,
    pub base_model: String,
    pub folder: String,
    pub size: i64,
    pub preview: String,
    pub nsfw_level: i64,
    /// 模型自带触发词；未命中 LoRA 管理器时为 `null`（对齐 Go nil 切片）。
    pub trigger_words: Option<Vec<String>>,
    #[serde(skip)]
    pub source_path: String,
}

pub const LORA_META_TTL_SECS: u64 = 120;
pub const LORA_PAGE_SIZE: i64 = 100;
pub const LORA_MAX_PAGES: i64 = 20;

pub fn normalize_lora_name(name: &str) -> String {
    let value = name.trim().replace('\\', "/");
    value.trim_start_matches('/').to_owned()
}

/// 取 `file_path` 里 `models/loras/` 之后的部分，与 ComfyUI 枚举名对齐。
pub fn lora_rel_path(file_path: &str) -> String {
    let normalized = normalize_lora_name(file_path);
    let lower = normalized.to_lowercase();
    let marker = "/models/loras/";
    if let Some(index) = lower.find(marker) {
        return normalized[index + marker.len()..].to_owned();
    }
    String::new()
}

/// 对齐 Go `path.Base`。
pub fn lora_base_name(name: &str) -> String {
    let normalized = normalize_lora_name(name);
    if normalized.is_empty() {
        return ".".to_owned();
    }
    let trimmed = normalized.trim_end_matches('/');
    if trimmed.is_empty() {
        return "/".to_owned();
    }
    match trimmed.rsplit('/').next() {
        Some(base) => base.to_owned(),
        None => trimmed.to_owned(),
    }
}

/// 对齐 Go `path.Ext`。
pub fn lora_ext(name: &str) -> String {
    let base = lora_base_name(name);
    match base.rfind('.') {
        Some(index) => base[index..].to_owned(),
        None => String::new(),
    }
}

pub fn lora_stem(name: &str) -> String {
    let base = lora_base_name(name);
    let ext = lora_ext(&base);
    base.strip_suffix(&ext).unwrap_or(&base).to_owned()
}

pub fn lora_preview_path(raw: &str) -> String {
    let raw = raw.trim();
    if !raw.starts_with("/api/lm/") {
        return String::new();
    }
    format!("/api/gen/lora-preview?path={}", query_escape(raw))
}

/// 把 Civitai 的 trainedWords 摊平：拆逗号/竖线/换行、去 `<lora:...>` 语法、去重（最多 24 个）。
pub fn clean_trigger_words(raw: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for entry in raw {
        let parts = entry.split([',', '，', '|', '\n']);
        for part in parts {
            let word = part.trim();
            if word.is_empty() || word.starts_with('<') {
                continue;
            }
            let key = word.to_lowercase();
            if !seen.insert(key) {
                continue;
            }
            out.push(word.to_owned());
            if out.len() >= 24 {
                return out;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_helpers_match_go() {
        let cases = [
            (
                "F:/AIimg/ComfyUI/models/loras/SDXL/NSFW/a.safetensors",
                "SDXL/NSFW/a.safetensors",
            ),
            (
                r"F:\AIimg\ComfyUI\models\loras\AnimaLora\cs\x.safetensors",
                "AnimaLora/cs/x.safetensors",
            ),
            ("/opt/comfy/models/loras/y.safetensors", "y.safetensors"),
            ("C:/other/place/z.safetensors", ""),
        ];
        for (path, want) in cases {
            assert_eq!(lora_rel_path(path), want, "{path}");
        }
        assert_eq!(
            lora_base_name(r"AnimaLora\cs\fengyao.safetensors"),
            "fengyao.safetensors"
        );
        assert_eq!(lora_stem(r"AnimaLora\cs\fengyao.safetensors"), "fengyao");
    }

    #[test]
    fn preview_path_matches_go() {
        let local = "/api/lm/previews?path=F%3A%2Fx.jpeg&v=1";
        assert!(lora_preview_path(local).starts_with("/api/gen/lora-preview?path="));
        assert_eq!(lora_preview_path("https://civitai.com/x.jpg"), "");
        assert_eq!(lora_preview_path(""), "");
    }

    #[test]
    fn clean_trigger_words_matches_go() {
        let raw = vec![
            "<lora:2koma-x:1>, 2koma fellatio, 2koma".to_owned(),
            "looking at viewer，blush".to_owned(),
        ];
        assert_eq!(
            clean_trigger_words(&raw),
            vec!["2koma fellatio", "2koma", "looking at viewer", "blush"]
        );
        assert!(clean_trigger_words(&["".into(), "  ".into(), "<lora:x:1>".into()]).is_empty());
    }
}
