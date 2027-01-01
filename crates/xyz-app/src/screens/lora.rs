//! S2.12 LoRA 管理页签（对齐 `LoraManagerPanel.tsx` + `LoraCard.tsx` + `FolderSidebar.tsx`
//! + `LoraModals.tsx` + `LoraExampleParts.tsx` + `LoraRecipesPanel.tsx` + `LoraMedia.tsx`
//! + `hooks/useLoras.ts`）。
//!
//! 列表 / 分面 / 详情 / 触发词 / 配方走 `/comfy/api/lm/*`（LoRA Manager 插件，经本地服务 `/comfy` 反代），
//! 示例图状态与本地示例文件走本地服务 `/xyz/example-images*`、`/xyz/example-image-files`。
//! 原生界面不播放视频（视频封面显示占位），NSFW 模糊用深色遮罩替代 CSS blur（不绘制原图）。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use egui::{
    Align, Align2, Color32, Context, CornerRadius, CursorIcon, Id, Layout, Rect, Sense, Stroke, Ui,
    Vec2,
};
use serde_json::{json, Map, Value};
use xyz_core::lora_manager::{
    base_model_abbreviation, build_folder_tree, build_lora_civitai_url, build_lora_examples,
    collect_ancestor_paths, example_display_url, extract_item_trained_words, format_bytes,
    format_strength, get_item_nsfw_level, get_media_nsfw_level, get_nsfw_level_name,
    get_nsfw_warning_text, is_lora_video, is_video_path, lora_syntax_name, make_lora_selection,
    merge_managed_model_items, normalize_lora_manager_settings, normalize_mature_blur_level,
    normalize_preview, parse_base_models, parse_example_media_list, parse_example_pending,
    parse_example_status, parse_folders, parse_lora_list, parse_recipes, parse_top_tags,
    parse_trigger_words_input, pick_card_preview_media, recipe_id, recipe_title,
    should_blur_nsfw_level, strip_html, sub_type_abbreviation, unique_strings,
    ExampleImagesPending, ExampleImagesStatus, FolderTreeNode, LoraBaseModel, LoraExampleMedia,
    LoraItem, LoraListResult, LoraManagerSettings, LoraQueryState, VALID_MATURE_BLUR_LEVELS,
};
use xyz_core::translation::{TranslationSettings, TRANSLATION_PROVIDERS};
use xyz_core::workflow::LoraSelection;
use xyz_ui::color::with_alpha_factor;
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button_sized, checkbox, divider, ellipsize, field, icon_button, modal, muted_label,
    rounded_image, rounded_rect, segmented, select, text_input, text_width, ButtonKind, ButtonSize,
    ToastKind, UiCtx,
};

use crate::api::LocalApi;
use crate::state::{AppEvent, AppState};
use crate::tabs::TabId;

pub const LORA_SIDEBAR_COLLAPSED_KEY: &str = "comfyui_lora_sidebar_collapsed";

pub const LORA_MODEL_TYPES: [(&str, &str); 2] = [("loras", "LoRA"), ("embeddings", "Embedding")];
pub const LORA_DENSITIES: [(&str, &str); 3] =
    [("compact", "紧凑"), ("medium", "中等"), ("large", "大图")];
pub const LORA_CARD_TARGETS: [(&str, &str); 6] = [
    ("default", "默认"),
    ("multi", "多人"),
    ("highres", "高修"),
    ("anima", "Anima"),
    ("moss", "Moss"),
    ("dataset", "数据"),
];
pub const LORA_DETAIL_TARGETS: [(&str, &str); 6] = [
    ("default", "默认"),
    ("multi", "多人"),
    ("highres", "高修"),
    ("anima", "Anima"),
    ("moss", "Moss"),
    ("dataset", "数据集"),
];
pub const LORA_TRIGGER_TARGETS: [(&str, &str); 5] = [
    ("default", "默认"),
    ("multi", "多人"),
    ("highres", "高修"),
    ("anima", "Anima"),
    ("moss", "Moss"),
];

fn trigger_place(blocks_enabled: bool) -> &'static str {
    if blocks_enabled {
        "LoRA 触发词"
    } else {
        "正向提示词"
    }
}

pub fn lora_target_label(target: &str) -> &'static str {
    match target {
        "default" => "默认生图",
        "multi" => "多人工作流",
        "highres" => "高清修复",
        "anima" => "Anima 生图",
        "moss" => "Moss 生图",
        "dataset" => "数据集工作台",
        "wardrobe" => "造型台",
        _ => "未知目标",
    }
}

pub fn example_type_for(model_type: &str) -> &'static str {
    if model_type == "embeddings" {
        "embedding"
    } else {
        "lora"
    }
}

pub fn model_label(model_type: &str) -> &'static str {
    if model_type == "embeddings" {
        "Embedding"
    } else {
        "LoRA"
    }
}

#[derive(Debug, Clone)]
pub struct LoraListPayload {
    pub list: LoraListResult,
    pub folders: Vec<String>,
    pub base_models: Vec<LoraBaseModel>,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ExtractOutcome {
    pub words: Vec<String>,
    pub save: Result<(), String>,
}

#[derive(Debug, Clone)]
pub struct PullOneOutcome {
    pub files: Vec<LoraExampleMedia>,
    pub metadata: Option<Value>,
    pub refresh_warning: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LoraDetailState {
    pub item: LoraItem,
    pub metadata: Option<Arc<Value>>,
    pub local_files: Arc<Vec<LoraExampleMedia>>,
    pub examples: Arc<Vec<LoraExampleMedia>>,
    pub loading: bool,
    pub error: String,
    pub strength: f64,
    pub renaming: bool,
    pub new_name: String,
    pub rename_busy: bool,
    pub trigger_editing: bool,
    pub draft_words: Vec<String>,
    pub draft_input: String,
    pub saving_words: bool,
    pub recipes: Option<Vec<Value>>,
    pub recipes_loading: bool,
    pub recipes_failed: bool,
    pub inserting_recipe: Option<String>,
    pub pulling: bool,
}

impl LoraDetailState {
    pub fn new(item: LoraItem) -> Self {
        let new_name = item.file_name.clone();
        let examples = Arc::new(build_lora_examples(&item, None, &[]));
        Self {
            item,
            metadata: None,
            local_files: Arc::new(Vec::new()),
            examples,
            loading: true,
            error: String::new(),
            strength: 1.0,
            renaming: false,
            new_name,
            rename_busy: false,
            trigger_editing: false,
            draft_words: Vec::new(),
            draft_input: String::new(),
            saving_words: false,
            recipes: None,
            recipes_loading: true,
            recipes_failed: false,
            inserting_recipe: None,
            pulling: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoraSettingsDraft {
    pub api_base: String,
    pub example_images_path: String,
    pub lora_syntax_format: String,
    pub blur_mature_content: bool,
    pub mature_blur_level: String,
    pub raw: Map<String, Value>,
    pub loaded: bool,
    pub loading: bool,
    pub saving: bool,
    pub tab: String,
    pub translation: TranslationSettings,
}

impl Default for LoraSettingsDraft {
    fn default() -> Self {
        Self {
            api_base: "/comfy".to_owned(),
            example_images_path: String::new(),
            lora_syntax_format: String::new(),
            blur_mature_content: true,
            mature_blur_level: "R".to_owned(),
            raw: Map::new(),
            loaded: false,
            loading: false,
            saving: false,
            tab: "general".to_owned(),
            translation: TranslationSettings::default(),
        }
    }
}

impl LoraSettingsDraft {
    pub fn apply_settings(&mut self, settings: &LoraManagerSettings) {
        self.example_images_path = settings.example_images_path.clone();
        self.lora_syntax_format = settings.lora_syntax_format.clone();
        self.blur_mature_content = settings.blur_mature_content;
        self.mature_blur_level = normalize_mature_blur_level(Some(&settings.mature_blur_level));
        self.raw = settings.raw.clone();
    }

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
        map.insert("onboarding_completed".to_owned(), Value::Bool(true));
        Value::Object(map)
    }
}

pub struct LoraTabState {
    pub model_type: String,
    pub result: LoraListResult,
    pub query: LoraQueryState,
    pub loading: bool,
    pub loaded_once: bool,
    pub folders: Vec<String>,
    pub base_models: Vec<LoraBaseModel>,
    pub tags: Vec<String>,
    pub density: String,
    pub detail: Option<LoraDetailState>,
    pub example_files: HashMap<String, Vec<LoraExampleMedia>>,
    pub example_status: Option<ExampleImagesStatus>,
    pub example_pending: Option<ExampleImagesPending>,
    pub example_info_loaded: bool,
    pub example_polling: bool,
    pub last_example_poll: f64,
    pub example_files_loading: bool,
    pub pending_example_hashes: HashSet<String>,
    pub pulling_hashes: Vec<String>,
    pub trigger_words: HashMap<String, Vec<String>>,
    pub sidebar_collapsed: Vec<String>,
    pub revealed: HashSet<String>,
    pub settings: LoraSettingsDraft,
    pub settings_open: bool,
    pub shot_detail_opened: bool,
}

impl Default for LoraTabState {
    fn default() -> Self {
        Self {
            model_type: "loras".to_owned(),
            result: LoraListResult::default(),
            query: LoraQueryState::default(),
            loading: false,
            loaded_once: false,
            folders: Vec::new(),
            base_models: Vec::new(),
            tags: Vec::new(),
            density: "medium".to_owned(),
            detail: None,
            example_files: HashMap::new(),
            example_status: None,
            example_pending: None,
            example_info_loaded: false,
            example_polling: false,
            last_example_poll: 0.0,
            example_files_loading: false,
            pending_example_hashes: HashSet::new(),
            pulling_hashes: Vec::new(),
            trigger_words: HashMap::new(),
            sidebar_collapsed: Vec::new(),
            revealed: HashSet::new(),
            settings: LoraSettingsDraft::default(),
            settings_open: false,
            shot_detail_opened: false,
        }
    }
}

// ---- 解析 ----

pub fn parse_trigger_words(value: &Value) -> Vec<String> {
    match value.get("trigger_words") {
        Some(Value::Array(items)) => unique_strings(
            &items
                .iter()
                .filter_map(|item| match item {
                    Value::String(text) => Some(text.clone()),
                    Value::Number(number) => Some(number.to_string()),
                    _ => None,
                })
                .collect::<Vec<_>>(),
        ),
        Some(Value::String(text)) => unique_strings(
            &text
                .split(',')
                .map(|word| word.trim().to_owned())
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>(),
        ),
        _ => Vec::new(),
    }
}

pub fn parse_metadata_response(value: &Value) -> Option<Value> {
    value
        .get("metadata")
        .filter(|meta| !meta.is_null())
        .cloned()
}

pub fn parse_recipe_syntax(value: &Value) -> String {
    value
        .get("syntax")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

pub fn parse_extract_metadata(value: &Value) -> Result<Map<String, Value>, String> {
    if value.get("success").and_then(Value::as_bool) == Some(false) {
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Failed to extract metadata")
            .to_owned());
    }
    Ok(value
        .get("metadata")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default())
}

pub fn extract_words_from_metadata(metadata: &Map<String, Value>) -> Vec<String> {
    let tags = metadata
        .get("ss_tagger_tags")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .or_else(|| {
            metadata
                .get("ss_trained_words")
                .and_then(Value::as_str)
                .filter(|text| !text.trim().is_empty())
        })
        .unwrap_or("");
    let words: Vec<String> = tags
        .split([',', '，', '\n'])
        .map(|word| word.trim().to_owned())
        .filter(|word| !word.is_empty())
        .collect();
    unique_strings(&words)
}

pub fn parse_ok_response(value: &Value, default_error: &str) -> Result<(), String> {
    if value.get("success").and_then(Value::as_bool) == Some(false) {
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .filter(|text| !text.is_empty())
            .unwrap_or(default_error)
            .to_owned());
    }
    Ok(())
}

pub fn parse_settings_saved(value: &Value, payload: &Value) -> Result<LoraManagerSettings, String> {
    parse_ok_response(value, "设置保存失败")?;
    let source = value.get("settings").unwrap_or(payload);
    Ok(normalize_lora_manager_settings(source))
}

pub fn parse_pull_all_status(value: &Value) -> Result<ExampleImagesStatus, String> {
    if value.get("success").and_then(Value::as_bool) == Some(false) {
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("插件没有启动示例图拉取")
            .to_owned());
    }
    let progress = value.get("status").cloned().unwrap_or(Value::Null);
    Ok(ExampleImagesStatus {
        success: true,
        is_downloading: true,
        total: progress.get("total").and_then(Value::as_u64).unwrap_or(0) as usize,
        completed: progress
            .get("completed")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize,
        current_model: progress
            .get("current_model")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        status: progress
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("running")
            .to_owned(),
        last_error: progress
            .get("last_error")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
    })
}

fn value_to_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(flag) => flag.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

// ---- 网络任务 ----

fn fetch_metadata(
    api: &LocalApi,
    model_type: &str,
    file_path: &str,
) -> Result<Option<Value>, String> {
    if file_path.is_empty() {
        return Ok(None);
    }
    let encoded = xyz_core::exampleimages::query_escape(file_path);
    let value = api.get_json(&format!(
        "/comfy/api/lm/{model_type}/metadata?file_path={encoded}"
    ))?;
    Ok(parse_metadata_response(&value))
}

fn fetch_example_files(api: &LocalApi, hash: &str) -> Vec<LoraExampleMedia> {
    let encoded = xyz_core::exampleimages::query_escape(hash);
    api.get_json(&format!("/xyz/example-image-files?model_hash={encoded}"))
        .map(|value| parse_example_media_list(&value))
        .unwrap_or_default()
}

fn fetch_recipes(api: &LocalApi, hash: &str) -> Result<Vec<Value>, String> {
    let encoded = xyz_core::exampleimages::query_escape(hash);
    let value = api.get_json(&format!("/comfy/api/lm/recipes/for-lora?hash={encoded}"))?;
    Ok(parse_recipes(&value))
}

pub fn spawn_lora_list(
    ctx: &Context,
    state: &AppState,
    model_type: String,
    query: LoraQueryState,
    append: bool,
    reload_facets: bool,
) {
    spawn_lora_list_with_rescan(ctx, state, model_type, query, append, reload_facets, false);
}

pub fn spawn_lora_list_with_rescan(
    ctx: &Context,
    state: &AppState,
    model_type: String,
    query: LoraQueryState,
    append: bool,
    reload_facets: bool,
    rescan: bool,
) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = (|| -> Result<LoraListPayload, String> {
            if rescan {
                // 用户点「刷新」时先触发 LoRA Manager 重扫磁盘索引（例如目录移动后旧路径 404）。
                // 若上游插件版本不支持或暂不可用，不阻断后续列表拉取。
                let _ = api.get_json(&format!("/comfy/api/lm/{model_type}/scan"));
            }
            let value = api.get_json(&format!(
                "/comfy/api/lm/{model_type}/list?{}",
                query.query_string()
            ))?;
            let list = parse_lora_list(&value);
            let (folders, base_models, tags) = if reload_facets {
                let folders = api
                    .get_json(&format!("/comfy/api/lm/{model_type}/folders"))
                    .map(|v| parse_folders(&v))
                    .unwrap_or_default();
                let base_models = api
                    .get_json(&format!("/comfy/api/lm/{model_type}/base-models"))
                    .map(|v| parse_base_models(&v))
                    .unwrap_or_default();
                let tags = api
                    .get_json(&format!("/comfy/api/lm/{model_type}/top-tags"))
                    .map(|v| parse_top_tags(&v))
                    .unwrap_or_default();
                (folders, base_models, tags)
            } else {
                (Vec::new(), Vec::new(), Vec::new())
            };
            Ok(LoraListPayload {
                list,
                folders,
                base_models,
                tags,
            })
        })();
        let _ = tx.send(AppEvent::LoraList {
            model_type,
            append,
            reload_facets,
            result,
        });
        ctx.request_repaint();
    });
}

pub fn spawn_lora_example_files(ctx: &Context, state: &AppState, hashes: Vec<String>) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let mut map = HashMap::new();
        for hash in hashes {
            let files = fetch_example_files(&api, &hash);
            map.insert(hash, files);
        }
        let _ = tx.send(AppEvent::LoraExampleFiles { result: Ok(map) });
        ctx.request_repaint();
    });
}

pub fn spawn_lora_example_info(ctx: &Context, state: &AppState, model_type: String) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let status = api
            .get_json("/xyz/example-images/status")
            .map(|value| parse_example_status(&value));
        let example_type = example_type_for(&model_type);
        let pending = api
            .post_json(
                "/xyz/example-images/check",
                &json!({ "model_types": [example_type] }),
            )
            .map(|value| parse_example_pending(&value));
        let _ = tx.send(AppEvent::LoraExampleInfo { status, pending });
        ctx.request_repaint();
    });
}

pub fn spawn_lora_example_status(ctx: &Context, state: &AppState) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = api
            .get_json("/xyz/example-images/status")
            .map(|value| parse_example_status(&value));
        let _ = tx.send(AppEvent::LoraExampleStatus(result));
        ctx.request_repaint();
    });
}

