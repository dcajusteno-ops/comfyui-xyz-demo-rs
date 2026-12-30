//! S2.12 LoRA 管理器领域逻辑（对齐 `lib/lora-helper.ts`、`lib/lora-media.ts`、`lib/nsfw.ts`、
//! `hooks/useLoras.ts` 与 `constants` 中的 LoRA 默认值）。

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::workflow::LoraSelection;

pub const NSFW_UNKNOWN: i64 = 0;
pub const NSFW_PG: i64 = 1;
pub const NSFW_PG13: i64 = 2;
pub const NSFW_R: i64 = 4;
pub const NSFW_X: i64 = 8;
pub const NSFW_XXX: i64 = 16;
pub const NSFW_BLOCKED: i64 = 32;
pub const VALID_MATURE_BLUR_LEVELS: [&str; 4] = ["PG13", "R", "X", "XXX"];

pub const DEFAULT_LORA_PAGE_SIZE: usize = 48;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LoraItem {
    #[serde(default)]
    pub model_name: String,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub folder: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_nsfw_level: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_model: Option<String>,
    #[serde(default)]
    pub file_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_size: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub auto_tags: Vec<String>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usage_tips: Option<String>,
    #[serde(default)]
    pub from_civitai: bool,
    #[serde(default)]
    pub usage_count: i64,
    #[serde(default)]
    pub update_available: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub civitai: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
}

impl LoraItem {
    pub fn key(&self) -> String {
        if self.model_name.is_empty() {
            self.file_name.clone()
        } else {
            self.model_name.clone()
        }
    }