pub fn spawn_lora_detail(ctx: &Context, state: &AppState, model_type: String, item: LoraItem) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let file_path = item.file_path.clone();
        let mut resolved_path: Option<String> = None;
        let mut resolved_sha: Option<String> = None;
        let mut metadata_result = fetch_metadata(&api, &model_type, &file_path);
        if metadata_result
            .as_ref()
            .map(|meta| meta.is_none())
            .unwrap_or(true)
            && !file_path.is_empty()
        {
            let search_name = if !item.model_name.is_empty() {
                item.model_name.clone()
            } else if !item.file_name.is_empty() {
                item.file_name.clone()
            } else {
                file_path.rsplit('/').next().unwrap_or("").to_owned()
            };
            if !search_name.is_empty() {
                let encoded = xyz_core::exampleimages::query_escape(&search_name);
                let query = format!(
                    "page=1&page_size=48&sort_by=name&search={encoded}&fuzzy_search=true&fuzzy=true"
                );
                if let Ok(value) = api.get_json(&format!("/comfy/api/lm/{model_type}/list?{query}"))
                {
                    let list = parse_lora_list(&value);
                    if let Some(matched) = list.items.into_iter().find(|candidate| {
                        candidate.model_name == search_name
                            || candidate.file_name == search_name
                            || candidate.file_path == file_path
                            || lora_syntax_name(candidate) == file_path
                    }) {
                        if !matched.file_path.is_empty() {
                            resolved_path = Some(matched.file_path.clone());
                            resolved_sha = matched.sha256.clone();
                            metadata_result = fetch_metadata(&api, &model_type, &matched.file_path);
                        }
                    }
                }
            }
        }
        let sha = resolved_sha
            .clone()
            .or_else(|| item.sha256.clone())
            .filter(|value| !value.is_empty());
        let local_files = sha
            .as_deref()
            .map(|hash| fetch_example_files(&api, hash))
            .unwrap_or_default();
        let recipes = if model_type == "loras" {
            match sha.as_deref() {
                Some(hash) => fetch_recipes(&api, hash),
                None => Ok(Vec::new()),
            }
        } else {
            Ok(Vec::new())
        };
        let _ = tx.send(AppEvent::LoraDetailLoaded {
            file_path,
            metadata: metadata_result,
            local_files,
            recipes,
            resolved_path,
            resolved_sha,
        });
        ctx.request_repaint();
    });
}

pub fn spawn_lora_recipes(ctx: &Context, state: &AppState, file_path: String, hash: String) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = fetch_recipes(&api, &hash);
        let _ = tx.send(AppEvent::LoraRecipes { file_path, result });
        ctx.request_repaint();
    });
}

pub fn spawn_lora_trigger_read(ctx: &Context, state: &AppState, key: String) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let encoded = xyz_core::exampleimages::query_escape(&key);
        let result = api
            .get_json(&format!(
                "/comfy/api/lm/loras/get-trigger-words?name={encoded}"
            ))
            .map(|value| parse_trigger_words(&value));
        let _ = tx.send(AppEvent::LoraTriggerRead { key, result });
        ctx.request_repaint();
    });
}

pub fn spawn_lora_trigger_extract(ctx: &Context, state: &AppState, key: String, file_path: String) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = (|| -> Result<ExtractOutcome, String> {
            let value = api.post_json(
                "/xyz/lora/extract-metadata",
                &json!({ "file_path": file_path }),
            )?;
            let metadata = parse_extract_metadata(&value)?;
            let words = extract_words_from_metadata(&metadata);
            if words.is_empty() {
                return Ok(ExtractOutcome {
                    words,
                    save: Ok(()),
                });
            }
            let save = api
                .post_json(
                    "/comfy/api/lm/loras/save-metadata",
                    &json!({
                        "file_path": file_path,
                        "civitai": { "trainedWords": words }
                    }),
                )
                .and_then(|value| parse_ok_response(&value, "Trigger words save failed"));
            Ok(ExtractOutcome { words, save })
        })();
        let _ = tx.send(AppEvent::LoraTriggerExtracted {
            key,
            file_path,
            result,
        });
        ctx.request_repaint();
    });
}

pub fn spawn_lora_trigger_save(
    ctx: &Context,
    state: &AppState,
    key: String,
    file_path: String,
    words: Vec<String>,
) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = api
            .post_json(
                "/comfy/api/lm/loras/save-metadata",
                &json!({
                    "file_path": file_path,
                    "civitai": { "trainedWords": words }
                }),
            )
            .and_then(|value| parse_ok_response(&value, "Trigger words save failed"));
        let _ = tx.send(AppEvent::LoraTriggerSaved {
            key,
            file_path,
            words,
            result,
        });
        ctx.request_repaint();
    });
}

pub fn spawn_lora_recipe_syntax(ctx: &Context, state: &AppState, recipe_id: String, title: String) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let encoded = xyz_core::exampleimages::query_escape(&recipe_id);
        let result = api
            .get_json(&format!("/comfy/api/lm/recipe/{encoded}/syntax"))
            .map(|value| parse_recipe_syntax(&value));
        let _ = tx.send(AppEvent::LoraRecipeSyntax {
            recipe_id,
            title,
            result,
        });
        ctx.request_repaint();
    });
}

pub fn spawn_lora_rename(
    ctx: &Context,
    state: &AppState,
    model_type: String,
    file_path: String,
    new_name: String,
) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = api
            .post_json(
                &format!("/comfy/api/lm/{model_type}/rename"),
                &json!({ "file_path": file_path, "new_file_name": new_name }),
            )
            .and_then(|value| parse_ok_response(&value, "重命名失败"));
        let _ = tx.send(AppEvent::LoraRenamed { file_path, result });
        ctx.request_repaint();
    });
}

pub fn spawn_lora_pull_all(ctx: &Context, state: &AppState, model_type: String) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let example_type = example_type_for(&model_type);
        let result = api
            .post_json(
                "/xyz/example-images/download",
                &json!({
                    "force": false,
                    "optimize": false,
                    "model_types": [example_type]
                }),
            )
            .and_then(|value| parse_pull_all_status(&value));
        let _ = tx.send(AppEvent::LoraPullAll(result));
        ctx.request_repaint();
    });
}

pub fn spawn_lora_pull_one(
    ctx: &Context,
    state: &AppState,
    model_type: String,
    item: LoraItem,
    hash: String,
) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let refresh_warning = api
            .post_json(
                &format!("/comfy/api/lm/{model_type}/fetch-civitai"),
                &json!({ "file_path": item.file_path }),
            )
            .err();
        let example_type = example_type_for(&model_type);
        let result = api
            .post_json(
                "/xyz/example-images/force-download",
                &json!({
                    "model_hashes": [hash],
                    "items": [item],
                    "force": true,
                    "optimize": false,
                    "model_types": [example_type]
                }),
            )
            .and_then(|value| parse_ok_response(&value, "插件没有完成单独拉取"))
            .map(|_| {
                let files = fetch_example_files(&api, &hash);
                let metadata = fetch_metadata(&api, &model_type, &item.file_path)
                    .ok()
                    .flatten();
                PullOneOutcome {
                    files,
                    metadata,
                    refresh_warning,
                }
            });
        let _ = tx.send(AppEvent::LoraPullOne {
            hash,
            file_path: item.file_path,
            result,
        });
        ctx.request_repaint();
    });
}

pub fn spawn_lora_settings_load(ctx: &Context, state: &AppState) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = api
            .get_json("/comfy/api/lm/settings")
            .map(|value| normalize_lora_manager_settings(&value));
        let _ = tx.send(AppEvent::LoraSettingsLoaded(result));
        ctx.request_repaint();
    });
}

pub fn spawn_lora_settings_save(
    ctx: &Context,
    state: &AppState,
    payload: Value,
    translation: TranslationSettings,
) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = api
            .post_json("/comfy/api/lm/settings", &payload)
            .and_then(|value| parse_settings_saved(&value, &payload));
        let _ = tx.send(AppEvent::LoraSettingsSaved {
            result,
            translation,
        });
        ctx.request_repaint();
    });
}

// ---- AppState 集成 ----

fn merge_lora(loras: &mut Vec<LoraSelection>, selection: LoraSelection) {
    if loras.iter().any(|lora| lora.name == selection.name) {
        return;
    }
    loras.push(selection);
}

fn join_prompt(current: &str, text: &str) -> String {
    let current = current.trim();
    if current.is_empty() {
        text.to_owned()
    } else {
        format!("{current}, {text}")
    }
}

impl AppState {
    pub fn lora_settings(&self) -> LoraManagerSettings {
        self.default_tab.options.lora_settings.clone()
    }

    pub fn lora_local_files(&self, item: &LoraItem) -> Vec<LoraExampleMedia> {
        item.sha256_lower()
            .and_then(|hash| self.lora_tab.example_files.get(&hash).cloned())
            .unwrap_or_default()
    }

    pub fn lora_trigger_words_for(&self, item: &LoraItem) -> Vec<String> {
        let key = item.key();
        match self.lora_tab.trigger_words.get(&key) {
            Some(words) => words.clone(),
            None => extract_item_trained_words(item),
        }
    }

    pub fn lora_is_revealed(&self, key: &str) -> bool {
        self.lora_tab.revealed.contains(key)
    }

    pub fn lora_toggle_reveal(&mut self, key: &str) {
        if key.is_empty() {
            return;
        }
        if !self.lora_tab.revealed.remove(key) {
            self.lora_tab.revealed.insert(key.to_owned());
        }
    }

    pub fn lora_persist_sidebar(&mut self) {
        let value = Value::Array(
            self.lora_tab
                .sidebar_collapsed
                .iter()
                .cloned()
                .map(Value::String)
                .collect(),
        );
        self.persist(LORA_SIDEBAR_COLLAPSED_KEY, value);
    }

    pub fn tick_lora(&mut self, ctx: &Context, now: f64) {
        let on_tab = self.active_tab == TabId::Loras || self.simple_lora.target.is_some();
        if on_tab && !self.lora_tab.loaded_once && !self.lora_tab.loading {
            self.lora_refresh(ctx);
        }
        if on_tab && self.lora_tab.loaded_once && !self.lora_tab.example_info_loaded {
            self.lora_tab.example_info_loaded = true;
            self.lora_refresh_example_info(ctx);
        }
        if self.lora_tab.example_polling && now - self.lora_tab.last_example_poll >= 2.2 {
            self.lora_tab.last_example_poll = now;
            spawn_lora_example_status(ctx, self);
        }
        if on_tab && self.lora_tab.loaded_once && !self.lora_tab.example_files_loading {
            let missing: Vec<String> = self
                .lora_tab
                .result
                .items
                .iter()
                .filter_map(|item| {
                    let hash = item.sha256_lower()?;
                    let needs = item
                        .preview_url
                        .as_deref()
                        .map(|url| url.is_empty() || is_video_path(url))
                        .unwrap_or(true);
                    if needs
                        && !self.lora_tab.example_files.contains_key(&hash)
                        && !self.lora_tab.pending_example_hashes.contains(&hash)
                    {
                        Some(hash)
                    } else {
                        None
                    }
                })
                .collect();
            if !missing.is_empty() {
                for hash in &missing {
                    self.lora_tab.pending_example_hashes.insert(hash.clone());
                }
                self.lora_tab.example_files_loading = true;
                spawn_lora_example_files(ctx, self, missing);
            }
        }
        if on_tab
            && self.lora_tab.loaded_once
            && self.lora_tab.detail.is_none()
            && !self.lora_tab.shot_detail_opened
        {
            if let Ok(raw) = std::env::var("XYZ_SHOTS_LORA_DETAIL") {
                self.lora_tab.shot_detail_opened = true;
                let index = raw.parse::<usize>().unwrap_or(0);
                if let Some(item) = self.lora_tab.result.items.get(index).cloned() {
                    self.lora_open_detail(ctx, item);
                }
            }
        }
    }

    pub fn lora_refresh(&mut self, ctx: &Context) {
        if self.lora_tab.loading {
            return;
        }
        let model_type = self.lora_tab.model_type.clone();
        let mut query = self.lora_tab.query.clone();
        query.page = 1;
        self.lora_tab.loading = true;
        spawn_lora_list(ctx, self, model_type, query, false, true);
    }

    /// 用户手动点击「刷新」：先触发 LoRA Manager 磁盘重扫，再清空预览图失败缓存并重拉列表/分面。
    pub fn lora_rescan_and_refresh(&mut self, ctx: &Context) {
        if self.lora_tab.loading {
            return;
        }
        self.failed_images.retain(|key| {
            !key.starts_with("/comfy/api/lm/previews") && !key.starts_with("/xyz/example")
        });
        let model_type = self.lora_tab.model_type.clone();
        let mut query = self.lora_tab.query.clone();
        query.page = 1;
        self.lora_tab.loading = true;
        spawn_lora_list_with_rescan(ctx, self, model_type, query, false, true, true);
    }

    pub fn lora_load_more(&mut self, ctx: &Context) {
        if self.lora_tab.loading {
            return;
        }
        if self.lora_tab.result.page >= self.lora_tab.result.total_pages {
            return;
        }
        let model_type = self.lora_tab.model_type.clone();
        let mut query = self.lora_tab.query.clone();
        query.page = self.lora_tab.result.page + 1;
        self.lora_tab.loading = true;
        spawn_lora_list(ctx, self, model_type, query, true, false);
    }

    pub fn lora_change_model_type(&mut self, ctx: &Context, model_type: &str) {
        if self.lora_tab.model_type == model_type {
            return;
        }
        self.lora_tab.model_type = model_type.to_owned();
        self.lora_tab.query = LoraQueryState::default();
        self.lora_tab.result = LoraListResult::default();
        self.lora_tab.folders.clear();
        self.lora_tab.base_models.clear();
        self.lora_tab.tags.clear();
        self.lora_tab.detail = None;
        self.lora_tab.loaded_once = false;
        self.lora_tab.example_info_loaded = false;
        self.lora_tab.example_pending = None;
        self.lora_tab.example_files.clear();
        self.lora_tab.pending_example_hashes.clear();
        self.lora_refresh(ctx);
    }

    pub fn lora_set_folder(&mut self, ctx: &Context, folder: &str) {
        if self.lora_tab.query.folder == folder {
            return;
        }
        self.lora_tab.query.folder = folder.to_owned();
        self.lora_tab.query.page = 1;
        if !folder.is_empty() {
            let ancestors = collect_ancestor_paths(folder);
            let before = self.lora_tab.sidebar_collapsed.len();
            self.lora_tab
                .sidebar_collapsed
                .retain(|path| !ancestors.contains(path));
            if self.lora_tab.sidebar_collapsed.len() != before {
                self.lora_persist_sidebar();
            }
        }
        self.lora_refresh(ctx);
    }

    pub fn lora_set_base_model(&mut self, ctx: &Context, base_model: &str) {
        if self.lora_tab.query.base_model == base_model {
            return;
        }
        self.lora_tab.query.base_model = base_model.to_owned();
        self.lora_tab.query.page = 1;
        self.lora_refresh(ctx);
    }

    pub fn lora_set_tag(&mut self, ctx: &Context, tag: &str) {
        if self.lora_tab.query.tag == tag {
            return;
        }
        self.lora_tab.query.tag = tag.to_owned();
        self.lora_tab.query.page = 1;
        self.lora_refresh(ctx);
    }

    pub fn lora_set_density(&mut self, density: &str) {
        self.lora_tab.density = density.to_owned();
    }

    pub fn lora_toggle_folder(&mut self, path: &str) {
        if let Some(pos) = self
            .lora_tab
            .sidebar_collapsed
            .iter()
            .position(|item| item == path)
        {
            self.lora_tab.sidebar_collapsed.remove(pos);
        } else {
            self.lora_tab.sidebar_collapsed.push(path.to_owned());
        }
        self.lora_persist_sidebar();
    }

    pub fn lora_open_detail(&mut self, ctx: &Context, item: LoraItem) {
        self.lora_tab.detail = Some(LoraDetailState::new(item.clone()));
        let model_type = self.lora_tab.model_type.clone();
        spawn_lora_detail(ctx, self, model_type, item);
    }

    pub fn lora_close_detail(&mut self) {
        self.lora_tab.detail = None;
    }

    pub fn lora_insert(&mut self, ctx: &Context, item: &LoraItem, target: &str, strength: f64) {
        let now = ctx.input(|input| input.time);
        let local_files = self.lora_local_files(item);
        let selection = make_lora_selection(item, &local_files, strength);
        let display = selection
            .display_name
            .clone()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| selection.name.clone());
        let label = lora_target_label(target);
        match target {
            "default" => {
                merge_lora(&mut self.default_tab.params.loras, selection);
                self.persist_default_params();
            }
            "multi" => {
                merge_lora(&mut self.multi_tab.params.base.loras, selection);
                self.persist_multi_params();
            }
            "highres" => {
                merge_lora(&mut self.highres_tab.params.base.loras, selection);
                self.persist_highres_params();
            }
            "anima" => {
                merge_lora(&mut self.anima_tab.params.base.loras, selection);
                self.persist_anima_params();
            }
            "moss" => {
                merge_lora(&mut self.moss_tab.params.base.loras, selection);
                self.persist_moss_params();
            }
            "dataset" => {
                if self.dataset_tab.params.mode == "anima" {
                    merge_lora(&mut self.dataset_tab.params.anima.base.loras, selection);
                } else {
                    merge_lora(&mut self.dataset_tab.params.sdxl.base.loras, selection);
                }
                self.persist_dataset_params();
            }
            "wardrobe" => {
                crate::screens::wardrobe::persist::merge_wardrobe_lora(
                    &mut self.wardrobe.generation.params.base.loras,
                    selection,
                );
                self.wardrobe_persist_generation();
            }
            _ => {
                self.push_toast(
                    ToastKind::Error,
                    "LoRA 插入失败",
                    format!("未知目标：{target}"),
                    now,
                );
                return;
            }
        }
        self.push_toast(
            ToastKind::Success,
            "LoRA 已插入",
            format!("{display} -> {label}"),
            now,
        );
    }

    pub fn lora_apply_trigger_words(&mut self, ctx: &Context, target: &str, words: &[String]) {
        if words.is_empty() {
            return;
        }
        let now = ctx.input(|input| input.time);
        let text = words.join(", ");
        let label = lora_target_label(target);
        match target {
            "dataset" => {
                let current = self.dataset_tab.params.trigger.trim().to_owned();
                self.dataset_tab.params.trigger = if current.is_empty() {
                    text
                } else {
                    format!("{current}, {text}")
                };
                self.persist_dataset_params();
                self.push_toast(
                    ToastKind::Success,
                    "触发词已应用",
                    "已写入 数据集工作台 的触发词",
                    now,
                );
            }
            "wardrobe" => {
                let mut words_next = self.wardrobe.generation.manual_triggers.clone();
                for word in words {
                    if !words_next.iter().any(|w| w == word) {
                        words_next.push(word.clone());
                    }
                }
                words_next.truncate(60);
                self.wardrobe.generation.manual_triggers = words_next;
                self.wardrobe_persist_generation();
                self.push_toast(
                    ToastKind::Success,
                    "触发词已应用",
                    "已写入造型台触发词",
                    now,
                );
            }
            "multi" => {
                if self.active_tab == TabId::Multi {
                    let current = self.multi_tab.params.global_prompt.trim().to_owned();
                    self.multi_tab.params.global_prompt = join_prompt(&current, &text);
                } else {
                    let current = self.multi_tab.params.base.positive_prompt.trim().to_owned();
                    self.multi_tab.params.base.positive_prompt = join_prompt(&current, &text);
                }
                self.persist_multi_params();
                self.push_toast(
                    ToastKind::Success,
                    "触发词已应用",
                    format!("已追加到 {label} 正向提示词"),
                    now,
                );
            }
            "highres" => {
                let blocks = self.highres_tab.params.base.blocks_enabled();
                let current = self
                    .highres_tab
                    .params
                    .base
                    .lora_triggers_edit_text()
                    .trim()
                    .to_owned();
                self.highres_tab
                    .params
                    .base
                    .set_lora_triggers_edit_text(join_prompt(&current, &text));
                self.persist_highres_params();
                self.push_toast(
                    ToastKind::Success,
                    "触发词已应用",
                    format!("已追加到 {label} {}", trigger_place(blocks)),
                    now,
                );
            }
            "anima" => {
                let blocks = self.anima_tab.params.base.blocks_enabled();
                let current = self
                    .anima_tab
                    .params
                    .base
                    .lora_triggers_edit_text()
                    .trim()
                    .to_owned();
                self.anima_tab
                    .params
                    .base
                    .set_lora_triggers_edit_text(join_prompt(&current, &text));
                self.persist_anima_params();
                self.push_toast(
                    ToastKind::Success,
                    "触发词已应用",
                    format!("已追加到 {label} {}", trigger_place(blocks)),
                    now,
                );
            }
            "moss" => {
                let current = self
                    .moss_tab
                    .params
                    .base
                    .lora_triggers_edit_text()
                    .trim()
                    .to_owned();
                self.moss_tab
                    .params
                    .base
                    .set_lora_triggers_edit_text(join_prompt(&current, &text));
                self.persist_moss_params();
                self.push_toast(
                    ToastKind::Success,
                    "触发词已应用",
                    format!("已追加到 {label} LoRA 触发词"),
                    now,
                );
            }
            _ => {
                let blocks = self.default_tab.params.blocks_enabled();
                let current = self
                    .default_tab
                    .params
                    .lora_triggers_edit_text()
                    .trim()
                    .to_owned();
                self.default_tab
                    .params
                    .set_lora_triggers_edit_text(join_prompt(&current, &text));
                self.persist_default_params();
                self.push_toast(
                    ToastKind::Success,
                    "触发词已应用",
                    format!("已追加到 {label} {}", trigger_place(blocks)),
                    now,
                );
            }
        }
    }

    pub fn lora_read_trigger_words(&mut self, ctx: &Context, item: &LoraItem) {
        if self.lora_tab.model_type != "loras" {
            return;
        }
        spawn_lora_trigger_read(ctx, self, item.key());
    }

    pub fn lora_extract_trigger_words(&mut self, ctx: &Context, item: &LoraItem) {
        if self.lora_tab.model_type != "loras" {
            return;
        }
        let now = ctx.input(|input| input.time);
        self.push_toast(
            ToastKind::Info,
            "正在从文件提取元数据...",
            &item.file_name,
            now,
        );
        if let Some(detail) = self.lora_tab.detail.as_mut() {
            detail.saving_words = true;
        }
        spawn_lora_trigger_extract(ctx, self, item.key(), item.file_path.clone());
    }

    pub fn lora_save_trigger_words(&mut self, ctx: &Context, item: &LoraItem, words: Vec<String>) {
        if self.lora_tab.model_type != "loras" {
            return;
        }
        let clean = unique_strings(
            &words
                .iter()
                .map(|word| word.trim().to_owned())
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>(),
        );
        if let Some(detail) = self.lora_tab.detail.as_mut() {
            detail.saving_words = true;
        }
        spawn_lora_trigger_save(ctx, self, item.key(), item.file_path.clone(), clean);
    }

    pub fn lora_insert_recipe(&mut self, ctx: &Context, recipe: &Value) {
        let id = recipe_id(recipe);
        let title = recipe_title(recipe);
        if id.is_empty() {
            let now = ctx.input(|input| input.time);
            self.push_toast(ToastKind::Error, "配方缺少 id", "无法获取配方语法", now);
            return;
        }
        if let Some(detail) = self.lora_tab.detail.as_mut() {
            detail.inserting_recipe = Some(id.clone());
        }
        spawn_lora_recipe_syntax(ctx, self, id, title);
    }

    pub fn lora_refresh_recipes(&mut self, ctx: &Context, item: &LoraItem) {
        let Some(hash) = item.sha256_lower() else {
            return;
        };
        if let Some(detail) = self.lora_tab.detail.as_mut() {
            detail.recipes_loading = true;
            detail.recipes_failed = false;
        }
        spawn_lora_recipes(ctx, self, item.file_path.clone(), hash);
    }

    pub fn lora_rename(&mut self, ctx: &Context, item: &LoraItem, new_name: &str) {
        let now = ctx.input(|input| input.time);
        let name = new_name.trim();
        if name.is_empty() {
            self.push_toast(ToastKind::Error, "重命名失败", "文件名不能为空", now);
            return;
        }
        if let Some(detail) = self.lora_tab.detail.as_mut() {
            detail.rename_busy = true;
        }
        let model_type = self.lora_tab.model_type.clone();
        spawn_lora_rename(
            ctx,
            self,
            model_type,
            item.file_path.clone(),
            name.to_owned(),
        );
    }

    pub fn lora_refresh_example_info(&mut self, ctx: &Context) {
        let model_type = self.lora_tab.model_type.clone();
        spawn_lora_example_info(ctx, self, model_type);
    }

    pub fn lora_pull_all_examples(&mut self, ctx: &Context) {
        let now = ctx.input(|input| input.time);
        let busy = self
            .lora_tab
            .example_status
            .as_ref()
            .is_some_and(|status| status.is_downloading)
            || !self.lora_tab.pulling_hashes.is_empty();
        if busy {
            return;
        }
        self.lora_tab.example_files.clear();
        self.push_toast(
            ToastKind::Info,
            "一键拉取已提交",
            "将自动跳过本地已有的示例图",
            now,
        );
        let model_type = self.lora_tab.model_type.clone();
        spawn_lora_pull_all(ctx, self, model_type);
    }

    pub fn lora_pull_one_example(&mut self, ctx: &Context, item: &LoraItem) {
        let now = ctx.input(|input| input.time);
        let Some(hash) = item.sha256_lower() else {
            self.push_toast(
                ToastKind::Error,
                "无法拉取示例图",
                "该 LoRA 没有 SHA256",
                now,
            );
            return;
        };
        if self.lora_tab.pulling_hashes.contains(&hash) {
            return;
        }
        self.lora_tab.pulling_hashes.push(hash.clone());
        let name = if item.model_name.is_empty() {
            item.file_name.clone()
        } else {
            item.model_name.clone()
        };
        self.push_toast(ToastKind::Info, "单独拉取已开始", name.clone(), now);
        self.lora_tab.example_status = Some(ExampleImagesStatus {
            success: true,
            is_downloading: true,
            total: 1,
            completed: 0,
            current_model: if name.is_empty() { hash.clone() } else { name },
            status: "running".to_owned(),
            last_error: String::new(),
        });
        self.lora_tab.example_polling = true;
        self.lora_tab.last_example_poll = 0.0;
        if let Some(detail) = self.lora_tab.detail.as_mut() {
            detail.pulling = true;
        }
        let model_type = self.lora_tab.model_type.clone();
        spawn_lora_pull_one(ctx, self, model_type, item.clone(), hash);
    }

    pub fn lora_open_settings(&mut self, ctx: &Context) {
        self.lora_tab.settings_open = true;
        self.lora_tab.settings.tab = "general".to_owned();
        self.lora_tab.settings.loading = true;
        let current = self.default_tab.options.lora_settings.clone();
        if current.onboarding_completed || !current.example_images_path.is_empty() {
            self.lora_tab.settings.apply_settings(&current);
        }
        self.lora_tab.settings.translation = self.default_tab.options.translation.clone();
        spawn_lora_settings_load(ctx, self);
    }

    pub fn lora_close_settings(&mut self) {
        self.lora_tab.settings_open = false;
        self.lora_tab.settings.saving = false;
        self.lora_tab.settings.loading = false;
    }

    pub fn lora_save_settings(&mut self, ctx: &Context) {
        if self.lora_tab.settings.saving {
            return;
        }
        let draft = self.lora_tab.settings.clone();
        let api_base_changed = draft.api_base.trim() != "/comfy";
        let now = ctx.input(|input| input.time);
        if draft.example_images_path.trim().is_empty() && !api_base_changed {
            self.push_toast(
                ToastKind::Error,
                "必填项缺失",
                "第一次使用请务必配置【示例图目录】！",
                now,
            );
            return;
        }
        if api_base_changed {
            self.push_toast(
                ToastKind::Info,
                "API Base URL 已忽略",
                "本地服务固定代理 /comfy",
                now,
            );
        }
        self.lora_tab.settings.saving = true;
        let payload = draft.payload();
        let translation = draft.translation.clone();
        spawn_lora_settings_save(ctx, self, payload, translation);
    }

    fn update_lora_item_words(&mut self, file_path: &str, words: &[String]) {
        let patch = |item: &mut LoraItem| {
            let mut civitai = item
                .civitai
                .as_ref()
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            civitai.insert(
                "trainedWords".to_owned(),
                Value::Array(words.iter().cloned().map(Value::String).collect()),
            );
            item.civitai = Some(Value::Object(civitai));
        };
        for item in &mut self.lora_tab.result.items {
            if item.file_path == file_path {
                patch(item);
            }
        }
        if let Some(detail) = self.lora_tab.detail.as_mut() {
            if detail.item.file_path == file_path {
                patch(&mut detail.item);
            }
        }
    }

    pub fn handle_lora_event(&mut self, ctx: &Context, event: AppEvent, now: f64) {
        match event {
            AppEvent::LoraList {
                model_type,
                append,
                reload_facets,
                result,
            } => {
                if model_type != self.lora_tab.model_type {
                    return;
                }
                self.lora_tab.loading = false;
                match result {
                    Ok(payload) => {
                        self.lora_tab.loaded_once = true;
                        if append {
                            let merged = merge_managed_model_items(
                                &self.lora_tab.result.items,
                                &payload.list.items,
                            );
                            self.lora_tab.result = LoraListResult {
                                items: merged,
                                ..payload.list
                            };
                        } else {
                            self.lora_tab.result = payload.list;
                        }
                        if reload_facets {
                            self.lora_tab.folders = payload.folders;
                            self.lora_tab.base_models = payload.base_models;
                            self.lora_tab.tags = payload.tags;
                        }
                    }
                    Err(err) => {
                        self.lora_tab.loaded_once = true;
                        self.push_toast(ToastKind::Error, "LoRA 列表加载失败", err, now);
                    }
                }
            }
            AppEvent::LoraExampleFiles { result } => {
                self.lora_tab.example_files_loading = false;
                self.lora_tab.pending_example_hashes.clear();
                if let Ok(map) = result {
                    for (hash, files) in map {
                        self.lora_tab.example_files.insert(hash, files);
                    }
                }
            }
            AppEvent::LoraExampleInfo { status, pending } => {
                match status {
                    Ok(status) => {
                        if status.is_downloading {
                            self.lora_tab.example_polling = true;
                            self.lora_tab.last_example_poll = 0.0;
                        }
                        self.lora_tab.example_status = Some(status);
                    }
                    Err(err) => {
                        self.push_toast(ToastKind::Error, "示例图状态读取失败", err, now);
                    }
                }
                if let Ok(pending) = pending {
                    self.lora_tab.example_pending = Some(pending);
                }
            }
            AppEvent::LoraExampleStatus(result) => match result {
                Ok(status) => {
                    self.lora_tab.example_status = Some(status.clone());
                    if !status.is_downloading {
                        self.lora_tab.example_polling = false;
                        if status.status == "completed" {
                            self.push_toast(
                                ToastKind::Success,
                                "示例图拉取完成",
                                format!("{}/{} 个模型已处理", status.completed, status.total),
                                now,
                            );
                            self.lora_tab.example_files.clear();
                            self.lora_refresh(ctx);
                            self.lora_refresh_example_info(ctx);
                        } else if status.status == "error" {
                            let message = if status.last_error.is_empty() {
                                "插件下载任务返回错误".to_owned()
                            } else {
                                status.last_error.clone()
                            };
                            self.push_toast(ToastKind::Error, "示例图拉取失败", message, now);
                        }
                    }
                }
                Err(err) => {
                    self.lora_tab.example_polling = false;
                    self.push_toast(ToastKind::Error, "示例图状态读取失败", err, now);
                }
            },
            AppEvent::LoraDetailLoaded {
                file_path,
                metadata,
                local_files,
                recipes,
                resolved_path,
                resolved_sha,
            } => {
                let Some(detail) = self.lora_tab.detail.as_mut() else {
                    return;
                };
                if detail.item.file_path != file_path {
                    return;
                }
                detail.loading = false;
                match metadata {
                    Ok(meta) => {
                        detail.metadata = meta.map(Arc::new);
                        detail.error.clear();
                    }
                    Err(err) => {
                        detail.error = err;
                    }
                }
                if let Some(path) = resolved_path {
                    detail.item.file_path = path;
                }
                if let Some(sha) = resolved_sha {
                    detail.item.sha256 = Some(sha);
                }
                detail.local_files = Arc::new(local_files.clone());
                detail.examples = Arc::new(build_lora_examples(
                    &detail.item,
                    detail.metadata.as_deref(),
                    detail.local_files.as_slice(),
                ));
                match recipes {
                    Ok(list) => {
                        detail.recipes = Some(list);
                        detail.recipes_failed = false;
                    }
                    Err(_) => {
                        detail.recipes = Some(Vec::new());
                        detail.recipes_failed = true;
                    }
                }
                detail.recipes_loading = false;
                if let Some(hash) = detail.item.sha256_lower() {
                    self.lora_tab.example_files.insert(hash, local_files);
                }
            }
            AppEvent::LoraRecipes { file_path, result } => {
                if let Some(detail) = self.lora_tab.detail.as_mut() {
                    if detail.item.file_path == file_path {
                        detail.recipes_loading = false;
                        match result {
                            Ok(list) => {
                                detail.recipes = Some(list);
                                detail.recipes_failed = false;
                            }
                            Err(_) => {
                                detail.recipes_failed = true;
                            }
                        }
                    }
                }
            }
            AppEvent::LoraTriggerRead { key, result } => match result {
                Ok(words) => {
                    self.lora_tab.trigger_words.insert(key, words.clone());
                    if words.is_empty() {
                        self.push_toast(ToastKind::Info, "触发词已读取", "该 LoRA 暂无触发词", now);
                    } else {
                        self.push_toast(ToastKind::Success, "触发词已读取", words.join(", "), now);
                    }
                }
                Err(err) => self.push_toast(ToastKind::Error, "触发词读取失败", err, now),
            },
            AppEvent::LoraTriggerExtracted {
                key,
                file_path,
                result,
            } => {
                if let Some(detail) = self.lora_tab.detail.as_mut() {
                    if detail.item.file_path == file_path {
                        detail.saving_words = false;
                    }
                }
                match result {
                    Ok(outcome) => {
                        if outcome.words.is_empty() {
                            self.push_toast(
                                ToastKind::Info,
                                "文件中未发现明显触发词元数据",
                                "建议通过 Civitai 同步或手动编辑",
                                now,
                            );
                        } else {
                            self.lora_tab
                                .trigger_words
                                .insert(key, outcome.words.clone());
                            self.update_lora_item_words(&file_path, &outcome.words);
                            if let Some(detail) = self.lora_tab.detail.as_mut() {
                                if detail.item.file_path == file_path {
                                    detail.draft_words = outcome.words.clone();
                                }
                            }
                            match outcome.save {
                                Ok(()) => self.push_toast(
                                    ToastKind::Success,
                                    format!("成功提取并保存 {} 个触发词", outcome.words.len()),
                                    outcome.words.join(", "),
                                    now,
                                ),
                                Err(err) => self.push_toast(
                                    ToastKind::Error,
                                    "提取成功但保存失败",
                                    err,
                                    now,
                                ),
                            }
                        }
                    }
                    Err(err) => self.push_toast(ToastKind::Error, "提取触发词失败", err, now),
                }
            }
            AppEvent::LoraTriggerSaved {
                key,
                file_path,
                words,
                result,
            } => {
                if let Some(detail) = self.lora_tab.detail.as_mut() {
                    if detail.item.file_path == file_path {
                        detail.saving_words = false;
                    }
                }
                match result {
                    Ok(()) => {
                        self.lora_tab.trigger_words.insert(key, words.clone());
                        self.update_lora_item_words(&file_path, &words);
                        if let Some(detail) = self.lora_tab.detail.as_mut() {
                            if detail.item.file_path == file_path {
                                detail.draft_words = words.clone();
                                detail.draft_input.clear();
                                detail.trigger_editing = false;
                            }
                        }
                        let message = if words.is_empty() {
                            "已清空触发词".to_owned()
                        } else {
                            words.join(", ")
                        };
                        self.push_toast(ToastKind::Success, "触发词已同步", message, now);
                    }
                    Err(err) => self.push_toast(ToastKind::Error, "触发词同步失败", err, now),
                }
            }
            AppEvent::LoraRecipeSyntax {
                recipe_id,
                title,
                result,
            } => {
                if let Some(detail) = self.lora_tab.detail.as_mut() {
                    if detail.inserting_recipe.as_deref() == Some(recipe_id.as_str()) {
                        detail.inserting_recipe = None;
                    }
                }
                match result {
                    Ok(syntax) => {
                        if syntax.trim().is_empty() {
                            self.push_toast(ToastKind::Error, "配方语法为空", title, now);
                        } else {
                            self.lora_apply_trigger_words(ctx, "default", &[syntax]);
                            self.push_toast(
                                ToastKind::Success,
                                "配方已插入",
                                format!("{title} → 默认生图正向提示词"),
                                now,
                            );
                        }
                    }
                    Err(err) => self.push_toast(ToastKind::Error, "配方语法获取失败", err, now),
                }
            }
            AppEvent::LoraRenamed { file_path, result } => match result {
                Ok(()) => {
                    if self
                        .lora_tab
                        .detail
                        .as_ref()
                        .is_some_and(|detail| detail.item.file_path == file_path)
                    {
                        self.lora_tab.detail = None;
                    }
                    self.push_toast(ToastKind::Success, "LoRA 已重命名", String::new(), now);
                    self.lora_refresh(ctx);
                }
                Err(err) => {
                    if let Some(detail) = self.lora_tab.detail.as_mut() {
                        detail.rename_busy = false;
                    }
                    self.push_toast(ToastKind::Error, "重命名失败", err, now);
                }
            },
            AppEvent::LoraPullAll(result) => match result {
                Ok(status) => {
                    self.lora_tab.example_status = Some(status);
                    self.lora_tab.example_polling = true;
                    self.lora_tab.last_example_poll = 0.0;
                }
                Err(err) => self.push_toast(ToastKind::Error, "一键拉取失败", err, now),
            },
            AppEvent::LoraPullOne {
                hash,
                file_path,
                result,
            } => {
                self.lora_tab.pulling_hashes.retain(|item| item != &hash);
                if let Some(detail) = self.lora_tab.detail.as_mut() {
                    if detail.item.file_path == file_path {
                        detail.pulling = false;
                    }
                }
                match result {
                    Ok(outcome) => {
                        self.lora_tab
                            .example_files
                            .insert(hash.clone(), outcome.files.clone());
                        if let Some(detail) = self.lora_tab.detail.as_mut() {
                            if detail.item.file_path == file_path {
                                detail.local_files = Arc::new(outcome.files.clone());
                                if let Some(meta) = outcome.metadata.clone() {
                                    detail.metadata = Some(Arc::new(meta));
                                }
                                detail.examples = Arc::new(build_lora_examples(
                                    &detail.item,
                                    detail.metadata.as_deref(),
                                    detail.local_files.as_slice(),
                                ));
                            }
                        }
                        if let Some(warning) = outcome.refresh_warning {
                            self.push_toast(ToastKind::Info, "元数据刷新未完成", warning, now);
                        }
                        self.lora_tab.example_status = Some(ExampleImagesStatus {
                            success: true,
                            is_downloading: false,
                            total: 1,
                            completed: 1,
                            current_model: String::new(),
                            status: "completed".to_owned(),
                            last_error: String::new(),
                        });
                        let count = outcome.files.len();
                        if count > 0 {
                            self.push_toast(
                                ToastKind::Success,
                                "单独拉取完成",
                                format!("已读取 {count} 个示例媒体"),
                                now,
                            );
                        } else {
                            self.push_toast(
                                ToastKind::Info,
                                "单独拉取完成",
                                "插件没有返回新的示例媒体",
                                now,
                            );
                        }
                        self.lora_refresh(ctx);
                        self.lora_refresh_example_info(ctx);
                    }
                    Err(err) => {
                        self.lora_tab.example_status = Some(ExampleImagesStatus {
                            success: false,
                            is_downloading: false,
                            total: 1,
                            completed: 0,
                            current_model: String::new(),
                            status: "error".to_owned(),
                            last_error: err.clone(),
                        });
                        self.push_toast(ToastKind::Error, "单独拉取失败", err, now);
                    }
                }
            }
            AppEvent::LoraSettingsLoaded(result) => {
                self.lora_tab.settings.loading = false;
                if let Ok(settings) = result {
                    self.lora_tab.settings.apply_settings(&settings);
                    self.lora_tab.settings.loaded = true;
                }
            }
            AppEvent::LoraSettingsSaved {
                result,
                translation,
            } => {
                self.lora_tab.settings.saving = false;
                match result {
                    Ok(settings) => {
                        self.default_tab.options.lora_settings = settings.clone();
                        self.default_tab.options.translation = translation.clone();
                        self.lora_tab.settings.apply_settings(&settings);
                        self.lora_tab.settings.translation = translation;
                        self.lora_tab.settings_open = false;
                        self.push_toast(ToastKind::Success, "设置已保存", String::new(), now);
                    }
                    Err(err) => self.push_toast(ToastKind::Error, "设置保存失败", err, now),
                }
            }
            _ => {}
        }
    }
}