    pub fn sha256_lower(&self) -> Option<String> {
        self.sha256
            .as_deref()
            .filter(|value| !value.is_empty())
            .map(str::to_lowercase)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoraListResult {
    pub items: Vec<LoraItem>,
    pub total: usize,
    pub page: usize,
    pub page_size: usize,
    pub total_pages: usize,
}

impl Default for LoraListResult {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            total: 0,
            page: 1,
            page_size: DEFAULT_LORA_PAGE_SIZE,
            total_pages: 1,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoraQueryState {
    pub search: String,
    pub folder: String,
    pub base_model: String,
    pub tag: String,
    pub page: usize,
    pub page_size: usize,
}

impl Default for LoraQueryState {
    fn default() -> Self {
        Self {
            search: String::new(),
            folder: String::new(),
            base_model: String::new(),
            tag: String::new(),
            page: 1,
            page_size: DEFAULT_LORA_PAGE_SIZE,
        }
    }
}

impl LoraQueryState {
    /// 对齐 `listManagedModels` 的查询串（`sort_by=name` 固定）。
    pub fn query_string(&self) -> String {
        let mut query = format!(
            "page={}&page_size={}&sort_by=name",
            self.page.max(1),
            self.page_size.max(1)
        );
        let search = self.search.trim();
        if !search.is_empty() {
            query.push_str(&format!(
                "&search={}&fuzzy_search=true&fuzzy=true",
                crate::exampleimages::query_escape(search)
            ));
        }
        if !self.folder.is_empty() {
            query.push_str(&format!(
                "&folder={}",
                crate::exampleimages::query_escape(&self.folder)
            ));
        }
        if !self.base_model.is_empty() {
            query.push_str(&format!(
                "&base_model={}",
                crate::exampleimages::query_escape(&self.base_model)
            ));
        }
        if !self.tag.is_empty() {
            query.push_str(&format!(
                "&tag={}",
                crate::exampleimages::query_escape(&self.tag)
            ));
        }
        query
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoraManagerSettings {
    pub blur_mature_content: bool,
    pub mature_blur_level: String,
    pub example_images_path: String,
    pub lora_syntax_format: String,
    pub onboarding_completed: bool,
    pub raw: Map<String, Value>,
}

impl Default for LoraManagerSettings {
    fn default() -> Self {
        Self {
            blur_mature_content: true,
            mature_blur_level: "R".to_owned(),
            example_images_path: String::new(),
            lora_syntax_format: String::new(),
            onboarding_completed: false,
            raw: Map::new(),
        }
    }
}

impl LoraManagerSettings {
    pub fn payload(&self) -> Value {
        let mut map = self.raw.clone();
        map.insert(
            "blur_mature_content".to_owned(),
            Value::Bool(self.blur_mature_content),
        );
        map.insert(
            "mature_blur_level".to_owned(),
            Value::String(self.mature_blur_level.clone()),
        );
        map.insert(
            "example_images_path".to_owned(),
            Value::String(self.example_images_path.clone()),
        );
        map.insert(
            "lora_syntax_format".to_owned(),
            Value::String(self.lora_syntax_format.clone()),
        );
        map.insert(
            "onboarding_completed".to_owned(),
            Value::Bool(self.onboarding_completed),
        );
        Value::Object(map)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LoraExampleMedia {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extension: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_video: Option<bool>,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, rename = "nsfwLevel", skip_serializing_if = "Option::is_none")]
    pub nsfw_level: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_meta: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_positive_prompt: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderTreeNode {
    pub name: String,
    pub path: String,
    pub children: Vec<FolderTreeNode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoraBaseModel {
    pub name: String,
    pub count: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExampleImagesStatus {
    pub success: bool,
    pub is_downloading: bool,
    pub total: usize,
    pub completed: usize,
    pub current_model: String,
    pub status: String,
    pub last_error: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExampleImagesPending {
    pub success: bool,
    pub pending_count: usize,
    pub failed_count: usize,
    pub total_models: usize,
    pub processed_count: usize,
    pub needs_download: bool,
}

pub fn unique_strings(values: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for value in values {
        let text = value.trim();
        if text.is_empty() {
            continue;
        }
        let key = text.to_lowercase();
        if seen.insert(key) {
            result.push(text.to_owned());
        }
    }
    result
}

pub fn build_folder_tree(folders: &[String]) -> Vec<FolderTreeNode> {
    let mut roots: Vec<FolderTreeNode> = Vec::new();
    for folder in folders {
        let parts: Vec<&str> = folder
            .split(['\\', '/'])
            .filter(|part| !part.is_empty())
            .collect();
        let mut path = String::new();
        let mut siblings = &mut roots;
        for part in parts {
            path = if path.is_empty() {
                part.to_owned()
            } else {
                format!("{path}/{part}")
            };
            let index = siblings.iter().position(|node| node.path == path);
            let index = match index {
                Some(index) => index,
                None => {
                    siblings.push(FolderTreeNode {
                        name: part.to_owned(),
                        path: path.clone(),
                        children: Vec::new(),
                    });
                    siblings.len() - 1
                }
            };
            siblings = &mut siblings[index].children;
        }
    }
    roots
}

pub fn collect_ancestor_paths(path: &str) -> Vec<String> {
    if path.is_empty() {
        return Vec::new();
    }
    let parts: Vec<&str> = path
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .collect();
    let mut ancestors = Vec::new();
    let mut current = String::new();
    for part in parts.iter().take(parts.len().saturating_sub(1)) {
        current = if current.is_empty() {
            (*part).to_owned()
        } else {
            format!("{current}/{part}")
        };
        ancestors.push(current.clone());
    }
    ancestors
}

pub fn extract_item_trained_words(item: &LoraItem) -> Vec<String> {
    let words = item
        .civitai
        .as_ref()
        .and_then(|civitai| civitai.get("trainedWords"))
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    unique_strings(&words)
}

pub fn sub_type_abbreviation(value: Option<&str>) -> &'static str {
    match value.map(str::to_lowercase).as_deref() {
        Some("locon") | Some("lycoris") => "LyCO",
        Some("dora") => "DoRA",
        Some("loha") => "LoHA",
        _ => "LoRA",
    }
}

pub fn base_model_abbreviation(value: Option<&str>) -> String {
    let text = value.filter(|value| !value.is_empty()).unwrap_or("Unknown");
    let normalized = text.to_lowercase();
    if normalized.contains("stable diffusion xl") || normalized.contains("sdxl") {
        return "SDXL".to_owned();
    }
    if normalized.contains("stable diffusion 1.5") || normalized.contains("sd 1.5") {
        return "SD1.5".to_owned();
    }
    if normalized.contains("illustrious") {
        return "Illustrious".to_owned();
    }
    if normalized.contains("pony") {
        return "Pony".to_owned();
    }
    if text.chars().count() > 14 {
        let prefix: String = text.chars().take(12).collect();
        format!("{prefix}...")
    } else {
        text.to_owned()
    }
}

pub fn merge_managed_model_items(current: &[LoraItem], next: &[LoraItem]) -> Vec<LoraItem> {
    let mut order: Vec<String> = Vec::new();
    let mut by_key: HashMap<String, LoraItem> = HashMap::new();
    for item in current.iter().chain(next.iter()) {
        let key = if item.file_path.is_empty() {
            format!("{}-{}", item.model_name, item.file_name)
        } else {
            item.file_path.clone()
        };
        if !by_key.contains_key(&key) {
            order.push(key.clone());
        }
        by_key.insert(key, item.clone());
    }
    order
        .into_iter()
        .filter_map(|key| by_key.remove(&key))
        .collect()
}

pub fn parse_trigger_words_input(value: &str) -> Vec<String> {
    let words: Vec<String> = value
        .split('\n')
        .map(|word| word.trim().to_owned())
        .filter(|word| !word.is_empty())
        .collect();
    unique_strings(&words)
}

pub fn format_strength(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        let text = format!("{value:.2}");
        let trimmed = text.trim_end_matches('0').trim_end_matches('.');
        trimmed.to_owned()
    }
}

pub fn lora_syntax_name(item: &LoraItem) -> String {
    if !item.folder.is_empty() && !item.file_name.is_empty() {
        format!("{}/{}", item.folder, item.file_name)
    } else if !item.file_name.is_empty() {
        item.file_name.clone()
    } else {
        item.model_name.clone()
    }
}

fn first_finite_number(values: &[Option<&Value>]) -> Option<f64> {
    for value in values.iter().flatten() {
        let parsed = match value {
            Value::Number(number) => number.as_f64(),
            Value::String(text) if !text.trim().is_empty() => text.trim().parse::<f64>().ok(),
            _ => None,
        };
        if let Some(number) = parsed {
            if number.is_finite() {
                return Some(number);
            }
        }
    }
    None
}

pub fn lora_model_id(item: &LoraItem) -> Option<f64> {
    let civitai = item.civitai.as_ref().and_then(Value::as_object);
    let metadata = item.metadata.as_ref().and_then(Value::as_object);
    first_finite_number(&[
        civitai.and_then(|map| map.get("modelId")),
        metadata.and_then(|map| map.get("modelId")),
        civitai.and_then(|map| map.get("model_id")),
        metadata.and_then(|map| map.get("model_id")),
    ])
}

pub fn build_lora_civitai_url(item: &LoraItem, metadata: Option<&Value>) -> Option<String> {
    let item_civitai = item.civitai.as_ref().and_then(Value::as_object);
    let item_metadata = item.metadata.as_ref().and_then(Value::as_object);
    let loaded = metadata.and_then(Value::as_object);
    let model_id = first_finite_number(&[
        item_civitai.and_then(|map| map.get("modelId")),
        item_civitai.and_then(|map| map.get("model_id")),
        loaded.and_then(|map| map.get("modelId")),
        loaded.and_then(|map| map.get("model_id")),
        item_metadata.and_then(|map| map.get("modelId")),
        item_metadata.and_then(|map| map.get("model_id")),
    ]);
    let version_id = first_finite_number(&[
        item_civitai.and_then(|map| map.get("id")),
        item_civitai.and_then(|map| map.get("modelVersionId")),
        item_civitai.and_then(|map| map.get("model_version_id")),
        loaded.and_then(|map| map.get("id")),
        loaded.and_then(|map| map.get("modelVersionId")),
        loaded.and_then(|map| map.get("model_version_id")),
        item_metadata.and_then(|map| map.get("id")),
        item_metadata.and_then(|map| map.get("modelVersionId")),
        item_metadata.and_then(|map| map.get("model_version_id")),
    ]);
    let encode = |value: f64| crate::exampleimages::query_escape(&format!("{}", value as i64));
    if let Some(model_id) = model_id {
        let base = format!("https://civitai.red/models/{}", encode(model_id));
        return Some(match version_id {
            Some(version_id) => format!("{base}?modelVersionId={}", encode(version_id)),
            None => base,
        });
    }
    if let Some(version_id) = version_id {
        return Some(format!(
            "https://civitai.red/model-versions/{}",
            encode(version_id)
        ));
    }
    if item.from_civitai {
        let query = if item.model_name.is_empty() {
            &item.file_name
        } else {
            &item.model_name
        };
        return Some(format!(
            "https://civitai.red/models?query={}",
            crate::exampleimages::query_escape(query)
        ));
    }
    None
}

pub fn normalize_preview(api_base: &str, preview: Option<&str>) -> String {
    let Some(preview) = preview.filter(|value| !value.is_empty()) else {
        return String::new();
    };
    if preview.starts_with("http://")
        || preview.starts_with("https://")
        || preview.starts_with("/xyz/")
        || preview.starts_with("data:")
    {
        return preview.to_owned();
    }
    let base = if api_base.is_empty() {
        "/comfy"
    } else {
        api_base
    }
    .trim_end_matches('/');
    if preview.starts_with('/') {
        format!("{base}{preview}")
    } else {
        format!("{base}/{preview}")
    }
}

pub fn normalize_mature_blur_level(value: Option<&str>) -> String {
    let normalized = value.unwrap_or("").trim().to_uppercase();
    if VALID_MATURE_BLUR_LEVELS.contains(&normalized.as_str()) {
        normalized
    } else {
        "R".to_owned()
    }
}

pub fn get_mature_blur_threshold(settings: Option<&LoraManagerSettings>) -> i64 {
    let level = normalize_mature_blur_level(settings.map(|s| s.mature_blur_level.as_str()));
    match level.as_str() {
        "PG13" => NSFW_PG13,
        "R" => NSFW_R,
        "X" => NSFW_X,
        "XXX" => NSFW_XXX,
        _ => NSFW_R,
    }
}

pub fn normalize_nsfw_level(value: Option<&Value>) -> i64 {
    let parsed = match value {
        Some(Value::Number(number)) => number.as_f64().unwrap_or(0.0),
        Some(Value::String(text)) => text.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    };
    if parsed.is_finite() {
        (parsed.trunc() as i64).max(0)
    } else {
        0
    }
}

fn metadata_nsfw_flag(metadata: Option<&Value>) -> bool {
    metadata
        .and_then(|value| value.get("model"))
        .and_then(|model| model.get("nsfw"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

pub fn get_item_nsfw_level(item: &LoraItem, metadata: Option<&Value>) -> i64 {
    if let Some(level) = &item.preview_nsfw_level {
        return normalize_nsfw_level(Some(level));
    }
    if metadata_nsfw_flag(metadata) || metadata_nsfw_flag(item.civitai.as_ref()) {
        return NSFW_R;
    }
    NSFW_UNKNOWN
}

pub fn get_media_nsfw_level(media: &LoraExampleMedia, fallback_level: i64) -> i64 {
    if let Some(level) = &media.nsfw_level {
        return normalize_nsfw_level(Some(level));
    }
    let metadata = media.metadata.as_ref();
    let meta = media.meta.as_ref();
    let metadata_level = normalize_nsfw_level(
        metadata
            .and_then(|map| map.get("nsfwLevel"))
            .or_else(|| meta.and_then(|map| map.get("nsfwLevel"))),
    );
    if metadata_level > 0 {
        return metadata_level;
    }
    let nsfw_flag = metadata
        .and_then(|map| map.get("nsfw"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || meta
            .and_then(|map| map.get("nsfw"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
    if nsfw_flag {
        return NSFW_R;
    }
    fallback_level.max(0)
}

pub fn should_blur_nsfw_level(level: i64, settings: Option<&LoraManagerSettings>) -> bool {
    let enabled = settings.map(|s| s.blur_mature_content).unwrap_or(true);
    enabled && level.max(0) >= get_mature_blur_threshold(settings)
}

pub fn get_nsfw_level_name(level: i64) -> &'static str {
    let normalized = level.max(0);
    if normalized >= NSFW_BLOCKED {
        "Blocked"
    } else if normalized >= NSFW_XXX {
        "XXX"
    } else if normalized >= NSFW_X {
        "X"
    } else if normalized >= NSFW_R {
        "R"
    } else if normalized >= NSFW_PG13 {
        "PG13"
    } else if normalized >= NSFW_PG {
        "PG"
    } else {
        "Unknown"
    }
}

pub fn get_nsfw_warning_text(level: i64) -> &'static str {
    let normalized = level.max(0);
    if normalized >= NSFW_XXX {
        "XXX-rated Content"
    } else if normalized >= NSFW_X {
        "X-rated Content"
    } else if normalized >= NSFW_R {
        "R-rated Content"
    } else {
        "Mature Content"
    }
}

fn media_extension(value: &str) -> String {
    let candidate = value.split(['?', '#']).next().unwrap_or(value);
    let decoded = percent_decode(candidate);
    let Some(dot) = decoded.rfind('.') else {
        return String::new();
    };
    let extension = decoded[dot..].to_lowercase();
    if extension.contains('/') || extension.contains('\\') {
        String::new()
    } else {
        extension
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).ok();
            if let Some(byte) = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                out.push(byte);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const VIDEO_EXTENSIONS: [&str; 5] = [".mp4", ".webm", ".mov", ".m4v", ".mkv"];

pub fn is_video_path(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    let mut candidates: Vec<String> = vec![value.to_owned()];
    if let Some((before_query, query)) = value.split_once('?') {
        candidates.push(before_query.to_owned());
        for pair in query.split('&') {
            if let Some((_, val)) = pair.split_once('=') {
                candidates.push(val.to_owned());
            }
        }
    }
    for fragment in value.split(['?', '&', '=']) {
        candidates.push(fragment.to_owned());
    }
    candidates
        .iter()
        .any(|candidate| VIDEO_EXTENSIONS.contains(&media_extension(candidate).as_str()))
}

pub fn is_lora_video(media: &LoraExampleMedia, src: &str) -> bool {
    media.is_video.unwrap_or(false)
        || media.kind.as_deref() == Some("video")
        || is_video_path(src)
        || is_video_path(media.path.as_deref().unwrap_or(""))
        || is_video_path(media.url.as_deref().unwrap_or(""))
}

pub fn local_example_source(file: &LoraExampleMedia) -> String {
    file.path
        .clone()
        .filter(|value| !value.is_empty())
        .or_else(|| file.url.clone().filter(|value| !value.is_empty()))
        .unwrap_or_default()
}

pub fn local_example_name(file: &LoraExampleMedia) -> String {
    let value = file
        .name
        .clone()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| local_example_source(file));
    value
        .split(['\\', '/'])
        .next_back()
        .unwrap_or(&value)
        .to_owned()
}

pub fn local_example_key(file: &LoraExampleMedia) -> String {
    let name = local_example_name(file);
    let base = match name.rfind('.') {
        Some(dot) => &name[..dot],
        None => &name,
    };
    base.to_lowercase()
}

pub fn local_example_extension(file: &LoraExampleMedia) -> String {
    if let Some(extension) = file.extension.as_deref().filter(|value| !value.is_empty()) {
        return extension.to_lowercase();
    }
    let name = local_example_name(file);
    match name.rfind('.') {
        Some(dot) => name[dot..].to_lowercase(),
        None => String::new(),
    }
}

pub fn local_example_score(file: &LoraExampleMedia) -> i32 {
    if is_lora_video(file, &local_example_source(file)) {
        return 50;
    }
    match local_example_extension(file).as_str() {
        ".webp" => 40,
        ".png" => 30,
        ".jpg" | ".jpeg" => 20,
        ".gif" => 10,
        _ => 0,
    }
}

pub fn pick_preferred_local_example(files: &[LoraExampleMedia]) -> Option<LoraExampleMedia> {
    let mut best: Option<&LoraExampleMedia> = None;
    for file in files {
        if best.is_none_or(|current| local_example_score(file) > local_example_score(current)) {
            best = Some(file);
        }
    }
    best.cloned()
}

pub fn dedupe_local_examples(files: &[LoraExampleMedia]) -> Vec<LoraExampleMedia> {
    let mut order: Vec<String> = Vec::new();
    let mut by_key: HashMap<String, LoraExampleMedia> = HashMap::new();
    for file in files {
        let key = local_example_key(file);
        match by_key.get(&key) {
            Some(current) if local_example_score(file) <= local_example_score(current) => {}
            _ => {
                if !by_key.contains_key(&key) {
                    order.push(key.clone());
                }
                by_key.insert(key, file.clone());
            }
        }
    }
    order
        .into_iter()
        .filter_map(|key| by_key.remove(&key))
        .collect()
}

pub fn normalize_local_example(local: &LoraExampleMedia) -> LoraExampleMedia {
    let source = local_example_source(local);
    let mut normalized = local.clone();
    normalized.source = Some("local".to_owned());
    if normalized.kind.is_none() {
        normalized.kind = Some(
            if local.is_video.unwrap_or(false) || is_video_path(&source) {
                "video"
            } else {
                "image"
            }
            .to_owned(),
        );
    }
    if normalized.path.as_deref().unwrap_or("").is_empty() && !source.is_empty() {
        normalized.path = Some(source.clone());
    }
    if normalized.url.as_deref().unwrap_or("").is_empty() && !source.is_empty() {
        normalized.url = Some(source);
    }
    normalized
}

fn image_index_from_name(name: &str) -> Option<usize> {
    let lower = name.to_lowercase();
    let rest = lower.strip_prefix("image_")?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let after = &rest[digits.len()..];
    if after.starts_with('.') {
        digits.parse::<usize>().ok()
    } else {
        None
    }
}

pub fn find_matching_local_example(
    remote: &LoraExampleMedia,
    index: usize,
    local_files: &[LoraExampleMedia],
) -> Option<LoraExampleMedia> {
    let custom_id = remote
        .id
        .as_ref()
        .filter(|value| !value.is_null())
        .map(|value| match value {
            Value::String(text) => format!("custom_{text}"),
            other => format!("custom_{other}"),
        })
        .unwrap_or_default();
    let candidates: Vec<LoraExampleMedia> = local_files
        .iter()
        .filter(|file| {
            let name = local_example_name(file);
            let image_match = image_index_from_name(&name);
            if !custom_id.is_empty() {
                name.starts_with(&custom_id) || image_match == Some(index)
            } else {
                image_match == Some(index)
            }
        })
        .cloned()
        .collect();
    pick_preferred_local_example(&candidates)
}

pub fn merge_remote_with_local_example(
    remote: &LoraExampleMedia,
    local: &LoraExampleMedia,
) -> LoraExampleMedia {
    let local_example = normalize_local_example(local);
    let mut merged = remote.clone();
    if local_example.id.is_some() {
        merged.id = local_example.id.clone();
    }
    if local_example.name.is_some() {
        merged.name = local_example.name.clone();
    }
    if local_example.path.is_some() {
        merged.path = local_example.path.clone();
    }
    if local_example.url.is_some() {
        merged.url = local_example.url.clone();
    }
    if local_example.extension.is_some() {
        merged.extension = local_example.extension.clone();
    }
    if local_example.is_video.is_some() {
        merged.is_video = local_example.is_video;
    }
    if local_example.kind.is_some() {
        merged.kind = local_example.kind.clone();
    }
    if local_example.width.is_some() {
        merged.width = local_example.width;
    }
    if local_example.height.is_some() {
        merged.height = local_example.height;
    }
    if local_example.meta.is_some() {
        merged.meta = local_example.meta.clone();
    }
    if local_example.metadata.is_some() {
        merged.metadata = local_example.metadata.clone();
    }
    merged.source = Some("local".to_owned());
    if merged.meta.is_none() {
        merged.meta = local_example.meta;
    }
    if merged.nsfw_level.is_none() {
        merged.nsfw_level = local_example.nsfw_level;
    }
    merged
}

pub fn pick_card_preview_media(
    item: &LoraItem,
    local_files: &[LoraExampleMedia],
) -> LoraExampleMedia {
    let images: Vec<LoraExampleMedia> = local_files
        .iter()
        .filter(|file| !is_lora_video(file, &local_example_source(file)))
        .cloned()
        .collect();
    let preferred_images: Vec<LoraExampleMedia> = images
        .iter()
        .filter(|file| {
            local_example_name(file)
                .to_lowercase()
                .starts_with("image_0.")
        })
        .cloned()
        .collect();
    let image_preview =
        pick_preferred_local_example(&preferred_images).or_else(|| images.first().cloned());
    if let Some(preview) = image_preview {
        let mut normalized = normalize_local_example(&preview);
        normalized.nsfw_level = item.preview_nsfw_level.clone().or(normalized.nsfw_level);
        return normalized;
    }
    let videos: Vec<LoraExampleMedia> = local_files
        .iter()
        .filter(|file| is_lora_video(file, &local_example_source(file)))
        .cloned()
        .collect();
    let preferred_videos: Vec<LoraExampleMedia> = videos
        .iter()
        .filter(|file| {
            local_example_name(file)
                .to_lowercase()
                .starts_with("image_0.")
        })
        .cloned()
        .collect();
    let video_preview =
        pick_preferred_local_example(&preferred_videos).or_else(|| videos.first().cloned());
    if let Some(preview) = video_preview {
        let mut normalized = normalize_local_example(&preview);
        normalized.nsfw_level = item.preview_nsfw_level.clone().or(normalized.nsfw_level);
        return normalized;
    }
    LoraExampleMedia {
        url: item.preview_url.clone(),
        kind: Some(
            if is_video_path(item.preview_url.as_deref().unwrap_or("")) {
                "video"
            } else {
                "image"
            }
            .to_owned(),
        ),
        nsfw_level: item.preview_nsfw_level.clone(),
        source: Some("preview".to_owned()),
        ..Default::default()
    }
}

pub fn build_lora_examples(
    item: &LoraItem,
    metadata: Option<&Value>,
    local_files: &[LoraExampleMedia],
) -> Vec<LoraExampleMedia> {
    let mut remote_images: Vec<LoraExampleMedia> = Vec::new();
    if let Some(metadata) = metadata {
        for key in ["images", "customImages"] {
            if let Some(list) = metadata.get(key).and_then(Value::as_array) {
                for entry in list {
                    if let Some(media) = parse_example_media(entry) {
                        remote_images.push(media);
                    }
                }
            }
        }
    }
    if !remote_images.is_empty() {
        return remote_images
            .iter()
            .enumerate()
            .map(
                |(index, remote)| match find_matching_local_example(remote, index, local_files) {
                    Some(local) => merge_remote_with_local_example(remote, &local),
                    None => {
                        let mut media = remote.clone();
                        if media.source.is_none() {
                            media.source = Some("civitai".to_owned());
                        }
                        media
                    }
                },
            )
            .collect();
    }
    let deduped = dedupe_local_examples(local_files);
    if !deduped.is_empty() {
        return deduped.iter().map(normalize_local_example).collect();
    }
    let mut merged = Vec::new();
    if let Some(preview_url) = item.preview_url.as_deref().filter(|url| !url.is_empty()) {
        merged.push(LoraExampleMedia {
            url: Some(preview_url.to_owned()),
            kind: Some(
                if is_video_path(preview_url) {
                    "video"
                } else {
                    "image"
                }
                .to_owned(),
            ),
            source: Some("preview".to_owned()),
            nsfw_level: Some(Value::from(get_item_nsfw_level(item, metadata))),
            ..Default::default()
        });
    }
    merged
}

pub fn make_lora_selection(
    item: &LoraItem,
    local_files: &[LoraExampleMedia],
    strength: f64,
) -> LoraSelection {
    let preview = pick_card_preview_media(item, local_files);
    let preview_url = preview
        .path
        .clone()
        .filter(|value| !value.is_empty())
        .or_else(|| preview.url.clone().filter(|value| !value.is_empty()))
        .or_else(|| item.preview_url.clone());
    LoraSelection {
        name: lora_syntax_name(item),
        display_name: Some(item.model_name.clone()),
        strength,
        clip_strength: strength,
        active: true,
        file_path: Some(item.file_path.clone()),
        sha256: item.sha256.clone(),
        preview_url,
        patch_name: None,
        trigger_words: Vec::new(),
    }
}

pub fn format_bytes(value: Option<f64>) -> String {
    let Some(bytes) = value.filter(|value| *value > 0.0) else {
        return "0 B".to_owned();
    };
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes;
    let mut unit = 0usize;
    while size >= 1024.0 && unit < units.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", size as i64, units[unit])
    } else {
        format!("{size:.1} {}", units[unit])
    }
}

pub fn strip_html(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '<' {
            let mut tag = String::new();
            for next in chars.by_ref() {
                if next == '>' {
                    break;
                }
                tag.push(next);
            }
            let lower = tag.trim().to_lowercase();
            if lower == "br"
                || lower == "br/"
                || lower == "br /"
                || lower == "/p"
                || lower == "/div"
            {
                out.push('\n');
            }
        } else {
            out.push(ch);
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .trim()
        .to_owned()
}

pub fn parse_lora_item(value: &Value) -> Option<LoraItem> {
    let obj = value.as_object()?;
    let text = |key: &str| {
        obj.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let opt_text = |key: &str| {
        obj.get(key)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
    };
    let number = |key: &str| {
        obj.get(key).and_then(|value| match value {
            Value::Number(number) => number.as_f64(),
            Value::String(text) if !text.trim().is_empty() => text.trim().parse::<f64>().ok(),
            _ => None,
        })
    };
    let flag = |key: &str| obj.get(key).and_then(Value::as_bool).unwrap_or(false);
    let list = |key: &str| {
        obj.get(key)
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| match item {
                        Value::String(text) => Some(text.clone()),
                        Value::Number(number) => Some(number.to_string()),
                        _ => None,
                    })
                    .collect::<Vec<String>>()
            })
            .unwrap_or_default()
    };
    Some(LoraItem {
        model_name: text("model_name"),
        file_name: text("file_name"),
        folder: text("folder"),
        preview_url: opt_text("preview_url"),
        preview_nsfw_level: obj
            .get("preview_nsfw_level")
            .filter(|value| !value.is_null())
            .cloned(),
        base_model: opt_text("base_model"),
        file_path: text("file_path"),
        file_size: number("file_size"),
        modified: number("modified"),
        sha256: opt_text("sha256"),
        tags: list("tags"),
        auto_tags: list("auto_tags"),
        favorite: flag("favorite"),
        notes: opt_text("notes"),
        usage_tips: opt_text("usage_tips"),
        from_civitai: flag("from_civitai"),
        usage_count: number("usage_count").unwrap_or(0.0) as i64,
        update_available: flag("update_available"),
        sub_type: opt_text("sub_type"),
        civitai: obj.get("civitai").filter(|value| !value.is_null()).cloned(),
        metadata: obj
            .get("metadata")
            .filter(|value| !value.is_null())
            .cloned(),
    })
}

pub fn parse_lora_list(value: &Value) -> LoraListResult {
    let items = value
        .get("items")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(parse_lora_item)
                .collect::<Vec<LoraItem>>()
        })
        .unwrap_or_default();
    let page = value
        .get("page")
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(1);
    let page_size = value
        .get("page_size")
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(DEFAULT_LORA_PAGE_SIZE);
    let total = value
        .get("total")
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(items.len());
    let total_pages = value
        .get("total_pages")
        .and_then(Value::as_u64)
        .map(|v| v as usize)
        .unwrap_or(1)
        .max(1);
    LoraListResult {
        items,
        total,
        page,
        page_size,
        total_pages,
    }
}

pub fn parse_folders(value: &Value) -> Vec<String> {
    value
        .get("folders")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_base_models(value: &Value) -> Vec<LoraBaseModel> {
    value
        .get("base_models")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|entry| {
                    let name = entry.get("name").and_then(Value::as_str)?.to_owned();
                    let count = entry.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
                    Some(LoraBaseModel { name, count })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_top_tags(value: &Value) -> Vec<String> {
    value
        .get("tags")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|entry| match entry {
                    Value::String(tag) => Some(tag.clone()),
                    Value::Object(map) => map.get("tag").and_then(Value::as_str).map(str::to_owned),
                    _ => None,
                })
                .filter(|tag| !tag.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

pub fn parse_example_media(value: &Value) -> Option<LoraExampleMedia> {
    let obj = value.as_object()?;
    let text = |key: &str| obj.get(key).and_then(Value::as_str).map(str::to_owned);
    let number = |key: &str| {
        obj.get(key).and_then(|value| match value {
            Value::Number(number) => number.as_f64(),
            Value::String(text) if !text.trim().is_empty() => text.trim().parse::<f64>().ok(),
            _ => None,
        })
    };
    Some(LoraExampleMedia {
        id: obj.get("id").filter(|value| !value.is_null()).cloned(),
        name: text("name"),
        path: text("path"),
        url: text("url"),
        extension: text("extension"),
        is_video: obj.get("is_video").and_then(Value::as_bool),
        kind: text("type"),
        width: number("width"),
        height: number("height"),
        nsfw_level: obj
            .get("nsfwLevel")
            .filter(|value| !value.is_null())
            .cloned(),
        meta: obj.get("meta").and_then(Value::as_object).cloned(),
        metadata: obj.get("metadata").and_then(Value::as_object).cloned(),
        has_meta: obj.get("has_meta").and_then(Value::as_bool),
        has_positive_prompt: obj.get("has_positive_prompt").and_then(Value::as_bool),
        source: text("source"),
    })
}

/// Civitai 示例图展示 URL：原图常见 4K+（实测 4577×5460 单张 30 MB / 解码约 100 MB），
/// 改请求 CDN 的 `width=2048` 变体（同一张图约 1.7 MB），下载与解码都快一个数量级。
pub fn example_display_url(url: &str) -> String {
    if url.contains("image.civitai.com") && url.contains("/original=true/") {
        url.replace("/original=true/", "/width=2048/")
    } else {
        url.to_owned()
    }
}

pub fn parse_example_media_list(value: &Value) -> Vec<LoraExampleMedia> {
    value
        .get("files")
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(parse_example_media).collect())
        .unwrap_or_default()
}

pub fn parse_example_status(value: &Value) -> ExampleImagesStatus {
    let status = value.get("status").cloned().unwrap_or(Value::Null);
    ExampleImagesStatus {
        success: value
            .get("success")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        is_downloading: value
            .get("is_downloading")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        total: status.get("total").and_then(Value::as_u64).unwrap_or(0) as usize,
        completed: status.get("completed").and_then(Value::as_u64).unwrap_or(0) as usize,
        current_model: status
            .get("current_model")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        status: status
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        last_error: status
            .get("last_error")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
    }
}

pub fn parse_example_pending(value: &Value) -> ExampleImagesPending {
    ExampleImagesPending {
        success: value
            .get("success")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        pending_count: value
            .get("pending_count")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize,
        failed_count: value
            .get("failed_count")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize,
        total_models: value
            .get("total_models")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize,
        processed_count: value
            .get("processed_count")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize,
        needs_download: value
            .get("needs_download")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    }
}

pub fn parse_recipes(value: &Value) -> Vec<Value> {
    value
        .get("recipes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

pub fn recipe_id(recipe: &Value) -> String {
    for key in ["recipe_id", "id", "file_path"] {
        if let Some(value) = recipe.get(key) {
            match value {
                Value::String(text) if !text.is_empty() => return text.clone(),
                Value::Number(number) => return number.to_string(),
                _ => {}
            }
        }
    }
    String::new()
}

pub fn recipe_title(recipe: &Value) -> String {
    for key in ["title", "name", "recipe_id", "id"] {
        if let Some(text) = recipe.get(key).and_then(Value::as_str) {
            if !text.is_empty() {
                return text.to_owned();
            }
        }
    }
    "未命名配方".to_owned()
}

pub fn normalize_lora_manager_settings(value: &Value) -> LoraManagerSettings {
    let source = value.get("settings").unwrap_or(value);
    let raw = source.as_object().cloned().unwrap_or_default();
    let blur = source
        .get("blur_mature_content")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let level =
        normalize_mature_blur_level(source.get("mature_blur_level").and_then(Value::as_str));
    let example_images_path = source
        .get("example_images_path")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let lora_syntax_format = source
        .get("lora_syntax_format")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let onboarding_completed = source
        .get("onboarding_completed")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    LoraManagerSettings {
        blur_mature_content: blur,
        mature_blur_level: level,
        example_images_path,
        lora_syntax_format,
        onboarding_completed,
        raw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn folder_tree_builds_nested_paths() {
        let folders = vec![
            "anime".to_owned(),
            "anime/2026".to_owned(),
            "anime/2026/spring".to_owned(),
            "real\\photo".to_owned(),
        ];
        let tree = build_folder_tree(&folders);
        assert_eq!(tree.len(), 2);
        assert_eq!(tree[0].name, "anime");
        assert_eq!(tree[0].path, "anime");
        assert_eq!(tree[0].children.len(), 1);
        assert_eq!(tree[0].children[0].path, "anime/2026");
        assert_eq!(tree[0].children[0].children[0].path, "anime/2026/spring");
        assert_eq!(tree[1].path, "real");
        assert_eq!(tree[1].children[0].path, "real/photo");
        assert_eq!(
            collect_ancestor_paths("anime/2026/spring"),
            vec!["anime".to_owned(), "anime/2026".to_owned()]
        );
        assert!(collect_ancestor_paths("").is_empty());
    }

    #[test]
    fn abbreviations_match_helper() {
        assert_eq!(sub_type_abbreviation(Some("LoCon")), "LyCO");
        assert_eq!(sub_type_abbreviation(Some("lycoris")), "LyCO");
        assert_eq!(sub_type_abbreviation(Some("DoRA")), "DoRA");
        assert_eq!(sub_type_abbreviation(Some("LoHa")), "LoHA");
        assert_eq!(sub_type_abbreviation(None), "LoRA");
        assert_eq!(
            base_model_abbreviation(Some("Stable Diffusion XL 1.0")),
            "SDXL"
        );
        assert_eq!(base_model_abbreviation(Some("SD 1.5")), "SD1.5");
        assert_eq!(
            base_model_abbreviation(Some("Illustrious v1.0")),
            "Illustrious"
        );
        assert_eq!(base_model_abbreviation(Some("Pony")), "Pony");
        assert_eq!(base_model_abbreviation(Some("Anima")), "Anima");
        assert_eq!(
            base_model_abbreviation(Some("Some Very Long Model Name")),
            "Some Very Lo..."
        );
    }

    #[test]
    fn nsfw_levels_and_blur_thresholds() {
        assert_eq!(normalize_mature_blur_level(Some("x")), "X");
        assert_eq!(normalize_mature_blur_level(Some("bogus")), "R");
        assert_eq!(normalize_mature_blur_level(None), "R");
        let mut settings = LoraManagerSettings::default();
        assert_eq!(get_mature_blur_threshold(Some(&settings)), NSFW_R);
        assert!(should_blur_nsfw_level(NSFW_R, Some(&settings)));
        assert!(!should_blur_nsfw_level(NSFW_PG13, Some(&settings)));
        settings.mature_blur_level = "X".to_owned();
        assert!(!should_blur_nsfw_level(NSFW_R, Some(&settings)));
        assert!(should_blur_nsfw_level(NSFW_X, Some(&settings)));
        settings.blur_mature_content = false;
        assert!(!should_blur_nsfw_level(NSFW_XXX, Some(&settings)));
        assert_eq!(get_nsfw_level_name(NSFW_XXX), "XXX");
        assert_eq!(get_nsfw_level_name(NSFW_PG13), "PG13");
        assert_eq!(get_nsfw_level_name(0), "Unknown");
        assert_eq!(get_nsfw_warning_text(NSFW_R), "R-rated Content");
        assert_eq!(get_nsfw_warning_text(NSFW_XXX), "XXX-rated Content");
    }

    #[test]
    fn item_and_media_nsfw_levels() {
        let mut item = LoraItem::default();
        assert_eq!(get_item_nsfw_level(&item, None), 0);
        item.preview_nsfw_level = Some(json!(8));
        assert_eq!(get_item_nsfw_level(&item, None), 8);
        let item2 = LoraItem {
            civitai: Some(json!({"model": {"nsfw": true}})),
            ..Default::default()
        };
        assert_eq!(get_item_nsfw_level(&item2, None), NSFW_R);
        let metadata = json!({"model": {"nsfw": true}});
        assert_eq!(
            get_item_nsfw_level(&LoraItem::default(), Some(&metadata)),
            NSFW_R
        );

        let mut media = LoraExampleMedia::default();
        assert_eq!(get_media_nsfw_level(&media, 4), 4);
        media.nsfw_level = Some(json!(16));
        assert_eq!(get_media_nsfw_level(&media, 4), 16);
        let media2 = LoraExampleMedia {
            meta: Some(serde_json::from_value(json!({"nsfwLevel": 8})).unwrap()),
            ..Default::default()
        };
        assert_eq!(get_media_nsfw_level(&media2, 0), 8);
        let media3 = LoraExampleMedia {
            metadata: Some(serde_json::from_value(json!({"nsfw": true})).unwrap()),
            ..Default::default()
        };
        assert_eq!(get_media_nsfw_level(&media3, 0), NSFW_R);
    }

    #[test]
    fn video_path_detection_handles_query_params() {
        assert!(is_video_path("https://x/a.mp4"));
        assert!(is_video_path("/comfy/api/lm/previews?path=xxx.mp4&v=123"));
        assert!(is_video_path("/comfy/api/lm/previews?path=xxx.webm"));
        assert!(is_video_path("a.MKV"));
        assert!(!is_video_path("a.png"));
        assert!(!is_video_path(""));
        assert!(!is_video_path("/comfy/api/lm/previews?path=xxx.png&v=123"));
        let media = LoraExampleMedia {
            is_video: Some(true),
            ..Default::default()
        };
        assert!(is_lora_video(&media, ""));
    }

    #[test]
    fn card_preview_prefers_still_image() {
        let item = LoraItem {
            preview_url: Some("/preview.png".to_owned()),
            preview_nsfw_level: Some(json!(4)),
            ..Default::default()
        };
        let local = vec![
            LoraExampleMedia {
                name: Some("image_0.mp4".to_owned()),
                path: Some("/local/image_0.mp4".to_owned()),
                is_video: Some(true),
                ..Default::default()
            },
            LoraExampleMedia {
                name: Some("image_0.webp".to_owned()),
                path: Some("/local/image_0.webp".to_owned()),
                ..Default::default()
            },
        ];
        let preview = pick_card_preview_media(&item, &local);
        assert_eq!(preview.path.as_deref(), Some("/local/image_0.webp"));
        assert_eq!(preview.nsfw_level, Some(json!(4)));
        let fallback = pick_card_preview_media(&item, &[]);
        assert_eq!(fallback.url.as_deref(), Some("/preview.png"));
        assert_eq!(fallback.source.as_deref(), Some("preview"));
        assert_eq!(fallback.kind.as_deref(), Some("image"));
    }

    #[test]
    fn examples_merge_remote_and_local() {
        let item = LoraItem {
            preview_url: Some("/p.png".to_owned()),
            ..Default::default()
        };
        let metadata = json!({
            "images": [
                {"url": "https://civitai/1.png", "id": 10},
                {"url": "https://civitai/2.png"}
            ]
        });
        let local = vec![
            LoraExampleMedia {
                name: Some("image_0.webp".to_owned()),
                path: Some("/local/image_0.webp".to_owned()),
                ..Default::default()
            },
            LoraExampleMedia {
                name: Some("custom_10.png".to_owned()),
                path: Some("/local/custom_10.png".to_owned()),
                ..Default::default()
            },
        ];
        let examples = build_lora_examples(&item, Some(&metadata), &local);
        assert_eq!(examples.len(), 2);
        assert_eq!(examples[0].source.as_deref(), Some("local"));
        assert_eq!(examples[0].path.as_deref(), Some("/local/image_0.webp"));
        assert_eq!(examples[1].source.as_deref(), Some("civitai"));
        assert_eq!(examples[1].url.as_deref(), Some("https://civitai/2.png"));

        let local_only = build_lora_examples(&item, None, &local);
        assert_eq!(local_only.len(), 2);
        assert!(local_only
            .iter()
            .all(|m| m.source.as_deref() == Some("local")));
        let preview_only = build_lora_examples(&item, None, &[]);
        assert_eq!(preview_only.len(), 1);
        assert_eq!(preview_only[0].source.as_deref(), Some("preview"));
    }

    #[test]
    fn settings_normalize_and_payload_roundtrip() {
        let value = json!({
            "success": true,
            "settings": {
                "blur_mature_content": false,
                "mature_blur_level": "xxx",
                "example_images_path": "E:/previews",
                "lora_syntax_format": "full",
                "onboarding_completed": true,
                "extra": 1
            }
        });
        let settings = normalize_lora_manager_settings(&value);
        assert!(!settings.blur_mature_content);
        assert_eq!(settings.mature_blur_level, "XXX");
        assert_eq!(settings.example_images_path, "E:/previews");
        assert_eq!(settings.lora_syntax_format, "full");
        assert!(settings.onboarding_completed);
        let payload = settings.payload();
        assert_eq!(payload["extra"], 1);
        assert_eq!(payload["mature_blur_level"], "XXX");
        assert_eq!(payload["blur_mature_content"], false);
    }

    #[test]
    fn parse_list_and_facets() {
        let value = json!({
            "items": [
                {"model_name": "m1", "file_name": "m1.safetensors", "folder": "a", "file_path": "a/m1.safetensors", "file_size": 2048, "sha256": "ABC"},
                {"model_name": "m2", "file_name": "m2.safetensors", "file_path": "m2.safetensors"}
            ],
            "total": 2,
            "page": 1,
            "page_size": 48,
            "total_pages": 1
        });
        let list = parse_lora_list(&value);
        assert_eq!(list.items.len(), 2);
        assert_eq!(list.total, 2);
        assert_eq!(list.items[0].key(), "m1");
        assert_eq!(list.items[0].sha256_lower().as_deref(), Some("abc"));
        assert_eq!(list.items[1].key(), "m2");
        assert_eq!(
            parse_folders(&json!({"folders": ["a", "b"]})),
            vec!["a", "b"]
        );
        let base = parse_base_models(&json!({"base_models": [{"name": "SDXL", "count": 3}]}));
        assert_eq!(base[0].name, "SDXL");
        assert_eq!(base[0].count, 3);
        assert_eq!(
            parse_top_tags(&json!({"tags": ["t1", {"tag": "t2", "count": 2}]})),
            vec!["t1", "t2"]
        );
    }

    #[test]
    fn query_string_encodes_filters() {
        let query = LoraQueryState {
            search: " anime girl ".to_owned(),
            folder: "a/b".to_owned(),
            base_model: "SDXL 1.0".to_owned(),
            tag: "t".to_owned(),
            page: 2,
            page_size: 48,
        };
        let text = query.query_string();
        assert!(text.starts_with("page=2&page_size=48&sort_by=name"));
        assert!(text.contains("search=anime+girl&fuzzy_search=true&fuzzy=true"));
        assert!(text.contains("folder=a%2Fb"));
        assert!(text.contains("base_model=SDXL+1.0"));
        assert!(text.contains("tag=t"));
    }

    #[test]
    fn syntax_strength_and_civitai_url() {
        assert_eq!(format_strength(1.0), "1");
        assert_eq!(format_strength(0.75), "0.75");
        assert_eq!(format_strength(0.5), "0.5");
        assert_eq!(format_strength(-1.25), "-1.25");
        let item = LoraItem {
            model_name: "m".to_owned(),
            file_name: "m.safetensors".to_owned(),
            folder: "a/b".to_owned(),
            ..Default::default()
        };
        assert_eq!(lora_syntax_name(&item), "a/b/m.safetensors");
        let item2 = LoraItem {
            file_name: "m.safetensors".to_owned(),
            ..Default::default()
        };
        assert_eq!(lora_syntax_name(&item2), "m.safetensors");
        let mut civitai_item = LoraItem {
            civitai: Some(json!({"modelId": 123, "id": 456})),
            ..Default::default()
        };
        assert_eq!(
            build_lora_civitai_url(&civitai_item, None).as_deref(),
            Some("https://civitai.red/models/123?modelVersionId=456")
        );
        civitai_item.civitai = Some(json!({"model_id": "789"}));
        assert_eq!(
            build_lora_civitai_url(&civitai_item, None).as_deref(),
            Some("https://civitai.red/models/789")
        );
        civitai_item.civitai = None;
        civitai_item.from_civitai = true;
        civitai_item.model_name = "my model".to_owned();
        assert_eq!(
            build_lora_civitai_url(&civitai_item, None).as_deref(),
            Some("https://civitai.red/models?query=my+model")
        );
        assert_eq!(lora_model_id(&civitai_item), None);
    }

    #[test]
    fn trigger_words_and_unique_strings() {
        assert_eq!(
            parse_trigger_words_input("a\n b \n\nA\nc"),
            vec!["a", "b", "c"]
        );
        assert_eq!(
            unique_strings(&["x".to_owned(), "X".to_owned(), " y ".to_owned()]),
            vec!["x", "y"]
        );
        let item = LoraItem {
            civitai: Some(json!({"trainedWords": ["w1", "W1", "w2"]})),
            ..Default::default()
        };
        assert_eq!(extract_item_trained_words(&item), vec!["w1", "w2"]);
    }

    #[test]
    fn merge_items_dedupes_by_path() {
        let a = LoraItem {
            file_path: "a".to_owned(),
            model_name: "old".to_owned(),
            ..Default::default()
        };
        let b = LoraItem {
            file_path: "a".to_owned(),
            model_name: "new".to_owned(),
            ..Default::default()
        };
        let c = LoraItem {
            file_path: "c".to_owned(),
            model_name: "c".to_owned(),
            ..Default::default()
        };
        let merged = merge_managed_model_items(&[a], &[b, c]);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].model_name, "new");
        assert_eq!(merged[1].model_name, "c");
    }

    #[test]
    fn make_selection_uses_preview_and_syntax() {
        let item = LoraItem {
            model_name: "m".to_owned(),
            file_name: "m.safetensors".to_owned(),
            folder: "f".to_owned(),
            file_path: "f/m.safetensors".to_owned(),
            sha256: Some("abc".to_owned()),
            preview_url: Some("/p.png".to_owned()),
            ..Default::default()
        };
        let selection = make_lora_selection(&item, &[], 0.8);
        assert_eq!(selection.name, "f/m.safetensors");
        assert_eq!(selection.display_name.as_deref(), Some("m"));
        assert_eq!(selection.strength, 0.8);
        assert_eq!(selection.clip_strength, 0.8);
        assert!(selection.active);
        assert_eq!(selection.preview_url.as_deref(), Some("/p.png"));
        assert_eq!(selection.sha256.as_deref(), Some("abc"));
    }

    #[test]
    fn preview_normalization_and_bytes() {
        assert_eq!(
            normalize_preview("/comfy", Some("/api/lm/previews?path=a.png")),
            "/comfy/api/lm/previews?path=a.png"
        );
        assert_eq!(
            normalize_preview("/comfy/", Some("api/x.png")),
            "/comfy/api/x.png"
        );
        assert_eq!(
            normalize_preview("/comfy", Some("https://x/y.png")),
            "https://x/y.png"
        );
        assert_eq!(
            normalize_preview("/comfy", Some("/xyz/a.png")),
            "/xyz/a.png"
        );
        assert_eq!(
            normalize_preview("/comfy", Some("data:image/png;base64,xx")),
            "data:image/png;base64,xx"
        );
        assert_eq!(normalize_preview("/comfy", None), "");
        assert_eq!(format_bytes(Some(512.0)), "512 B");
        assert_eq!(format_bytes(Some(2048.0)), "2.0 KB");
        assert_eq!(format_bytes(Some(5.0 * 1024.0 * 1024.0)), "5.0 MB");
        assert_eq!(format_bytes(None), "0 B");
    }

    #[test]
    fn example_display_url_rewrites_civitai_original() {
        assert_eq!(
            example_display_url("https://image.civitai.com/x/original=true/150236980.jpeg"),
            "https://image.civitai.com/x/width=2048/150236980.jpeg"
        );
        assert_eq!(
            example_display_url("https://image.civitai.com/x/width=1024/150236980.jpeg"),
            "https://image.civitai.com/x/width=1024/150236980.jpeg"
        );
        assert_eq!(
            example_display_url("https://example.com/original=true/a.png"),
            "https://example.com/original=true/a.png"
        );
    }
}