// ---- 界面 ----

fn cover_uv(image: Vec2, rect: Vec2) -> (f32, f32, f32, f32) {
    if image.x <= 0.0 || image.y <= 0.0 || rect.x <= 0.0 || rect.y <= 0.0 {
        return (0.0, 0.0, 1.0, 1.0);
    }
    let img_aspect = image.x / image.y;
    let rect_aspect = rect.x / rect.y;
    if img_aspect > rect_aspect {
        let frac = (rect_aspect / img_aspect).clamp(0.0, 1.0);
        let u0 = (1.0 - frac) / 2.0;
        (u0, 0.0, u0 + frac, 1.0)
    } else {
        let frac = (img_aspect / rect_aspect).clamp(0.0, 1.0);
        (0.0, 0.0, 1.0, frac)
    }
}

fn contain_rect(container: Rect, image: Vec2) -> Rect {
    if image.x <= 0.0 || image.y <= 0.0 {
        return container;
    }
    let scale = (container.width() / image.x).min(container.height() / image.y);
    Rect::from_center_size(container.center(), image * scale)
}

fn pill_label(ui: &mut Ui, text: &str, fg: Color32, bg: Color32, stroke: Option<Stroke>) {
    let font = fonts::regular(12.0);
    let width = text_width(ui, text, font.clone()) + 16.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(&painter, rect, 12, bg, stroke);
    painter.text(rect.center(), Align2::CENTER_CENTER, text, font, fg);
}

fn empty_strip(ui: &mut Ui, theme: &Theme, text: &str, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 40.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        8,
        theme.surface_alt(),
        Some(Stroke::new(1.0, theme.border())),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        fonts::regular(12.0),
        theme.muted(),
    );
}

fn info_card<R>(ui: &mut Ui, theme: &Theme, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(7)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

fn info_item(ui: &mut Ui, theme: &Theme, label: &str, value: &str) {
    info_card(ui, theme, |ui| {
        muted_label(ui, theme, label);
        ui.add_space(3.0);
        ui.add(
            egui::Label::new(
                egui::RichText::new(value)
                    .font(fonts::regular(13.0))
                    .color(theme.text()),
            )
            .wrap(),
        );
    });
}

fn text_button(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    label: &str,
    icon: &str,
    enabled: bool,
) -> egui::Response {
    let font = fonts::regular(12.0);
    let width = 8.0 + 14.0 + 5.0 + text_width(ui, label, font.clone()) + 8.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), sense);
    let painter = ui.painter().clone();
    let hovered = enabled && resp.hovered();
    let factor = if enabled { 1.0 } else { 0.52 };
    let bg = if hovered {
        with_alpha_factor(theme.accent(), 0.28)
    } else {
        theme.accent_soft()
    };
    rounded_rect(&painter, rect, 5, with_alpha_factor(bg, factor), None);
    let fg = with_alpha_factor(theme.accent(), factor);
    cx.icon(
        ui,
        icon,
        Rect::from_center_size(
            egui::pos2(rect.left() + 8.0 + 7.0, rect.center().y),
            Vec2::splat(14.0),
        ),
        fg,
    );
    painter.text(
        egui::pos2(rect.left() + 8.0 + 14.0 + 5.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

fn password_input(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut String,
    hint: &str,
    width: f32,
) -> egui::Response {
    let frame = egui::Frame::new()
        .fill(theme.input_bg())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 8));
    ui.add(
        egui::TextEdit::singleline(value)
            .password(true)
            .hint_text(egui::RichText::new(hint).color(theme.muted()))
            .desired_width(width)
            .font(fonts::regular(13.0))
            .text_color(theme.text())
            .frame(frame),
    )
}

fn header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, theme: &Theme, ctx: &Context) {
    let mut model_type = state.lora_tab.model_type.clone();
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        cx.icon(ui, "Boxes", rect, theme.accent());
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("LoRA 管理器")
                .font(fonts::bold(18.0))
                .color(theme.text()),
        );
        ui.add_space(10.0);
        let options: Vec<(String, &str)> = LORA_MODEL_TYPES
            .iter()
            .map(|(id, label)| ((*id).to_owned(), *label))
            .collect();
        if segmented(ui, theme, &mut model_type, &options) {
            state.lora_change_model_type(ctx, &model_type);
        }
    });
}

fn toolbar(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, theme: &Theme, ctx: &Context) {
    let busy = state
        .lora_tab
        .example_status
        .as_ref()
        .is_some_and(|status| status.is_downloading)
        || !state.lora_tab.pulling_hashes.is_empty();
    let loading = state.lora_tab.loading;
    let mut refresh = false;
    let mut pull_all = false;
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let font = fonts::regular(12.0);
                let width = text_width(ui, "A - Z", font.clone()) + 20.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::hover());
                let painter = ui.painter().clone();
                rounded_rect(
                    &painter,
                    rect,
                    6,
                    theme.surface(),
                    Some(Stroke::new(1.0, theme.border())),
                );
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "A - Z",
                    font,
                    theme.muted(),
                );
                if icon_button(
                    ui,
                    cx,
                    "RefreshCw",
                    Some("刷新"),
                    "重扫磁盘并刷新列表",
                    false,
                    !loading,
                )
                .clicked()
                {
                    refresh = true;
                }
                let label = if busy {
                    "拉取中"
                } else {
                    "一键拉取示例图"
                };
                if icon_button(
                    ui,
                    cx,
                    "Download",
                    Some(label),
                    "一键拉取示例图",
                    false,
                    !busy,
                )
                .clicked()
                {
                    pull_all = true;
                }
            });
        });
    if refresh {
        state.lora_rescan_and_refresh(ctx);
    }
    if pull_all {
        state.lora_pull_all_examples(ctx);
    }
}

#[allow(clippy::too_many_arguments)]
fn folder_node(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    node: &FolderTreeNode,
    level: usize,
    selected: &str,
    collapsed: &[String],
    select: &mut Option<String>,
    toggle: &mut Option<String>,
) {
    let has_children = !node.children.is_empty();
    let is_collapsed = has_children && collapsed.iter().any(|path| path == &node.path);
    let row_w = ui.available_width();
    let (row_rect, _) = ui.allocate_exact_size(Vec2::new(row_w, 32.0), Sense::hover());
    let toggle_w = if has_children { 30.0 } else { 0.0 };
    let btn_rect = Rect::from_min_max(
        row_rect.min,
        egui::pos2(row_rect.right() - toggle_w, row_rect.bottom()),
    );
    let resp = ui.interact(
        btn_rect,
        Id::unique(("lora-folder", node.path.as_str())),
        Sense::click(),
    );
    let is_selected = selected == node.path;
    let painter = ui.painter().clone();
    if is_selected || resp.hovered() {
        painter.rect_filled(btn_rect, CornerRadius::ZERO, theme.surface_hover());
    }
    if is_selected {
        painter.rect_filled(
            Rect::from_min_size(btn_rect.min, Vec2::new(3.0, btn_rect.height())),
            CornerRadius::ZERO,
            theme.accent(),
        );
    }
    let fg = if is_selected || resp.hovered() {
        theme.accent()
    } else {
        theme.text()
    };
    let pad = 12.0 + level as f32 * 16.0;
    let icon_rect = Rect::from_center_size(
        egui::pos2(btn_rect.left() + pad + 7.5, btn_rect.center().y),
        Vec2::splat(15.0),
    );
    cx.icon(ui, "Folder", icon_rect, fg);
    let name_x = btn_rect.left() + pad + 15.0 + 7.0;
    let max_w = (btn_rect.right() - 10.0 - name_x).max(20.0);
    let name = ellipsize(ui, &node.name, fonts::regular(13.0), max_w);
    painter.text(
        egui::pos2(name_x, btn_rect.center().y),
        Align2::LEFT_CENTER,
        name,
        fonts::regular(13.0),
        fg,
    );
    if resp.clicked() {
        *select = Some(node.path.clone());
    }
    if has_children {
        let toggle_rect = Rect::from_min_size(
            egui::pos2(row_rect.right() - 24.0, row_rect.top() + 4.0),
            Vec2::new(24.0, 24.0),
        );
        let t_resp = ui.interact(
            toggle_rect,
            Id::unique(("lora-folder-toggle", node.path.as_str())),
            Sense::click(),
        );
        let t_fg = if t_resp.hovered() {
            theme.accent()
        } else {
            theme.muted()
        };
        cx.icon(
            ui,
            if is_collapsed {
                "ChevronRight"
            } else {
                "ChevronDown"
            },
            Rect::from_center_size(toggle_rect.center(), Vec2::splat(14.0)),
            t_fg,
        );
        if t_resp.clicked() {
            *toggle = Some(node.path.clone());
        }
    }
    if !is_collapsed {
        for child in &node.children {
            folder_node(
                ui,
                cx,
                theme,
                child,
                level + 1,
                selected,
                collapsed,
                select,
                toggle,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn sidebar(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    width: f32,
    height: f32,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        8,
        theme.surface_alt(),
        Some(Stroke::new(1.0, theme.border())),
    );
    let inner = rect.shrink(1.0);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let label = model_label(&state.lora_tab.model_type);
    let total = state.lora_tab.result.total;
    let selected = state.lora_tab.query.folder.clone();
    let root_rect = Rect::from_min_size(inner.min, Vec2::new(inner.width(), 42.0));
    let root_resp = child.interact(root_rect, Id::unique("lora-folder-root"), Sense::click());
    let p = child.painter().clone();
    if selected.is_empty() {
        rounded_rect(&p, root_rect, 7, theme.surface_hover(), None);
    }
    let fg = if selected.is_empty() {
        theme.accent()
    } else {
        theme.text()
    };
    cx.icon(
        &child,
        "FolderOpen",
        Rect::from_center_size(
            egui::pos2(root_rect.left() + 22.0, root_rect.center().y),
            Vec2::splat(16.0),
        ),
        fg,
    );
    p.text(
        egui::pos2(root_rect.left() + 36.0, root_rect.center().y),
        Align2::LEFT_CENTER,
        format!("全部 {label}"),
        fonts::regular(13.0),
        fg,
    );
    p.text(
        egui::pos2(root_rect.right() - 12.0, root_rect.center().y),
        Align2::RIGHT_CENTER,
        total.to_string(),
        fonts::regular(12.0),
        theme.muted(),
    );
    p.line_segment(
        [
            egui::pos2(root_rect.left(), root_rect.bottom()),
            egui::pos2(root_rect.right(), root_rect.bottom()),
        ],
        Stroke::new(1.0, theme.border()),
    );
    if root_resp.clicked() {
        state.lora_set_folder(ctx, "");
    }
    let tree_rect = Rect::from_min_max(
        egui::pos2(inner.left(), root_rect.bottom() + 1.0),
        inner.max,
    );
    let mut tree_ui = child.new_child(
        egui::UiBuilder::new()
            .max_rect(tree_rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let tree = build_folder_tree(&state.lora_tab.folders);
    let collapsed = state.lora_tab.sidebar_collapsed.clone();
    let mut select: Option<String> = None;
    let mut toggle: Option<String> = None;
    egui::ScrollArea::vertical()
        .id_salt("lora-folder-scroll")
        .auto_shrink([false, false])
        .show(&mut tree_ui, |ui| {
            ui.add_space(7.0);
            if tree.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("暂无文件夹")
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
            }
            for node in &tree {
                folder_node(
                    ui,
                    cx,
                    theme,
                    node,
                    0,
                    &selected,
                    &collapsed,
                    &mut select,
                    &mut toggle,
                );
            }
            ui.add_space(7.0);
        });
    if let Some(path) = toggle {
        state.lora_toggle_folder(&path);
    }
    if let Some(folder) = select {
        state.lora_set_folder(ctx, &folder);
    }
}

fn filter_row(ui: &mut Ui, state: &mut AppState, theme: &Theme, ctx: &Context, width: f32) {
    let mut folder = state.lora_tab.query.folder.clone();
    let mut base_model = state.lora_tab.query.base_model.clone();
    let mut tag = state.lora_tab.query.tag.clone();
    let mut density = state.lora_tab.density.clone();
    let folders = state.lora_tab.folders.clone();
    let base_models = state.lora_tab.base_models.clone();
    let tags = state.lora_tab.tags.clone();
    let mut folder_changed = false;
    let mut base_changed = false;
    let mut tag_changed = false;
    let mut density_changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let density_w = 120.0;
        let rest = (width - density_w - 24.0).max(300.0);
        let w_folder = rest * 0.9 / 4.0;
        let w_base = rest * 1.1 / 4.0;
        let w_tag = rest / 4.0;
        let mut folder_opts: Vec<(String, String)> = vec![(String::new(), "全部文件夹".to_owned())];
        folder_opts.extend(folders.iter().map(|item| (item.clone(), item.clone())));
        let folder_pairs: Vec<(String, &str)> = folder_opts
            .iter()
            .map(|(value, label)| (value.clone(), label.as_str()))
            .collect();
        if select(
            ui,
            theme,
            "lora-filter-folder",
            &mut folder,
            &folder_pairs,
            w_folder,
        ) {
            folder_changed = true;
        }
        let mut base_opts: Vec<(String, String)> = vec![(String::new(), "全部模型类型".to_owned())];
        base_opts.extend(
            base_models
                .iter()
                .map(|item| (item.name.clone(), format!("{} ({})", item.name, item.count))),
        );
        let base_pairs: Vec<(String, &str)> = base_opts
            .iter()
            .map(|(value, label)| (value.clone(), label.as_str()))
            .collect();
        if select(
            ui,
            theme,
            "lora-filter-base",
            &mut base_model,
            &base_pairs,
            w_base,
        ) {
            base_changed = true;
        }
        let mut tag_opts: Vec<(String, String)> = vec![(String::new(), "全部标签".to_owned())];
        tag_opts.extend(tags.iter().map(|item| (item.clone(), item.clone())));
        let tag_pairs: Vec<(String, &str)> = tag_opts
            .iter()
            .map(|(value, label)| (value.clone(), label.as_str()))
            .collect();
        if select(ui, theme, "lora-filter-tag", &mut tag, &tag_pairs, w_tag) {
            tag_changed = true;
        }
        let density_pairs: Vec<(String, &str)> = LORA_DENSITIES
            .iter()
            .map(|(id, label)| ((*id).to_owned(), *label))
            .collect();
        if select(
            ui,
            theme,
            "lora-filter-density",
            &mut density,
            &density_pairs,
            density_w,
        ) {
            density_changed = true;
        }
    });
    if folder_changed {
        state.lora_set_folder(ctx, &folder);
    }
    if base_changed {
        state.lora_set_base_model(ctx, &base_model);
    }
    if tag_changed {
        state.lora_set_tag(ctx, &tag);
    }
    if density_changed {
        state.lora_set_density(&density);
    }
}

fn summary_row(ui: &mut Ui, cx: &mut UiCtx, state: &AppState, theme: &Theme) {
    let settings = state.lora_settings();
    let loaded = state.lora_tab.result.items.len();
    let total = state.lora_tab.result.total;
    let label = model_label(&state.lora_tab.model_type);
    let blur_enabled = settings.blur_mature_content;
    let level = normalize_mature_blur_level(Some(&settings.mature_blur_level));
    let folder = state.lora_tab.query.folder.clone();
    let downloading = state
        .lora_tab
        .example_status
        .as_ref()
        .is_some_and(|status| status.is_downloading);
    let pulling = state.lora_tab.pulling_hashes.len();
    let busy = downloading || pulling > 0;
    let status_text = if downloading {
        let progress = state.lora_tab.example_status.as_ref();
        format!(
            "示例图拉取中 {}/{}",
            progress.map(|s| s.completed).unwrap_or(0),
            progress.map(|s| s.total).unwrap_or(0)
        )
    } else if pulling > 0 {
        format!("单独拉取中 {pulling} 个")
    } else if let Some(pending) = &state.lora_tab.example_pending {
        format!(
            "示例图：待拉取 {} / 失败 {}",
            pending.pending_count, pending.failed_count
        )
    } else {
        "示例图状态未读取".to_owned()
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(14.0, 6.0);
        ui.label(
            egui::RichText::new(format!("已加载 {loaded} / {total} {label}"))
                .font(fonts::regular(13.0))
                .color(theme.muted()),
        );
        if blur_enabled {
            pill_label(
                ui,
                &format!("限制级：{level}+ 模糊"),
                theme.accent(),
                theme.accent_soft(),
                Some(Stroke::new(1.0, theme.accent())),
            );
        } else {
            pill_label(
                ui,
                "限制级：不模糊",
                theme.muted(),
                theme.surface_alt(),
                Some(Stroke::new(1.0, theme.border())),
            );
        }
        if !folder.is_empty() {
            ui.label(
                egui::RichText::new(format!("文件夹：{folder}"))
                    .font(fonts::regular(13.0))
                    .color(theme.muted()),
            );
        }
        let font = fonts::regular(12.0);
        let text_w = text_width(ui, &status_text, font.clone());
        let width = 16.0 + 6.0 + text_w + 16.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::hover());
        let painter = ui.painter().clone();
        rounded_rect(
            &painter,
            rect,
            12,
            theme.accent_soft(),
            Some(Stroke::new(1.0, theme.accent())),
        );
        cx.icon(
            ui,
            if busy { "RefreshCw" } else { "ImageIcon" },
            Rect::from_center_size(
                egui::pos2(rect.left() + 16.0, rect.center().y),
                Vec2::splat(13.0),
            ),
            theme.accent(),
        );
        painter.text(
            egui::pos2(rect.left() + 16.0 + 6.0, rect.center().y),
            Align2::LEFT_CENTER,
            &status_text,
            font,
            theme.accent(),
        );
    });
}

fn progress_strip(ui: &mut Ui, theme: &Theme, state: &AppState, width: f32) {
    let Some(status) = &state.lora_tab.example_status else {
        return;
    };
    let pulling = state.lora_tab.pulling_hashes.len();
    if !status.is_downloading && pulling == 0 {
        return;
    }
    ui.add_space(6.0);
    let percent = if status.total > 0 {
        ((status.completed as f32 / status.total as f32) * 100.0).round()
    } else {
        0.0
    };
    let text = if status.is_downloading {
        format!(
            "正在从 Civitai 拉取: {percent:.0}% ({}/{})",
            status.completed, status.total
        )
    } else {
        format!("正在拉取本地示例图: {pulling} 个")
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
    let painter = ui.painter().clone();
    let bar = Rect::from_min_size(rect.min, Vec2::new(width, 7.0));
    rounded_rect(&painter, bar, 4, theme.surface_hover(), None);
    let fill_w = width * (percent / 100.0);
    if fill_w > 0.0 {
        rounded_rect(
            &painter,
            Rect::from_min_size(bar.min, Vec2::new(fill_w, 7.0)),
            4,
            theme.accent(),
            None,
        );
    }
    painter.text(
        egui::pos2(rect.left(), rect.top() + 12.0),
        Align2::LEFT_TOP,
        text,
        fonts::regular(12.0),
        theme.muted(),
    );
}

fn load_status(ui: &mut Ui, theme: &Theme, state: &AppState, width: f32) {
    let loading = state.lora_tab.loading;
    let has_more = state.lora_tab.result.page < state.lora_tab.result.total_pages;
    let count = state.lora_tab.result.items.len();
    let label = model_label(&state.lora_tab.model_type);
    let text = if loading {
        "正在加载...".to_owned()
    } else if has_more {
        "滚动到底部继续加载".to_owned()
    } else {
        format!("已加载全部 {count} 个 {label}")
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 38.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        8,
        theme.surface_alt(),
        Some(Stroke::new(1.0, theme.border())),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        fonts::regular(12.0),
        theme.muted(),
    );
}

#[allow(clippy::too_many_arguments)]
fn card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    item: &LoraItem,
    card_w: f32,
    cover_h: f32,
    density: &str,
    simple: Option<&str>,
) {
    let settings = state.lora_settings();
    let footer_h = if density == "compact" { 56.0 } else { 62.0 };
    let card_h = cover_h + footer_h;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
    // 用 rect_contains_pointer 而非 resp.hovered()：悬停到封面上的快捷按钮时卡片仍算 hover，
    // 否则按钮会因卡片失去 hover 而消失（egui 只把最上层交互控件标记为 hovered）。
    let hovered = ui.rect_contains_pointer(rect);
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        10,
        theme.surface(),
        Some(Stroke::new(
            1.0,
            if hovered {
                theme.accent()
            } else {
                theme.border()
            },
        )),
    );
    let cover = Rect::from_min_size(
        rect.min + Vec2::splat(1.0),
        Vec2::new(card_w - 2.0, cover_h - 1.0),
    );
    let footer = Rect::from_min_max(egui::pos2(rect.left(), rect.top() + cover_h), rect.max);
    let top_round = CornerRadius {
        nw: 9,
        ne: 9,
        sw: 0,
        se: 0,
    };
    painter.rect_filled(cover, top_round, theme.surface_alt());
    let local_files = state.lora_local_files(item);
    let preview = pick_card_preview_media(item, &local_files);
    let src = normalize_preview(
        "/comfy",
        preview
            .path
            .as_deref()
            .filter(|value| !value.is_empty())
            .or(preview.url.as_deref()),
    );
    let fallback_level = get_item_nsfw_level(item, None);
    let level = get_media_nsfw_level(&preview, fallback_level);
    let blur = should_blur_nsfw_level(level, Some(&settings));
    let revealed = !src.is_empty() && state.lora_is_revealed(&src);
    let is_blurred = blur && !revealed;
    let is_video = is_lora_video(&preview, &src);
    let mut sub_clicked = false;
    if is_blurred {
        painter.rect_filled(cover, top_round, Color32::from_rgb(22, 24, 30));
        let box_w = (card_w * 0.72).clamp(140.0, 260.0);
        let warn = Rect::from_center_size(cover.center(), Vec2::new(box_w, 86.0));
        rounded_rect(
            &painter,
            warn,
            6,
            theme.surface_alt(),
            Some(Stroke::new(1.0, theme.border())),
        );
        painter.text(
            egui::pos2(warn.center().x, warn.top() + 18.0),
            Align2::CENTER_CENTER,
            get_nsfw_warning_text(level),
            fonts::bold(14.0),
            theme.text(),
        );
        painter.text(
            egui::pos2(warn.center().x, warn.top() + 38.0),
            Align2::CENTER_CENTER,
            format!("NSFW {}", get_nsfw_level_name(level)),
            fonts::regular(11.0),
            theme.muted(),
        );
        let show_rect = Rect::from_center_size(
            egui::pos2(warn.center().x, warn.bottom() - 20.0),
            Vec2::new(56.0, 24.0),
        );
        let show_resp = ui.interact(
            show_rect,
            Id::unique(("lora-card-show", item.file_path.as_str())),
            Sense::click(),
        );
        rounded_rect(
            &painter,
            show_rect,
            5,
            if show_resp.hovered() {
                theme.accent_hover()
            } else {
                theme.accent()
            },
            None,
        );
        painter.text(
            show_rect.center(),
            Align2::CENTER_CENTER,
            "Show",
            fonts::bold(12.0),
            theme.white(),
        );
        if show_resp.clicked() {
            state.lora_toggle_reveal(&src);
            sub_clicked = true;
        }
    } else if is_video {
        cx.icon(
            ui,
            "Film",
            Rect::from_center_size(cover.center() - Vec2::new(0.0, 10.0), Vec2::splat(34.0)),
            theme.muted(),
        );
        painter.text(
            egui::pos2(cover.center().x, cover.center().y + 20.0),
            Align2::CENTER_CENTER,
            "视频预览",
            fonts::regular(12.0),
            theme.muted(),
        );
    } else if !src.is_empty() {
        if ui.clip_rect().expand(240.0).intersects(rect) {
            state.ensure_image(ctx, &src);
        }
        if let Some((tex_id, size)) = state
            .textures
            .get(&src)
            .map(|texture| (texture.id(), texture.resolution_vec2()))
        {
            let (u0, v0, u1, v1) = cover_uv(size, cover.size());
            rounded_image(
                &painter,
                tex_id,
                cover,
                top_round,
                Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1)),
                Color32::WHITE,
            );
        } else {
            cx.icon(
                ui,
                "Layers",
                Rect::from_center_size(cover.center(), Vec2::splat(34.0)),
                theme.muted(),
            );
        }
    } else {
        cx.icon(
            ui,
            "Layers",
            Rect::from_center_size(cover.center(), Vec2::splat(34.0)),
            theme.muted(),
        );
    }
    let badge_font = fonts::regular(11.0);
    let badge_text = format!(
        "{}  |  {}",
        sub_type_abbreviation(item.sub_type.as_deref()),
        base_model_abbreviation(item.base_model.as_deref())
    );
    let badge_w = text_width(ui, &badge_text, badge_font.clone()) + 14.0;
    let badge_rect = Rect::from_min_size(cover.min + Vec2::new(8.0, 8.0), Vec2::new(badge_w, 20.0));
    rounded_rect(
        &painter,
        badge_rect,
        5,
        Color32::from_rgba_unmultiplied(0, 0, 0, 140),
        None,
    );
    painter.text(
        badge_rect.center(),
        Align2::CENTER_CENTER,
        &badge_text,
        badge_font.clone(),
        Color32::WHITE,
    );
    if item.update_available {
        let up_w = text_width(ui, "Update", badge_font.clone()) + 10.0;
        let up_rect = Rect::from_min_size(
            egui::pos2(badge_rect.right() + 6.0, badge_rect.top()),
            Vec2::new(up_w, 20.0),
        );
        rounded_rect(&painter, up_rect, 4, theme.danger(), None);
        painter.text(
            up_rect.center(),
            Align2::CENTER_CENTER,
            "Update",
            badge_font.clone(),
            Color32::WHITE,
        );
    }
    if blur {
        let center = egui::pos2(cover.right() - 8.0 - 13.0, cover.top() + 8.0 + 13.0);
        let toggle_rect = Rect::from_center_size(center, Vec2::splat(26.0));
        let t_resp = ui.interact(
            toggle_rect,
            Id::unique(("lora-card-reveal", item.file_path.as_str())),
            Sense::click(),
        );
        painter.circle_filled(center, 13.0, Color32::from_rgba_unmultiplied(0, 0, 0, 128));
        cx.icon(
            ui,
            if revealed { "EyeOff" } else { "Eye" },
            Rect::from_center_size(center, Vec2::splat(14.0)),
            Color32::WHITE,
        );
        if t_resp.clicked() {
            state.lora_toggle_reveal(&src);
            sub_clicked = true;
        }
    }
    if hovered && !is_blurred && simple.is_some() {
        let label = simple.unwrap_or("");
        let qf = fonts::regular(11.0);
        let text = format!("添加到{label}");
        let width = text_width(ui, &text, qf.clone()) + 14.0;
        let btn = Rect::from_min_size(
            egui::pos2(cover.right() - 8.0 - width, cover.bottom() - 8.0 - 20.0),
            Vec2::new(width, 20.0),
        );
        let b_resp = ui.interact(
            btn,
            Id::unique(("lora-card-simple", item.file_path.as_str())),
            Sense::click(),
        );
        let bg = if b_resp.hovered() {
            theme.accent()
        } else {
            Color32::from_rgba_unmultiplied(0, 0, 0, 158)
        };
        rounded_rect(
            &painter,
            btn,
            5,
            bg,
            Some(Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(255, 255, 255, 56),
            )),
        );
        painter.text(
            btn.center(),
            Align2::CENTER_CENTER,
            &text,
            qf.clone(),
            Color32::WHITE,
        );
        if b_resp.clicked() {
            if let Some(target) = state.simple_lora.target.clone() {
                state.lora_insert(ctx, item, &target, 1.0);
                state.simple_lora.target = None;
            }
            sub_clicked = true;
        }
    } else if hovered && !is_blurred {
        let qf = fonts::regular(11.0);
        let mut x = cover.right() - 8.0;
        let mut y = cover.bottom() - 8.0 - 20.0;
        let mut clicked_target: Option<&'static str> = None;
        for (label, target) in LORA_CARD_TARGETS {
            let width = text_width(ui, label, qf.clone()) + 14.0;
            if x - width < cover.left() + 8.0 && x < cover.right() - 8.0 {
                x = cover.right() - 8.0;
                y -= 24.0;
            }
            let btn = Rect::from_min_size(egui::pos2(x - width, y), Vec2::new(width, 20.0));
            let b_resp = ui.interact(
                btn,
                Id::unique(("lora-card-quick", item.file_path.as_str(), target)),
                Sense::click(),
            );
            let bg = if b_resp.hovered() {
                theme.accent()
            } else {
                Color32::from_rgba_unmultiplied(0, 0, 0, 158)
            };
            rounded_rect(
                &painter,
                btn,
                5,
                bg,
                Some(Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 56),
                )),
            );
            painter.text(
                btn.center(),
                Align2::CENTER_CENTER,
                label,
                qf.clone(),
                Color32::WHITE,
            );
            if b_resp.clicked() {
                clicked_target = Some(target);
                sub_clicked = true;
            }
            x -= width + 4.0;
        }
        if let Some(target) = clicked_target {
            state.lora_insert(ctx, item, target, 1.0);
        }
    }
    painter.line_segment(
        [
            egui::pos2(footer.left(), footer.top()),
            egui::pos2(footer.right(), footer.top()),
        ],
        Stroke::new(1.0, theme.border()),
    );
    let key = item.key();
    let name_font = fonts::bold(if density == "compact" { 12.0 } else { 13.0 });
    let small_font = fonts::regular(if density == "compact" { 10.5 } else { 11.0 });
    let pad_x = if density == "compact" { 9.0 } else { 10.0 };
    let name = ellipsize(ui, &key, name_font.clone(), card_w - pad_x * 2.0);
    painter.text(
        egui::pos2(footer.left() + pad_x, footer.top() + 8.0),
        Align2::LEFT_TOP,
        name,
        name_font,
        theme.text(),
    );
    let folder = if item.folder.is_empty() {
        "root"
    } else {
        item.folder.as_str()
    };
    let meta = format!("{folder} · {}", format_bytes(item.file_size));
    let meta = ellipsize(ui, &meta, small_font.clone(), card_w - pad_x * 2.0);
    painter.text(
        egui::pos2(footer.left() + pad_x, footer.top() + 26.0),
        Align2::LEFT_TOP,
        meta,
        small_font.clone(),
        theme.muted(),
    );
    let words = state.lora_trigger_words_for(item);
    let tags_text = words
        .iter()
        .take(2)
        .cloned()
        .collect::<Vec<_>>()
        .join(" / ");
    let tags_text = ellipsize(ui, &tags_text, small_font.clone(), card_w - pad_x * 2.0);
    painter.text(
        egui::pos2(footer.left() + pad_x, footer.top() + 42.0),
        Align2::LEFT_TOP,
        tags_text,
        small_font,
        theme.accent(),
    );
    if resp.clicked() && !sub_clicked {
        state.lora_open_detail(ctx, item.clone());
    }
    let _ = resp.on_hover_cursor(CursorIcon::PointingHand);
}

fn grid(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    width: f32,
    simple: Option<&str>,
) {
    let items = state.lora_tab.result.items.clone();
    let density = state.lora_tab.density.clone();
    let min_w = match density.as_str() {
        "compact" => 218.0,
        "large" => 280.0,
        _ => 250.0,
    };
    let gap_x = 14.0;
    let gap_y = 12.0;
    let cols = (((width + gap_x) / (min_w + gap_x)).floor() as usize).max(1);
    let card_w = ((width - gap_x * (cols.saturating_sub(1)) as f32) / cols as f32).max(120.0);
    let cover_h = if density == "large" {
        card_w * 0.8
    } else {
        card_w
    };
    if items.is_empty() {
        let label = model_label(&state.lora_tab.model_type);
        empty_strip(
            ui,
            theme,
            &format!("没有匹配的 {label}，试试清空搜索或切换筛选"),
            width,
        );
        return;
    }
    let mut index = 0;
    while index < items.len() {
        let row_end = (index + cols).min(items.len());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap_x;
            for item in &items[index..row_end] {
                card(
                    ui, cx, state, theme, ctx, item, card_w, cover_h, &density, simple,
                );
            }
        });
        ui.add_space(gap_y);
        index = row_end;
    }
}

#[allow(clippy::too_many_arguments)]
fn model_area(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    height: f32,
    width: f32,
    simple: Option<&str>,
) {
    ui.allocate_ui_with_layout(
        Vec2::new(width, height),
        Layout::top_down(Align::LEFT),
        |ui| {
            ui.set_width(width);
            let start_y = ui.cursor().top();
            filter_row(ui, state, theme, ctx, width);
            ui.add_space(6.0);
            summary_row(ui, cx, state, theme);
            progress_strip(ui, theme, state, width);
            ui.add_space(8.0);
            let used = ui.cursor().top() - start_y;
            let grid_h = (height - used - 46.0).max(120.0);
            let has_more = state.lora_tab.result.page < state.lora_tab.result.total_pages;
            let loading = state.lora_tab.loading;
            let scroll_id = if simple.is_some() {
                "lora-simple-grid-scroll"
            } else {
                "lora-grid-scroll"
            };
            let output = egui::ScrollArea::vertical()
                .id_salt(scroll_id)
                .max_height(grid_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    grid(ui, cx, state, theme, ctx, width - 4.0, simple);
                });
            let near_bottom = output.content_size.y
                - output.state.clamped_offset().y
                - output.inner_rect.height()
                < 520.0;
            if near_bottom && has_more && !loading {
                state.lora_load_more(ctx);
            }
            ui.add_space(8.0);
            load_status(ui, theme, state, width);
        },
    );
}

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    header(ui, cx, state, &theme, &ctx);
    ui.add_space(8.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let width = ui.available_width();
    toolbar(ui, cx, state, &theme, &ctx);
    ui.add_space(10.0);
    let browser_h = ui.available_height().max(240.0);
    let collapsed = ui.ctx().content_rect().width() <= 1120.0;
    if collapsed {
        let side_h = 220.0_f32.min((browser_h * 0.4).max(120.0));
        sidebar(ui, cx, state, &theme, &ctx, width, side_h);
        ui.add_space(10.0);
        let rest_h = (browser_h - side_h - 10.0).max(240.0);
        model_area(ui, cx, state, &theme, &ctx, rest_h, width, None);
    } else {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            sidebar(ui, cx, state, &theme, &ctx, 230.0, browser_h);
            model_area(
                ui,
                cx,
                state,
                &theme,
                &ctx,
                browser_h,
                (width - 230.0 - 12.0).max(300.0),
                None,
            );
        });
    }
}

/// 简易 LoRA 管理器面板（对齐 TS `LoraManagerPanel isSimple`）：完整浏览器（文件夹侧栏 +
/// 筛选行 + 摘要 + 卡片网格 + 加载更多），卡片悬停只显示一个「添加到 X」按钮，点击插入后关闭弹窗。
pub(crate) fn simple_panel(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    width: f32,
    height: f32,
) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let label = state
        .simple_lora
        .target
        .clone()
        .map(|target| lora_target_label(&target).to_owned())
        .unwrap_or_default();
    // 对齐 TS `isSimple`：只隐藏「LoRA 管理器」标题，保留模型类型切换与工具栏。
    let mut model_type = state.lora_tab.model_type.clone();
    let options: Vec<(String, &str)> = LORA_MODEL_TYPES
        .iter()
        .map(|(id, label)| ((*id).to_owned(), *label))
        .collect();
    if segmented(ui, &theme, &mut model_type, &options) {
        state.lora_change_model_type(&ctx, &model_type);
    }
    ui.add_space(8.0);
    toolbar(ui, cx, state, &theme, &ctx);
    ui.add_space(10.0);
    let browser_h = (height - 96.0).max(200.0);
    let collapsed = ui.ctx().content_rect().width() <= 1120.0;
    if collapsed {
        let side_h = 220.0_f32.min((browser_h * 0.4).max(120.0));
        sidebar(ui, cx, state, &theme, &ctx, width, side_h);
        ui.add_space(10.0);
        let rest_h = (browser_h - side_h - 10.0).max(240.0);
        model_area(ui, cx, state, &theme, &ctx, rest_h, width, Some(&label));
    } else {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            sidebar(ui, cx, state, &theme, &ctx, 230.0, browser_h);
            model_area(
                ui,
                cx,
                state,
                &theme,
                &ctx,
                browser_h,
                (width - 230.0 - 12.0).max(300.0),
                Some(&label),
            );
        });
    }
}

// ---- 详情弹窗 ----

enum DetailAction {
    Insert {
        target: &'static str,
        strength: f64,
    },
    ApplyWords {
        target: &'static str,
        words: Vec<String>,
    },
    ReadWords,
    ExtractWords,
    SaveWords(Vec<String>),
    InsertRecipe(Value),
    RefreshRecipes,
    PullExamples,
    Rename(String),
    OpenLightbox(String),
    Copy(String, String),
}

fn tag_pill(ui: &mut Ui, theme: &Theme, text: &str) {
    let font = fonts::regular(12.0);
    let width = text_width(ui, text, font.clone()) + 16.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        12,
        theme.accent_soft(),
        Some(Stroke::new(1.0, theme.accent())),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font,
        theme.accent(),
    );
}

pub(crate) fn detail_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    let Some(initial) = state.lora_tab.detail.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let settings = state.lora_settings();
    let item = initial.item.clone();
    let key = item.key();
    let is_lora = state.lora_tab.model_type == "loras";
    let trigger_words = state.lora_trigger_words_for(&item);
    let example_status = state.lora_tab.example_status.clone();
    let pulling_count = if initial.pulling { 1 } else { 0 };
    let mut d = initial;
    let mut actions: Vec<DetailAction> = Vec::new();
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("lora-detail-modal"),
        "LoRA 详情",
        1180.0,
        |ui, cx| {
            ui.set_max_height(880.0);
            let item_civitai = item.civitai.as_ref();
            let metadata = d.metadata.as_ref();
            let mut trained_words = trigger_words.clone();
            for source in [
                metadata
                    .and_then(|meta| meta.get("trainedWords"))
                    .and_then(Value::as_array),
                item_civitai
                    .and_then(|civitai| civitai.get("trainedWords"))
                    .and_then(Value::as_array),
            ]
            .into_iter()
            .flatten()
            {
                trained_words.extend(source.iter().filter_map(Value::as_str).map(str::to_owned));
            }
            let trained_words = unique_strings(&trained_words);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if d.renaming {
                    let resp = text_input(ui, &theme, &mut d.new_name, "新文件名", 280.0);
                    if resp.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                        actions.push(DetailAction::Rename(d.new_name.trim().to_owned()));
                    }
                    if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                        d.renaming = false;
                    }
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Primary,
                        ButtonSize::Sm,
                        "",
                        Some("CheckCircle2"),
                        !d.rename_busy,
                    )
                    .clicked()
                    {
                        actions.push(DetailAction::Rename(d.new_name.trim().to_owned()));
                    }
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "",
                        Some("X"),
                        !d.rename_busy,
                    )
                    .clicked()
                    {
                        d.renaming = false;
                    }
                } else {
                    let title_w = (ui.available_width() - 300.0).max(120.0);
                    let shown_key = ellipsize(ui, &key, fonts::bold(20.0), title_w);
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(shown_key)
                                .font(fonts::bold(20.0))
                                .color(theme.text()),
                        )
                        .truncate(),
                    );
                    if icon_button(ui, cx, "Settings", None, "重命名文件", false, true).clicked()
                    {
                        d.new_name = item.file_name.clone();
                        d.renaming = true;
                    }
                }
                if let Some(url) = build_lora_civitai_url(&item, d.metadata.as_deref()) {
                    let font = fonts::regular(12.0);
                    let width = 16.0 + 6.0 + text_width(ui, "Civitai", font.clone()) + 20.0;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::click());
                    let painter = ui.painter().clone();
                    let hovered = resp.hovered();
                    rounded_rect(
                        &painter,
                        rect,
                        15,
                        if hovered {
                            theme.accent()
                        } else {
                            theme.accent_soft()
                        },
                        Some(Stroke::new(1.0, theme.accent())),
                    );
                    let fg = if hovered {
                        theme.white()
                    } else {
                        theme.accent()
                    };
                    cx.icon(
                        ui,
                        "Globe2",
                        Rect::from_center_size(
                            egui::pos2(rect.left() + 18.0, rect.center().y),
                            Vec2::splat(16.0),
                        ),
                        fg,
                    );
                    painter.text(
                        egui::pos2(rect.left() + 30.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        "Civitai",
                        font,
                        fg,
                    );
                    if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        xyz_platform::shell::open_url(&url);
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let has_sha = item.sha256_lower().is_some();
                    let label = if d.pulling {
                        "拉取中"
                    } else {
                        "拉取示例图"
                    };
                    if icon_button(
                        ui,
                        cx,
                        "Download",
                        Some(label),
                        "拉取示例图",
                        false,
                        has_sha && !d.pulling,
                    )
                    .clicked()
                    {
                        actions.push(DetailAction::PullExamples);
                    }
                });
            });
            let mut tags = item.tags.clone();
            tags.extend(item.auto_tags.clone());
            if let Some(list) = metadata
                .and_then(|meta| meta.get("model"))
                .and_then(|model| model.get("tags"))
                .and_then(Value::as_array)
            {
                tags.extend(list.iter().filter_map(Value::as_str).map(str::to_owned));
            }
            let tags = unique_strings(&tags);
            if !tags.is_empty() {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(7.0, 7.0);
                    for tag in &tags {
                        tag_pill(ui, &theme, tag);
                    }
                });
            }
            if !d.error.is_empty() {
                ui.add_space(8.0);
                let width = ui.available_width();
                empty_strip(ui, &theme, &format!("详情数据读取失败：{}", d.error), width);
            }
            ui.add_space(10.0);
            egui::ScrollArea::vertical()
                .id_salt("lora-detail-body")
                .max_height(660.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let avail = ui.available_width();
                    let gap = 14.0;
                    let left_w =
                        ((avail - gap) * 0.45).clamp(340.0, (avail - gap - 260.0).max(340.0));
                    let right_w = (avail - gap - left_w).max(240.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.vertical(|ui| {
                            ui.set_width(left_w);
                            detail_left(
                                ui,
                                cx,
                                state,
                                &theme,
                                &item,
                                &mut d,
                                &trained_words,
                                is_lora,
                                &mut actions,
                            );
                        });
                        ui.vertical(|ui| {
                            ui.set_width(right_w);
                            detail_right(
                                ui,
                                cx,
                                state,
                                &theme,
                                &item,
                                &mut d,
                                &settings,
                                &example_status,
                                pulling_count,
                                &mut actions,
                            );
                        });
                    });
                });
        },
    );
    if outcome.closed {
        state.lora_close_detail();
        return;
    }
    if state.lora_tab.detail.is_some() {
        state.lora_tab.detail = Some(d);
    }
    let now = ctx.input(|input| input.time);
    for action in actions {
        match action {
            DetailAction::Insert { target, strength } => {
                state.lora_insert(ctx, &item, target, strength)
            }
            DetailAction::ApplyWords { target, words } => {
                state.lora_apply_trigger_words(ctx, target, &words)
            }
            DetailAction::ReadWords => state.lora_read_trigger_words(ctx, &item),
            DetailAction::ExtractWords => state.lora_extract_trigger_words(ctx, &item),
            DetailAction::SaveWords(words) => state.lora_save_trigger_words(ctx, &item, words),
            DetailAction::InsertRecipe(recipe) => state.lora_insert_recipe(ctx, &recipe),
            DetailAction::RefreshRecipes => state.lora_refresh_recipes(ctx, &item),
            DetailAction::PullExamples => state.lora_pull_one_example(ctx, &item),
            DetailAction::Rename(name) => state.lora_rename(ctx, &item, &name),
            DetailAction::OpenLightbox(src) => state.lightbox = Some(src),
            DetailAction::Copy(title, text) => {
                ctx.copy_text(text);
                state.push_toast(
                    ToastKind::Success,
                    format!("{title} 已复制"),
                    String::new(),
                    now,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn detail_left(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    item: &LoraItem,
    d: &mut LoraDetailState,
    trained_words: &[String],
    is_lora: bool,
    actions: &mut Vec<DetailAction>,
) {
    let metadata = d.metadata.clone();
    let item_civitai = item.civitai.as_ref();
    let version_name = metadata
        .as_ref()
        .and_then(|meta| meta.get("name"))
        .and_then(Value::as_str)
        .or_else(|| {
            item_civitai
                .and_then(|civitai| civitai.get("name"))
                .and_then(Value::as_str)
        })
        .unwrap_or("N/A")
        .to_owned();
    let description_html = metadata
        .as_ref()
        .and_then(|meta| meta.get("description"))
        .and_then(Value::as_str)
        .or_else(|| {
            metadata
                .as_ref()
                .and_then(|meta| meta.get("model"))
                .and_then(|model| model.get("description"))
                .and_then(Value::as_str)
        })
        .or(item.notes.as_deref())
        .unwrap_or("")
        .to_owned();
    let usage = format!(
        "<lora:{}:{}>",
        lora_syntax_name(item),
        format_strength(d.strength)
    );
    let base_model = metadata
        .as_ref()
        .and_then(|meta| meta.get("baseModel"))
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .or(item.base_model.as_deref())
        .unwrap_or("未知")
        .to_owned();
    let local_path = match item.file_path.rsplit_once('/') {
        Some((dir, _)) => format!("{dir}/"),
        None => {
            if item.folder.is_empty() {
                "N/A".to_owned()
            } else {
                item.folder.clone()
            }
        }
    };
    info_card(ui, theme, |ui| {
        muted_label(ui, theme, "使用语法");
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let copy_w = 74.0;
            let strength_w = 120.0;
            let code_w = (ui.available_width() - strength_w - copy_w - 16.0).max(120.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(code_w, 36.0), Sense::hover());
            let painter = ui.painter().clone();
            rounded_rect(
                &painter,
                rect,
                7,
                theme.input_bg(),
                Some(Stroke::new(1.0, theme.border())),
            );
            let shown = ellipsize(ui, &usage, fonts::mono(13.0), code_w - 20.0);
            painter.text(
                egui::pos2(rect.left() + 10.0, rect.center().y),
                Align2::LEFT_CENTER,
                shown,
                fonts::mono(13.0),
                theme.text(),
            );
            ui.add_sized(
                [strength_w, 34.0],
                egui::DragValue::new(&mut d.strength)
                    .range(-10.0..=10.0)
                    .speed(0.05)
                    .max_decimals(2)
                    .update_while_editing(false),
            )
            .on_hover_text("强度");
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "复制",
                Some("Copy"),
                true,
            )
            .clicked()
            {
                ui.ctx().copy_text(usage.clone());
                state.push_toast(
                    ToastKind::Success,
                    "LoRA 语法已复制",
                    usage.clone(),
                    ui.input(|input| input.time),
                );
            }
        });
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
            for (target, label) in LORA_DETAIL_TARGETS {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Primary,
                    ButtonSize::Sm,
                    label,
                    Some("BadgePlus"),
                    true,
                )
                .clicked()
                {
                    actions.push(DetailAction::Insert {
                        target,
                        strength: d.strength,
                    });
                }
            }
        });
    });
    ui.add_space(10.0);
    ui.columns(2, |cols| {
        info_item(&mut cols[0], theme, "版本", &version_name);
        info_item(
            &mut cols[1],
            theme,
            "文件名",
            if item.file_name.is_empty() {
                "N/A"
            } else {
                &item.file_name
            },
        );
    });
    ui.add_space(10.0);
    info_item(ui, theme, "本地路径", &local_path);
    ui.add_space(10.0);
    info_card(ui, theme, |ui| {
        ui.columns(2, |cols| {
            muted_label(&mut cols[0], theme, "基础模型");
            cols[0].label(
                egui::RichText::new(&base_model)
                    .font(fonts::regular(13.0))
                    .color(theme.text()),
            );
            muted_label(&mut cols[1], theme, "文件大小");
            cols[1].label(
                egui::RichText::new(format_bytes(item.file_size))
                    .font(fonts::regular(13.0))
                    .color(theme.text()),
            );
        });
    });
    ui.add_space(10.0);
    trigger_words_card(ui, cx, state, theme, d, trained_words, is_lora, actions);
    if is_lora {
        ui.add_space(10.0);
        recipes_card(ui, cx, theme, d, actions);
    }
    ui.add_space(10.0);
    info_card(ui, theme, |ui| {
        ui.horizontal(|ui| {
            muted_label(ui, theme, "版本说明");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Ghost,
                    ButtonSize::Sm,
                    "复制",
                    Some("Copy"),
                    true,
                )
                .clicked()
                {
                    let text = strip_html(&description_html);
                    ui.ctx().copy_text(text);
                    state.push_toast(
                        ToastKind::Success,
                        "已复制该段内容",
                        String::new(),
                        ui.input(|input| input.time),
                    );
                }
            });
        });
        ui.add_space(4.0);
        let text = strip_html(&description_html);
        if text.is_empty() {
            muted_label(ui, theme, "N/A");
        } else {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(text)
                        .font(fonts::regular(13.0))
                        .color(theme.text()),
                )
                .wrap(),
            );
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn trigger_words_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    d: &mut LoraDetailState,
    trained_words: &[String],
    is_lora: bool,
    actions: &mut Vec<DetailAction>,
) {
    info_card(ui, theme, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            muted_label(ui, theme, "触发词");
            if d.trigger_editing {
                if text_button(ui, cx, theme, "保存", "CheckCircle2", !d.saving_words).clicked() {
                    let mut words = d.draft_words.clone();
                    words.extend(parse_trigger_words_input(&d.draft_input));
                    actions.push(DetailAction::SaveWords(unique_strings(&words)));
                }
                if text_button(ui, cx, theme, "取消", "X", !d.saving_words).clicked() {
                    d.draft_words = trained_words.to_vec();
                    d.draft_input.clear();
                    d.trigger_editing = false;
                }
            } else {
                if !trained_words.is_empty() {
                    for (target, label) in LORA_TRIGGER_TARGETS {
                        if text_button(ui, cx, theme, label, "BadgePlus", true).clicked() {
                            actions.push(DetailAction::ApplyWords {
                                target,
                                words: trained_words.to_vec(),
                            });
                        }
                    }
                }
                if is_lora && text_button(ui, cx, theme, "提取并保存", "ScanSearch", true).clicked()
                {
                    actions.push(DetailAction::ExtractWords);
                }
                if text_button(ui, cx, theme, "读取", "Brain", true).clicked() {
                    actions.push(DetailAction::ReadWords);
                }
                if text_button(ui, cx, theme, "编辑", "Plus", true).clicked() {
                    d.draft_words = trained_words.to_vec();
                    d.draft_input.clear();
                    d.trigger_editing = true;
                }
            }
        });
        if d.trigger_editing {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let add_w = 76.0;
                let input_w = (ui.available_width() - add_w - 8.0).max(120.0);
                let resp = text_input(
                    ui,
                    theme,
                    &mut d.draft_input,
                    "添加触发词，回车确认",
                    input_w,
                );
                let enter =
                    resp.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                    d.draft_input.clear();
                }
                let mut add = enter;
                if text_button(ui, cx, theme, "添加", "Plus", true).clicked() {
                    add = true;
                }
                if add {
                    let next = parse_trigger_words_input(&d.draft_input);
                    if !next.is_empty() {
                        let mut words = d.draft_words.clone();
                        words.extend(next);
                        d.draft_words = unique_strings(&words);
                        d.draft_input.clear();
                    }
                    if enter {
                        resp.request_focus();
                    }
                }
            });
        }
        ui.add_space(8.0);
        let visible: Vec<String> = if d.trigger_editing {
            d.draft_words.clone()
        } else {
            trained_words.to_vec()
        };
        if visible.is_empty() {
            muted_label(ui, theme, "暂无触发词");
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                let mut removed: Option<String> = None;
                for word in &visible {
                    let font = fonts::regular(12.0);
                    let text_w = text_width(ui, word, font.clone()).min(360.0);
                    let width = text_w + 16.0 + 13.0 + 6.0 + 8.0;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click());
                    let painter = ui.painter().clone();
                    let (bg, border, fg) = if d.trigger_editing {
                        (theme.surface_hover(), theme.accent(), theme.text())
                    } else {
                        (theme.surface_alt(), theme.border(), theme.accent())
                    };
                    rounded_rect(&painter, rect, 5, bg, Some(Stroke::new(1.0, border)));
                    let shown = ellipsize(ui, word, font.clone(), 360.0);
                    painter.text(
                        egui::pos2(rect.left() + 8.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        shown,
                        font,
                        fg,
                    );
                    cx.icon(
                        ui,
                        if d.trigger_editing { "X" } else { "Copy" },
                        Rect::from_center_size(
                            egui::pos2(rect.right() - 14.0, rect.center().y),
                            Vec2::splat(13.0),
                        ),
                        if d.trigger_editing {
                            theme.danger()
                        } else {
                            theme.accent()
                        },
                    );
                    if resp.clicked() {
                        if d.trigger_editing {
                            removed = Some(word.clone());
                        } else {
                            ui.ctx().copy_text(word.clone());
                            state.push_toast(
                                ToastKind::Success,
                                "触发词已复制",
                                word.clone(),
                                ui.input(|input| input.time),
                            );
                        }
                    }
                }
                if let Some(word) = removed {
                    d.draft_words.retain(|item| item != &word);
                }
            });
        }
    });
}

fn recipes_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    d: &mut LoraDetailState,
    actions: &mut Vec<DetailAction>,
) {
    info_card(ui, theme, |ui| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
            cx.icon(ui, "ChefHat", rect, theme.muted());
            ui.add_space(4.0);
            let count = d.recipes.as_ref().map(|list| list.len()).unwrap_or(0);
            let title = if count > 0 {
                format!("配方 ({count})")
            } else {
                "配方".to_owned()
            };
            muted_label(ui, theme, &title);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if text_button(ui, cx, theme, "刷新", "RefreshCw", !d.recipes_loading).clicked() {
                    actions.push(DetailAction::RefreshRecipes);
                }
            });
        });
        ui.add_space(6.0);
        let recipes = d.recipes.clone().unwrap_or_default();
        if d.recipes_loading && recipes.is_empty() {
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(13.0));
                muted_label(ui, theme, "正在加载配方…");
            });
        } else if !d.recipes_loading && d.recipes_failed && recipes.is_empty() {
            muted_label(ui, theme, "配方加载失败（LoRA Manager 插件未就绪或无网络）");
        } else if !d.recipes_loading && recipes.is_empty() {
            muted_label(ui, theme, "该 LoRA 暂无配方");
        }
        for (index, recipe) in recipes.iter().enumerate() {
            let id = recipe_id(recipe);
            let title = recipe_title(recipe);
            let base_model = recipe
                .get("base_model")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let prompt = recipe
                .get("prompt")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let sub = [base_model, prompt]
                .into_iter()
                .filter(|value| !value.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            let busy = d.inserting_recipe.as_deref() == Some(id.as_str()) && !id.is_empty();
            egui::Frame::new()
                .fill(theme.surface())
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(8)
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            let width = (ui.available_width() - 100.0).max(80.0);
                            ui.set_width(width);
                            let shown = ellipsize(ui, &title, fonts::regular(13.0), width);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(shown)
                                        .font(fonts::regular(13.0))
                                        .color(theme.text()),
                                )
                                .truncate(),
                            );
                            if !sub.is_empty() {
                                let shown = ellipsize(ui, &sub, fonts::regular(12.0), width);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(shown)
                                            .font(fonts::regular(12.0))
                                            .color(theme.muted()),
                                    )
                                    .truncate(),
                                );
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if text_button(
                                ui,
                                cx,
                                theme,
                                "一键插入",
                                "BadgePlus",
                                !busy && !id.is_empty(),
                            )
                            .clicked()
                            {
                                actions.push(DetailAction::InsertRecipe(recipe.clone()));
                            }
                        });
                    });
                });
            if index + 1 < recipes.len() {
                ui.add_space(8.0);
            }
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn detail_right(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    item: &LoraItem,
    d: &mut LoraDetailState,
    settings: &LoraManagerSettings,
    example_status: &Option<ExampleImagesStatus>,
    pulling_count: usize,
    actions: &mut Vec<DetailAction>,
) {
    let fallback_level = get_item_nsfw_level(item, d.metadata.as_deref());
    let examples = d.examples.as_ref();
    ui.label(
        egui::RichText::new(if examples.is_empty() {
            "示例媒体".to_owned()
        } else {
            format!("示例媒体 ({})", examples.len())
        })
        .font(fonts::bold(14.0))
        .color(theme.text()),
    );
    if let Some(status) = example_status {
        if status.is_downloading || pulling_count > 0 {
            let percent = if status.total > 0 {
                ((status.completed as f32 / status.total as f32) * 100.0).round()
            } else {
                0.0
            };
            let text = if status.is_downloading {
                format!(
                    "正在从 Civitai 拉取: {percent:.0}% ({}/{})",
                    status.completed, status.total
                )
            } else {
                format!("正在拉取本地示例图: {pulling_count} 个")
            };
            ui.add_space(4.0);
            let width = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::hover());
            let painter = ui.painter().clone();
            let bar = Rect::from_min_size(rect.min, Vec2::new(width, 7.0));
            rounded_rect(&painter, bar, 4, theme.surface_hover(), None);
            let fill = width * percent / 100.0;
            if fill > 0.0 {
                rounded_rect(
                    &painter,
                    Rect::from_min_size(bar.min, Vec2::new(fill, 7.0)),
                    4,
                    theme.accent(),
                    None,
                );
            }
            painter.text(
                egui::pos2(rect.left(), rect.top() + 11.0),
                Align2::LEFT_TOP,
                text,
                fonts::regular(12.0),
                theme.muted(),
            );
        }
    }
    ui.add_space(8.0);
    if d.loading {
        let width = ui.available_width();
        empty_strip(ui, theme, "正在加载示例图片/视频...", width);
    } else if examples.is_empty() {
        let width = ui.available_width();
        empty_strip(ui, theme, "没有示例媒体，插件也会在这里显示导入入口", width);
    }
    for (index, media) in examples.iter().enumerate() {
        example_card(
            ui,
            cx,
            state,
            theme,
            item,
            media,
            index,
            fallback_level,
            settings,
            actions,
        );
        if index + 1 < examples.len() {
            ui.add_space(12.0);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn example_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    item: &LoraItem,
    media: &LoraExampleMedia,
    index: usize,
    fallback_level: i64,
    settings: &LoraManagerSettings,
    actions: &mut Vec<DetailAction>,
) {
    let card_w = ui.available_width();
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width((card_w - 20.0).max(200.0));
            let inner_w = ui.available_width();
            let gap = 10.0;
            let media_w = ((inner_w - gap) * 0.48).max(200.0);
            let meta_w = (inner_w - gap - media_w).max(180.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.vertical(|ui| {
                    ui.set_width(media_w);
                    example_media(
                        ui,
                        cx,
                        state,
                        theme,
                        item,
                        media,
                        index,
                        fallback_level,
                        settings,
                        actions,
                    );
                });
                ui.vertical(|ui| {
                    ui.set_width(meta_w);
                    example_metadata(ui, cx, theme, media, index, actions);
                });
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn example_media(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    item: &LoraItem,
    media: &LoraExampleMedia,
    index: usize,
    fallback_level: i64,
    settings: &LoraManagerSettings,
    actions: &mut Vec<DetailAction>,
) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 340.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(&painter, rect, 7, theme.surface(), None);
    let preview = match media.path.as_deref().filter(|value| !value.is_empty()) {
        Some(path) => path.to_owned(),
        None => media
            .url
            .as_deref()
            .map(example_display_url)
            .unwrap_or_default(),
    };
    let src = normalize_preview(
        "/comfy",
        Some(preview.as_str()).filter(|value| !value.is_empty()),
    );
    let level = get_media_nsfw_level(media, fallback_level);
    let blur = should_blur_nsfw_level(level, Some(settings));
    let reveal_key = format!("example:{src}");
    let revealed = !src.is_empty() && state.lora_is_revealed(&reveal_key);
    let is_blurred = blur && !revealed;
    let is_video = is_lora_video(media, &src);
    let can_open = !src.is_empty() && !is_video;
    if is_blurred {
        painter.rect_filled(rect, CornerRadius::same(7), Color32::from_rgb(22, 24, 30));
        let box_w = (width * 0.7).clamp(140.0, 260.0);
        let warn = Rect::from_center_size(rect.center(), Vec2::new(box_w, 86.0));
        rounded_rect(
            &painter,
            warn,
            6,
            theme.surface_alt(),
            Some(Stroke::new(1.0, theme.border())),
        );
        painter.text(
            egui::pos2(warn.center().x, warn.top() + 18.0),
            Align2::CENTER_CENTER,
            get_nsfw_warning_text(level),
            fonts::bold(14.0),
            theme.text(),
        );
        painter.text(
            egui::pos2(warn.center().x, warn.top() + 38.0),
            Align2::CENTER_CENTER,
            format!("NSFW {}", get_nsfw_level_name(level)),
            fonts::regular(11.0),
            theme.muted(),
        );
        let show_rect = Rect::from_center_size(
            egui::pos2(warn.center().x, warn.bottom() - 20.0),
            Vec2::new(56.0, 24.0),
        );
        let show_resp = ui.interact(
            show_rect,
            Id::unique(("lora-example-show", item.file_path.as_str(), index)),
            Sense::click(),
        );
        rounded_rect(
            &painter,
            show_rect,
            5,
            if show_resp.hovered() {
                theme.accent_hover()
            } else {
                theme.accent()
            },
            None,
        );
        painter.text(
            show_rect.center(),
            Align2::CENTER_CENTER,
            "Show",
            fonts::bold(12.0),
            theme.white(),
        );
        if show_resp.clicked() {
            state.lora_toggle_reveal(&reveal_key);
        }
    } else if is_video {
        cx.icon(
            ui,
            "Film",
            Rect::from_center_size(rect.center() - Vec2::new(0.0, 10.0), Vec2::splat(34.0)),
            theme.muted(),
        );
        painter.text(
            egui::pos2(rect.center().x, rect.center().y + 20.0),
            Align2::CENTER_CENTER,
            "视频示例（原生界面不播放）",
            fonts::regular(12.0),
            theme.muted(),
        );
    } else if !src.is_empty() {
        if ui.clip_rect().expand(600.0).intersects(rect) {
            state.ensure_image(ui.ctx(), &src);
        }
        if let Some((tex_id, size)) = state
            .textures
            .get(&src)
            .map(|texture| (texture.id(), texture.resolution_vec2()))
        {
            let dest = contain_rect(rect.shrink(6.0), size);
            rounded_image(
                &painter,
                tex_id,
                dest,
                CornerRadius::same(8),
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            cx.icon(
                ui,
                "ImageIcon",
                Rect::from_center_size(rect.center(), Vec2::splat(34.0)),
                theme.muted(),
            );
            let status = if state.failed_images.contains(&src) {
                Some("加载失败")
            } else if state.pending_images.contains(&src) {
                Some("加载中…")
            } else {
                None
            };
            if let Some(status) = status {
                painter.text(
                    egui::pos2(rect.center().x, rect.center().y + 28.0),
                    Align2::CENTER_CENTER,
                    status,
                    fonts::regular(12.0),
                    theme.muted(),
                );
            }
        }
    } else {
        cx.icon(
            ui,
            "ImageOff",
            Rect::from_center_size(rect.center(), Vec2::splat(34.0)),
            theme.muted(),
        );
    }
    let label = match media.source.as_deref() {
        Some("local") => "Local",
        Some("preview") => "Preview",
        _ => {
            if src.is_empty() {
                "Missing"
            } else {
                "Civitai"
            }
        }
    };
    let badge_text = format!("#{} {label}", index + 1);
    let font = fonts::regular(12.0);
    let badge_w = 14.0 + 6.0 + text_width(ui, &badge_text, font.clone()) + 14.0;
    let badge = Rect::from_min_size(rect.min + Vec2::new(8.0, 8.0), Vec2::new(badge_w, 24.0));
    rounded_rect(
        &painter,
        badge,
        12,
        Color32::from_rgba_unmultiplied(0, 0, 0, 128),
        None,
    );
    cx.icon(
        ui,
        if is_video { "Film" } else { "ImageIcon" },
        Rect::from_center_size(
            egui::pos2(badge.left() + 14.0, badge.center().y),
            Vec2::splat(14.0),
        ),
        Color32::WHITE,
    );
    painter.text(
        egui::pos2(badge.left() + 24.0, badge.center().y),
        Align2::LEFT_CENTER,
        &badge_text,
        font,
        Color32::WHITE,
    );
    if can_open && !is_blurred {
        let open_rect = Rect::from_center_size(
            egui::pos2(rect.right() - 8.0 - 15.0, rect.bottom() - 8.0 - 15.0),
            Vec2::splat(30.0),
        );
        let o_resp = ui.interact(
            open_rect,
            Id::unique(("lora-example-open", item.file_path.as_str(), index)),
            Sense::click(),
        );
        painter.circle_filled(
            open_rect.center(),
            15.0,
            if o_resp.hovered() {
                theme.accent()
            } else {
                Color32::from_rgba_unmultiplied(0, 0, 0, 128)
            },
        );
        cx.icon(
            ui,
            "Maximize2",
            Rect::from_center_size(open_rect.center(), Vec2::splat(15.0)),
            Color32::WHITE,
        );
        if o_resp.clicked() {
            actions.push(DetailAction::OpenLightbox(src.clone()));
        }
    }
    if blur {
        let center = egui::pos2(rect.right() - 8.0 - 13.0, rect.top() + 8.0 + 13.0);
        let toggle_rect = Rect::from_center_size(center, Vec2::splat(26.0));
        let t_resp = ui.interact(
            toggle_rect,
            Id::unique(("lora-example-reveal", item.file_path.as_str(), index)),
            Sense::click(),
        );
        painter.circle_filled(center, 13.0, Color32::from_rgba_unmultiplied(0, 0, 0, 128));
        cx.icon(
            ui,
            if revealed { "EyeOff" } else { "Eye" },
            Rect::from_center_size(center, Vec2::splat(14.0)),
            Color32::WHITE,
        );
        if t_resp.clicked() {
            state.lora_toggle_reveal(&reveal_key);
        }
    }
}

fn prompt_block(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    label: &str,
    text: &str,
    index: usize,
    actions: &mut Vec<DetailAction>,
) {
    ui.horizontal(|ui| {
        muted_label(ui, theme, label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if text_button(ui, cx, theme, "复制", "Copy", true).clicked() {
                actions.push(DetailAction::Copy(label.to_owned(), text.to_owned()));
            }
        });
    });
    ui.add_space(4.0);
    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(6)
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical()
                .id_salt(("lora-prompt", label, index))
                .max_height(120.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(text)
                                .font(fonts::regular(12.0))
                                .color(theme.text()),
                        )
                        .wrap(),
                    );
                });
        });
}

fn example_metadata(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    media: &LoraExampleMedia,
    index: usize,
    actions: &mut Vec<DetailAction>,
) {
    let meta = media.meta.as_ref();
    let get = |key: &str| {
        meta.and_then(|map| map.get(key))
            .map(value_to_text)
            .filter(|value| !value.is_empty())
    };
    let params: Vec<(&str, String)> = [
        ("Size", get("Size")),
        ("Seed", get("seed")),
        ("Steps", get("steps")),
        ("Sampler", get("sampler")),
        ("CFG", get("cfgScale")),
        ("Clip Skip", get("clipSkip")),
        ("Model", get("Model")),
    ]
    .into_iter()
    .filter_map(|(name, value)| value.map(|value| (name, value)))
    .collect();
    let prompt = meta
        .and_then(|map| map.get("prompt"))
        .map(value_to_text)
        .unwrap_or_default();
    let negative = meta
        .and_then(|map| {
            map.get("negativePrompt")
                .or_else(|| map.get("negative_prompt"))
        })
        .map(value_to_text)
        .unwrap_or_default();
    if params.is_empty() && prompt.is_empty() && negative.is_empty() {
        muted_label(ui, theme, "没有生成参数");
        return;
    }
    if !params.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            for (name, value) in &params {
                let text = format!("{name}: {value}");
                let font = fonts::regular(11.0);
                let width = text_width(ui, &text, font.clone()) + 14.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
                let painter = ui.painter().clone();
                rounded_rect(
                    &painter,
                    rect,
                    4,
                    theme.surface(),
                    Some(Stroke::new(1.0, theme.border())),
                );
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    text,
                    font,
                    theme.text(),
                );
            }
        });
        ui.add_space(8.0);
    }
    if !prompt.is_empty() {
        prompt_block(ui, cx, theme, "Prompt", &prompt, index, actions);
        ui.add_space(8.0);
    }
    if !negative.is_empty() {
        prompt_block(ui, cx, theme, "Negative Prompt", &negative, index, actions);
    }
}

// ---- 设置弹窗 ----

pub fn settings_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) -> bool {
    if !state.lora_tab.settings_open {
        return false;
    }
    let theme = cx.theme.clone();
    let mut save = false;
    let mut d = state.lora_tab.settings.clone();
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("lora-settings-modal"),
        "设置",
        980.0,
        |ui, cx| {
            ui.set_max_height(560.0);
            let avail = ui.available_width();
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                ui.vertical(|ui| {
                    ui.set_width(200.0);
                    for (id, label, icon) in [
                        ("general", "基本设置", "Settings"),
                        ("translation", "翻译设置", "Globe2"),
                    ] {
                        let active = d.tab == id;
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(200.0, 40.0), Sense::click());
                        let painter = ui.painter().clone();
                        if active {
                            rounded_rect(&painter, rect, 8, theme.surface_alt(), None);
                        } else if resp.hovered() {
                            rounded_rect(&painter, rect, 8, theme.surface_hover(), None);
                        }
                        let fg = if active { theme.text() } else { theme.muted() };
                        cx.icon(
                            ui,
                            icon,
                            Rect::from_center_size(
                                egui::pos2(rect.left() + 22.0, rect.center().y),
                                Vec2::splat(16.0),
                            ),
                            fg,
                        );
                        painter.text(
                            egui::pos2(rect.left() + 38.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            label,
                            if active {
                                fonts::bold(13.0)
                            } else {
                                fonts::regular(13.0)
                            },
                            fg,
                        );
                        if resp.clicked() {
                            d.tab = id.to_owned();
                        }
                        ui.add_space(6.0);
                    }
                    ui.add_space(8.0);
                    divider(ui, &theme);
                    ui.add_space(8.0);
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Primary,
                        ButtonSize::Md,
                        "保存设置",
                        Some("Settings"),
                        !d.saving,
                    )
                    .clicked()
                    {
                        save = true;
                    }
                });
                ui.vertical(|ui| {
                    ui.set_width((avail - 200.0 - 16.0).max(300.0));
                    egui::ScrollArea::vertical()
                        .id_salt("lora-settings-scroll")
                        .max_height(520.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let content_w = (ui.available_width() - 8.0).max(240.0);
                            if d.tab == "translation" {
                                ui.label(
                                    egui::RichText::new("翻译设置")
                                        .font(fonts::bold(17.0))
                                        .color(theme.text()),
                                );
                                ui.add_space(10.0);
                                field(ui, &theme, "翻译服务商", |ui| {
                                    let mut provider = d.translation.provider.clone();
                                    let opts: Vec<(String, &str)> = TRANSLATION_PROVIDERS
                                        .iter()
                                        .map(|(id, label)| ((*id).to_owned(), *label))
                                        .collect();
                                    if select(
                                        ui,
                                        &theme,
                                        "lora-translation-provider",
                                        &mut provider,
                                        &opts,
                                        280.0,
                                    ) {
                                        d.translation.provider = provider;
                                    }
                                });
                                ui.add_space(10.0);
                                if d.translation.provider == "baidu" {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 12.0;
                                        let width = (content_w - 12.0) / 2.0;
                                        field(ui, &theme, "App ID", |ui| {
                                            let mut value = d
                                                .translation
                                                .baidu_app_id
                                                .clone()
                                                .unwrap_or_default();
                                            if text_input(
                                                ui,
                                                &theme,
                                                &mut value,
                                                "百度翻译 App ID",
                                                width,
                                            )
                                            .changed()
                                            {
                                                d.translation.baidu_app_id = Some(value);
                                            }
                                        });
                                        field(ui, &theme, "Secret Key", |ui| {
                                            let mut value = d
                                                .translation
                                                .baidu_secret
                                                .clone()
                                                .unwrap_or_default();
                                            if password_input(
                                                ui,
                                                &theme,
                                                &mut value,
                                                "百度翻译 Secret Key",
                                                width,
                                            )
                                            .changed()
                                            {
                                                d.translation.baidu_secret = Some(value);
                                            }
                                        });
                                    });
                                } else if d.translation.provider == "aliyun" {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 12.0;
                                        let width = (content_w - 12.0) / 2.0;
                                        field(ui, &theme, "AccessKey ID", |ui| {
                                            let mut value = d
                                                .translation
                                                .aliyun_access_key_id
                                                .clone()
                                                .unwrap_or_default();
                                            if text_input(
                                                ui,
                                                &theme,
                                                &mut value,
                                                "阿里云 AccessKey ID",
                                                width,
                                            )
                                            .changed()
                                            {
                                                d.translation.aliyun_access_key_id = Some(value);
                                            }
                                        });
                                        field(ui, &theme, "AccessKey Secret", |ui| {
                                            let mut value = d
                                                .translation
                                                .aliyun_access_key_secret
                                                .clone()
                                                .unwrap_or_default();
                                            if password_input(
                                                ui,
                                                &theme,
                                                &mut value,
                                                "阿里云 AccessKey Secret",
                                                width,
                                            )
                                            .changed()
                                            {
                                                d.translation.aliyun_access_key_secret =
                                                    Some(value);
                                            }
                                        });
                                    });
                                }
                            } else {
                                ui.label(
                                    egui::RichText::new("基本设置")
                                        .font(fonts::bold(17.0))
                                        .color(theme.text()),
                                );
                                ui.add_space(10.0);
                                field(ui, &theme, "API Base URL", |ui| {
                                    text_input(ui, &theme, &mut d.api_base, "/comfy", content_w);
                                });
                                ui.add_space(8.0);
                                field(ui, &theme, "示例图目录 (首次使用必填)", |ui| {
                                    text_input(
                                        ui,
                                        &theme,
                                        &mut d.example_images_path,
                                        "必须配置，例如 E:/comfyui/lora_previews",
                                        content_w,
                                    );
                                });
                                ui.add_space(8.0);
                                field(ui, &theme, "LoRA 语法格式", |ui| {
                                    text_input(
                                        ui,
                                        &theme,
                                        &mut d.lora_syntax_format,
                                        "legacy / full",
                                        content_w,
                                    );
                                });
                                ui.add_space(12.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 24.0;
                                    checkbox(
                                        ui,
                                        &theme,
                                        &mut d.blur_mature_content,
                                        "模糊限制级内容",
                                    );
                                    field(ui, &theme, "限制级模糊阈值", |ui| {
                                        let mut level =
                                            normalize_mature_blur_level(Some(&d.mature_blur_level));
                                        let opts: Vec<(String, &str)> = VALID_MATURE_BLUR_LEVELS
                                            .iter()
                                            .map(|item| ((*item).to_owned(), *item))
                                            .collect();
                                        if select(
                                            ui,
                                            &theme,
                                            "lora-mature-level",
                                            &mut level,
                                            &opts,
                                            140.0,
                                        ) {
                                            d.mature_blur_level = level;
                                        }
                                    });
                                });
                                ui.add_space(12.0);
                                let payload = d.payload();
                                let text =
                                    serde_json::to_string_pretty(&payload).unwrap_or_default();
                                egui::Frame::new()
                                    .fill(theme.surface_alt())
                                    .stroke(Stroke::new(1.0, theme.border()))
                                    .corner_radius(8)
                                    .inner_margin(egui::Margin::same(12))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        egui::ScrollArea::vertical()
                                            .id_salt("lora-settings-json")
                                            .max_height(180.0)
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                ui.label(
                                                    egui::RichText::new(text)
                                                        .font(fonts::mono(12.0))
                                                        .color(theme.text()),
                                                );
                                            });
                                    });
                            }
                        });
                });
            });
        },
    );
    if outcome.closed {
        state.lora_close_settings();
        return true;
    }
    state.lora_tab.settings = d;
    if save {
        state.lora_save_settings(ctx);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_words_parse_array_and_string() {
        let array = json!({"success": true, "trigger_words": ["a", "A", "b"]});
        assert_eq!(parse_trigger_words(&array), vec!["a", "b"]);
        let text = json!({"success": true, "trigger_words": "x, y ,, z"});
        assert_eq!(parse_trigger_words(&text), vec!["x", "y", "z"]);
        let empty = json!({"success": true, "trigger_words": []});
        assert!(parse_trigger_words(&empty).is_empty());
        assert!(parse_trigger_words(&json!({})).is_empty());
    }

    #[test]
    fn extract_metadata_words() {
        let mut metadata = Map::new();
        metadata.insert(
            "ss_tagger_tags".to_owned(),
            Value::String("alpha, beta，gamma\nalpha".to_owned()),
        );
        assert_eq!(
            extract_words_from_metadata(&metadata),
            vec!["alpha", "beta", "gamma"]
        );
        let mut trained = Map::new();
        trained.insert(
            "ss_trained_words".to_owned(),
            Value::String("w1, w2".to_owned()),
        );
        assert_eq!(extract_words_from_metadata(&trained), vec!["w1", "w2"]);
        assert!(extract_words_from_metadata(&Map::new()).is_empty());
    }

    #[test]
    fn extract_metadata_response_handles_failure() {
        let ok = json!({"success": true, "metadata": {"ss_tagger_tags": "a"}});
        let parsed = parse_extract_metadata(&ok).unwrap();
        assert_eq!(
            parsed.get("ss_tagger_tags").and_then(Value::as_str),
            Some("a")
        );
        let err = parse_extract_metadata(&json!({"success": false, "error": "boom"}));
        assert_eq!(err.unwrap_err(), "boom");
        let empty = parse_extract_metadata(&json!({"success": true})).unwrap();
        assert!(empty.is_empty());
    }

    #[test]
    fn settings_saved_and_pull_all_status() {
        let payload = json!({"example_images_path": "E:/p", "blur_mature_content": true});
        let saved = parse_settings_saved(
            &json!({"success": true, "settings": {"example_images_path": "E:/p", "mature_blur_level": "x"}}),
            &payload,
        )
        .unwrap();
        assert_eq!(saved.example_images_path, "E:/p");
        assert_eq!(saved.mature_blur_level, "X");
        let fallback = parse_settings_saved(&json!({"success": true}), &payload).unwrap();
        assert_eq!(fallback.example_images_path, "E:/p");
        let failed = parse_settings_saved(&json!({"success": false, "error": "nope"}), &payload);
        assert_eq!(failed.unwrap_err(), "nope");

        let started = parse_pull_all_status(&json!({
            "success": true,
            "status": {"total": 5, "completed": 2, "current_model": "m", "status": "running"}
        }))
        .unwrap();
        assert!(started.is_downloading);
        assert_eq!(started.total, 5);
        assert_eq!(started.completed, 2);
        assert_eq!(started.current_model, "m");
        let err = parse_pull_all_status(&json!({"success": false, "error": "busy"}));
        assert_eq!(err.unwrap_err(), "busy");
    }

    #[test]
    fn metadata_and_recipe_parsers() {
        assert_eq!(
            parse_metadata_response(&json!({"success": true, "metadata": {"name": "v1"}})),
            Some(json!({"name": "v1"}))
        );
        assert_eq!(
            parse_metadata_response(&json!({"success": true, "metadata": null})),
            None
        );
        assert_eq!(
            parse_recipe_syntax(&json!({"syntax": "<lora:x:1>"})),
            "<lora:x:1>"
        );
        assert_eq!(parse_recipe_syntax(&json!({})), "");
        assert!(parse_ok_response(&json!({"success": true}), "x").is_ok());
        assert_eq!(
            parse_ok_response(&json!({"success": false}), "x").unwrap_err(),
            "x"
        );
    }

    #[test]
    fn target_labels_and_example_type() {
        assert_eq!(lora_target_label("default"), "默认生图");
        assert_eq!(lora_target_label("dataset"), "数据集工作台");
        assert_eq!(lora_target_label("wardrobe"), "造型台");
        assert_eq!(lora_target_label("other"), "未知目标");
        assert_eq!(example_type_for("loras"), "lora");
        assert_eq!(example_type_for("embeddings"), "embedding");
        assert_eq!(model_label("loras"), "LoRA");
        assert_eq!(model_label("embeddings"), "Embedding");
    }

    #[test]
    fn settings_draft_payload_merges_raw() {
        let mut draft = LoraSettingsDraft::default();
        draft.raw.insert("custom".to_owned(), json!(1));
        draft.example_images_path = "E:/previews".to_owned();
        draft.mature_blur_level = "X".to_owned();
        let payload = draft.payload();
        assert_eq!(payload["custom"], 1);
        assert_eq!(payload["example_images_path"], "E:/previews");
        assert_eq!(payload["mature_blur_level"], "X");
        assert_eq!(payload["onboarding_completed"], true);
        assert_eq!(payload["blur_mature_content"], true);
    }
}
