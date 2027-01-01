//! S2.21 提示词编辑器 + 提示词侧栏 + 翻译工具 + 通配符助手（对齐 `PromptEditorDialog.tsx` +
//! `PromptEditorData.ts` + `PromptSidebar.tsx` + `PromptTagBlocks.tsx` + `PromptLintBadge.tsx` +
//! `TranslationToolDialog.tsx` + `WildcardHelper.tsx` + `lib/{promptLibrary,translation,promptLint,
//! promptUtils,dynamicPrompt,wildcards}.ts`）。
//!
//! 词库（内置 17,222 条）首次打开编辑器 / 侧栏 / 翻译工具时加载一次并常驻 `Arc<Vec<PromptEntry>>`；
//! 我的词条 / 收藏 / 最近 / 模板与侧栏、编辑器共用同一份 `/api/prompts` 状态，每次修改立即落盘。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use egui::{Align, Color32, Context, Id, Layout, Rect, ScrollArea, Sense, Stroke, Ui, Vec2};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use xyz_core::prompt::{
    adjust_weight_for_tag, append_prompt, apply_all_lint_fixes, apply_lint_fix,
    detect_dynamic_syntax, handle_prompt_weight_adjustment, lint_prompt,
    normalize_imported_entries, normalize_network_entries, parse_imported_lines, parse_prompt_tags,
    resolve_dynamic_prompt, to_portable_entries, PromptEntry, PromptLintContext,
    TranslationDirection, NEGATIVE_PRESET_PACKS, POSITIVE_PRESET_PACKS, RECENTS_LIMIT,
    SIDEBAR_PAGE_SIZE,
};
use xyz_core::prompt_blocks::PromptBlockKind;
use xyz_core::translation::{
    aliyun_params, baidu_url, finalize_translation, form_body, iso_timestamp_now, local_translate,
    mymemory_url, parse_aliyun_response, parse_baidu_response, parse_mymemory_response,
    translate_error, TranslationSettings,
};
use xyz_ui::color::with_alpha_factor;
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button_sized, divider, ellipsize, icon_button, modal, muted_label, rounded_rect, select,
    text_area, text_input, text_width, ButtonKind, ButtonSize, ToastKind, UiCtx,
};

use crate::api::{spawn_task, LocalApi};
use crate::screens::notes::now_ms;
use crate::state::{AppEvent, AppState};
use crate::tabs::TabId;

pub const PROMPT_DICTIONARY_URL: &str = "/data/prompt-library/all_prompts_merged.cleaned.json";
const HTTP_TIMEOUT_SECS: u64 = 20;

/* ------------------------------------------------------------------ *
 * 状态模型
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptTemplate {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub positive: String,
    #[serde(default)]
    pub negative: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditorPart {
    pub key: String,
    pub entry_id: String,
    pub text: String,
    pub text_zh: String,
    pub source: String,
    pub category: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorSide {
    #[default]
    Positive,
    Negative,
}

impl EditorSide {
    pub fn is_positive(self) -> bool {
        self == Self::Positive
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EditorViewMode {
    #[default]
    All,
    Templates,
    Recent,
    Favorites,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SidebarTab {
    #[default]
    Favorites,
    Templates,
    Recents,
    Library,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateKind {
    Positive,
    Negative,
    Combo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TagBlockTarget {
    Editor,
    Default,
    DefaultPromptBlock,
    #[allow(dead_code)]
    MultiGlobal,
    #[allow(dead_code)]
    MultiNegative,
    HighresPositive,
    HighresNegative,
    HighresPromptBlock,
    AnimaPositive,
    AnimaNegative,
    AnimaPromptBlock,
    MossPrompt,
    MossNegative,
}

/// 翻译结果回填目标。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslationTarget {
    Tool,
    EditorBase(EditorSide),
    TagBlock {
        target: TagBlockTarget,
        side: EditorSide,
        index: usize,
    },
    /// 生成页签提示词输入框（对齐 TS `TextAreaField` 的「翻译为英文」）。
    Field {
        key: PromptFieldKey,
    },
}

/// 生成页签提示词输入框标识：决定折叠状态持久化 key 与翻译回填目标。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PromptFieldKey {
    DefaultPositive,
    DefaultNegative,
    DefaultBlock(PromptBlockKind),
    MultiNegative,
    MultiGlobal,
    HighresPositive,
    HighresNegative,
    HighresDetailer(usize),
    HighresBlock(PromptBlockKind),
    AnimaPositive,
    AnimaNegative,
    AnimaDetailer(usize),
    AnimaBlock(PromptBlockKind),
    MultiCharacter(usize),
    MossNegative,
    MossBlock(PromptBlockKind),
}

/// 详情修复器标题（对齐 TS `DetailerControls` 的 `title`，折叠 key 用）。
pub const DETAILER_TITLES: [&str; 5] = [
    "全图修复参数",
    "手部修复参数",
    "脸部修复参数",
    "眼部修复参数",
    "NSFW修复参数",
];

pub fn detailer_title(index: usize) -> &'static str {
    DETAILER_TITLES.get(index).copied().unwrap_or("")
}

impl PromptFieldKey {
    /// 标签文本（折叠 key 与翻译回填共用；与 TS `TextAreaField` 的 `label` 一致）。
    pub fn label(self) -> &'static str {
        match self {
            Self::DefaultPositive | Self::HighresPositive | Self::AnimaPositive => "正向提示词",
            Self::DefaultNegative
            | Self::MultiNegative
            | Self::HighresNegative
            | Self::AnimaNegative
            | Self::MossNegative => "反向提示词",
            Self::MultiGlobal => "共享场景与互动（人数 / 共同动作 / 景别）",
            Self::HighresDetailer(_) | Self::AnimaDetailer(_) => "独立正向提示词",
            Self::MultiCharacter(_) => "角色特征（外貌 / 服装）",
            Self::DefaultBlock(kind)
            | Self::HighresBlock(kind)
            | Self::AnimaBlock(kind)
            | Self::MossBlock(kind) => kind.label(),
        }
    }

    /// 与 TS `TextAreaField` 相同的折叠持久化 key：`comfyui_prompt_collapsed:{scope}:{label}`。
    pub fn collapse_key(self) -> String {
        let scope = match self {
            Self::DefaultPositive | Self::DefaultNegative | Self::DefaultBlock(_) => {
                "default".to_owned()
            }
            Self::MultiNegative | Self::MultiGlobal => "multi".to_owned(),
            Self::HighresPositive | Self::HighresNegative | Self::HighresBlock(_) => {
                "highres".to_owned()
            }
            Self::HighresDetailer(index) => format!("highres:{}", detailer_title(index)),
            Self::AnimaPositive | Self::AnimaNegative | Self::AnimaBlock(_) => "anima".to_owned(),
            Self::AnimaDetailer(index) => format!("anima:{}", detailer_title(index)),
            Self::MultiCharacter(_) => "multi-workspace".to_owned(),
            Self::MossNegative | Self::MossBlock(_) => "moss".to_owned(),
        };
        let key_label = match self {
            Self::MultiGlobal => "全局 prompt",
            Self::MultiCharacter(_) => "角色 prompt",
            _ => self.label(),
        };
        format!("comfyui_prompt_collapsed:{scope}:{key_label}")
    }

    /// TS：反向提示词默认折叠，其余默认展开。
    pub fn default_collapsed(self) -> bool {
        matches!(
            self,
            Self::DefaultNegative
                | Self::MultiNegative
                | Self::HighresNegative
                | Self::AnimaNegative
                | Self::MossNegative
        )
    }
}

#[derive(Debug, Clone, Default)]
pub struct PromptsData {
    pub favorites: Vec<String>,
    pub recents: Vec<String>,
    pub custom_entries: Vec<PromptEntry>,
    pub templates: Vec<PromptTemplate>,
    pub revision: i64,
    pub loaded: bool,
}

impl PromptsData {
    pub fn from_value(value: &Value) -> Self {
        let mut data = Self::default();
        let Some(body) = value.get("data") else {
            return data;
        };
        data.favorites = string_list(body.get("favorites"));
        data.recents = string_list(body.get("recents"));
        data.custom_entries = body
            .get("customEntries")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| serde_json::from_value::<PromptEntry>(item.clone()).ok())
                    .collect()
            })
            .unwrap_or_default();
        data.templates = body
            .get("templates")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| serde_json::from_value::<PromptTemplate>(item.clone()).ok())
                    .collect()
            })
            .unwrap_or_default();
        data.revision = body.get("revision").and_then(Value::as_i64).unwrap_or(0);
        data
    }

    pub fn payload(&self) -> Value {
        json!({
            "favorites": self.favorites,
            "recents": self.recents,
            "customEntries": self.custom_entries,
            "templates": self.templates,
            "baseRevision": self.revision,
        })
    }
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone, Default)]
pub struct TagBlocksState {
    pub translations: HashMap<usize, String>,
    pub translating: HashSet<usize>,
}

#[derive(Debug, Clone)]
pub struct PromptEditorState {
    pub loading: bool,
    pub error: Option<String>,
    pub custom_form_en: String,
    pub custom_form_zh: String,
    pub custom_form_category: String,
    pub template_name: String,
    pub template_category: String,
    pub import_open: bool,
    pub import_text: String,
    pub import_url: String,
    pub importing_network: bool,
    pub search: String,
    pub active_category: String,
    pub active_source: String,
    pub active_subcategory: String,
    pub active_scope: String,
    pub view_mode: EditorViewMode,
    pub active_editor: EditorSide,
    pub page: usize,
    pub items_per_page: usize,
    pub positive_base: String,
    pub negative_base: String,
    pub positive_parts: Vec<EditorPart>,
    pub negative_parts: Vec<EditorPart>,
    pub quick_input: String,
    pub translating: bool,
    pub confirm_clear_custom: bool,
    pub part_seq: u64,
    pub tag_blocks: TagBlocksState,
    pub lint_expanded: bool,
    pub cursor: Option<(usize, usize)>,
    pub pending_selection: Option<(usize, usize)>,
    pub shots_filled: bool,
}

impl Default for PromptEditorState {
    fn default() -> Self {
        Self {
            loading: false,
            error: None,
            custom_form_en: String::new(),
            custom_form_zh: String::new(),
            custom_form_category: "我的词库".to_owned(),
            template_name: String::new(),
            template_category: "我的模板".to_owned(),
            import_open: false,
            import_text: String::new(),
            import_url: String::new(),
            importing_network: false,
            search: String::new(),
            active_category: String::new(),
            active_source: String::new(),
            active_subcategory: String::new(),
            active_scope: String::new(),
            view_mode: EditorViewMode::All,
            active_editor: EditorSide::Positive,
            page: 1,
            items_per_page: 12,
            positive_base: String::new(),
            negative_base: String::new(),
            positive_parts: Vec::new(),
            negative_parts: Vec::new(),
            quick_input: String::new(),
            translating: false,
            confirm_clear_custom: false,
            part_seq: 0,
            tag_blocks: TagBlocksState::default(),
            lint_expanded: false,
            cursor: None,
            pending_selection: None,
            shots_filled: false,
        }
    }
}

impl PromptEditorState {
    pub fn reset_for_open(&mut self) {
        self.positive_base.clear();
        self.negative_base.clear();
        self.positive_parts.clear();
        self.negative_parts.clear();
        self.tag_blocks.translations.clear();
        self.tag_blocks.translating.clear();
        self.lint_expanded = false;
        self.translating = false;
        self.cursor = None;
        self.pending_selection = None;
    }

    pub fn final_prompts(&self) -> (String, String) {
        let join = |base: &str, parts: &[EditorPart]| {
            let mut items: Vec<String> = Vec::new();
            if !base.is_empty() {
                items.push(base.to_owned());
            }
            for part in parts {
                if !part.text.is_empty() {
                    items.push(part.text.clone());
                }
            }
            items.join(", ")
        };
        (
            join(&self.positive_base, &self.positive_parts),
            join(&self.negative_base, &self.negative_parts),
        )
    }

    pub fn base(&self, side: EditorSide) -> &str {
        match side {
            EditorSide::Positive => &self.positive_base,
            EditorSide::Negative => &self.negative_base,
        }
    }

    pub fn base_mut(&mut self, side: EditorSide) -> &mut String {
        match side {
            EditorSide::Positive => &mut self.positive_base,
            EditorSide::Negative => &mut self.negative_base,
        }
    }

    pub fn parts(&self, side: EditorSide) -> &[EditorPart] {
        match side {
            EditorSide::Positive => &self.positive_parts,
            EditorSide::Negative => &self.negative_parts,
        }
    }

    pub fn parts_mut(&mut self, side: EditorSide) -> &mut Vec<EditorPart> {
        match side {
            EditorSide::Positive => &mut self.positive_parts,
            EditorSide::Negative => &mut self.negative_parts,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PromptSidebarState {
    pub tab: SidebarTab,
    pub search: String,
    pub page: usize,
    pub show_add_form: bool,
    pub form_en: String,
    pub form_zh: String,
    pub confirm_delete: Option<(String, bool)>,
    pub renaming_template: Option<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct TranslationToolState {
    pub input: String,
    pub output: String,
    pub direction: TranslationDirection,
    pub translating: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WildcardFile {
    pub name: String,
    pub content: String,
    pub missing: bool,
    pub revision: i64,
}

#[derive(Debug, Clone)]
pub enum WildcardSaveError {
    Conflict(String),
    Other(String),
}

#[derive(Debug, Clone)]
pub struct WildcardHelperState {
    pub open: bool,
    pub loading: bool,
    pub files: Vec<WildcardFile>,
    pub error: Option<String>,
    pub sample: String,
    pub preview: String,
    pub editing: Option<String>,
    pub draft: String,
    pub saving: bool,
}

impl Default for WildcardHelperState {
    fn default() -> Self {
        Self {
            open: false,
            loading: false,
            files: Vec::new(),
            error: None,
            sample: "{油画|水彩}, __styles__".to_owned(),
            preview: String::new(),
            editing: None,
            draft: String::new(),
            saving: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct PromptState {
    pub dictionary: Arc<Vec<PromptEntry>>,
    pub dictionary_loading: bool,
    pub dictionary_error: Option<String>,
    pub prompts: PromptsData,
    pub prompts_loading: bool,
    pub sidebar_open: bool,
    pub sidebar: PromptSidebarState,
    pub editor: PromptEditorState,
    pub translation: TranslationToolState,
    pub wildcards: WildcardHelperState,
    /// 各生成页签文本域的标签块翻译缓存（`Editor` 用 `editor.tag_blocks`）。
    pub tab_tag_blocks: HashMap<TagBlockTarget, TagBlocksState>,
    /// 各生成页签 lint 徽标的展开状态。
    pub lint_open: HashMap<TagBlockTarget, bool>,
    /// 生成页签提示词折叠状态（key 见 `PromptFieldKey::collapse_key`，与 TS / Go 同 key）。
    pub collapsed_prompts: HashMap<String, bool>,
    /// 正在翻译的生成页签提示词字段（collapse key）。
    pub translating_prompts: HashSet<String>,
}

impl PromptState {
    pub fn lint_expanded(&self, target: TagBlockTarget) -> bool {
        self.lint_open.get(&target).copied().unwrap_or(false)
    }

    pub fn set_lint_expanded(&mut self, target: TagBlockTarget, value: bool) {
        self.lint_open.insert(target, value);
    }

    /// 提示词字段是否折叠（未保存过时按 TS 默认：反向折叠、其余展开）。
    pub fn prompt_collapsed(&self, key: PromptFieldKey) -> bool {
        *self
            .collapsed_prompts
            .get(&key.collapse_key())
            .unwrap_or(&key.default_collapsed())
    }
}

/* ------------------------------------------------------------------ *
 * 后台任务（阻塞线程）
 * ------------------------------------------------------------------ */

/// 内置词库的 `search_text` 是 `source category subcategory scope text_en text_zh` 的冗余拼接
/// （17,222 条合计约 1 MB）；加载后丢掉，搜索时由这些字段现拼，省下这部分常驻内存。
pub fn strip_dictionary_search_text(entries: &mut [PromptEntry]) {
    for entry in entries {
        entry.search_text = None;
    }
}

pub fn load_prompt_dictionary(api: &LocalApi) -> Result<Vec<PromptEntry>, String> {
    let text = api.get_text(PROMPT_DICTIONARY_URL)?;
    let value: Value = serde_json::from_str(&text).map_err(|err| err.to_string())?;
    if !value.is_array() {
        return Err("词库数据结构异常".to_owned());
    }
    let mut entries: Vec<PromptEntry> =
        serde_json::from_value(value).map_err(|err| err.to_string())?;
    strip_dictionary_search_text(&mut entries);
    Ok(entries)
}

fn load_prompts(api: &LocalApi) -> Result<PromptsData, String> {
    let value = api.get_json("/api/prompts")?;
    let mut data = PromptsData::from_value(&value);
    data.loaded = true;
    Ok(data)
}

fn save_prompts(api: &LocalApi, payload: &Value) -> Result<i64, String> {
    let (status, body) = api.post_json_status("/api/prompts", payload)?;
    if status == 409 {
        return Ok(body.get("revision").and_then(Value::as_i64).unwrap_or(0));
    }
    if !(200..300).contains(&status) {
        return Err(format!("/api/prompts HTTP {status}"));
    }
    Ok(body.get("revision").and_then(Value::as_i64).unwrap_or(0))
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .connect_timeout(Duration::from_secs(5))
        .build()
        .map_err(|err| err.to_string())
}

fn random_digits(len: usize) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut x = nanos
        ^ COUNTER
            .fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed)
            .wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mut out = String::with_capacity(len);
    for _ in 0..len {
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        let digit = (x.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) % 10;
        out.push((b'0' + digit as u8) as char);
    }
    out
}

fn translate_mymemory(text: &str, direction: TranslationDirection) -> Result<String, String> {
    let client = http_client()?;
    let url = mymemory_url(text, direction);
    let resp = client.get(&url).send().map_err(|err| err.to_string())?;
    let value: Value = resp.json().map_err(|err| err.to_string())?;
    parse_mymemory_response(&value)
}

fn translate_baidu(
    text: &str,
    settings: &TranslationSettings,
    direction: TranslationDirection,
) -> Result<String, String> {
    let app_id = settings.baidu_app_id.as_deref().unwrap_or("");
    let secret = settings.baidu_secret.as_deref().unwrap_or("");
    if app_id.is_empty() || secret.is_empty() {
        return Err("请在设置中配置百度翻译的 App ID 和 Secret".to_owned());
    }
    let salt = random_digits(16);
    let url = baidu_url(text, app_id, secret, &salt, direction);
    let client = http_client()?;
    let resp = client.get(&url).send().map_err(|err| err.to_string())?;
    let value: Value = resp.json().map_err(|err| err.to_string())?;
    parse_baidu_response(&value)
}

fn translate_aliyun(
    api: &LocalApi,
    text: &str,
    settings: &TranslationSettings,
    direction: TranslationDirection,
) -> Result<String, String> {
    let key_id = settings.aliyun_access_key_id.as_deref().unwrap_or("");
    let secret = settings.aliyun_access_key_secret.as_deref().unwrap_or("");
    if key_id.is_empty() || secret.is_empty() {
        return Err("请在设置中配置阿里云的 AccessKey ID 和 Secret".to_owned());
    }
    let timestamp = iso_timestamp_now();
    let nonce = format!("{}{}", random_digits(16), now_ms());
    let params = aliyun_params(text, key_id, secret, direction, &timestamp, &nonce);
    let body = form_body(&params);
    let client = http_client()?;
    let url = format!("{}/proxy/aliyun/", api.base());
    let resp = client
        .post(&url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .map_err(|err| err.to_string())?;
    let value: Value = resp.json().map_err(|err| err.to_string())?;
    parse_aliyun_response(&value)
}

/// 完整翻译链路：空文本直返 → 本地词典精确匹配 → provider → zh2en 结果小写 → 错误包装。
pub fn translate_text_blocking(
    api: &LocalApi,
    dictionary: &Arc<Vec<PromptEntry>>,
    text: &str,
    settings: &TranslationSettings,
    direction: TranslationDirection,
) -> Result<String, String> {
    if text.trim().is_empty() {
        return Ok(text.to_owned());
    }
    let dict: Arc<Vec<PromptEntry>> = if dictionary.is_empty() {
        Arc::new(load_prompt_dictionary(api).unwrap_or_default())
    } else {
        Arc::clone(dictionary)
    };
    if let Some(hit) = local_translate(&dict, text, direction) {
        return Ok(hit);
    }
    let result = match settings.provider.as_str() {
        "baidu" => translate_baidu(text, settings, direction),
        "aliyun" => translate_aliyun(api, text, settings, direction),
        _ => translate_mymemory(text, direction),
    };
    match result {
        Ok(value) => Ok(finalize_translation(&value, direction)),
        Err(err) => Err(translate_error(&settings.provider, &err)),
    }
}

fn load_wildcard_files(api: &LocalApi) -> Result<Vec<WildcardFile>, String> {
    let value = api.get_json("/xyz/wildcards")?;
    let Some(files) = value.get("files").and_then(Value::as_array) else {
        return Err("词库接口返回异常".to_owned());
    };
    Ok(files
        .iter()
        .map(|file| WildcardFile {
            name: file
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            content: file
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            missing: file
                .get("missing")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            revision: file.get("revision").and_then(Value::as_i64).unwrap_or(0),
        })
        .collect())
}

fn save_wildcard_file(
    api: &LocalApi,
    name: &str,
    content: &str,
    base_revision: i64,
) -> Result<i64, WildcardSaveError> {
    let payload = json!({"name": name, "content": content, "baseRevision": base_revision});
    let (status, body) = api
        .post_json_status("/xyz/wildcards", &payload)
        .map_err(WildcardSaveError::Other)?;
    if status == 409 {
        let message = body
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("词库已在其它窗口被修改，请刷新后重试")
            .to_owned();
        return Err(WildcardSaveError::Conflict(message));
    }
    if !(200..300).contains(&status) {
        let message = body
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("词库保存失败")
            .to_owned();
        return Err(WildcardSaveError::Other(message));
    }
    body.get("revision")
        .and_then(Value::as_i64)
        .ok_or_else(|| WildcardSaveError::Other("词库保存返回异常".to_owned()))
}

fn network_import_blocking(url: &str, stamp: i64) -> Result<Vec<PromptEntry>, String> {
    let client = http_client()?;
    let resp = client.get(url).send().map_err(|err| err.to_string())?;
    if !resp.status().is_success() {
        return Err("Failed to fetch".to_owned());
    }
    let value: Value = resp.json().map_err(|err| err.to_string())?;
    normalize_network_entries(&value, stamp)
}

/* ------------------------------------------------------------------ *
 * AppState 方法
 * ------------------------------------------------------------------ */

fn unique_id(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!(
        "{prefix}-{}-{}",
        now_ms(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    )
}

fn append_with_comma(current: &str, addition: &str) -> String {
    if addition.trim().is_empty() {
        return current.to_owned();
    }
    if current.trim().is_empty() {
        return addition.trim().to_owned();
    }
    let trimmed = current.trim();
    let sep = if trimmed.ends_with(',') || trimmed.ends_with('，') {
        " "
    } else {
        ", "
    };
    format!("{trimmed}{sep}{}", addition.trim())
}

impl AppState {
    pub fn ensure_prompt_dictionary(&mut self, ctx: &Context) {
        if !self.prompt.dictionary.is_empty() || self.prompt.dictionary_loading {
            return;
        }
        self.prompt.dictionary_loading = true;
        self.prompt.dictionary_error = None;
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            AppEvent::PromptDictionary(load_prompt_dictionary(&api))
        });
    }

    pub fn ensure_prompts_loaded(&mut self, ctx: &Context) {
        if self.prompt.prompts_loading {
            return;
        }
        self.prompt.prompts_loading = true;
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            AppEvent::PromptsLoaded(load_prompts(&api))
        });
    }

    pub fn persist_prompts(&mut self, ctx: &Context) {
        let payload = self.prompt.prompts.payload();
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            AppEvent::PromptsSaved(save_prompts(&api, &payload))
        });
    }

    pub fn open_prompt_editor(&mut self, ctx: &Context) {
        self.prompt.editor.reset_for_open();
        self.ensure_prompt_dictionary(ctx);
        self.ensure_prompts_loaded(ctx);
    }

    pub fn open_prompt_sidebar(&mut self, ctx: &Context) {
        self.prompt.sidebar_open = true;
        self.ensure_prompt_dictionary(ctx);
        self.ensure_prompts_loaded(ctx);
    }

    pub fn open_prompt_templates_sidebar(&mut self, ctx: &Context) {
        self.prompt.sidebar.tab = SidebarTab::Templates;
        self.open_prompt_sidebar(ctx);
    }

    pub fn toggle_prompt_sidebar(&mut self, ctx: &Context) {
        if self.prompt.sidebar_open {
            self.prompt.sidebar_open = false;
        } else {
            self.open_prompt_sidebar(ctx);
        }
    }

    pub fn open_translation_tool(&mut self, ctx: &Context) {
        self.prompt.translation = TranslationToolState::default();
        self.ensure_prompt_dictionary(ctx);
    }

    fn spawn_translation(
        &mut self,
        ctx: &Context,
        text: String,
        direction: TranslationDirection,
        target: TranslationTarget,
    ) {
        let api = self.api.clone();
        let dictionary = Arc::clone(&self.prompt.dictionary);
        let settings = self.default_tab.options.translation.clone();
        spawn_task(ctx, &self.tx, move || {
            let result = translate_text_blocking(&api, &dictionary, &text, &settings, direction);
            AppEvent::TranslationDone { target, result }
        });
    }

    /* -------------------------- 编辑器：词条操作 -------------------------- */

    fn remember_recent(&mut self, id: &str) {
        let recents = &mut self.prompt.prompts.recents;
        recents.retain(|item| item != id);
        recents.insert(0, id.to_owned());
        recents.truncate(RECENTS_LIMIT);
    }

    pub fn prompt_editor_add_part(&mut self, entry: &PromptEntry) {
        if self.prompt.editor.view_mode == EditorViewMode::Templates {
            if !entry.text_en.is_empty() {
                let base = &mut self.prompt.editor.positive_base;
                *base = if base.is_empty() {
                    entry.text_en.clone()
                } else {
                    format!("{base}, {}", entry.text_en)
                };
            }
            if let Some(negative) = entry.search_text.as_deref().filter(|s| !s.is_empty()) {
                let base = &mut self.prompt.editor.negative_base;
                *base = if base.is_empty() {
                    negative.to_owned()
                } else {
                    format!("{base}, {negative}")
                };
            }
            return;
        }
        if entry.text_en.is_empty() {
            return;
        }
        self.prompt.editor.part_seq += 1;
        let key = format!("{}-{}-{}", entry.id, now_ms(), self.prompt.editor.part_seq);
        let part = EditorPart {
            key,
            entry_id: entry.id.clone(),
            text: entry.text_en.clone(),
            text_zh: entry.text_zh.clone(),
            source: entry.source.clone(),
            category: entry.category.clone(),
        };
        let side = self.prompt.editor.active_editor;
        self.prompt.editor.parts_mut(side).push(part);
        self.remember_recent(&entry.id);
    }

    pub fn prompt_editor_add_manual(&mut self) {
        let terms: Vec<String> = self
            .prompt
            .editor
            .quick_input
            .split([',', '，', '\n'])
            .map(|term| term.trim().to_owned())
            .filter(|term| !term.is_empty())
            .collect();
        if terms.is_empty() {
            return;
        }
        let side = self.prompt.editor.active_editor;
        for term in terms {
            self.prompt.editor.part_seq += 1;
            let key = format!("manual-{}-{}", now_ms(), self.prompt.editor.part_seq);
            self.prompt.editor.parts_mut(side).push(EditorPart {
                key,
                entry_id: String::new(),
                text: term,
                text_zh: String::new(),
                source: "manual".to_owned(),
                category: String::new(),
            });
        }
        self.prompt.editor.quick_input.clear();
    }

    pub fn prompt_editor_apply_preset(&mut self, terms: &[&str], positive: bool) {
        let side = if positive {
            EditorSide::Positive
        } else {
            EditorSide::Negative
        };
        let seen: HashSet<String> = self
            .prompt
            .editor
            .parts(side)
            .iter()
            .map(|part| part.text.to_lowercase().trim().to_owned())
            .collect();
        let mut seq = self.prompt.editor.part_seq;
        let mut new_parts = Vec::new();
        for term in terms {
            if seen.contains(term.to_lowercase().trim()) {
                continue;
            }
            seq += 1;
            new_parts.push(EditorPart {
                key: format!("manual-{}-{}", now_ms(), seq),
                entry_id: String::new(),
                text: (*term).to_owned(),
                text_zh: String::new(),
                source: "manual".to_owned(),
                category: String::new(),
            });
        }
        self.prompt.editor.part_seq = seq;
        self.prompt.editor.parts_mut(side).extend(new_parts);
    }

    pub fn prompt_editor_dedupe_parts(&mut self, positive: bool) {
        let side = if positive {
            EditorSide::Positive
        } else {
            EditorSide::Negative
        };
        let mut seen: HashSet<String> = HashSet::new();
        let parts = self.prompt.editor.parts(side);
        let next: Vec<EditorPart> = parts
            .iter()
            .filter(|part| {
                let key = part.text.to_lowercase().trim().to_owned();
                if key.is_empty() || seen.contains(&key) {
                    return false;
                }
                seen.insert(key);
                true
            })
            .cloned()
            .collect();
        *self.prompt.editor.parts_mut(side) = next;
    }

    pub fn prompt_editor_move_part(&mut self, index: usize, up: bool, positive: bool) {
        let side = if positive {
            EditorSide::Positive
        } else {
            EditorSide::Negative
        };
        let parts = self.prompt.editor.parts_mut(side);
        let next_index = if up {
            index.checked_sub(1)
        } else {
            Some(index + 1)
        };
        let Some(next_index) = next_index else {
            return;
        };
        if next_index >= parts.len() {
            return;
        }
        parts.swap(index, next_index);
    }

    pub fn prompt_editor_remove_part(&mut self, key: &str, positive: bool) {
        let side = if positive {
            EditorSide::Positive
        } else {
            EditorSide::Negative
        };
        self.prompt
            .editor
            .parts_mut(side)
            .retain(|part| part.key != key);
    }

    pub fn prompt_editor_save_custom(&mut self, ctx: &Context) {
        let text_en = self.prompt.editor.custom_form_en.trim().to_owned();
        let text_zh = self.prompt.editor.custom_form_zh.trim().to_owned();
        if text_en.is_empty() && text_zh.is_empty() {
            return;
        }
        let category = self.prompt.editor.custom_form_category.trim().to_owned();
        let entry = PromptEntry {
            id: unique_id("custom"),
            source: "我的词库".to_owned(),
            category: if category.is_empty() {
                "未分类".to_owned()
            } else {
                category
            },
            subcategory: String::new(),
            scope: "default".to_owned(),
            text_en,
            text_zh,
            search_text: None,
        };
        self.prompt.prompts.custom_entries.insert(0, entry);
        self.prompt.editor.custom_form_en.clear();
        self.prompt.editor.custom_form_zh.clear();
        self.prompt.editor.custom_form_category = "我的词库".to_owned();
        self.persist_prompts(ctx);
    }

    pub fn prompt_editor_batch_import(&mut self, ctx: &Context) {
        if self.prompt.editor.import_text.trim().is_empty() {
            return;
        }
        let entries = parse_imported_lines(&self.prompt.editor.import_text, now_ms(), "我的词库");
        let count = entries.len();
        self.prompt.prompts.custom_entries.splice(0..0, entries);
        self.prompt.editor.import_text.clear();
        self.prompt.editor.import_open = false;
        self.persist_prompts(ctx);
        let now = ctx.input(|i| i.time);
        self.push_toast(
            ToastKind::Success,
            "导入完成",
            format!("成功导入 {count} 条词条"),
            now,
        );
    }

    pub fn prompt_editor_import_file(&mut self, ctx: &Context) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("词库", &["json", "txt", "csv"])
            .pick_file()
        else {
            return;
        };
        let now = ctx.input(|i| i.time);
        let content = match std::fs::read_to_string(&path) {
            Ok(content) => content,
            Err(err) => {
                self.push_toast(ToastKind::Error, "读取文件失败", err.to_string(), now);
                return;
            }
        };
        let is_json = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
        let entries = if is_json {
            match serde_json::from_str::<Value>(&content) {
                Ok(value) => match normalize_imported_entries(&value, now_ms()) {
                    Ok(entries) => entries,
                    Err(err) => {
                        self.push_toast(ToastKind::Error, "JSON 解析失败", err, now);
                        return;
                    }
                },
                Err(err) => {
                    self.push_toast(ToastKind::Error, "JSON 解析失败", err.to_string(), now);
                    return;
                }
            }
        } else {
            parse_imported_lines(&content, now_ms(), "本地文件")
        };
        let count = entries.len();
        self.prompt.prompts.custom_entries.splice(0..0, entries);
        self.persist_prompts(ctx);
        self.push_toast(
            ToastKind::Success,
            "导入完成",
            format!("成功导入 {count} 条词条"),
            now,
        );
    }

    pub fn prompt_editor_export_library(&mut self, ctx: &Context) {
        if self.prompt.prompts.custom_entries.is_empty() {
            return;
        }
        let today =
            time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
        let stamp = format!(
            "{:04}-{:02}-{:02}",
            today.year(),
            u8::from(today.month()),
            today.day()
        );
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("我的词库-{stamp}.json"))
            .add_filter("JSON", &["json"])
            .save_file()
        else {
            return;
        };
        let payload = to_portable_entries(&self.prompt.prompts.custom_entries);
        let now = ctx.input(|i| i.time);
        match serde_json::to_string_pretty(&payload)
            .map_err(|err| err.to_string())
            .and_then(|text| std::fs::write(&path, text).map_err(|err| err.to_string()))
        {
            Ok(()) => self.push_toast(
                ToastKind::Success,
                "导出成功",
                format!("已导出 {} 条词条", payload.len()),
                now,
            ),
            Err(err) => self.push_toast(ToastKind::Error, "导出失败", err, now),
        }
    }

    pub fn prompt_editor_network_import(&mut self, ctx: &Context) {
        let url = self.prompt.editor.import_url.trim().to_owned();
        if url.is_empty() || self.prompt.editor.importing_network {
            return;
        }
        self.prompt.editor.importing_network = true;
        let stamp = now_ms();
        spawn_task(ctx, &self.tx, move || {
            AppEvent::PromptImportDone(network_import_blocking(&url, stamp))
        });
    }

    pub fn prompt_editor_save_template(&mut self, ctx: &Context, kind: TemplateKind) {
        let name = self.prompt.editor.template_name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        let (positive, negative) = self.prompt.editor.final_prompts();
        let category = self.prompt.editor.template_category.trim().to_owned();
        let template = PromptTemplate {
            id: unique_id("template"),
            name,
            category: if category.is_empty() {
                "我的模板".to_owned()
            } else {
                category
            },
            positive: if matches!(kind, TemplateKind::Positive | TemplateKind::Combo) {
                positive
            } else {
                String::new()
            },
            negative: if matches!(kind, TemplateKind::Negative | TemplateKind::Combo) {
                negative
            } else {
                String::new()
            },
        };
        self.prompt.prompts.templates.insert(0, template);
        self.prompt.editor.template_name.clear();
        self.prompt.editor.template_category = "我的模板".to_owned();
        self.persist_prompts(ctx);
    }

    pub fn prompt_editor_toggle_favorite(&mut self, ctx: &Context, id: &str) {
        let favorites = &mut self.prompt.prompts.favorites;
        if let Some(pos) = favorites.iter().position(|item| item == id) {
            favorites.remove(pos);
        } else {
            favorites.insert(0, id.to_owned());
        }
        self.persist_prompts(ctx);
    }

    pub fn prompt_editor_delete_custom(&mut self, ctx: &Context, id: &str) {
        self.prompt
            .prompts
            .custom_entries
            .retain(|entry| entry.id != id);
        self.persist_prompts(ctx);
    }

    pub fn prompt_editor_delete_template(&mut self, ctx: &Context, id: &str) {
        self.prompt
            .prompts
            .templates
            .retain(|template| template.id != id);
        self.persist_prompts(ctx);
    }

    pub fn prompt_editor_clear_custom(&mut self, ctx: &Context) {
        self.prompt.prompts.custom_entries.clear();
        self.prompt.editor.confirm_clear_custom = false;
        self.persist_prompts(ctx);
    }

    /// 生成页签提示词输入框的「翻译为英文」：结果按 `PromptFieldKey` 回填（见 `apply_prompt_field_translation`）。
    pub fn prompt_field_translate(&mut self, ctx: &Context, key: PromptFieldKey, text: String) {
        self.spawn_translation(
            ctx,
            text,
            TranslationDirection::Zh2En,
            TranslationTarget::Field { key },
        );
    }

    pub fn prompt_editor_translate(&mut self, ctx: &Context, direction: TranslationDirection) {
        let side = self.prompt.editor.active_editor;
        let value = self.prompt.editor.base(side).to_owned();
        if value.trim().is_empty() || self.prompt.editor.translating {
            return;
        }
        self.prompt.editor.translating = true;
        self.spawn_translation(ctx, value, direction, TranslationTarget::EditorBase(side));
    }

    pub fn prompt_editor_adjust_weight(&mut self, delta: f64) {
        let side = self.prompt.editor.active_editor;
        let text = self.prompt.editor.base(side).to_owned();
        let (start_char, end_char) = self.prompt.editor.cursor.unwrap_or((0, 0));
        let start = char_to_byte(&text, start_char);
        let end = char_to_byte(&text, end_char);
        if let Some((next, new_start, new_end)) =
            handle_prompt_weight_adjustment(&text, start, end, delta)
        {
            *self.prompt.editor.base_mut(side) = next.clone();
            self.prompt.editor.pending_selection =
                Some((byte_to_char(&next, new_start), byte_to_char(&next, new_end)));
        }
    }

    pub fn prompt_editor_translate_tag(
        &mut self,
        ctx: &Context,
        target: TagBlockTarget,
        side: EditorSide,
        index: usize,
        word: &str,
    ) {
        let blocks = match target {
            TagBlockTarget::Editor => &mut self.prompt.editor.tag_blocks,
            _ => self.prompt.tab_tag_blocks.entry(target).or_default(),
        };
        if blocks.translating.contains(&index) {
            return;
        }
        blocks.translating.insert(index);
        self.spawn_translation(
            ctx,
            word.to_owned(),
            TranslationDirection::En2Zh,
            TranslationTarget::TagBlock {
                target,
                side,
                index,
            },
        );
    }

    pub fn prompt_editor_apply(&mut self, ctx: &Context) {
        let (positive, negative) = self.prompt.editor.final_prompts();
        let tab = self.active_tab;
        match tab {
            TabId::Dataset => {
                let params = &mut self.dataset_tab.params;
                params.character_prompt = append_with_comma(&params.character_prompt, &positive);
                if params.mode == "anima" {
                    params.anima.base.negative_prompt =
                        append_with_comma(&params.anima.base.negative_prompt, &negative);
                } else {
                    params.sdxl.base.negative_prompt =
                        append_with_comma(&params.sdxl.base.negative_prompt, &negative);
                }
                self.persist_dataset_params();
            }
            TabId::Multi => {
                let params = &mut self.multi_tab.params;
                params.summary = append_with_comma(&params.summary, &positive);
                params.base.negative_prompt =
                    append_with_comma(&params.base.negative_prompt, &negative);
                self.persist_multi_params();
            }
            TabId::Highres => {
                let params = &mut self.highres_tab.params;
                let current = params.base.positive_edit_text();
                params
                    .base
                    .set_positive_edit_text(append_with_comma(&current, &positive));
                params.base.negative_prompt =
                    append_with_comma(&params.base.negative_prompt, &negative);
                self.persist_highres_params();
            }
            TabId::Anima => {
                let params = &mut self.anima_tab.params;
                let current = params.base.positive_edit_text();
                params
                    .base
                    .set_positive_edit_text(append_with_comma(&current, &positive));
                params.base.negative_prompt =
                    append_with_comma(&params.base.negative_prompt, &negative);
                self.persist_anima_params();
            }
            TabId::Moss => {
                let params = &mut self.moss_tab.params;
                let current = params.base.positive_edit_text();
                params
                    .base
                    .set_positive_edit_text(append_with_comma(&current, &positive));
                params.base.negative_prompt =
                    append_with_comma(&params.base.negative_prompt, &negative);
                self.persist_moss_params();
            }
            _ => {
                let params = &mut self.default_tab.params;
                let current = params.positive_edit_text();
                params.set_positive_edit_text(append_with_comma(&current, &positive));
                params.negative_prompt = append_with_comma(&params.negative_prompt, &negative);
                self.persist_default_params();
            }
        }
        let now = ctx.input(|i| i.time);
        self.push_toast(
            ToastKind::Success,
            "提示词已应用",
            "已成功追加到输入框",
            now,
        );
    }

    /* -------------------------- 侧栏：收藏 / 手动添加 / 删除 -------------------------- */

    pub fn prompt_sidebar_save_current(&mut self, ctx: &Context, positive: bool) {
        let text = if positive {
            self.current_prompt_text(true)
        } else {
            self.current_prompt_text(false)
        };
        let text = text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        let entry = PromptEntry {
            id: unique_id("custom"),
            source: "我的词库".to_owned(),
            category: if positive {
                "我的正向词".to_owned()
            } else {
                "我的反向词".to_owned()
            },
            subcategory: String::new(),
            scope: "default".to_owned(),
            text_en: text,
            text_zh: String::new(),
            search_text: None,
        };
        let id = entry.id.clone();
        self.prompt.prompts.custom_entries.insert(0, entry);
        self.prompt.prompts.favorites.insert(0, id);
        self.prompt.sidebar.tab = SidebarTab::Favorites;
        self.prompt.sidebar.page = 1;
        self.persist_prompts(ctx);
    }

    pub fn prompt_sidebar_save_manual(&mut self, ctx: &Context) {
        let text_en = self.prompt.sidebar.form_en.trim().to_owned();
        let text_zh = self.prompt.sidebar.form_zh.trim().to_owned();
        if text_en.is_empty() && text_zh.is_empty() {
            return;
        }
        let entry = PromptEntry {
            id: unique_id("custom"),
            source: "我的词库".to_owned(),
            category: "手动添加".to_owned(),
            subcategory: String::new(),
            scope: "default".to_owned(),
            text_en,
            text_zh,
            search_text: None,
        };
        let id = entry.id.clone();
        self.prompt.prompts.custom_entries.insert(0, entry);
        self.prompt.prompts.favorites.insert(0, id);
        self.prompt.sidebar.form_en.clear();
        self.prompt.sidebar.form_zh.clear();
        self.prompt.sidebar.show_add_form = false;
        self.prompt.sidebar.tab = SidebarTab::Favorites;
        self.prompt.sidebar.page = 1;
        self.persist_prompts(ctx);
    }

    pub fn prompt_sidebar_confirm_delete(&mut self, ctx: &Context) {
        let Some((id, is_template)) = self.prompt.sidebar.confirm_delete.take() else {
            return;
        };
        if is_template {
            self.prompt
                .prompts
                .templates
                .retain(|template| template.id != id);
        } else {
            self.prompt
                .prompts
                .custom_entries
                .retain(|entry| entry.id != id);
            self.prompt
                .prompts
                .favorites
                .retain(|favorite| favorite != &id);
        }
        self.persist_prompts(ctx);
    }

    /// 侧栏「入正向 / 入反向 / 应用正向 / 应用反向 / 组合应用」：追加到当前页签的提示词。
    pub fn prompt_sidebar_select(&mut self, ctx: &Context, text: &str, positive: bool) {
        let tab = match self.active_tab {
            TabId::AnimaLibrary | TabId::Wardrobe | TabId::Workbench => TabId::Anima,
            other => other,
        };
        let apply = |current: &str| {
            append_prompt(current, text, false).unwrap_or_else(|| current.to_owned())
        };
        match tab {
            TabId::Dataset => {
                let params = &mut self.dataset_tab.params;
                if positive {
                    params.character_prompt = apply(&params.character_prompt);
                } else if params.mode == "anima" {
                    params.anima.base.negative_prompt = apply(&params.anima.base.negative_prompt);
                } else {
                    params.sdxl.base.negative_prompt = apply(&params.sdxl.base.negative_prompt);
                }
                self.persist_dataset_params();
            }
            TabId::Multi => {
                let params = &mut self.multi_tab.params;
                if positive {
                    params.summary = apply(&params.summary);
                } else {
                    params.base.negative_prompt = apply(&params.base.negative_prompt);
                }
                self.persist_multi_params();
            }
            TabId::Highres => {
                let params = &mut self.highres_tab.params;
                if positive {
                    let current = params.base.positive_edit_text();
                    params.base.set_positive_edit_text(apply(&current));
                } else {
                    params.base.negative_prompt = apply(&params.base.negative_prompt);
                }
                self.persist_highres_params();
            }
            TabId::Anima => {
                let params = &mut self.anima_tab.params;
                if positive {
                    let current = params.base.positive_edit_text();
                    params.base.set_positive_edit_text(apply(&current));
                } else {
                    params.base.negative_prompt = apply(&params.base.negative_prompt);
                }
                self.persist_anima_params();
            }
            TabId::Moss => {
                let params = &mut self.moss_tab.params;
                if positive {
                    let current = params.base.positive_edit_text();
                    params.base.set_positive_edit_text(apply(&current));
                } else {
                    params.base.negative_prompt = apply(&params.base.negative_prompt);
                }
                self.persist_moss_params();
            }
            _ => {
                let params = &mut self.default_tab.params;
                if positive {
                    let current = params.positive_edit_text();
                    params.set_positive_edit_text(apply(&current));
                } else {
                    params.negative_prompt = apply(&params.negative_prompt);
                }
                self.persist_default_params();
            }
        }
        let now = ctx.input(|i| i.time);
        let preview: String = text.chars().take(20).collect();
        self.push_toast(
            ToastKind::Info,
            "提示词已添加",
            format!("{preview}..."),
            now,
        );
    }

    /// 当前页签的正向 / 反向提示词（侧栏「收藏当前正向 / 反向」用）。
    pub fn current_prompt_text(&self, positive: bool) -> String {
        let tab = match self.active_tab {
            TabId::AnimaLibrary | TabId::Wardrobe | TabId::Workbench => TabId::Anima,
            other => other,
        };
        match tab {
            TabId::Dataset => {
                let params = &self.dataset_tab.params;
                if positive {
                    params.character_prompt.clone()
                } else if params.mode == "anima" {
                    params.anima.base.negative_prompt.clone()
                } else {
                    params.sdxl.base.negative_prompt.clone()
                }
            }
            TabId::Multi => {
                if positive {
                    self.multi_tab.params.summary.clone()
                } else {
                    self.multi_tab.params.base.negative_prompt.clone()
                }
            }
            TabId::Highres => {
                if positive {
                    self.highres_tab.params.base.positive_prompt.clone()
                } else {
                    self.highres_tab.params.base.negative_prompt.clone()
                }
            }
            TabId::Anima => {
                if positive {
                    self.anima_tab.params.base.positive_prompt.clone()
                } else {
                    self.anima_tab.params.base.negative_prompt.clone()
                }
            }
            TabId::Moss => {
                if positive {
                    self.moss_tab.params.base.positive_prompt.clone()
                } else {
                    self.moss_tab.params.base.negative_prompt.clone()
                }
            }
            _ => {
                if positive {
                    self.default_tab.params.positive_prompt.clone()
                } else {
                    self.default_tab.params.negative_prompt.clone()
                }
            }
        }
    }

    /* -------------------------- 翻译工具 -------------------------- */

    pub fn translation_tool_translate(&mut self, ctx: &Context) {
        let text = self.prompt.translation.input.clone();
        if text.trim().is_empty() || self.prompt.translation.translating {
            return;
        }
        self.prompt.translation.translating = true;
        let direction = self.prompt.translation.direction;
        self.spawn_translation(ctx, text, direction, TranslationTarget::Tool);
    }

    pub fn translation_tool_toggle_direction(&mut self) {
        let state = &mut self.prompt.translation;
        state.direction = match state.direction {
            TranslationDirection::Zh2En => TranslationDirection::En2Zh,
            TranslationDirection::En2Zh => TranslationDirection::Zh2En,
        };
        if !state.output.is_empty() {
            state.input = std::mem::take(&mut state.output);
        }
    }

    /* -------------------------- 通配符助手 -------------------------- */

    pub fn wildcard_helper_open(&mut self, ctx: &Context) {
        self.prompt.wildcards.open = true;
        self.prompt.wildcards.error = None;
        self.wildcard_helper_refresh(ctx);
    }

    pub fn wildcard_helper_refresh(&mut self, ctx: &Context) {
        self.prompt.wildcards.loading = true;
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            AppEvent::WildcardFiles(load_wildcard_files(&api))
        });
    }

    pub fn wildcard_helper_reroll(&mut self) {
        let seed = format!("{}", now_ms());
        self.prompt.wildcards.preview =
            resolve_dynamic_prompt(&self.prompt.wildcards.sample, &seed, &self.wildcards);
    }

    pub fn wildcard_helper_save(&mut self, ctx: &Context) {
        let Some(name) = self.prompt.wildcards.editing.clone() else {
            return;
        };
        let Some(file) = self
            .prompt
            .wildcards
            .files
            .iter()
            .find(|file| file.name == name)
            .cloned()
        else {
            return;
        };
        if self.prompt.wildcards.saving {
            return;
        }
        self.prompt.wildcards.saving = true;
        let content = self.prompt.wildcards.draft.clone();
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            let result = save_wildcard_file(&api, &name, &content, file.revision);
            AppEvent::WildcardSaved { name, result }
        });
    }
}

pub fn char_to_byte(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}

pub fn byte_to_char(text: &str, byte_index: usize) -> usize {
    text.char_indices()
        .take_while(|(byte, _)| *byte < byte_index)
        .count()
}

/* ------------------------------------------------------------------ *
 * 通用绘制辅助
 * ------------------------------------------------------------------ */

fn icon_label(
    ui: &mut Ui,
    cx: &mut UiCtx,
    icon: &str,
    text: &str,
    color: Color32,
    font: egui::FontId,
) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
    cx.icon(
        ui,
        icon,
        Rect::from_center_size(
            egui::pos2(rect.left() + 8.0, rect.center().y),
            Vec2::splat(15.0),
        ),
        color,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 22.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        font,
        color,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_button(
    ui: &mut Ui,
    cx: &mut UiCtx,
    rect: Rect,
    label: &str,
    icon: Option<&str>,
    fg: Color32,
    fill: Color32,
    stroke: Option<Stroke>,
    font_size: f32,
) -> bool {
    let resp = ui.interact(
        rect,
        ui.scope_id()
            .with(("pbtn", rect.min.x as i32, rect.min.y as i32, label)),
        Sense::click(),
    );
    let painter = ui.painter().clone();
    let hovered = resp.hovered();
    let fill = if hovered {
        cx.theme.surface_hover()
    } else {
        fill
    };
    rounded_rect(&painter, rect, 6, fill, stroke);
    let font = fonts::regular(font_size);
    let text_w = if label.is_empty() {
        0.0
    } else {
        text_width(ui, label, font.clone())
    };
    let icon_w = if icon.is_some() { 14.0 } else { 0.0 };
    let gap = if icon.is_some() && !label.is_empty() {
        4.0
    } else {
        0.0
    };
    let mut x = rect.center().x - (icon_w + gap + text_w) / 2.0;
    if let Some(icon) = icon {
        cx.icon(
            ui,
            icon,
            Rect::from_center_size(egui::pos2(x + 7.0, rect.center().y), Vec2::splat(14.0)),
            fg,
        );
        x += icon_w + gap;
    }
    if !label.is_empty() {
        painter.text(
            egui::pos2(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    }
    if hovered {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    } else {
        resp.clicked()
    }
}

#[allow(clippy::too_many_arguments)]
fn button_rect(
    ui: &mut Ui,
    cx: &mut UiCtx,
    width: f32,
    height: f32,
    label: &str,
    icon: Option<&str>,
    fg: Color32,
    fill: Color32,
    stroke: Option<Stroke>,
    font_size: f32,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    paint_button(ui, cx, rect, label, icon, fg, fill, stroke, font_size)
}

fn small_icon_button(
    ui: &mut Ui,
    cx: &mut UiCtx,
    rect: Rect,
    icon: &str,
    color: Color32,
    tooltip: &str,
) -> bool {
    let resp = ui.interact(
        rect,
        ui.scope_id()
            .with(("card-icon", rect.min.x as i32, rect.min.y as i32, icon)),
        Sense::click(),
    );
    let hovered = resp.hovered();
    let painter = ui.painter().clone();
    if hovered {
        rounded_rect(&painter, rect, 4, cx.theme.surface_hover(), None);
    }
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(14.0));
    cx.icon(
        ui,
        icon,
        icon_rect,
        if hovered { cx.theme.text() } else { color },
    );
    if hovered {
        resp.on_hover_text(tooltip).clicked()
    } else {
        resp.clicked()
    }
}

fn small_text_button(ui: &mut Ui, rect: Rect, label: &str, theme: &Theme) -> bool {
    let resp = ui.interact(
        rect,
        ui.scope_id()
            .with(("tag-btn", rect.min.x as i32, rect.min.y as i32, label)),
        Sense::click(),
    );
    let painter = ui.painter().clone();
    if resp.hovered() {
        rounded_rect(&painter, rect.shrink(1.0), 4, theme.surface_hover(), None);
    }
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        fonts::regular(13.0),
        theme.text(),
    );
    if resp.hovered() {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    } else {
        resp.clicked()
    }
}

fn pill_button(
    ui: &mut Ui,
    cx: &mut UiCtx,
    icon: Option<&str>,
    label: &str,
    fg: Color32,
    bg: Color32,
    border: Color32,
) -> bool {
    let font = fonts::regular(12.0);
    let text_w = text_width(ui, label, font.clone());
    let icon_w = if icon.is_some() { 15.0 } else { 0.0 };
    let gap = if icon.is_some() { 5.0 } else { 0.0 };
    let width = 20.0 + icon_w + gap + text_w;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
    let painter = ui.painter().clone();
    rounded_rect(&painter, rect, 12, bg, Some(Stroke::new(1.0, border)));
    let mut x = rect.left() + 10.0;
    if let Some(icon) = icon {
        cx.icon(
            ui,
            icon,
            Rect::from_center_size(egui::pos2(x + 7.5, rect.center().y), Vec2::splat(13.0)),
            fg,
        );
        x += icon_w + gap;
    }
    painter.text(
        egui::pos2(x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    if resp.hovered() {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    } else {
        resp.clicked()
    }
}

fn severity_colors(theme: &Theme, severity: xyz_core::prompt::LintSeverity) -> (Color32, Color32) {
    use xyz_core::prompt::LintSeverity;
    match severity {
        LintSeverity::Error => (theme.danger(), theme.danger_soft()),
        LintSeverity::Warning => (theme.warning(), theme.warning_soft()),
        LintSeverity::Info => (theme.info(), theme.info_soft()),
    }
}

fn severity_icon(severity: xyz_core::prompt::LintSeverity) -> &'static str {
    use xyz_core::prompt::LintSeverity;
    match severity {
        LintSeverity::Error => "CircleAlert",
        LintSeverity::Warning => "CircleHelp",
        LintSeverity::Info => "Info",
    }
}

fn set_text_selection(ctx: &Context, id: Id, start: usize, end: usize) {
    if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, id) {
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(start),
                egui::text::CCursor::new(end),
            )));
        state.store(ctx, id);
    }
}

/* ------------------------------------------------------------------ *
 * 标签块（PromptTagBlocks）与 lint 徽标（PromptLintBadge）
 * ------------------------------------------------------------------ */

/// 生成页签提示词输入框（对齐 TS `TextAreaField` 的折叠 / 展开 + 折叠预览 + 翻译为英文）：
/// - 标签行右侧：折叠 / 展开按钮（持久化到 `comfyui_prompt_collapsed:{scope}:{label}`）+ 翻译为英文按钮；
/// - 折叠时只显示单行虚线预览（点击展开），调用方按 `state.prompt.prompt_collapsed(key)` 跳过标签块 / lint 徽标；
/// - 反向提示词默认折叠，其余默认展开。返回内容是否被编辑（展开 / 折叠与翻译回填不算）。
#[allow(clippy::too_many_arguments)]
pub fn prompt_field(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    key: PromptFieldKey,
    value: &mut String,
    hint: &str,
    rows: usize,
    width: f32,
) -> bool {
    prompt_field_with_label(ui, cx, state, key, key.label(), value, hint, rows, width)
}

#[allow(clippy::too_many_arguments)]
pub fn prompt_field_with_label(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    key: PromptFieldKey,
    label: &str,
    value: &mut String,
    hint: &str,
    rows: usize,
    width: f32,
) -> bool {
    let theme = cx.theme.clone();
    let collapse_key = key.collapse_key();
    let collapsed = state.prompt.prompt_collapsed(key);
    let translating = state.prompt.translating_prompts.contains(&collapse_key);
    let mut changed = false;
    let mut toggle = false;
    let mut translate = false;

    ui.vertical(|ui| {
        let (row_rect, _) = ui.allocate_exact_size(Vec2::new(width, 22.0), Sense::hover());
        let painter = ui.painter().clone();
        painter.text(
            egui::pos2(row_rect.left(), row_rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            fonts::regular(12.0),
            theme.muted(),
        );
        // 翻译为英文（右对齐，距右边缘 8px；对齐 TS inline style）
        let trans_label = if translating {
            "翻译中..."
        } else {
            "翻译为英文"
        };
        let trans_font = fonts::regular(12.0);
        let trans_w = 8.0 + 12.0 + 4.0 + text_width(ui, trans_label, trans_font.clone()) + 8.0;
        let trans_rect = Rect::from_min_size(
            egui::pos2(row_rect.right() - 8.0 - trans_w, row_rect.center().y - 11.0),
            Vec2::new(trans_w, 22.0),
        );
        let trans_resp = ui.interact(
            trans_rect,
            ui.scope_id().with(("prompt-translate", key)),
            Sense::click(),
        );
        rounded_rect(
            &painter,
            trans_rect,
            4,
            theme.accent_soft(),
            Some(Stroke::new(1.0, theme.accent())),
        );
        cx.icon(
            ui,
            "Globe2",
            Rect::from_center_size(
                egui::pos2(trans_rect.left() + 8.0 + 6.0, trans_rect.center().y),
                Vec2::splat(12.0),
            ),
            theme.accent(),
        );
        painter.text(
            egui::pos2(trans_rect.left() + 8.0 + 12.0 + 4.0, trans_rect.center().y),
            egui::Align2::LEFT_CENTER,
            trans_label,
            trans_font,
            theme.accent(),
        );
        let trans_resp = if trans_resp.hovered() {
            trans_resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            trans_resp
        };
        if trans_resp.clicked() && !translating && !value.trim().is_empty() {
            translate = true;
        }

        // 折叠 / 展开（在翻译按钮左侧，间距 6px）
        let fold_label = if collapsed { "展开" } else { "折叠" };
        let fold_font = fonts::regular(12.0);
        let fold_w = text_width(ui, fold_label, fold_font.clone()) + 16.0;
        let fold_rect = Rect::from_min_size(
            egui::pos2(trans_rect.left() - 6.0 - fold_w, row_rect.center().y - 11.0),
            Vec2::new(fold_w, 22.0),
        );
        let fold_resp = ui.interact(
            fold_rect,
            ui.scope_id().with(("prompt-fold", key)),
            Sense::click(),
        );
        let fold_hovered = fold_resp.hovered();
        let (fold_fg, fold_stroke) = if fold_hovered {
            (theme.accent(), Stroke::new(1.0, theme.accent()))
        } else {
            (theme.muted(), Stroke::new(1.0, theme.border()))
        };
        rounded_rect(
            &painter,
            fold_rect,
            4,
            theme.surface_alt(),
            Some(fold_stroke),
        );
        painter.text(
            fold_rect.center(),
            egui::Align2::CENTER_CENTER,
            fold_label,
            fold_font,
            fold_fg,
        );
        let fold_resp = fold_resp.on_hover_text(if collapsed {
            "展开提示词"
        } else {
            "折叠提示词"
        });
        let fold_resp = if fold_resp.hovered() {
            fold_resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            fold_resp
        };
        if fold_resp.clicked() {
            toggle = true;
        }

        if collapsed {
            ui.add_space(4.0);
            let preview = collapsed_preview(value);
            let (preview_rect, preview_resp) =
                ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
            let hovered = preview_resp.hovered();
            let painter = ui.painter().clone();
            let border = if hovered {
                theme.accent()
            } else {
                theme.border()
            };
            rounded_rect(&painter, preview_rect, 6, theme.surface_alt(), None);
            let stroke = Stroke::new(1.0, border);
            let inset = preview_rect.shrink(0.5);
            for (a, b) in [
                (inset.left_top(), inset.right_top()),
                (inset.right_top(), inset.right_bottom()),
                (inset.right_bottom(), inset.left_bottom()),
                (inset.left_bottom(), inset.left_top()),
            ] {
                painter.extend(egui::Shape::dashed_line(&[a, b], stroke, 4.0, 3.0));
            }
            let text = ellipsize(ui, &preview, fonts::regular(12.0), (width - 20.0).max(40.0));
            painter.text(
                egui::pos2(preview_rect.left() + 10.0, preview_rect.center().y),
                egui::Align2::LEFT_CENTER,
                text,
                fonts::regular(12.0),
                if hovered { theme.text() } else { theme.muted() },
            );
            let preview_resp = preview_resp.on_hover_text("点击展开提示词");
            let preview_resp = if preview_resp.hovered() {
                preview_resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            } else {
                preview_resp
            };
            if preview_resp.clicked() {
                toggle = true;
            }
        } else {
            ui.add_space(4.0);
            if text_area(ui, &theme, value, hint, rows, (width - 24.0).max(80.0)).changed() {
                changed = true;
            }
        }
    });

    if toggle {
        let next = !collapsed;
        state
            .prompt
            .collapsed_prompts
            .insert(collapse_key.clone(), next);
        state.persist(&collapse_key, Value::Bool(next));
    }
    if translate {
        state.prompt.translating_prompts.insert(collapse_key);
        state.prompt_field_translate(ui.ctx(), key, value.clone());
    }
    changed
}

/// TS `TextAreaField` 折叠预览：trim + 连续空白折叠为单空格，截前 120 字符；空内容显示「（空）」。
fn collapsed_preview(value: &str) -> String {
    let preview = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if preview.is_empty() {
        return "（空）".to_owned();
    }
    let mut out: String = preview.chars().take(120).collect();
    if preview.chars().count() > 120 {
        out.push('…');
    }
    out
}

/// 检测提示词是否为结构化 MOSS 画框 JSON、多行自然语言或超长文本（避免在标签块区重复或溢出渲染）。
pub fn is_structured_or_long_prompt(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.starts_with('{')
        && (trimmed.contains("\"summary\"")
            || trimmed.contains("\"items\"")
            || trimmed.contains("\"bbox\""))
    {
        return true;
    }
    trimmed.contains('\n') || trimmed.chars().count() > 260
}

pub fn prompt_tag_blocks(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    target: TagBlockTarget,
    side: EditorSide,
    value: &str,
) -> Option<String> {
    if is_structured_or_long_prompt(value) {
        let theme = &cx.theme;
        let trimmed = value.trim();
        let hint = if trimmed.starts_with('{') {
            "画框 JSON：已隐藏重复标签块，请直接在上框编辑或点「画框布局」可视化调整"
        } else {
            "长文本自然语言：已隐藏标签块，请直接在上框编辑"
        };
        ui.label(
            egui::RichText::new(hint)
                .font(fonts::regular(11.0))
                .color(theme.muted()),
        );
        return None;
    }
    let tags = parse_prompt_tags(value);
    if tags.is_empty() {
        return None;
    }
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let mut new_value: Option<String> = None;
    let mut translate_request: Option<(usize, String)> = None;
    let row_w = ui.available_width();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
        let blocks = match target {
            TagBlockTarget::Editor => Some(&state.prompt.editor.tag_blocks),
            _ => state.prompt.tab_tag_blocks.get(&target),
        };
        for (index, tag) in tags.iter().enumerate() {
            let adjustable = !tag.dynamic && !tag.broken;
            let word_w = text_width(ui, &tag.word, fonts::regular(13.0));
            let weight_text = if tag.weight != 1.0 {
                Some(format!("{:.2}", tag.weight))
            } else {
                None
            };
            let weight_w = weight_text
                .as_ref()
                .map(|text| text_width(ui, text, fonts::bold(12.0)) + 4.0)
                .unwrap_or(0.0);
            let btn_w = 22.0;
            let buttons = if adjustable { 3 } else { 1 };
            let buttons_w = btn_w * buttons as f32;
            let max_text_w = (row_w - 12.0 - 8.0 - buttons_w).max(80.0);
            let natural_w = word_w + weight_w;
            let wrapped = if natural_w > max_text_w || tag.word.contains('\n') {
                let mut job = egui::text::LayoutJob::default();
                job.wrap.max_width = max_text_w;
                job.wrap.max_rows = 8;
                job.wrap.overflow_character = Some('…');
                job.append(
                    &tag.word,
                    0.0,
                    egui::TextFormat {
                        font_id: fonts::regular(13.0),
                        color: theme.text(),
                        ..Default::default()
                    },
                );
                if let Some(weight) = &weight_text {
                    job.append(
                        &format!(" {weight}"),
                        0.0,
                        egui::TextFormat {
                            font_id: fonts::bold(12.0),
                            color: theme.accent(),
                            ..Default::default()
                        },
                    );
                }
                Some(ui.painter().layout_job(job))
            } else {
                None
            };
            let text_w = wrapped
                .as_ref()
                .map(|g| g.size().x.min(max_text_w))
                .unwrap_or(natural_w);
            let chip_h = wrapped
                .as_ref()
                .map(|g| (g.size().y + 10.0).max(28.0))
                .unwrap_or(28.0);
            let total_w = (12.0 + text_w + 8.0 + buttons_w).min(row_w);
            let translation = blocks.and_then(|b| b.translations.get(&index)).cloned();
            let height = chip_h + if translation.is_some() { 16.0 } else { 0.0 };
            let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, height), Sense::hover());
            let chip = Rect::from_min_size(rect.min, Vec2::new(total_w, chip_h));
            let painter = ui.painter().clone();
            rounded_rect(
                &painter,
                chip,
                6,
                theme.surface_alt(),
                Some(Stroke::new(1.0, theme.border())),
            );
            if let Some(galley) = wrapped {
                let pos = egui::pos2(chip.left() + 6.0, chip.center().y - galley.size().y / 2.0);
                painter.galley(pos, galley, theme.text());
            } else {
                painter.text(
                    egui::pos2(chip.left() + 6.0, chip.center().y),
                    egui::Align2::LEFT_CENTER,
                    &tag.word,
                    fonts::regular(13.0),
                    theme.text(),
                );
                if let Some(weight) = &weight_text {
                    painter.text(
                        egui::pos2(chip.left() + 6.0 + word_w + 4.0, chip.center().y),
                        egui::Align2::LEFT_CENTER,
                        weight,
                        fonts::bold(12.0),
                        theme.accent(),
                    );
                }
            }
            let x = chip.right() - buttons_w;
            painter.line_segment(
                [
                    egui::pos2(x, chip.top() + 1.0),
                    egui::pos2(x, chip.bottom() - 1.0),
                ],
                Stroke::new(1.0, theme.border()),
            );
            let btn_rect = |idx: usize| {
                Rect::from_min_size(
                    egui::pos2(x + btn_w * idx as f32, chip.top()),
                    Vec2::new(btn_w, chip.height()),
                )
            };
            if adjustable {
                if small_text_button(ui, btn_rect(0), "+", &theme) {
                    new_value = Some(adjust_weight_for_tag(value, tag, 0.1));
                }
                if small_text_button(ui, btn_rect(1), "-", &theme) {
                    new_value = Some(adjust_weight_for_tag(value, tag, -0.1));
                }
                if small_icon_button(ui, cx, btn_rect(2), "Globe2", theme.text(), "翻译为中文")
                {
                    translate_request = Some((index, tag.word.clone()));
                }
            } else {
                if small_icon_button(ui, cx, btn_rect(0), "Globe2", theme.text(), "翻译为中文")
                {
                    translate_request = Some((index, tag.word.clone()));
                }
                let hover = ui.interact(
                    chip,
                    ui.scope_id().with(("tag-chip", index, chip.min.x as i32)),
                    Sense::hover(),
                );
                hover.on_hover_text("动态提示词组（{a|b}）与括号不完整的词条不支持加权");
            }
            if let Some(text) = translation {
                painter.text(
                    egui::pos2(rect.center().x, chip.bottom() + 8.0),
                    egui::Align2::CENTER_CENTER,
                    text,
                    fonts::regular(11.0),
                    theme.accent(),
                );
            }
        }
    });
    if let Some((index, word)) = translate_request {
        state.prompt_editor_translate_tag(&ctx, target, side, index, &word);
    }
    new_value
}

/// 生成页签的 lint 上下文：LoRA 名取当前页签已选 LoRA，通配符名取 `state.wildcards` 键。
pub fn lint_context(
    loras: &[xyz_core::workflow::LoraSelection],
    wildcards: &std::collections::BTreeMap<String, Vec<String>>,
) -> PromptLintContext {
    PromptLintContext {
        lora_names: loras.iter().map(|lora| lora.name.clone()).collect(),
        wildcard_names: wildcards.keys().cloned().collect(),
    }
}

/// 两列标签块 + lint 徽标（高修 / Anima 共用）：返回 (正向, 反向) 的新值；
/// `show_positive` / `show_negative` 为 false（提示词已折叠）时整列跳过。
#[allow(clippy::too_many_arguments)]
pub fn prompt_tag_blocks_pair_masked(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    positive_target: TagBlockTarget,
    negative_target: TagBlockTarget,
    positive: &str,
    negative: &str,
    lint_ctx: &PromptLintContext,
    show_positive: bool,
    show_negative: bool,
) -> (Option<String>, Option<String>) {
    let mut new_positive: Option<String> = None;
    let mut new_negative: Option<String> = None;
    let spacing = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = 14.0;
    ui.columns(2, |cols| {
        if show_positive {
            if let Some(next) = prompt_tag_blocks(
                &mut cols[0],
                cx,
                state,
                positive_target,
                EditorSide::Positive,
                positive,
            ) {
                new_positive = Some(next);
            }
            let mut expanded = state.prompt.lint_expanded(positive_target);
            let current = new_positive.as_deref().unwrap_or(positive);
            if let Some(next) =
                prompt_lint_badge(&mut cols[0], cx, current, lint_ctx, &mut expanded, None)
            {
                new_positive = Some(next);
            }
            state.prompt.set_lint_expanded(positive_target, expanded);
        }
        if show_negative {
            if let Some(next) = prompt_tag_blocks(
                &mut cols[1],
                cx,
                state,
                negative_target,
                EditorSide::Negative,
                negative,
            ) {
                new_negative = Some(next);
            }
            let mut expanded = state.prompt.lint_expanded(negative_target);
            let current = new_negative.as_deref().unwrap_or(negative);
            if let Some(next) =
                prompt_lint_badge(&mut cols[1], cx, current, lint_ctx, &mut expanded, None)
            {
                new_negative = Some(next);
            }
            state.prompt.set_lint_expanded(negative_target, expanded);
        }
    });
    ui.spacing_mut().item_spacing.x = spacing;
    (new_positive, new_negative)
}

pub fn prompt_lint_badge(
    ui: &mut Ui,
    cx: &mut UiCtx,
    value: &str,
    lint_ctx: &PromptLintContext,
    expanded: &mut bool,
    textarea_id: Option<Id>,
) -> Option<String> {
    if value.trim().is_empty() {
        return None;
    }
    let theme = cx.theme.clone();
    let issues = lint_prompt(value, lint_ctx);
    let top = issues.iter().map(|issue| issue.severity).min();
    let fixable = issues.iter().filter(|issue| issue.fixable).count();
    let mut new_value: Option<String> = None;
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
        match top {
            Some(severity) => {
                let (color, soft) = severity_colors(&theme, severity);
                let label = format!("{} 个提示", issues.len());
                if pill_button(ui, cx, Some("ShieldCheck"), &label, color, soft, color) {
                    *expanded = !*expanded;
                }
            }
            None => {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(72.0, 22.0), Sense::hover());
                cx.icon(
                    ui,
                    "ShieldCheck",
                    Rect::from_center_size(
                        egui::pos2(rect.left() + 8.0, rect.center().y),
                        Vec2::splat(13.0),
                    ),
                    theme.success(),
                );
                ui.painter().text(
                    egui::pos2(rect.left() + 20.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    "无提示",
                    fonts::regular(12.0),
                    theme.success(),
                );
            }
        }
        if fixable > 0 {
            let label = format!("修复可修复项（{fixable}）");
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                &label,
                Some("Wand2"),
                true,
            )
            .clicked()
            {
                new_value = Some(apply_all_lint_fixes(value, &issues));
            }
        }
    });
    if *expanded {
        ui.add_space(2.0);
        for issue in &issues {
            let (color, _) = severity_colors(&theme, issue.severity);
            let (rect, resp) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), 24.0),
                if textarea_id.is_some() {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let painter = ui.painter().clone();
            if resp.hovered() {
                rounded_rect(&painter, rect, 6, theme.surface_hover(), None);
            }
            cx.icon(
                ui,
                severity_icon(issue.severity),
                Rect::from_center_size(
                    egui::pos2(rect.left() + 10.0, rect.center().y),
                    Vec2::splat(13.0),
                ),
                color,
            );
            let fix_w = if issue.fixable { 48.0 } else { 0.0 };
            let max_w = (rect.width() - 24.0 - fix_w - 8.0).max(40.0);
            let message = ellipsize(ui, &issue.message, fonts::regular(12.0), max_w);
            painter.text(
                egui::pos2(rect.left() + 22.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                message,
                fonts::regular(12.0),
                theme.text(),
            );
            if issue.fixable {
                let fix_rect = Rect::from_min_size(
                    egui::pos2(rect.right() - fix_w, rect.top() + 2.0),
                    Vec2::new(fix_w - 4.0, 20.0),
                );
                if paint_button(
                    ui,
                    cx,
                    fix_rect,
                    "修复",
                    None,
                    theme.accent(),
                    Color32::TRANSPARENT,
                    Some(Stroke::new(1.0, theme.border())),
                    11.0,
                ) {
                    new_value = Some(apply_lint_fix(value, issue.code));
                }
            } else if resp.clicked() {
                if let Some(id) = textarea_id {
                    let start = byte_to_char(value, issue.start);
                    let end = byte_to_char(value, issue.end);
                    set_text_selection(ui.ctx(), id, start, end);
                }
            }
        }
    }
    new_value
}

/* ------------------------------------------------------------------ *
 * 提示词编辑器（PromptEditorDialog）
 * ------------------------------------------------------------------ */

fn view_row(ui: &mut Ui, theme: &Theme, label: &str, count: Option<usize>, active: bool) -> bool {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
    let painter = ui.painter().clone();
    if active {
        rounded_rect(
            &painter,
            rect,
            6,
            theme.surface(),
            Some(Stroke::new(1.0, theme.border())),
        );
    } else if resp.hovered() {
        rounded_rect(&painter, rect, 6, theme.surface_hover(), None);
    }
    let color = if active { theme.accent() } else { theme.text() };
    let font = if active {
        fonts::bold(13.0)
    } else {
        fonts::regular(13.0)
    };
    painter.text(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        color,
    );
    if let Some(count) = count {
        painter.text(
            egui::pos2(rect.right() - 12.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            count.to_string(),
            fonts::regular(12.0),
            theme.muted(),
        );
    }
    if resp.hovered() {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    } else {
        resp.clicked()
    }
}

struct EditorFacets {
    sources: Vec<(String, usize)>,
    categories: Vec<(String, usize)>,
    subcategories: Vec<(String, usize)>,
    scopes: Vec<(String, usize)>,
}

fn facet_counts<'a>(items: impl Iterator<Item = &'a str>) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for name in items {
        if let Some(entry) = out.iter_mut().find(|(existing, _)| existing == name) {
            entry.1 += 1;
        } else {
            out.push((name.to_owned(), 1));
        }
    }
    out.sort_by_key(|entry| std::cmp::Reverse(entry.1));
    out
}

fn projected_templates(templates: &[PromptTemplate]) -> Vec<PromptEntry> {
    templates
        .iter()
        .map(|template| PromptEntry {
            id: template.id.clone(),
            source: "我的模板".to_owned(),
            category: template.category.clone(),
            subcategory: "模板".to_owned(),
            scope: "default".to_owned(),
            text_en: template.positive.clone(),
            text_zh: template.name.clone(),
            search_text: Some(template.negative.clone()),
        })
        .collect()
}

fn source_of(entry: &PromptEntry) -> &str {
    if entry.source.is_empty() {
        "未分类"
    } else {
        entry.source.as_str()
    }
}

fn category_of(entry: &PromptEntry) -> &str {
    if entry.category.is_empty() {
        "未分类"
    } else {
        entry.category.as_str()
    }
}

fn subcategory_of(entry: &PromptEntry) -> &str {
    if entry.subcategory.is_empty() {
        "未分类"
    } else {
        entry.subcategory.as_str()
    }
}

fn scope_of(entry: &PromptEntry) -> &str {
    if entry.scope.is_empty() {
        "default"
    } else {
        entry.scope.as_str()
    }
}

fn editor_base_list<'a>(state: &'a AppState, projected: &'a [PromptEntry]) -> Vec<&'a PromptEntry> {
    let editor = &state.prompt.editor;
    let prompts = &state.prompt.prompts;
    let mut list: Vec<&PromptEntry> = if editor.view_mode == EditorViewMode::Templates {
        projected.iter().collect()
    } else {
        prompts
            .custom_entries
            .iter()
            .chain(state.prompt.dictionary.iter())
            .collect()
    };
    match editor.view_mode {
        EditorViewMode::Favorites => {
            let set: HashSet<&str> = prompts.favorites.iter().map(String::as_str).collect();
            list.retain(|entry| set.contains(entry.id.as_str()));
        }
        EditorViewMode::Recent => {
            let set: HashSet<&str> = prompts.recents.iter().map(String::as_str).collect();
            list.retain(|entry| set.contains(entry.id.as_str()));
        }
        _ => {}
    }
    list
}

fn editor_facets(state: &AppState) -> EditorFacets {
    let editor = &state.prompt.editor;
    let projected = projected_templates(&state.prompt.prompts.templates);
    let mut list = editor_base_list(state, &projected);
    let sources = facet_counts(list.iter().map(|entry| source_of(entry)));
    if !editor.active_source.is_empty() {
        list.retain(|entry| source_of(entry) == editor.active_source);
    }
    let categories = facet_counts(list.iter().map(|entry| category_of(entry)));
    if !editor.active_category.is_empty() {
        list.retain(|entry| category_of(entry) == editor.active_category);
    }
    let subcategories = facet_counts(list.iter().map(|entry| subcategory_of(entry)));
    if !editor.active_subcategory.is_empty() {
        list.retain(|entry| subcategory_of(entry) == editor.active_subcategory);
    }
    let scopes = facet_counts(list.iter().map(|entry| scope_of(entry)));
    EditorFacets {
        sources,
        categories,
        subcategories,
        scopes,
    }
}

fn editor_filtered<'a>(state: &'a AppState, projected: &'a [PromptEntry]) -> Vec<&'a PromptEntry> {
    let editor = &state.prompt.editor;
    let prompts = &state.prompt.prompts;
    let mut list = editor_base_list(state, projected);
    if !editor.active_source.is_empty() {
        list.retain(|entry| source_of(entry) == editor.active_source);
    }
    if !editor.active_category.is_empty() {
        list.retain(|entry| category_of(entry) == editor.active_category);
    }
    if !editor.active_subcategory.is_empty() {
        list.retain(|entry| subcategory_of(entry) == editor.active_subcategory);
    }
    if !editor.active_scope.is_empty() {
        list.retain(|entry| scope_of(entry) == editor.active_scope);
    }
    if !editor.search.trim().is_empty() {
        let keywords: Vec<String> = editor
            .search
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        list.retain(|entry| {
            let haystack = format!(
                "{} {} {} {} {} {} {}",
                entry.text_en,
                entry.text_zh,
                entry.source,
                entry.category,
                entry.subcategory,
                entry.scope,
                entry.search_text.as_deref().unwrap_or("")
            )
            .to_lowercase();
            keywords.iter().all(|kw| haystack.contains(kw.as_str()))
        });
    }
    if editor.view_mode == EditorViewMode::Recent {
        let rank: HashMap<&str, usize> = prompts
            .recents
            .iter()
            .enumerate()
            .map(|(index, id)| (id.as_str(), index))
            .collect();
        list.sort_by_key(|entry| rank.get(entry.id.as_str()).copied().unwrap_or(9999));
    }
    list
}

pub fn show_editor(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) -> bool {
    if std::env::var("XYZ_SHOTS_PROMPT_FILL").is_ok()
        && !state.prompt.editor.shots_filled
        && !state.prompt.dictionary.is_empty()
    {
        state.prompt.editor.shots_filled = true;
        for index in [0usize, 100, 200] {
            if let Some(entry) = state.prompt.dictionary.get(index).cloned() {
                state.prompt_editor_add_part(&entry);
            }
        }
    }
    let screen = ctx.content_rect();
    let width = (screen.width() * 0.92).clamp(900.0, 1400.0);
    let body_height = (screen.height() - 210.0).clamp(300.0, 720.0);
    let mut closed = false;
    let mut close_requested = false;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("prompt-editor-modal"),
        "提示词编辑器",
        width,
        |ui, cx| {
            let theme = cx.theme.clone();
            let all_entries =
                state.prompt.prompts.custom_entries.len() + state.prompt.dictionary.len();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Stable Diffusion 提示词优化工具 · 词库 {all_entries} 条"
                    ))
                    .font(fonts::regular(12.0))
                    .color(theme.muted()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Primary,
                        ButtonSize::Sm,
                        "完成并应用",
                        None,
                        true,
                    )
                    .clicked()
                    {
                        state.prompt_editor_apply(ctx);
                        close_requested = true;
                    }
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "复制全部",
                        Some("Copy"),
                        true,
                    )
                    .clicked()
                    {
                        let (positive, negative) = state.prompt.editor.final_prompts();
                        ui.ctx().copy_text(format!("{positive}\n{negative}"));
                    }
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "通配符",
                        Some("Braces"),
                        true,
                    )
                    .clicked()
                    {
                        state.wildcard_helper_open(ctx);
                    }
                });
            });
            ui.add_space(6.0);
            divider(ui, &theme);
            ui.add_space(6.0);
            let total_w = ui.available_width();
            let left_w = 260.0;
            let right_w = 420.0;
            let gap = 8.0;
            let mid_w = (total_w - left_w - right_w - gap * 2.0).max(260.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, body_height), Sense::hover());
            let left_rect = Rect::from_min_size(rect.min, Vec2::new(left_w, body_height));
            let mid_rect = Rect::from_min_size(
                egui::pos2(rect.min.x + left_w + gap, rect.min.y),
                Vec2::new(mid_w, body_height),
            );
            let right_rect = Rect::from_min_size(
                egui::pos2(mid_rect.max.x + gap, rect.min.y),
                Vec2::new(right_w, body_height),
            );
            let mut left_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(left_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            editor_left(&mut left_ui, cx, state, &theme, ctx, left_w, body_height);
            let mut mid_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(mid_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            editor_middle(&mut mid_ui, cx, state, &theme, ctx, mid_w, body_height);
            let mut right_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(right_rect)
                    .layout(Layout::top_down(Align::Min)),
            );
            editor_right(&mut right_ui, cx, state, &theme, ctx, right_w, body_height);
        },
    );
    if outcome.closed || close_requested {
        closed = true;
    }
    if state.prompt.wildcards.open {
        show_wildcard_helper(ctx, cx, state);
    }
    closed
}

fn editor_left(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    width: f32,
    height: f32,
) {
    ScrollArea::vertical()
        .id_salt("prompt-editor-left")
        .max_height(height)
        .show(ui, |ui| {
            ui.set_width((width - 10.0).max(120.0));
            ui.add_space(4.0);
            icon_label(
                ui,
                cx,
                "Bookmark",
                "灵动词库",
                theme.muted(),
                fonts::bold(13.0),
            );
            ui.add_space(6.0);
            let view = state.prompt.editor.view_mode;
            let rows: [(&str, EditorViewMode, Option<usize>); 4] = [
                ("所有词条", EditorViewMode::All, None),
                (
                    "组合模板",
                    EditorViewMode::Templates,
                    Some(state.prompt.prompts.templates.len()),
                ),
                (
                    "近期使用",
                    EditorViewMode::Recent,
                    Some(state.prompt.prompts.recents.len()),
                ),
                (
                    "我的收藏",
                    EditorViewMode::Favorites,
                    Some(state.prompt.prompts.favorites.len()),
                ),
            ];
            let mut next_view = None;
            for (label, mode, count) in rows {
                if view_row(ui, theme, label, count, view == mode) {
                    next_view = Some(mode);
                }
            }
            if let Some(mode) = next_view {
                state.prompt.editor.view_mode = mode;
                state.prompt.editor.page = 1;
            }
            ui.add_space(8.0);
            divider(ui, theme);
            ui.add_space(8.0);
            if state.prompt.editor.import_open {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("批量导入词库")
                            .font(fonts::bold(12.0))
                            .color(theme.muted()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, cx, "X", None, "关闭", false, true).clicked() {
                            state.prompt.editor.import_open = false;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new("格式: 中文, 英文, 分类 (每行一条)")
                        .font(fonts::regular(11.0))
                        .color(theme.muted()),
                );
                ui.add_space(4.0);
                let mut text = state.prompt.editor.import_text.clone();
                let w = ui.available_width();
                if text_area(ui, theme, &mut text, "", 8, w).changed() {
                    state.prompt.editor.import_text = text;
                }
                ui.add_space(4.0);
                if button_rect(
                    ui,
                    cx,
                    ui.available_width(),
                    28.0,
                    "确认导入",
                    None,
                    theme.accent(),
                    theme.accent_soft(),
                    Some(Stroke::new(1.0, theme.accent())),
                    12.0,
                ) {
                    state.prompt_editor_batch_import(ctx);
                }
            } else {
                ui.label(
                    egui::RichText::new("词库管理")
                        .font(fonts::bold(12.0))
                        .color(theme.muted()),
                );
                ui.add_space(4.0);
                let half = ((ui.available_width() - 6.0) / 2.0).max(60.0);
                ui.horizontal(|ui| {
                    if button_rect(
                        ui,
                        cx,
                        half,
                        28.0,
                        "批量导入词条",
                        Some("Plus"),
                        theme.text(),
                        Color32::TRANSPARENT,
                        Some(Stroke::new(1.0, theme.border())),
                        11.0,
                    ) {
                        state.prompt.editor.import_open = true;
                    }
                    if button_rect(
                        ui,
                        cx,
                        half,
                        28.0,
                        "上传文件",
                        Some("Upload"),
                        theme.text(),
                        Color32::TRANSPARENT,
                        Some(Stroke::new(1.0, theme.border())),
                        11.0,
                    ) {
                        state.prompt_editor_import_file(ctx);
                    }
                });
                ui.add_space(4.0);
                let export_count = state.prompt.prompts.custom_entries.len();
                let export_label = format!("导出我的词库 ({export_count})");
                let export_enabled = export_count > 0;
                let export_fg = if export_enabled {
                    theme.text()
                } else {
                    with_alpha_factor(theme.muted(), 0.5)
                };
                let export_w = ui.available_width();
                if button_rect(
                    ui,
                    cx,
                    export_w,
                    28.0,
                    &export_label,
                    Some("Download"),
                    export_fg,
                    Color32::TRANSPARENT,
                    Some(Stroke::new(1.0, theme.border())),
                    11.0,
                ) && export_enabled
                {
                    state.prompt_editor_export_library(ctx);
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let input_w = (ui.available_width() - 52.0).max(60.0);
                    let mut url = state.prompt.editor.import_url.clone();
                    if text_input(ui, theme, &mut url, "网络词库 JSON URL", input_w).changed() {
                        state.prompt.editor.import_url = url;
                    }
                    let enabled = !state.prompt.editor.importing_network
                        && !state.prompt.editor.import_url.trim().is_empty();
                    let label = if state.prompt.editor.importing_network {
                        "..."
                    } else {
                        "导入"
                    };
                    let fg = if enabled {
                        theme.text()
                    } else {
                        with_alpha_factor(theme.muted(), 0.5)
                    };
                    if button_rect(
                        ui,
                        cx,
                        46.0,
                        30.0,
                        label,
                        None,
                        fg,
                        theme.surface(),
                        Some(Stroke::new(1.0, theme.border())),
                        11.0,
                    ) && enabled
                    {
                        state.prompt_editor_network_import(ctx);
                    }
                });
                ui.add_space(6.0);
                if button_rect(
                    ui,
                    cx,
                    ui.available_width(),
                    28.0,
                    "清空所有自定义词条",
                    None,
                    theme.danger(),
                    theme.accent_soft(),
                    Some(Stroke::new(1.0, theme.danger())),
                    11.0,
                ) {
                    state.prompt.editor.confirm_clear_custom = true;
                }
                if state.prompt.editor.confirm_clear_custom {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("确定要清空自定义词库吗？")
                            .font(fonts::regular(11.0))
                            .color(theme.danger()),
                    );
                    ui.horizontal(|ui| {
                        if button_rect(
                            ui,
                            cx,
                            56.0,
                            24.0,
                            "取消",
                            None,
                            theme.text(),
                            theme.surface_alt(),
                            Some(Stroke::new(1.0, theme.border())),
                            11.0,
                        ) {
                            state.prompt.editor.confirm_clear_custom = false;
                        }
                        if button_rect(
                            ui,
                            cx,
                            64.0,
                            24.0,
                            "确定清空",
                            None,
                            theme.white(),
                            theme.danger(),
                            None,
                            11.0,
                        ) {
                            state.prompt_editor_clear_custom(ctx);
                        }
                    });
                }
            }
            ui.add_space(8.0);
            divider(ui, theme);
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("添加到我的词库")
                    .font(fonts::bold(12.0))
                    .color(theme.muted()),
            );
            ui.add_space(4.0);
            let w = ui.available_width();
            let mut en = state.prompt.editor.custom_form_en.clone();
            if text_input(ui, theme, &mut en, "英文提示词", w).changed() {
                state.prompt.editor.custom_form_en = en;
            }
            let mut zh = state.prompt.editor.custom_form_zh.clone();
            if text_input(ui, theme, &mut zh, "中文提示词", w).changed() {
                state.prompt.editor.custom_form_zh = zh;
            }
            ui.horizontal(|ui| {
                let cat_w = (ui.available_width() - 56.0).max(60.0);
                let mut cat = state.prompt.editor.custom_form_category.clone();
                if text_input(ui, theme, &mut cat, "分类 (默认: 我的词库)", cat_w).changed()
                {
                    state.prompt.editor.custom_form_category = cat;
                }
                let enabled = !state.prompt.editor.custom_form_en.is_empty()
                    || !state.prompt.editor.custom_form_zh.is_empty();
                let fg = if enabled {
                    theme.accent()
                } else {
                    with_alpha_factor(theme.accent(), 0.5)
                };
                if button_rect(
                    ui,
                    cx,
                    50.0,
                    30.0,
                    "保存",
                    None,
                    fg,
                    theme.accent_soft(),
                    Some(Stroke::new(1.0, theme.accent())),
                    12.0,
                ) && enabled
                {
                    state.prompt_editor_save_custom(ctx);
                }
            });
            ui.add_space(8.0);
        });
}

fn editor_middle(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    width: f32,
    height: f32,
) {
    let facets = editor_facets(state);
    ui.add_space(4.0);
    let mut search = state.prompt.editor.search.clone();
    let search_w = (width - 10.0).max(120.0);
    if text_input(ui, theme, &mut search, "搜索中英文词条...", search_w).changed() {
        state.prompt.editor.search = search;
        state.prompt.editor.page = 1;
    }
    ui.add_space(4.0);
    let select_w = ((width - 10.0 - 18.0) / 4.0).max(76.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
        let mut source = state.prompt.editor.active_source.clone();
        let mut options: Vec<(String, String)> = vec![(String::new(), "全部来源".to_owned())];
        options.extend(
            facets
                .sources
                .iter()
                .map(|(name, _)| (name.clone(), name.clone())),
        );
        let pairs: Vec<(String, &str)> = options
            .iter()
            .map(|(value, label)| (value.clone(), label.as_str()))
            .collect();
        if select(
            ui,
            theme,
            "prompt-editor-source",
            &mut source,
            &pairs,
            select_w,
        ) {
            state.prompt.editor.active_source = source;
            state.prompt.editor.page = 1;
        }
        let mut category = state.prompt.editor.active_category.clone();
        let mut options: Vec<(String, String)> = vec![(String::new(), "全部分类".to_owned())];
        options.extend(
            facets
                .categories
                .iter()
                .map(|(name, _)| (name.clone(), name.clone())),
        );
        let pairs: Vec<(String, &str)> = options
            .iter()
            .map(|(value, label)| (value.clone(), label.as_str()))
            .collect();
        if select(
            ui,
            theme,
            "prompt-editor-category",
            &mut category,
            &pairs,
            select_w,
        ) {
            state.prompt.editor.active_category = category;
            state.prompt.editor.page = 1;
        }
        let mut subcategory = state.prompt.editor.active_subcategory.clone();
        let mut options: Vec<(String, String)> = vec![(String::new(), "全部子分类".to_owned())];
        options.extend(
            facets
                .subcategories
                .iter()
                .map(|(name, _)| (name.clone(), name.clone())),
        );
        let pairs: Vec<(String, &str)> = options
            .iter()
            .map(|(value, label)| (value.clone(), label.as_str()))
            .collect();
        if select(
            ui,
            theme,
            "prompt-editor-subcategory",
            &mut subcategory,
            &pairs,
            select_w,
        ) {
            state.prompt.editor.active_subcategory = subcategory;
            state.prompt.editor.page = 1;
        }
        let mut scope = state.prompt.editor.active_scope.clone();
        let mut options: Vec<(String, String)> = vec![(String::new(), "全部作用域".to_owned())];
        options.extend(
            facets
                .scopes
                .iter()
                .map(|(name, _)| (name.clone(), name.clone())),
        );
        let pairs: Vec<(String, &str)> = options
            .iter()
            .map(|(value, label)| (value.clone(), label.as_str()))
            .collect();
        if select(
            ui,
            theme,
            "prompt-editor-scope",
            &mut scope,
            &pairs,
            select_w,
        ) {
            state.prompt.editor.active_scope = scope;
            state.prompt.editor.page = 1;
        }
    });
    ui.add_space(4.0);
    divider(ui, theme);
    ui.add_space(4.0);
    let projected = projected_templates(&state.prompt.prompts.templates);
    let list = editor_filtered(state, &projected);
    let total = list.len();
    let per_page = state.prompt.editor.items_per_page.max(1);
    let total_pages = total.div_ceil(per_page).max(1);
    let page = state.prompt.editor.page.clamp(1, total_pages);
    let page_items: Vec<PromptEntry> = list
        .iter()
        .skip((page - 1) * per_page)
        .take(per_page)
        .map(|entry| (*entry).clone())
        .collect();
    drop(list);
    state.prompt.editor.page = page;
    let list_height = (height - 150.0).max(160.0);
    let mut clicked_entry: Option<PromptEntry> = None;
    let mut toggle_fav: Option<String> = None;
    let mut delete_custom: Option<String> = None;
    let mut delete_template: Option<String> = None;
    let favorites: HashSet<&str> = state
        .prompt
        .prompts
        .favorites
        .iter()
        .map(String::as_str)
        .collect();
    let loading = state.prompt.dictionary_loading && state.prompt.dictionary.is_empty();
    ScrollArea::vertical()
        .id_salt("prompt-editor-list")
        .max_height(list_height)
        .show(ui, |ui| {
            ui.set_width((width - 10.0).max(120.0));
            if loading {
                muted_label(ui, theme, "加载词库中...");
                return;
            }
            if page_items.is_empty() {
                muted_label(ui, theme, "没有找到匹配的词条");
                return;
            }
            let gap = 8.0;
            let inner_w = ui.available_width();
            let cols = ((inner_w + gap) / (240.0 + gap)).floor().max(1.0) as usize;
            let card_w = ((inner_w - gap * (cols as f32 - 1.0)) / cols as f32).max(120.0);
            let mut index = 0;
            while index < page_items.len() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                    for entry in page_items.iter().skip(index).take(cols) {
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(card_w, 84.0), Sense::click());
                        let painter = ui.painter().clone();
                        let border = if resp.hovered() {
                            theme.border_strong()
                        } else {
                            theme.border()
                        };
                        rounded_rect(
                            &painter,
                            rect,
                            8,
                            theme.surface_alt(),
                            Some(Stroke::new(1.0, border)),
                        );
                        let is_custom = entry.id.starts_with("custom-");
                        let is_template = entry.id.starts_with("template-");
                        let fav = favorites.contains(entry.id.as_str());
                        let title_max = (card_w - 16.0 - 44.0).max(40.0);
                        let title = ellipsize(ui, &entry.text_en, fonts::bold(13.0), title_max);
                        painter.text(
                            egui::pos2(rect.left() + 8.0, rect.top() + 16.0),
                            egui::Align2::LEFT_CENTER,
                            title,
                            fonts::bold(13.0),
                            theme.text(),
                        );
                        let zh = if entry.text_zh.is_empty() {
                            "-"
                        } else {
                            entry.text_zh.as_str()
                        };
                        let zh_text =
                            ellipsize(ui, zh, fonts::regular(12.0), (card_w - 16.0).max(40.0));
                        painter.text(
                            egui::pos2(rect.left() + 8.0, rect.top() + 38.0),
                            egui::Align2::LEFT_CENTER,
                            zh_text,
                            fonts::regular(12.0),
                            theme.muted(),
                        );
                        let cat = if entry.category.is_empty() {
                            "未分类"
                        } else {
                            entry.category.as_str()
                        };
                        let cat_w = text_width(ui, cat, fonts::regular(10.0)) + 10.0;
                        let cat_rect = Rect::from_min_size(
                            egui::pos2(rect.left() + 8.0, rect.bottom() - 24.0),
                            Vec2::new(cat_w.min(card_w - 16.0), 18.0),
                        );
                        rounded_rect(
                            &painter,
                            cat_rect,
                            4,
                            theme.surface(),
                            Some(Stroke::new(1.0, theme.border())),
                        );
                        painter.text(
                            cat_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            ellipsize(ui, cat, fonts::regular(10.0), cat_rect.width() - 6.0),
                            fonts::regular(10.0),
                            theme.muted(),
                        );
                        let mut x = rect.right() - 8.0 - 18.0;
                        let heart_rect =
                            Rect::from_min_size(egui::pos2(x, rect.top() + 6.0), Vec2::splat(18.0));
                        if small_icon_button(
                            ui,
                            cx,
                            heart_rect,
                            "Heart",
                            if fav { theme.danger() } else { theme.muted() },
                            "收藏",
                        ) {
                            toggle_fav = Some(entry.id.clone());
                        }
                        x -= 18.0;
                        if is_custom {
                            let del_rect = Rect::from_min_size(
                                egui::pos2(x, rect.top() + 6.0),
                                Vec2::splat(18.0),
                            );
                            if small_icon_button(
                                ui,
                                cx,
                                del_rect,
                                "X",
                                theme.muted(),
                                "删除自定义词条",
                            ) {
                                delete_custom = Some(entry.id.clone());
                            }
                            x -= 18.0;
                        }
                        if is_template {
                            let del_rect = Rect::from_min_size(
                                egui::pos2(x, rect.top() + 6.0),
                                Vec2::splat(18.0),
                            );
                            if small_icon_button(ui, cx, del_rect, "X", theme.muted(), "删除模板")
                            {
                                delete_template = Some(entry.id.clone());
                            }
                        }
                        if resp.clicked() {
                            clicked_entry = Some(entry.clone());
                        }
                    }
                });
                index += cols;
            }
        });
    if let Some(entry) = clicked_entry {
        state.prompt_editor_add_part(&entry);
    }
    if let Some(id) = toggle_fav {
        state.prompt_editor_toggle_favorite(ctx, &id);
    }
    if let Some(id) = delete_custom {
        state.prompt_editor_delete_custom(ctx, &id);
    }
    if let Some(id) = delete_template {
        state.prompt_editor_delete_template(ctx, &id);
    }
    ui.add_space(4.0);
    divider(ui, theme);
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(format!("共 {total} 条结果"))
                .font(fonts::regular(12.0))
                .color(theme.muted()),
        );
        let mut per = state.prompt.editor.items_per_page;
        let per_opts: [(usize, &str); 4] = [
            (8, "8 / 页"),
            (12, "12 / 页"),
            (24, "24 / 页"),
            (48, "48 / 页"),
        ];
        if select(
            ui,
            theme,
            "prompt-editor-per-page",
            &mut per,
            &per_opts,
            132.0,
        ) {
            state.prompt.editor.items_per_page = per;
            state.prompt.editor.page = 1;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut next_page: Option<usize> = None;
            if icon_button(
                ui,
                cx,
                "ChevronsRight",
                None,
                "最后一页",
                false,
                page < total_pages,
            )
            .clicked()
            {
                next_page = Some(total_pages);
            }
            if icon_button(
                ui,
                cx,
                "ChevronRight",
                None,
                "下一页",
                false,
                page < total_pages,
            )
            .clicked()
            {
                next_page = Some(page + 1);
            }
            let count = total_pages.min(5);
            let mut pages: Vec<usize> = Vec::new();
            for i in 0..count {
                let p = if page < 3 {
                    i + 1
                } else if page > total_pages.saturating_sub(2) {
                    total_pages.saturating_sub(4).max(1) + i
                } else {
                    page - 2 + i
                };
                if p >= 1 && p <= total_pages && !pages.contains(&p) {
                    pages.push(p);
                }
            }
            for p in pages.into_iter().rev() {
                let active = p == page;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::click());
                let painter = ui.painter().clone();
                if active {
                    rounded_rect(
                        &painter,
                        rect,
                        4,
                        theme.accent_soft(),
                        Some(Stroke::new(1.0, theme.accent())),
                    );
                }
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    p.to_string(),
                    fonts::regular(12.0),
                    if active { theme.accent() } else { theme.text() },
                );
                if resp.clicked() {
                    next_page = Some(p);
                }
            }
            if icon_button(ui, cx, "ChevronLeft", None, "上一页", false, page > 1).clicked() {
                next_page = Some(page - 1);
            }
            if icon_button(ui, cx, "ChevronsLeft", None, "第一页", false, page > 1).clicked() {
                next_page = Some(1);
            }
            if let Some(p) = next_page {
                state.prompt.editor.page = p.clamp(1, total_pages);
            }
        });
    });
}

fn editor_right(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    width: f32,
    height: f32,
) {
    ui.add_space(4.0);
    let active = state.prompt.editor.active_editor;
    let half = ((width - 10.0 - 6.0) / 2.0).max(80.0);
    ui.horizontal(|ui| {
        let pos_active = active == EditorSide::Positive;
        let (fg, fill, stroke) = if pos_active {
            (
                theme.white(),
                theme.accent(),
                Some(Stroke::new(1.0, theme.accent())),
            )
        } else {
            (
                theme.text(),
                theme.surface(),
                Some(Stroke::new(1.0, theme.border())),
            )
        };
        if button_rect(
            ui,
            cx,
            half,
            34.0,
            "正向编辑区",
            None,
            fg,
            fill,
            stroke,
            13.0,
        ) {
            state.prompt.editor.active_editor = EditorSide::Positive;
        }
        let neg_active = active == EditorSide::Negative;
        let (fg, fill, stroke) = if neg_active {
            (
                theme.white(),
                theme.danger(),
                Some(Stroke::new(1.0, theme.danger())),
            )
        } else {
            (
                theme.text(),
                theme.surface(),
                Some(Stroke::new(1.0, theme.border())),
            )
        };
        if button_rect(
            ui,
            cx,
            half,
            34.0,
            "反向编辑区",
            None,
            fg,
            fill,
            stroke,
            13.0,
        ) {
            state.prompt.editor.active_editor = EditorSide::Negative;
        }
    });
    ui.add_space(6.0);
    ScrollArea::vertical()
        .id_salt("prompt-editor-right")
        .max_height((height - 46.0).max(160.0))
        .show(ui, |ui| {
            ui.set_width((width - 10.0).max(160.0));
            let side = state.prompt.editor.active_editor;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.label(
                    egui::RichText::new("基础 Prompt")
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                let translating = state.prompt.editor.translating;
                let label = if translating {
                    "翻译中..."
                } else {
                    "翻译为英文"
                };
                if button_rect(
                    ui,
                    cx,
                    84.0,
                    22.0,
                    label,
                    Some("Globe2"),
                    theme.accent(),
                    theme.accent_soft(),
                    Some(Stroke::new(1.0, theme.accent())),
                    11.0,
                ) {
                    state.prompt_editor_translate(ctx, TranslationDirection::Zh2En);
                }
                let label = if translating {
                    "翻译中..."
                } else {
                    "翻译为中文"
                };
                if button_rect(
                    ui,
                    cx,
                    84.0,
                    22.0,
                    label,
                    Some("Globe2"),
                    theme.accent(),
                    theme.accent_soft(),
                    Some(Stroke::new(1.0, theme.accent())),
                    11.0,
                ) {
                    state.prompt_editor_translate(ctx, TranslationDirection::En2Zh);
                }
                ui.label(
                    egui::RichText::new("权重:")
                        .font(fonts::regular(11.0))
                        .color(theme.muted()),
                );
                if button_rect(
                    ui,
                    cx,
                    36.0,
                    22.0,
                    "+0.1",
                    None,
                    theme.text(),
                    theme.surface_alt(),
                    Some(Stroke::new(1.0, theme.border())),
                    11.0,
                ) {
                    state.prompt_editor_adjust_weight(0.1);
                }
                if button_rect(
                    ui,
                    cx,
                    36.0,
                    22.0,
                    "-0.1",
                    None,
                    theme.text(),
                    theme.surface_alt(),
                    Some(Stroke::new(1.0, theme.border())),
                    11.0,
                ) {
                    state.prompt_editor_adjust_weight(-0.1);
                }
                if button_rect(
                    ui,
                    cx,
                    34.0,
                    22.0,
                    "清空",
                    None,
                    theme.danger(),
                    Color32::TRANSPARENT,
                    None,
                    11.0,
                ) {
                    state.prompt.editor.base_mut(side).clear();
                    state.prompt.editor.tag_blocks.translations.clear();
                }
            });
            ui.add_space(4.0);
            let textarea_id = Id::unique("prompt-editor-base");
            let mut text = state.prompt.editor.base(side).to_owned();
            let output = egui::TextEdit::multiline(&mut text)
                .id(textarea_id)
                .hint_text(
                    egui::RichText::new("可直接粘贴当前项目的 Prompt...").color(theme.muted()),
                )
                .desired_width(f32::INFINITY)
                .desired_rows(4)
                .font(fonts::mono(13.0))
                .text_color(theme.text())
                .frame(
                    egui::Frame::new()
                        .fill(theme.surface())
                        .stroke(Stroke::new(1.0, theme.border()))
                        .corner_radius(egui::CornerRadius::same(8))
                        .inner_margin(egui::Margin::same(10)),
                )
                .show(ui);
            if output.response.changed() {
                *state.prompt.editor.base_mut(side) = text.clone();
            }
            if let Some(range) = output.cursor_range {
                let (a, b) = (
                    usize::from(range.primary.index),
                    usize::from(range.secondary.index),
                );
                state.prompt.editor.cursor = Some((a.min(b), a.max(b)));
            }
            if output.response.has_focus() {
                let delta = ui.input(|i| {
                    if i.modifiers.command && i.key_pressed(egui::Key::ArrowUp) {
                        Some(0.1)
                    } else if i.modifiers.command && i.key_pressed(egui::Key::ArrowDown) {
                        Some(-0.1)
                    } else {
                        None
                    }
                });
                if let Some(delta) = delta {
                    state.prompt_editor_adjust_weight(delta);
                }
            }
            if let Some((start, end)) = state.prompt.editor.pending_selection.take() {
                set_text_selection(ctx, textarea_id, start, end);
            }
            let current = state.prompt.editor.base(side).to_owned();
            if let Some(next) =
                prompt_tag_blocks(ui, cx, state, TagBlockTarget::Editor, side, &current)
            {
                *state.prompt.editor.base_mut(side) = next;
            }
            let current = state.prompt.editor.base(side).to_owned();
            let lint_ctx = PromptLintContext::default();
            let mut expanded = state.prompt.editor.lint_expanded;
            if let Some(next) = prompt_lint_badge(
                ui,
                cx,
                &current,
                &lint_ctx,
                &mut expanded,
                Some(textarea_id),
            ) {
                *state.prompt.editor.base_mut(side) = next;
            }
            state.prompt.editor.lint_expanded = expanded;

            ui.add_space(8.0);
            egui::Frame::new()
                .fill(theme.surface())
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        egui::RichText::new("常用预设词包")
                            .font(fonts::regular(11.0))
                            .color(theme.muted()),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        let packs: &[xyz_core::prompt::PresetPack] = if side.is_positive() {
                            &POSITIVE_PRESET_PACKS
                        } else {
                            &NEGATIVE_PRESET_PACKS
                        };
                        for pack in packs {
                            if pill_button(
                                ui,
                                cx,
                                None,
                                pack.name,
                                theme.text(),
                                theme.surface_alt(),
                                theme.border(),
                            ) {
                                state.prompt_editor_apply_preset(pack.terms, side.is_positive());
                            }
                        }
                    });
                });
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("手动补充词条，支持逗号分隔")
                    .font(fonts::regular(12.0))
                    .color(theme.muted()),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let input_w = (ui.available_width() - 44.0).max(80.0);
                let mut quick = state.prompt.editor.quick_input.clone();
                let resp = text_input(
                    ui,
                    theme,
                    &mut quick,
                    "例如: masterpiece, best quality",
                    input_w,
                );
                if resp.changed() {
                    state.prompt.editor.quick_input = quick;
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    state.prompt_editor_add_manual();
                }
                if icon_button(ui, cx, "Plus", None, "添加", false, true).clicked() {
                    state.prompt_editor_add_manual();
                }
            });
            ui.add_space(8.0);
            let parts_len = state.prompt.editor.parts(side).len();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("已选词条 ({parts_len} 条)"))
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_rect(
                        ui,
                        cx,
                        34.0,
                        20.0,
                        "清空",
                        None,
                        theme.danger(),
                        Color32::TRANSPARENT,
                        None,
                        11.0,
                    ) {
                        state.prompt.editor.parts_mut(side).clear();
                    }
                    if button_rect(
                        ui,
                        cx,
                        34.0,
                        20.0,
                        "去重",
                        None,
                        theme.accent(),
                        Color32::TRANSPARENT,
                        None,
                        11.0,
                    ) {
                        state.prompt_editor_dedupe_parts(side.is_positive());
                    }
                });
            });
            ui.add_space(4.0);
            let box_w = ui.available_width();
            let parts = state.prompt.editor.parts(side).to_vec();
            let mut remove_key: Option<String> = None;
            let mut move_req: Option<(usize, bool)> = None;
            egui::Frame::new()
                .fill(theme.surface())
                .stroke(Stroke::new(1.0, theme.border_strong()))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width((box_w - 18.0).max(80.0));
                    ui.set_min_height(100.0);
                    if parts.is_empty() {
                        ui.add_space(30.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                egui::RichText::new("还没有加入词条。在左侧点击词条即可添加。")
                                    .font(fonts::regular(12.0))
                                    .color(theme.muted()),
                            );
                        });
                        return;
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        for (index, part) in parts.iter().enumerate() {
                            let text_w = text_width(ui, &part.text, fonts::regular(12.0));
                            let chip_w = (text_w + 16.0 + 22.0 + 24.0).min(box_w - 24.0);
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(chip_w, 26.0), Sense::hover());
                            let painter = ui.painter().clone();
                            rounded_rect(
                                &painter,
                                rect,
                                6,
                                theme.surface_alt(),
                                Some(Stroke::new(1.0, theme.border())),
                            );
                            let label = ellipsize(
                                ui,
                                &part.text,
                                fonts::regular(12.0),
                                (chip_w - 16.0 - 22.0 - 24.0).max(20.0),
                            );
                            painter.text(
                                egui::pos2(rect.left() + 8.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                label,
                                fonts::regular(12.0),
                                theme.text(),
                            );
                            let arrows_x = rect.right() - 24.0 - 22.0;
                            let up_rect = Rect::from_min_size(
                                egui::pos2(arrows_x, rect.top()),
                                Vec2::new(22.0, 13.0),
                            );
                            let down_rect = Rect::from_min_size(
                                egui::pos2(arrows_x, rect.top() + 13.0),
                                Vec2::new(22.0, 13.0),
                            );
                            if index > 0
                                && small_icon_button(
                                    ui,
                                    cx,
                                    up_rect,
                                    "ChevronUp",
                                    theme.muted(),
                                    "上移",
                                )
                            {
                                move_req = Some((index, true));
                            }
                            if index + 1 < parts.len()
                                && small_icon_button(
                                    ui,
                                    cx,
                                    down_rect,
                                    "ChevronDown",
                                    theme.muted(),
                                    "下移",
                                )
                            {
                                move_req = Some((index, false));
                            }
                            let x_rect = Rect::from_min_size(
                                egui::pos2(rect.right() - 24.0, rect.top()),
                                Vec2::new(24.0, 26.0),
                            );
                            if small_icon_button(ui, cx, x_rect, "X", theme.danger(), "移除") {
                                remove_key = Some(part.key.clone());
                            }
                        }
                    });
                });
            if let Some((index, up)) = move_req {
                state.prompt_editor_move_part(index, up, side.is_positive());
            }
            if let Some(key) = remove_key {
                state.prompt_editor_remove_part(&key, side.is_positive());
            }
            ui.add_space(8.0);
            let (final_pos, final_neg) = state.prompt.editor.final_prompts();
            let final_text = if side.is_positive() {
                final_pos
            } else {
                final_neg
            };
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "最终 {} Prompt",
                        if side.is_positive() {
                            "正向"
                        } else {
                            "反向"
                        }
                    ))
                    .font(fonts::regular(12.0))
                    .color(theme.muted()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_rect(
                        ui,
                        cx,
                        34.0,
                        20.0,
                        "复制",
                        None,
                        theme.accent(),
                        Color32::TRANSPARENT,
                        None,
                        11.0,
                    ) {
                        ui.ctx().copy_text(final_text.clone());
                    }
                });
            });
            ui.add_space(4.0);
            egui::Frame::new()
                .fill(theme.accent_soft())
                .stroke(Stroke::new(1.0, theme.accent()))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(96.0);
                    let shown = if final_text.is_empty() {
                        " "
                    } else {
                        final_text.as_str()
                    };
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(shown)
                                .font(fonts::mono(12.0))
                                .color(theme.text()),
                        )
                        .wrap(),
                    );
                });
            ui.add_space(8.0);
            egui::Frame::new()
                .fill(theme.surface())
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("保存模板:")
                                .font(fonts::regular(12.0))
                                .color(theme.muted()),
                        );
                        let name_w = ((ui.available_width() - 100.0) * 0.6).max(60.0);
                        let mut name = state.prompt.editor.template_name.clone();
                        if text_input(ui, theme, &mut name, "模板名称", name_w).changed() {
                            state.prompt.editor.template_name = name;
                        }
                        let mut category = state.prompt.editor.template_category.clone();
                        if text_input(ui, theme, &mut category, "分类", 80.0).changed() {
                            state.prompt.editor.template_category = category;
                        }
                    });
                    ui.add_space(4.0);
                    let enabled = !state.prompt.editor.template_name.trim().is_empty();
                    let third = ((ui.available_width() - 12.0) / 3.0).max(60.0);
                    ui.horizontal(|ui| {
                        if button_rect(
                            ui,
                            cx,
                            third,
                            28.0,
                            "存为正向",
                            None,
                            theme.accent(),
                            Color32::TRANSPARENT,
                            Some(Stroke::new(1.0, theme.accent())),
                            12.0,
                        ) && enabled
                        {
                            state.prompt_editor_save_template(ctx, TemplateKind::Positive);
                        }
                        if button_rect(
                            ui,
                            cx,
                            third,
                            28.0,
                            "存为反向",
                            None,
                            theme.danger(),
                            Color32::TRANSPARENT,
                            Some(Stroke::new(1.0, theme.danger())),
                            12.0,
                        ) && enabled
                        {
                            state.prompt_editor_save_template(ctx, TemplateKind::Negative);
                        }
                        if button_rect(
                            ui,
                            cx,
                            third,
                            28.0,
                            "存为组合",
                            None,
                            theme.accent(),
                            theme.accent_soft(),
                            Some(Stroke::new(1.0, theme.accent())),
                            12.0,
                        ) && enabled
                        {
                            state.prompt_editor_save_template(ctx, TemplateKind::Combo);
                        }
                    });
                });
            ui.add_space(8.0);
        });
}

/* ------------------------------------------------------------------ *
 * 提示词侧栏（PromptSidebar）
 * ------------------------------------------------------------------ */

enum SidebarItem {
    Entry(PromptEntry),
    Template(PromptTemplate),
}

pub fn show_sidebar(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    if !state.prompt.sidebar_open {
        return;
    }
    let theme = cx.theme.clone();
    let screen = ctx.content_rect();
    let width = 320.0_f32.min(screen.width());
    egui::Area::new(Id::unique("prompt-sidebar"))
        .order(egui::Order::Foreground)
        .fixed_pos(egui::pos2(screen.right() - width, screen.top()))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme.surface_solid())
                .stroke(Stroke::new(1.0, theme.border()))
                .inner_margin(egui::Margin::ZERO)
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.set_min_height(screen.height());
                    ui.set_max_height(screen.height());
                    sidebar_body(ui, cx, state, &theme, ctx, width, screen.height());
                });
        });
    if state.prompt.sidebar.confirm_delete.is_some() {
        sidebar_confirm(ctx, cx, state, &theme);
    }
}

fn sidebar_body(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    width: f32,
    height: f32,
) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        cx.icon(
            ui,
            "Bookmark",
            Rect::from_center_size(
                egui::pos2(ui.cursor().min.x + 9.0, ui.cursor().min.y + 10.0),
                Vec2::splat(18.0),
            ),
            theme.accent(),
        );
        ui.add_space(24.0);
        ui.label(
            egui::RichText::new("提示词仓库")
                .font(fonts::bold(15.0))
                .color(theme.text()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(6.0);
            if icon_button(ui, cx, "X", None, "关闭", false, true).clicked() {
                state.prompt.sidebar_open = false;
            }
        });
    });
    ui.add_space(8.0);
    divider(ui, theme);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        let w = (width - 24.0).max(80.0);
        let mut search = state.prompt.sidebar.search.clone();
        if text_input(ui, theme, &mut search, "搜索提示词...", w).changed() {
            state.prompt.sidebar.search = search;
            state.prompt.sidebar.page = 1;
        }
    });
    ui.add_space(8.0);
    let positive = state.current_prompt_text(true);
    let negative = state.current_prompt_text(false);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        let half = ((width - 24.0 - 8.0) / 2.0).max(80.0);
        let pos_enabled = !positive.trim().is_empty();
        let fg = if pos_enabled {
            theme.accent()
        } else {
            with_alpha_factor(theme.accent(), 0.5)
        };
        if button_rect(
            ui,
            cx,
            half,
            28.0,
            "收藏当前正向",
            Some("Plus"),
            fg,
            theme.accent_soft(),
            Some(Stroke::new(1.0, theme.accent())),
            11.0,
        ) && pos_enabled
        {
            state.prompt_sidebar_save_current(ctx, true);
        }
        let neg_enabled = !negative.trim().is_empty();
        let fg = if neg_enabled {
            theme.danger()
        } else {
            with_alpha_factor(theme.danger(), 0.5)
        };
        if button_rect(
            ui,
            cx,
            half,
            28.0,
            "收藏当前反向",
            Some("Plus"),
            fg,
            theme.danger_soft(),
            Some(Stroke::new(1.0, theme.danger())),
            11.0,
        ) && neg_enabled
        {
            state.prompt_sidebar_save_current(ctx, false);
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        let w = (width - 24.0).max(80.0);
        let label = if state.prompt.sidebar.show_add_form {
            "取消添加"
        } else {
            "手动填入提示词"
        };
        let fill = if state.prompt.sidebar.show_add_form {
            theme.surface_alt()
        } else {
            Color32::TRANSPARENT
        };
        if button_rect(
            ui,
            cx,
            w,
            28.0,
            label,
            Some("Tag"),
            theme.text(),
            fill,
            Some(Stroke::new(1.0, theme.border())),
            11.0,
        ) {
            state.prompt.sidebar.show_add_form = !state.prompt.sidebar.show_add_form;
        }
    });
    if state.prompt.sidebar.show_add_form {
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(theme.surface_alt())
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width((width - 24.0).max(80.0));
                let mut en = state.prompt.sidebar.form_en.clone();
                if text_input(
                    ui,
                    theme,
                    &mut en,
                    "英文提示词 (必填)",
                    ui.available_width(),
                )
                .changed()
                {
                    state.prompt.sidebar.form_en = en;
                }
                ui.add_space(4.0);
                let mut zh = state.prompt.sidebar.form_zh.clone();
                if text_input(ui, theme, &mut zh, "中文备注 (可选)", ui.available_width()).changed()
                {
                    state.prompt.sidebar.form_zh = zh;
                }
                ui.add_space(4.0);
                let enabled = !state.prompt.sidebar.form_en.trim().is_empty();
                let fg = if enabled {
                    theme.white()
                } else {
                    with_alpha_factor(theme.white(), 0.5)
                };
                if button_rect(
                    ui,
                    cx,
                    ui.available_width(),
                    28.0,
                    "保存到词库",
                    None,
                    fg,
                    theme.accent(),
                    None,
                    12.0,
                ) && enabled
                {
                    state.prompt_sidebar_save_manual(ctx);
                }
            });
    }
    ui.add_space(6.0);
    divider(ui, theme);
    let tab = state.prompt.sidebar.tab;
    let tabs: [(&str, &str, SidebarTab); 4] = [
        ("Heart", "收藏", SidebarTab::Favorites),
        ("Layout", "模板", SidebarTab::Templates),
        ("Clock", "最近", SidebarTab::Recents),
        ("Tag", "词库", SidebarTab::Library),
    ];
    let tab_w = width / 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
        for (icon, label, value) in tabs {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(tab_w, 52.0), Sense::click());
            let painter = ui.painter().clone();
            let active = tab == value;
            let color = if active {
                theme.accent()
            } else {
                theme.muted()
            };
            cx.icon(
                ui,
                icon,
                Rect::from_center_size(
                    egui::pos2(rect.center().x, rect.top() + 18.0),
                    Vec2::splat(16.0),
                ),
                color,
            );
            painter.text(
                egui::pos2(rect.center().x, rect.top() + 38.0),
                egui::Align2::CENTER_CENTER,
                label,
                fonts::regular(11.0),
                color,
            );
            if active {
                painter.line_segment(
                    [
                        egui::pos2(rect.left() + 8.0, rect.bottom() - 1.0),
                        egui::pos2(rect.right() - 8.0, rect.bottom() - 1.0),
                    ],
                    Stroke::new(2.0, theme.accent()),
                );
            }
            if resp.clicked() {
                state.prompt.sidebar.tab = value;
                state.prompt.sidebar.page = 1;
            }
        }
    });
    divider(ui, theme);

    // 列表
    let prompts = &state.prompt.prompts;
    let search = state.prompt.sidebar.search.trim().to_lowercase();
    let mut refs: Vec<SidebarItem> = Vec::new();
    match tab {
        SidebarTab::Templates => {
            for template in &prompts.templates {
                if !search.is_empty() {
                    let haystack = format!(
                        "{} {} {}",
                        template.name, template.positive, template.negative
                    )
                    .to_lowercase();
                    if !haystack.contains(&search) {
                        continue;
                    }
                }
                refs.push(SidebarItem::Template(template.clone()));
            }
        }
        _ => {
            let fav_set: HashSet<&str> = prompts.favorites.iter().map(String::as_str).collect();
            let rec_set: HashSet<&str> = prompts.recents.iter().map(String::as_str).collect();
            let mut entries: Vec<&PromptEntry> = prompts
                .custom_entries
                .iter()
                .chain(state.prompt.dictionary.iter())
                .filter(|entry| match tab {
                    SidebarTab::Favorites => fav_set.contains(entry.id.as_str()),
                    SidebarTab::Recents => rec_set.contains(entry.id.as_str()),
                    _ => true,
                })
                .filter(|entry| {
                    if search.is_empty() {
                        return true;
                    }
                    let haystack =
                        format!("{} {} {}", entry.text_en, entry.text_zh, entry.category)
                            .to_lowercase();
                    haystack.contains(&search)
                })
                .collect();
            if tab == SidebarTab::Recents {
                let rank: HashMap<&str, usize> = prompts
                    .recents
                    .iter()
                    .enumerate()
                    .map(|(index, id)| (id.as_str(), index))
                    .collect();
                entries.sort_by_key(|entry| rank.get(entry.id.as_str()).copied().unwrap_or(9999));
            }
            refs.extend(
                entries
                    .into_iter()
                    .map(|entry| SidebarItem::Entry(entry.clone())),
            );
        }
    }
    let total = refs.len();
    let total_pages = total.div_ceil(SIDEBAR_PAGE_SIZE).max(1);
    let page = state.prompt.sidebar.page.clamp(1, total_pages);
    let page_items: Vec<SidebarItem> = refs
        .into_iter()
        .skip((page - 1) * SIDEBAR_PAGE_SIZE)
        .take(SIDEBAR_PAGE_SIZE)
        .collect();
    state.prompt.sidebar.page = page;
    let loading = state.prompt.prompts_loading && !state.prompt.prompts.loaded;
    let mut select_text: Option<(String, bool)> = None;
    let mut delete_request: Option<(String, bool)> = None;
    let mut start_rename: Option<(String, String)> = None;
    let mut commit_rename: Option<(String, String)> = None;
    let mut cancel_rename = false;
    let mut rename_state = state.prompt.sidebar.renaming_template.clone();
    let list_height = (height - 330.0).max(120.0);
    ScrollArea::vertical()
        .id_salt("prompt-sidebar-list")
        .max_height(list_height)
        .show(ui, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.set_width((width - 24.0).max(80.0));
                    if loading {
                        ui.add_space(24.0);
                        ui.vertical_centered(|ui| {
                            muted_label(ui, theme, "加载中...");
                        });
                        return;
                    }
                    if page_items.is_empty() {
                        ui.add_space(24.0);
                        ui.vertical_centered(|ui| {
                            muted_label(
                                ui,
                                theme,
                                if search.is_empty() {
                                    "暂无数据"
                                } else {
                                    "没有找到相关内容"
                                },
                            );
                        });
                        return;
                    }
                    let card_w = (width - 24.0).max(80.0);
                    for item in &page_items {
                        let is_renaming_card = matches!(item, SidebarItem::Template(t) if rename_state.as_ref().is_some_and(|(id, _)| id == &t.id));
                        let card_h = if is_renaming_card { 108.0 } else { 92.0 };
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
                        let painter = ui.painter().clone();
                        rounded_rect(
                            &painter,
                            rect,
                            8,
                            theme.surface_alt(),
                            Some(Stroke::new(1.0, theme.border())),
                        );
                        match item {
                            SidebarItem::Entry(entry) => {
                                let title = if entry.text_zh.is_empty() {
                                    entry.text_en.as_str()
                                } else {
                                    entry.text_zh.as_str()
                                };
                                let is_custom = entry.id.starts_with("custom-");
                                let title_max = if is_custom {
                                    card_w - 20.0 - 22.0
                                } else {
                                    card_w - 20.0
                                };
                                painter.text(
                                    egui::pos2(rect.left() + 10.0, rect.top() + 16.0),
                                    egui::Align2::LEFT_CENTER,
                                    ellipsize(ui, title, fonts::bold(13.0), title_max),
                                    fonts::bold(13.0),
                                    theme.text(),
                                );
                                if is_custom {
                                    let del_rect = Rect::from_min_size(
                                        egui::pos2(rect.right() - 26.0, rect.top() + 6.0),
                                        Vec2::splat(20.0),
                                    );
                                    if small_icon_button(
                                        ui,
                                        cx,
                                        del_rect,
                                        "Trash2",
                                        theme.muted(),
                                        "删除词条",
                                    ) {
                                        delete_request = Some((entry.id.clone(), false));
                                    }
                                }
                                painter.text(
                                    egui::pos2(rect.left() + 10.0, rect.top() + 38.0),
                                    egui::Align2::LEFT_CENTER,
                                    ellipsize(ui, &entry.text_en, fonts::mono(11.0), card_w - 20.0),
                                    fonts::mono(11.0),
                                    theme.muted(),
                                );
                                let btn_w = (card_w - 20.0 - 4.0) / 2.0;
                                let btn_y = rect.bottom() - 30.0;
                                let pos_rect = Rect::from_min_size(
                                    egui::pos2(rect.left() + 10.0, btn_y),
                                    Vec2::new(btn_w, 22.0),
                                );
                                let neg_rect = Rect::from_min_size(
                                    egui::pos2(rect.left() + 10.0 + btn_w + 4.0, btn_y),
                                    Vec2::new(btn_w, 22.0),
                                );
                                if paint_button(
                                    ui,
                                    cx,
                                    pos_rect,
                                    "入正向",
                                    None,
                                    theme.accent(),
                                    theme.accent_soft(),
                                    Some(Stroke::new(1.0, theme.accent())),
                                    10.0,
                                ) {
                                    select_text = Some((entry.text_en.clone(), true));
                                }
                                if paint_button(
                                    ui,
                                    cx,
                                    neg_rect,
                                    "入反向",
                                    None,
                                    theme.danger(),
                                    theme.danger_soft(),
                                    Some(Stroke::new(1.0, theme.danger())),
                                    10.0,
                                ) {
                                    select_text = Some((entry.text_en.clone(), false));
                                }
                            }
                            SidebarItem::Template(template) => {
                                let card_painter = painter.with_clip_rect(rect);
                                let is_renaming = rename_state
                                    .as_ref()
                                    .is_some_and(|(id, _)| id == &template.id);
                                if is_renaming {
                                    let edit_rect = Rect::from_min_size(
                                        egui::pos2(rect.left() + 8.0, rect.top() + 8.0),
                                        Vec2::new((card_w - 64.0).max(60.0), 28.0),
                                    );
                                    if let Some((_, draft)) = rename_state.as_mut() {
                                        // 使用 new_child 避免 ui.put 篡改外层列表游标导致卡片重叠错位
                                        let mut edit_ui = ui.new_child(
                                            egui::UiBuilder::new()
                                                .max_rect(edit_rect)
                                                .layout(Layout::left_to_right(Align::Center)),
                                        );
                                        edit_ui.spacing_mut().interact_size.y = 24.0;
                                        let resp = edit_ui.add_sized(
                                            edit_rect.size(),
                                            egui::TextEdit::singleline(draft)
                                                .font(fonts::regular(12.0))
                                                .margin(egui::Margin::symmetric(6, 4))
                                                .align(egui::Align2::LEFT_CENTER)
                                                .hint_text("模板名称"),
                                        );
                                        if resp.lost_focus()
                                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                        {
                                            commit_rename =
                                                Some((template.id.clone(), draft.clone()));
                                        }
                                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                            cancel_rename = true;
                                        }
                                    }
                                    let ok_rect = Rect::from_min_size(
                                        egui::pos2(rect.right() - 48.0, rect.top() + 12.0),
                                        Vec2::splat(20.0),
                                    );
                                    if small_icon_button(
                                        ui,
                                        cx,
                                        ok_rect,
                                        "Check",
                                        theme.accent(),
                                        "保存名称",
                                    ) {
                                        if let Some((_, draft)) = &rename_state {
                                            commit_rename =
                                                Some((template.id.clone(), draft.clone()));
                                        }
                                    }
                                    let cancel_rect = Rect::from_min_size(
                                        egui::pos2(rect.right() - 26.0, rect.top() + 12.0),
                                        Vec2::splat(20.0),
                                    );
                                    if small_icon_button(
                                        ui,
                                        cx,
                                        cancel_rect,
                                        "X",
                                        theme.muted(),
                                        "取消",
                                    ) {
                                        cancel_rename = true;
                                    }
                                } else {
                                    card_painter.text(
                                        egui::pos2(rect.left() + 10.0, rect.top() + 16.0),
                                        egui::Align2::LEFT_CENTER,
                                        ellipsize(
                                            ui,
                                            &template.name,
                                            fonts::bold(13.0),
                                            card_w - 20.0 - 44.0,
                                        ),
                                        fonts::bold(13.0),
                                        theme.text(),
                                    );
                                    let edit_rect = Rect::from_min_size(
                                        egui::pos2(rect.right() - 48.0, rect.top() + 6.0),
                                        Vec2::splat(20.0),
                                    );
                                    if small_icon_button(
                                        ui,
                                        cx,
                                        edit_rect,
                                        "Pencil",
                                        theme.muted(),
                                        "修改名称",
                                    ) {
                                        start_rename =
                                            Some((template.id.clone(), template.name.clone()));
                                    }
                                    let del_rect = Rect::from_min_size(
                                        egui::pos2(rect.right() - 26.0, rect.top() + 6.0),
                                        Vec2::splat(20.0),
                                    );
                                    if small_icon_button(
                                        ui,
                                        cx,
                                        del_rect,
                                        "Trash2",
                                        theme.muted(),
                                        "删除模板",
                                    ) {
                                        delete_request = Some((template.id.clone(), true));
                                    }
                                }
                                let preview_y = if is_renaming {
                                    rect.top() + 54.0
                                } else {
                                    rect.top() + 38.0
                                };
                                card_painter.text(
                                    egui::pos2(rect.left() + 10.0, preview_y),
                                    egui::Align2::LEFT_CENTER,
                                    ellipsize(
                                        ui,
                                        &template.positive,
                                        fonts::mono(11.0),
                                        card_w - 20.0,
                                    ),
                                    fonts::mono(11.0),
                                    theme.muted(),
                                );
                                let has_negative = !template.negative.is_empty();
                                let count = if has_negative { 3.0 } else { 2.0 };
                                let btn_w = (card_w - 20.0 - 4.0 * (count - 1.0)) / count;
                                let btn_y = rect.bottom() - 30.0;
                                let mut x = rect.left() + 10.0;
                                let pos_rect = Rect::from_min_size(
                                    egui::pos2(x, btn_y),
                                    Vec2::new(btn_w, 22.0),
                                );
                                x += btn_w + 4.0;
                                if paint_button(
                                    ui,
                                    cx,
                                    pos_rect,
                                    "应用正向",
                                    None,
                                    theme.accent(),
                                    theme.accent_soft(),
                                    Some(Stroke::new(1.0, theme.accent())),
                                    10.0,
                                ) {
                                    select_text = Some((template.positive.clone(), true));
                                }
                                if has_negative {
                                    let neg_rect = Rect::from_min_size(
                                        egui::pos2(x, btn_y),
                                        Vec2::new(btn_w, 22.0),
                                    );
                                    x += btn_w + 4.0;
                                    if paint_button(
                                        ui,
                                        cx,
                                        neg_rect,
                                        "应用反向",
                                        None,
                                        theme.danger(),
                                        theme.danger_soft(),
                                        Some(Stroke::new(1.0, theme.danger())),
                                        10.0,
                                    ) {
                                        select_text = Some((template.negative.clone(), false));
                                    }
                                }
                                let combo_rect = Rect::from_min_size(
                                    egui::pos2(x, btn_y),
                                    Vec2::new(btn_w, 22.0),
                                );
                                if paint_button(
                                    ui,
                                    cx,
                                    combo_rect,
                                    "组合应用",
                                    None,
                                    theme.text(),
                                    theme.surface(),
                                    Some(Stroke::new(1.0, theme.border())),
                                    10.0,
                                ) {
                                    state.prompt_sidebar_select(ctx, &template.positive, true);
                                    if has_negative {
                                        state.prompt_sidebar_select(ctx, &template.negative, false);
                                    }
                                }
                            }
                        }
                        ui.add_space(8.0);
                    }
                });
            });
        });
    state.prompt.sidebar.renaming_template = rename_state;
    if let Some((id, name)) = start_rename {
        state.prompt.sidebar.renaming_template = Some((id, name));
    }
    if cancel_rename {
        state.prompt.sidebar.renaming_template = None;
    }
    if let Some((id, new_name)) = commit_rename {
        let trimmed = new_name.trim().to_owned();
        if !trimmed.is_empty() {
            if let Some(tpl) = state
                .prompt
                .prompts
                .templates
                .iter_mut()
                .find(|t| t.id == id)
            {
                tpl.name = trimmed.clone();
                state.persist_prompts(ctx);
                let now = ui.input(|i| i.time);
                state.push_toast(ToastKind::Success, "已修改模板名称", trimmed, now);
            }
        }
        state.prompt.sidebar.renaming_template = None;
    }
    if let Some((text, positive)) = select_text {
        state.prompt_sidebar_select(ctx, &text, positive);
    }
    if let Some((id, is_template)) = delete_request {
        state.prompt.sidebar.confirm_delete = Some((id, is_template));
    }
    if total_pages > 1 {
        divider(ui, theme);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            let enabled_prev = page > 1;
            let fg = if enabled_prev {
                theme.text()
            } else {
                with_alpha_factor(theme.muted(), 0.5)
            };
            if button_rect(
                ui,
                cx,
                70.0,
                24.0,
                "上一页",
                Some("ChevronLeft"),
                fg,
                theme.surface_alt(),
                Some(Stroke::new(1.0, theme.border())),
                11.0,
            ) && enabled_prev
            {
                state.prompt.sidebar.page = page - 1;
            }
            ui.label(
                egui::RichText::new(format!("{page} / {total_pages}"))
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
            let enabled_next = page < total_pages;
            let fg = if enabled_next {
                theme.text()
            } else {
                with_alpha_factor(theme.muted(), 0.5)
            };
            if button_rect(
                ui,
                cx,
                70.0,
                24.0,
                "下一页",
                Some("ChevronRight"),
                fg,
                theme.surface_alt(),
                Some(Stroke::new(1.0, theme.border())),
                11.0,
            ) && enabled_next
            {
                state.prompt.sidebar.page = page + 1;
            }
        });
        ui.add_space(6.0);
    }
}

fn sidebar_confirm(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, theme: &Theme) {
    let Some((_, is_template)) = state.prompt.sidebar.confirm_delete.clone() else {
        return;
    };
    let screen = ctx.content_rect();
    let width = 260.0;
    let pos = egui::pos2(
        screen.right() - 320.0 + (320.0 - width) / 2.0,
        screen.center().y - 90.0,
    );
    egui::Area::new(Id::unique("prompt-sidebar-confirm"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(theme.surface_solid())
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(egui::CornerRadius::same(12))
                .inner_margin(egui::Margin::same(18))
                .show(ui, |ui| {
                    ui.set_width(width - 36.0);
                    ui.vertical_centered(|ui| {
                        cx.icon(
                            ui,
                            "Trash2",
                            Rect::from_center_size(
                                egui::pos2(
                                    ui.cursor().min.x + ui.available_width() / 2.0,
                                    ui.cursor().min.y + 16.0,
                                ),
                                Vec2::splat(28.0),
                            ),
                            theme.danger(),
                        );
                        ui.add_space(36.0);
                        ui.label(
                            egui::RichText::new("确认删除")
                                .font(fonts::bold(15.0))
                                .color(theme.text()),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "确定要删除这个{}吗？此操作不可撤销。",
                                if is_template { "模板" } else { "词条" }
                            ))
                            .font(fonts::regular(12.0))
                            .color(theme.muted()),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let half = (ui.available_width() - 8.0) / 2.0;
                            if button_rect(
                                ui,
                                cx,
                                half,
                                30.0,
                                "取消",
                                None,
                                theme.text(),
                                theme.surface_alt(),
                                Some(Stroke::new(1.0, theme.border())),
                                12.0,
                            ) {
                                state.prompt.sidebar.confirm_delete = None;
                            }
                            if button_rect(
                                ui,
                                cx,
                                half,
                                30.0,
                                "确定删除",
                                None,
                                theme.white(),
                                theme.danger(),
                                None,
                                12.0,
                            ) {
                                state.prompt_sidebar_confirm_delete(ctx);
                            }
                        });
                    });
                });
        });
}

/* ------------------------------------------------------------------ *
 * 独立翻译工具（TranslationToolDialog）
 * ------------------------------------------------------------------ */

pub fn show_translation_tool(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) -> bool {
    let mut closed = false;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("translation-tool-modal"),
        "独立翻译工具",
        600.0,
        |ui, cx| {
            let theme = cx.theme.clone();
            let direction = state.prompt.translation.direction;
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(match direction {
                        TranslationDirection::Zh2En => "中文输入",
                        TranslationDirection::En2Zh => "英文输入",
                    })
                    .font(fonts::regular(13.0))
                    .color(theme.text()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let label = match direction {
                        TranslationDirection::Zh2En => "切换为 英翻中",
                        TranslationDirection::En2Zh => "切换为 中翻英",
                    };
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        label,
                        Some("ArrowRightLeft"),
                        true,
                    )
                    .clicked()
                    {
                        state.translation_tool_toggle_direction();
                    }
                });
            });
            ui.add_space(8.0);
            let mut input = state.prompt.translation.input.clone();
            let hint = match direction {
                TranslationDirection::Zh2En => "请输入要翻译的中文...",
                TranslationDirection::En2Zh => "请输入要翻译的英文...",
            };
            let output = egui::TextEdit::multiline(&mut input)
                .hint_text(egui::RichText::new(hint).color(theme.muted()))
                .desired_width(f32::INFINITY)
                .desired_rows(5)
                .font(fonts::regular(13.0))
                .text_color(theme.text())
                .frame(
                    egui::Frame::new()
                        .fill(theme.surface_alt())
                        .stroke(Stroke::new(1.0, theme.border()))
                        .corner_radius(egui::CornerRadius::same(8))
                        .inner_margin(egui::Margin::same(10)),
                )
                .show(ui);
            if output.response.changed() {
                state.prompt.translation.input = input;
            }
            ui.add_space(8.0);
            let translating = state.prompt.translation.translating;
            let enabled = !translating && !state.prompt.translation.input.trim().is_empty();
            let label = if translating {
                "翻译中..."
            } else {
                "开始翻译"
            };
            let w = ui.available_width();
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 38.0), Sense::hover());
            let fg = if enabled {
                theme.white()
            } else {
                with_alpha_factor(theme.white(), 0.6)
            };
            if paint_button(
                ui,
                cx,
                rect,
                label,
                None,
                fg,
                if enabled {
                    theme.accent()
                } else {
                    with_alpha_factor(theme.accent(), 0.5)
                },
                None,
                13.0,
            ) && enabled
            {
                state.translation_tool_translate(ctx);
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("翻译结果")
                        .font(fonts::regular(13.0))
                        .color(theme.text()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let has_output = !state.prompt.translation.output.trim().is_empty();
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "一键复制",
                        Some("Copy"),
                        has_output,
                    )
                    .clicked()
                    {
                        ui.ctx().copy_text(state.prompt.translation.output.clone());
                        let now = ui.input(|i| i.time);
                        state.push_toast(
                            ToastKind::Success,
                            "复制成功",
                            "翻译结果已复制到剪贴板",
                            now,
                        );
                    }
                });
            });
            ui.add_space(8.0);
            let mut output_text = state.prompt.translation.output.clone();
            egui::TextEdit::multiline(&mut output_text)
                .hint_text(egui::RichText::new("翻译结果将显示在这里...").color(theme.muted()))
                .desired_width(f32::INFINITY)
                .desired_rows(5)
                .interactive(false)
                .font(fonts::regular(13.0))
                .text_color(theme.text())
                .frame(
                    egui::Frame::new()
                        .fill(theme.surface())
                        .stroke(Stroke::new(1.0, theme.border()))
                        .corner_radius(egui::CornerRadius::same(8))
                        .inner_margin(egui::Margin::same(10)),
                )
                .show(ui);
        },
    );
    if outcome.closed {
        closed = true;
    }
    closed
}

/* ------------------------------------------------------------------ *
 * 通配符助手（WildcardHelper）
 * ------------------------------------------------------------------ */

pub fn show_wildcard_helper(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) -> bool {
    let mut closed = false;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("wildcard-helper-modal"),
        "动态提示词 / 通配符",
        560.0,
        |ui, cx| {
            let theme = cx.theme.clone();
            let theme = &theme;
            ui.label(
                egui::RichText::new(
                    "支持两种语法：{蓝天|星空|黄昏} 随机三选一；__styles__ 从词库抽一行。Lora 语法与动态语法可并存，提交时按 seed 展开（同 seed 可复现）。词库可直接在线编辑并落盘。",
                )
                .font(fonts::regular(12.0))
                .color(theme.muted()),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "插入多选",
                    Some("Braces"),
                    true,
                )
                .clicked()
                {
                    let side = state.prompt.editor.active_editor;
                    let base = state.prompt.editor.base_mut(side);
                    if base.is_empty() {
                        *base = "{a|b|c}".to_owned();
                    } else {
                        *base = format!("{base}, {{a|b|c}}");
                    }
                }
                let input_w = (ui.available_width() - 110.0).max(80.0);
                let mut sample = state.prompt.wildcards.sample.clone();
                if text_input(ui, theme, &mut sample, "示例提示词", input_w).changed() {
                    state.prompt.wildcards.sample = sample;
                }
                let (syntax_choices, syntax_wildcards) =
                    detect_dynamic_syntax(&state.prompt.wildcards.sample);
                let has_syntax = syntax_choices + syntax_wildcards > 0;
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "展开预览",
                    Some("Dices"),
                    has_syntax,
                )
                .clicked()
                {
                    state.wildcard_helper_reroll();
                }
            });
            if !state.prompt.wildcards.preview.is_empty() {
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(theme.surface_alt())
                    .stroke(Stroke::new(1.0, theme.border()))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(&state.prompt.wildcards.preview)
                                .font(fonts::regular(12.0))
                                .color(theme.text()),
                        );
                    });
            }
            ui.add_space(8.0);
            if state.prompt.wildcards.loading && state.prompt.wildcards.files.is_empty() {
                muted_label(ui, theme, "加载词库中…");
            }
            if let Some(err) = &state.prompt.wildcards.error {
                ui.label(
                    egui::RichText::new(err)
                        .font(fonts::regular(12.0))
                        .color(theme.danger()),
                );
            }
            let packs: Vec<(String, Vec<String>)> = state
                .wildcards
                .iter()
                .map(|(name, entries)| (name.clone(), entries.clone()))
                .collect();
            let mut start_edit: Option<String> = None;
            let mut save_clicked = false;
            let mut cancel_edit = false;
            let mut insert_text: Option<String> = None;
            let list_h = (ctx.content_rect().height() - 310.0).clamp(140.0, 420.0);
            egui::ScrollArea::vertical()
                .id_salt("wildcard-pack-list")
                .max_height(list_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (name, entries) in &packs {
                        let editing =
                            state.prompt.wildcards.editing.as_deref() == Some(name.as_str());
                        egui::Frame::new()
                            .fill(theme.surface_alt())
                            .stroke(Stroke::new(1.0, theme.border()))
                            .corner_radius(egui::CornerRadius::same(8))
                            .inner_margin(egui::Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!("__{name}__"))
                                            .font(fonts::mono(13.0))
                                            .color(theme.accent()),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!("{} 条", entries.len()))
                                            .font(fonts::regular(11.0))
                                            .color(theme.muted()),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if editing {
                                            if button_sized(
                                                ui,
                                                cx,
                                                ButtonKind::Primary,
                                                ButtonSize::Sm,
                                                "保存",
                                                Some("Save"),
                                                !state.prompt.wildcards.saving,
                                            )
                                            .clicked()
                                            {
                                                save_clicked = true;
                                            }
                                            if button_sized(
                                                ui,
                                                cx,
                                                ButtonKind::Secondary,
                                                ButtonSize::Sm,
                                                "取消",
                                                Some("X"),
                                                !state.prompt.wildcards.saving,
                                            )
                                            .clicked()
                                            {
                                                cancel_edit = true;
                                            }
                                        } else {
                                            let has_file = state
                                                .prompt
                                                .wildcards
                                                .files
                                                .iter()
                                                .any(|file| &file.name == name);
                                            if button_sized(
                                                ui,
                                                cx,
                                                ButtonKind::Secondary,
                                                ButtonSize::Sm,
                                                "编辑",
                                                Some("Pencil"),
                                                has_file,
                                            )
                                            .clicked()
                                            {
                                                start_edit = Some(name.clone());
                                            }
                                            if button_sized(
                                                ui,
                                                cx,
                                                ButtonKind::Secondary,
                                                ButtonSize::Sm,
                                                "插入",
                                                None,
                                                true,
                                            )
                                            .clicked()
                                            {
                                                insert_text = Some(format!("__{name}__"));
                                            }
                                        }
                                    });
                                });
                                ui.add_space(6.0);
                                if editing {
                                    let mut draft = state.prompt.wildcards.draft.clone();
                                    let output = egui::TextEdit::multiline(&mut draft)
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(8)
                                        .font(fonts::mono(12.0))
                                        .text_color(theme.text())
                                        .frame(
                                            egui::Frame::new()
                                                .fill(theme.surface())
                                                .stroke(Stroke::new(1.0, theme.border()))
                                                .corner_radius(egui::CornerRadius::same(6))
                                                .inner_margin(egui::Margin::same(8)),
                                        )
                                        .show(ui);
                                    if output.response.changed() {
                                        state.prompt.wildcards.draft = draft;
                                    }
                                } else {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                        for word in entries.iter().take(8) {
                                            let w =
                                                text_width(ui, word, fonts::regular(11.0)) + 16.0;
                                            let (rect, _) = ui.allocate_exact_size(
                                                Vec2::new(w, 22.0),
                                                Sense::hover(),
                                            );
                                            let painter = ui.painter().clone();
                                            rounded_rect(
                                                &painter,
                                                rect,
                                                11,
                                                theme.surface(),
                                                Some(Stroke::new(1.0, theme.border())),
                                            );
                                            painter.text(
                                                rect.center(),
                                                egui::Align2::CENTER_CENTER,
                                                ellipsize(ui, word, fonts::regular(11.0), w - 10.0),
                                                fonts::regular(11.0),
                                                theme.text(),
                                            );
                                        }
                                        if entries.len() > 8 {
                                            ui.label(
                                                egui::RichText::new("…")
                                                    .font(fonts::regular(11.0))
                                                    .color(theme.muted()),
                                            );
                                        }
                                    });
                                }
                            });
                        ui.add_space(8.0);
                    }
                });
            if let Some(name) = start_edit {
                if let Some(file) = state
                    .prompt
                    .wildcards
                    .files
                    .iter()
                    .find(|file| file.name == name)
                {
                    state.prompt.wildcards.editing = Some(name);
                    state.prompt.wildcards.draft = file.content.clone();
                }
            }
            if cancel_edit {
                state.prompt.wildcards.editing = None;
            }
            if save_clicked {
                state.wildcard_helper_save(ctx);
            }
            if let Some(text) = insert_text {
                let side = state.prompt.editor.active_editor;
                let base = state.prompt.editor.base_mut(side);
                if base.is_empty() {
                    *base = text;
                } else {
                    *base = format!("{base}, {text}");
                }
            }
        },
    );
    if outcome.closed {
        state.prompt.wildcards.open = false;
        closed = true;
    }
    closed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tabs::TabId;
    use serde_json::json;

    #[test]
    fn prompt_field_keys_match_ts_collapse_keys() {
        assert_eq!(
            PromptFieldKey::DefaultPositive.collapse_key(),
            "comfyui_prompt_collapsed:default:正向提示词"
        );
        assert_eq!(
            PromptFieldKey::DefaultNegative.collapse_key(),
            "comfyui_prompt_collapsed:default:反向提示词"
        );
        assert_eq!(
            PromptFieldKey::MultiNegative.collapse_key(),
            "comfyui_prompt_collapsed:multi:反向提示词"
        );
        assert_eq!(
            PromptFieldKey::MultiGlobal.collapse_key(),
            "comfyui_prompt_collapsed:multi:全局 prompt"
        );
        assert_eq!(
            PromptFieldKey::HighresNegative.collapse_key(),
            "comfyui_prompt_collapsed:highres:反向提示词"
        );
        assert_eq!(
            PromptFieldKey::HighresDetailer(0).collapse_key(),
            "comfyui_prompt_collapsed:highres:全图修复参数:独立正向提示词"
        );
        assert_eq!(
            PromptFieldKey::AnimaDetailer(4).collapse_key(),
            "comfyui_prompt_collapsed:anima:NSFW修复参数:独立正向提示词"
        );
        assert_eq!(
            PromptFieldKey::MultiCharacter(2).collapse_key(),
            "comfyui_prompt_collapsed:multi-workspace:角色 prompt"
        );
        // TS：反向提示词默认折叠，其余默认展开
        for key in [
            PromptFieldKey::DefaultNegative,
            PromptFieldKey::MultiNegative,
            PromptFieldKey::HighresNegative,
            PromptFieldKey::AnimaNegative,
        ] {
            assert!(key.default_collapsed(), "{key:?}");
        }
        for key in [
            PromptFieldKey::DefaultPositive,
            PromptFieldKey::HighresPositive,
            PromptFieldKey::AnimaPositive,
            PromptFieldKey::MultiGlobal,
            PromptFieldKey::AnimaDetailer(0),
            PromptFieldKey::MultiCharacter(0),
        ] {
            assert!(!key.default_collapsed(), "{key:?}");
        }
        let mut state = PromptState::default();
        assert!(state.prompt_collapsed(PromptFieldKey::AnimaNegative));
        state
            .collapsed_prompts
            .insert(PromptFieldKey::AnimaNegative.collapse_key(), false);
        assert!(!state.prompt_collapsed(PromptFieldKey::AnimaNegative));
    }

    #[test]
    fn collapsed_preview_collapses_whitespace_and_truncates() {
        assert_eq!(collapsed_preview("  a  b\n c "), "a b c");
        assert_eq!(collapsed_preview("   "), "（空）");
        let long: String = "x".repeat(130);
        let preview = collapsed_preview(&long);
        assert_eq!(preview.chars().count(), 121);
        assert!(preview.ends_with('…'));
        assert_eq!(collapsed_preview(&"y".repeat(120)), "y".repeat(120));
    }

    fn test_state() -> AppState {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let api = LocalApi::new("http://127.0.0.1:1");
        AppState::new(api, runtime.handle().clone(), false)
    }

    fn entry(
        id: &str,
        en: &str,
        zh: &str,
        source: &str,
        category: &str,
        scope: &str,
    ) -> PromptEntry {
        PromptEntry {
            id: id.to_owned(),
            source: source.to_owned(),
            category: category.to_owned(),
            subcategory: "default".to_owned(),
            scope: scope.to_owned(),
            text_en: en.to_owned(),
            text_zh: zh.to_owned(),
            search_text: None,
        }
    }

    fn seeded_state() -> AppState {
        let mut state = test_state();
        state.prompt.dictionary = Arc::new(vec![
            entry("d1", "1girl", "一个女孩", "gwliang", "人物", "normal"),
            entry("d2", "long hair", "长发", "gwliang", "头发", "normal"),
            entry("d3", "blue sky", "蓝天", "newzone", "场景", "r18"),
            entry("d4", "smile", "微笑", "newzone", "表情", "default"),
        ]);
        state
    }

    #[test]
    fn prompts_data_round_trip() {
        let value = json!({
            "success": true,
            "data": {
                "revision": 7,
                "favorites": ["custom-1"],
                "recents": ["d1", "d2"],
                "customEntries": [{"id": "custom-1", "source": "我的词库", "category": "手动添加", "subcategory": "", "scope": "default", "text_en": "hello", "text_zh": "你好"}],
                "templates": [{"id": "template-1", "name": "模板", "category": "我的模板", "positive": "a", "negative": "b"}]
            }
        });
        let data = PromptsData::from_value(&value);
        assert_eq!(data.revision, 7);
        assert_eq!(data.favorites, vec!["custom-1"]);
        assert_eq!(data.recents, vec!["d1", "d2"]);
        assert_eq!(data.custom_entries.len(), 1);
        assert_eq!(data.custom_entries[0].text_zh, "你好");
        assert_eq!(data.templates.len(), 1);
        assert_eq!(data.templates[0].negative, "b");
        let payload = data.payload();
        assert_eq!(payload["baseRevision"], 7);
        assert_eq!(payload["customEntries"][0]["text_en"], "hello");
        assert_eq!(payload["templates"][0]["name"], "模板");

        let empty = PromptsData::from_value(&json!({"success": true, "data": {}}));
        assert_eq!(empty.revision, 0);
        assert!(empty.favorites.is_empty());
    }

    #[test]
    fn editor_parts_manual_dedupe_move_remove() {
        let mut state = seeded_state();
        let first = state.prompt.dictionary[0].clone();
        state.prompt_editor_add_part(&first);
        state.prompt_editor_add_part(&first);
        assert_eq!(state.prompt.editor.positive_parts.len(), 2);
        assert_eq!(state.prompt.prompts.recents, vec!["d1"]);
        state.prompt_editor_dedupe_parts(true);
        assert_eq!(state.prompt.editor.positive_parts.len(), 1);

        state.prompt.editor.quick_input = "masterpiece, best quality，1girl".to_owned();
        state.prompt_editor_add_manual();
        assert_eq!(state.prompt.editor.positive_parts.len(), 4);
        assert!(state.prompt.editor.quick_input.is_empty());
        assert_eq!(
            state.prompt.editor.final_prompts().0,
            "1girl, masterpiece, best quality, 1girl"
        );

        state.prompt_editor_move_part(3, true, true);
        assert_eq!(state.prompt.editor.positive_parts[2].text, "1girl");
        state.prompt_editor_move_part(0, true, true);
        assert_eq!(state.prompt.editor.positive_parts[0].text, "1girl");
        let key = state.prompt.editor.positive_parts[1].key.clone();
        state.prompt_editor_remove_part(&key, true);
        assert_eq!(state.prompt.editor.positive_parts.len(), 3);

        state.prompt.editor.positive_base = "base".to_owned();
        state.prompt.editor.negative_base = "neg".to_owned();
        state.prompt.editor.negative_parts.push(EditorPart {
            key: "k".to_owned(),
            text: "bad".to_owned(),
            ..Default::default()
        });
        let (positive, negative) = state.prompt.editor.final_prompts();
        assert!(positive.starts_with("base, "));
        assert_eq!(negative, "neg, bad");
    }

    #[test]
    fn editor_preset_pack_skips_existing_terms() {
        let mut state = seeded_state();
        state.prompt.editor.positive_parts.push(EditorPart {
            key: "k".to_owned(),
            text: "Masterpiece".to_owned(),
            ..Default::default()
        });
        state.prompt_editor_apply_preset(POSITIVE_PRESET_PACKS[0].terms, true);
        let texts: Vec<&str> = state
            .prompt
            .editor
            .positive_parts
            .iter()
            .map(|part| part.text.as_str())
            .collect();
        assert_eq!(
            texts,
            [
                "Masterpiece",
                "best quality",
                "1girl",
                "detailed face",
                "soft lighting"
            ]
        );
    }

    #[test]
    fn editor_templates_view_appends_to_base() {
        let mut state = seeded_state();
        state.prompt.prompts.templates.push(PromptTemplate {
            id: "template-1".to_owned(),
            name: "人像".to_owned(),
            category: "我的模板".to_owned(),
            positive: "1girl, smile".to_owned(),
            negative: "low quality".to_owned(),
        });
        state.prompt.editor.view_mode = EditorViewMode::Templates;
        let projected = projected_templates(&state.prompt.prompts.templates);
        let list = editor_filtered(&state, &projected);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].text_zh, "人像");
        let template_entry = list[0].clone();
        state.prompt_editor_add_part(&template_entry);
        assert_eq!(state.prompt.editor.positive_base, "1girl, smile");
        assert_eq!(state.prompt.editor.negative_base, "low quality");
        assert!(state.prompt.editor.positive_parts.is_empty());
    }

    #[test]
    fn editor_facets_and_filters() {
        let mut state = seeded_state();
        let facets = editor_facets(&state);
        assert_eq!(facets.sources.len(), 2);
        assert_eq!(facets.sources[0], ("gwliang".to_owned(), 2));
        assert_eq!(facets.categories.len(), 4);
        assert_eq!(facets.scopes.len(), 3);

        state.prompt.editor.active_source = "newzone".to_owned();
        let facets = editor_facets(&state);
        assert_eq!(facets.categories.len(), 2);
        assert_eq!(facets.categories[0].0, "场景");
        let projected = projected_templates(&state.prompt.prompts.templates);
        let list = editor_filtered(&state, &projected);
        assert_eq!(list.len(), 2);
        assert!(list.iter().all(|entry| entry.source == "newzone"));

        state.prompt.editor.active_source.clear();
        state.prompt.editor.search = "LONG hair".to_owned();
        let list = editor_filtered(&state, &projected);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "d2");

        state.prompt.editor.search.clear();
        state.prompt.editor.active_scope = "r18".to_owned();
        let list = editor_filtered(&state, &projected);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "d3");

        state.prompt.editor.active_scope.clear();
        state.prompt.prompts.favorites = vec!["d4".to_owned()];
        state.prompt.editor.view_mode = EditorViewMode::Favorites;
        let list = editor_filtered(&state, &projected);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "d4");

        state.prompt.editor.view_mode = EditorViewMode::Recent;
        state.prompt.prompts.recents = vec!["d3".to_owned(), "d1".to_owned()];
        let list = editor_filtered(&state, &projected);
        let ids: Vec<&str> = list.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids, ["d3", "d1"]);
    }

    #[test]
    fn editor_save_custom_and_template_persist_in_memory() {
        let mut state = seeded_state();
        let ctx = egui::Context::default();
        state.prompt.editor.custom_form_en = " hello ".to_owned();
        state.prompt.editor.custom_form_zh = " 你好 ".to_owned();
        state.prompt_editor_save_custom(&ctx);
        assert_eq!(state.prompt.prompts.custom_entries.len(), 1);
        let saved = &state.prompt.prompts.custom_entries[0];
        assert_eq!(saved.text_en, "hello");
        assert_eq!(saved.category, "我的词库");
        assert!(saved.id.starts_with("custom-"));
        assert!(state.prompt.editor.custom_form_en.is_empty());
        assert_eq!(state.prompt.editor.custom_form_category, "我的词库");

        let id = saved.id.clone();
        state.prompt_editor_toggle_favorite(&ctx, &id);
        assert_eq!(state.prompt.prompts.favorites, vec![id.clone()]);
        state.prompt_editor_toggle_favorite(&ctx, &id);
        assert!(state.prompt.prompts.favorites.is_empty());

        state.prompt.editor.positive_base = "1girl".to_owned();
        state.prompt.editor.negative_base = "low quality".to_owned();
        state.prompt.editor.template_name = "我的组合".to_owned();
        state.prompt_editor_save_template(&ctx, TemplateKind::Combo);
        state.prompt.editor.template_name = "只正向".to_owned();
        state.prompt_editor_save_template(&ctx, TemplateKind::Positive);
        state.prompt.editor.template_name = "只反向".to_owned();
        state.prompt_editor_save_template(&ctx, TemplateKind::Negative);
        assert_eq!(state.prompt.prompts.templates.len(), 3);
        assert_eq!(state.prompt.prompts.templates[2].positive, "1girl");
        assert_eq!(state.prompt.prompts.templates[2].negative, "low quality");
        assert_eq!(state.prompt.prompts.templates[1].positive, "1girl");
        assert!(state.prompt.prompts.templates[1].negative.is_empty());
        assert!(state.prompt.prompts.templates[0].positive.is_empty());
        assert_eq!(state.prompt.prompts.templates[0].negative, "low quality");

        state.prompt_editor_delete_custom(&ctx, &id);
        assert!(state.prompt.prompts.custom_entries.is_empty());
        state.prompt_editor_delete_template(&ctx, &state.prompt.prompts.templates[0].id.clone());
        assert_eq!(state.prompt.prompts.templates.len(), 2);
    }

    #[test]
    fn editor_batch_import_parses_lines() {
        let mut state = seeded_state();
        let ctx = egui::Context::default();
        state.prompt.editor.import_text = "中文, english, 分类\n甲\t乙\n".to_owned();
        state.prompt.editor.import_open = true;
        state.prompt_editor_batch_import(&ctx);
        assert_eq!(state.prompt.prompts.custom_entries.len(), 2);
        assert_eq!(state.prompt.prompts.custom_entries[0].source, "我的词库");
        assert_eq!(state.prompt.prompts.custom_entries[0].category, "分类");
        assert_eq!(state.prompt.prompts.custom_entries[1].category, "批量导入");
        assert!(!state.prompt.editor.import_open);
        assert!(state.prompt.editor.import_text.is_empty());
    }

    #[test]
    fn sidebar_save_current_and_manual() {
        let mut state = seeded_state();
        let ctx = egui::Context::default();
        state.default_tab.params.positive_prompt = "1girl, smile".to_owned();
        state.default_tab.params.negative_prompt = "  ".to_owned();
        state.prompt_sidebar_save_current(&ctx, true);
        assert_eq!(state.prompt.prompts.custom_entries.len(), 1);
        assert_eq!(
            state.prompt.prompts.custom_entries[0].category,
            "我的正向词"
        );
        assert_eq!(
            state.prompt.prompts.custom_entries[0].text_en,
            "1girl, smile"
        );
        assert_eq!(state.prompt.prompts.favorites.len(), 1);
        assert_eq!(state.prompt.sidebar.tab, SidebarTab::Favorites);
        state.prompt_sidebar_save_current(&ctx, false);
        assert_eq!(state.prompt.prompts.custom_entries.len(), 1);

        state.prompt.sidebar.form_en = "solo".to_owned();
        state.prompt.sidebar.form_zh = "单人".to_owned();
        state.prompt.sidebar.show_add_form = true;
        state.prompt_sidebar_save_manual(&ctx);
        assert_eq!(state.prompt.prompts.custom_entries.len(), 2);
        assert_eq!(state.prompt.prompts.custom_entries[0].category, "手动添加");
        assert!(!state.prompt.sidebar.show_add_form);
        assert!(state.prompt.sidebar.form_en.is_empty());

        let id = state.prompt.prompts.custom_entries[0].id.clone();
        state.prompt.sidebar.confirm_delete = Some((id.clone(), false));
        state.prompt_sidebar_confirm_delete(&ctx);
        assert_eq!(state.prompt.prompts.custom_entries.len(), 1);
        assert!(!state.prompt.prompts.favorites.contains(&id));
    }

    #[test]
    fn sidebar_select_appends_to_active_tab() {
        let mut state = seeded_state();
        let ctx = egui::Context::default();
        state.default_tab.params.positive_prompt = "base".to_owned();
        state.default_tab.params.negative_prompt.clear();
        state.prompt_sidebar_select(&ctx, "1girl", true);
        assert_eq!(state.default_tab.params.positive_prompt, "base, 1girl");
        state.prompt_sidebar_select(&ctx, "low quality", false);
        assert_eq!(state.default_tab.params.negative_prompt, "low quality");

        state.active_tab = TabId::AnimaLibrary;
        state.anima_tab.params.base.positive_prompt = "a".to_owned();
        state.prompt_sidebar_select(&ctx, "b", true);
        assert_eq!(state.anima_tab.params.base.positive_prompt, "a, b");

        state.active_tab = TabId::Multi;
        state.multi_tab.params.summary = "g".to_owned();
        state.multi_tab.params.base.negative_prompt.clear();
        state.prompt_sidebar_select(&ctx, "x", true);
        assert_eq!(state.multi_tab.params.summary, "g, x");
        state.prompt_sidebar_select(&ctx, "neg", false);
        assert_eq!(state.multi_tab.params.base.negative_prompt, "neg");

        state.active_tab = TabId::Dataset;
        state.dataset_tab.params.mode = "sdxl".to_owned();
        state.dataset_tab.params.character_prompt = "c".to_owned();
        state.dataset_tab.params.sdxl.base.negative_prompt.clear();
        state.prompt_sidebar_select(&ctx, "d", true);
        assert_eq!(state.dataset_tab.params.character_prompt, "c, d");
        state.prompt_sidebar_select(&ctx, "n", false);
        assert_eq!(state.dataset_tab.params.sdxl.base.negative_prompt, "n");

        assert_eq!(state.current_prompt_text(true), "c, d");
        assert_eq!(state.current_prompt_text(false), "n");
    }

    #[test]
    fn editor_apply_appends_with_comma_rules() {
        let mut state = seeded_state();
        let ctx = egui::Context::default();
        state.default_tab.params.positive_prompt = "base,".to_owned();
        state.default_tab.params.negative_prompt.clear();
        state.prompt.editor.positive_base = "1girl".to_owned();
        state.prompt.editor.negative_base = "bad".to_owned();
        state.prompt_editor_apply(&ctx);
        assert_eq!(state.default_tab.params.positive_prompt, "base, 1girl");
        assert_eq!(state.default_tab.params.negative_prompt, "bad");
        state.prompt_editor_apply(&ctx);
        assert_eq!(
            state.default_tab.params.positive_prompt,
            "base, 1girl, 1girl"
        );

        state.active_tab = TabId::Multi;
        state.multi_tab.params.summary.clear();
        state.multi_tab.params.base.negative_prompt.clear();
        state.prompt.editor.positive_base = "g".to_owned();
        state.prompt.editor.negative_base = String::new();
        state.prompt_editor_apply(&ctx);
        assert_eq!(state.multi_tab.params.summary, "g");
        assert!(state.multi_tab.params.base.negative_prompt.is_empty());
    }

    #[test]
    fn editor_adjust_weight_uses_cursor_and_sets_selection() {
        let mut state = seeded_state();
        state.prompt.editor.positive_base = "(a, b), c".to_owned();
        state.prompt.editor.cursor = Some((1, 1));
        state.prompt_editor_adjust_weight(0.1);
        assert_eq!(state.prompt.editor.positive_base, "(a:1.2), (b:1.1), c");
        assert_eq!(state.prompt.editor.pending_selection, Some((0, 16)));

        state.prompt.editor.positive_base = "中文, (best quality:1.2)".to_owned();
        state.prompt.editor.cursor = Some((8, 8));
        state.prompt_editor_adjust_weight(0.1);
        assert_eq!(
            state.prompt.editor.positive_base,
            "中文, (best quality:1.3)"
        );
    }

    #[test]
    fn char_byte_conversion_handles_multibyte() {
        let text = "中文, abc";
        assert_eq!(char_to_byte(text, 0), 0);
        assert_eq!(char_to_byte(text, 2), 6);
        assert_eq!(char_to_byte(text, 3), 7);
        assert_eq!(char_to_byte(text, 99), text.len());
        assert_eq!(byte_to_char(text, 6), 2);
        assert_eq!(byte_to_char(text, 7), 3);
        assert_eq!(byte_to_char(text, 0), 0);
    }

    #[test]
    fn translation_tool_toggle_swaps_output_into_input() {
        let mut state = seeded_state();
        state.prompt.translation.input = "你好".to_owned();
        state.prompt.translation.output = "hello".to_owned();
        assert_eq!(
            state.prompt.translation.direction,
            TranslationDirection::Zh2En
        );
        state.translation_tool_toggle_direction();
        assert_eq!(
            state.prompt.translation.direction,
            TranslationDirection::En2Zh
        );
        assert_eq!(state.prompt.translation.input, "hello");
        assert!(state.prompt.translation.output.is_empty());
        state.translation_tool_toggle_direction();
        assert_eq!(
            state.prompt.translation.direction,
            TranslationDirection::Zh2En
        );
        assert_eq!(state.prompt.translation.input, "hello");
    }

    #[test]
    fn translate_text_blocking_hits_local_dictionary() {
        let api = LocalApi::new("http://127.0.0.1:1");
        let dictionary = Arc::new(vec![
            entry("d1", "1girl", "一个女孩", "gwliang", "人物", "normal"),
            entry("d2", "solo", "", "gwliang", "人物", "normal"),
        ]);
        let settings = TranslationSettings::default();
        assert_eq!(
            translate_text_blocking(
                &api,
                &dictionary,
                " 1GIRL ",
                &settings,
                TranslationDirection::En2Zh
            )
            .unwrap(),
            "一个女孩"
        );
        assert_eq!(
            translate_text_blocking(
                &api,
                &dictionary,
                "一个女孩",
                &settings,
                TranslationDirection::Zh2En
            )
            .unwrap(),
            "1girl"
        );
        assert_eq!(
            translate_text_blocking(
                &api,
                &dictionary,
                "   ",
                &settings,
                TranslationDirection::Zh2En
            )
            .unwrap(),
            "   "
        );
    }

    #[test]
    fn translation_events_update_state() {
        let mut state = seeded_state();
        let ctx = egui::Context::default();
        state.prompt.translation.translating = true;
        state.handle_event(
            &ctx,
            AppEvent::TranslationDone {
                target: TranslationTarget::Tool,
                result: Ok("hello".to_owned()),
            },
            1.0,
        );
        assert!(!state.prompt.translation.translating);
        assert_eq!(state.prompt.translation.output, "hello");

        state.prompt.editor.translating = true;
        state.handle_event(
            &ctx,
            AppEvent::TranslationDone {
                target: TranslationTarget::EditorBase(EditorSide::Negative),
                result: Ok("low quality".to_owned()),
            },
            1.0,
        );
        assert!(!state.prompt.editor.translating);
        assert_eq!(state.prompt.editor.negative_base, "low quality");

        state.prompt.editor.tag_blocks.translating.insert(2);
        state.handle_event(
            &ctx,
            AppEvent::TranslationDone {
                target: TranslationTarget::TagBlock {
                    target: TagBlockTarget::Editor,
                    side: EditorSide::Positive,
                    index: 2,
                },
                result: Ok("长发".to_owned()),
            },
            1.0,
        );
        assert!(!state.prompt.editor.tag_blocks.translating.contains(&2));
        assert_eq!(
            state
                .prompt
                .editor
                .tag_blocks
                .translations
                .get(&2)
                .map(String::as_str),
            Some("长发")
        );

        state.handle_event(
            &ctx,
            AppEvent::TranslationDone {
                target: TranslationTarget::Tool,
                result: Err("翻译失败 (mymemory): boom".to_owned()),
            },
            2.0,
        );
        let record = state.notification_log.first().unwrap();
        assert_eq!(record.title, "翻译失败");
        assert_eq!(record.message, "翻译失败 (mymemory): boom");
    }

    #[test]
    fn prompt_events_update_dictionary_and_prompts() {
        let mut state = seeded_state();
        let ctx = egui::Context::default();
        state.prompt.dictionary_loading = true;
        state.handle_event(
            &ctx,
            AppEvent::PromptDictionary(Ok(vec![entry("x", "a", "甲", "s", "c", "default")])),
            1.0,
        );
        assert!(!state.prompt.dictionary_loading);
        assert_eq!(state.prompt.dictionary.len(), 1);
        assert!(state.prompt.dictionary_error.is_none());

        state.prompt.dictionary_loading = true;
        state.handle_event(
            &ctx,
            AppEvent::PromptDictionary(Err("boom".to_owned())),
            1.0,
        );
        assert_eq!(state.prompt.dictionary_error.as_deref(), Some("boom"));
        assert_eq!(state.prompt.editor.error.as_deref(), Some("boom"));

        state.prompt.prompts_loading = true;
        state.handle_event(
            &ctx,
            AppEvent::PromptsLoaded(Ok(PromptsData {
                favorites: vec!["f".to_owned()],
                revision: 3,
                loaded: true,
                ..Default::default()
            })),
            1.0,
        );
        assert!(!state.prompt.prompts_loading);
        assert_eq!(state.prompt.prompts.revision, 3);
        assert_eq!(state.prompt.prompts.favorites, vec!["f"]);

        state.handle_event(&ctx, AppEvent::PromptsSaved(Ok(4)), 1.0);
        assert_eq!(state.prompt.prompts.revision, 4);

        state.prompt.editor.importing_network = true;
        state.prompt.editor.import_url = "https://example.com/a.json".to_owned();
        state.handle_event(
            &ctx,
            AppEvent::PromptImportDone(Ok(vec![entry(
                "n1",
                "net",
                "网",
                "网络导入",
                "未分类",
                "default",
            )])),
            1.0,
        );
        assert!(!state.prompt.editor.importing_network);
        assert_eq!(state.prompt.prompts.custom_entries.len(), 1);
        assert!(state.prompt.editor.import_url.is_empty());
    }

    #[test]
    fn wildcard_events_refresh_registry_and_files() {
        let mut state = seeded_state();
        let ctx = egui::Context::default();
        state.prompt.wildcards.loading = true;
        state.handle_event(
            &ctx,
            AppEvent::WildcardFiles(Ok(vec![WildcardFile {
                name: "styles".to_owned(),
                content: "# c\noil painting\nwatercolor\noil painting\n".to_owned(),
                missing: false,
                revision: 2,
            }])),
            1.0,
        );
        assert!(!state.prompt.wildcards.loading);
        assert_eq!(
            state.wildcards.get("styles").cloned().unwrap_or_default(),
            vec!["oil painting".to_owned(), "watercolor".to_owned()]
        );
        assert_eq!(state.prompt.wildcards.files.len(), 1);

        state.prompt.wildcards.editing = Some("styles".to_owned());
        state.prompt.wildcards.draft = "new line\n".to_owned();
        state.prompt.wildcards.saving = true;
        state.handle_event(
            &ctx,
            AppEvent::WildcardSaved {
                name: "styles".to_owned(),
                result: Ok(3),
            },
            1.0,
        );
        assert!(!state.prompt.wildcards.saving);
        assert!(state.prompt.wildcards.editing.is_none());
        assert_eq!(state.prompt.wildcards.files[0].revision, 3);
        assert_eq!(state.prompt.wildcards.files[0].content, "new line\n");
        let record = state.notification_log.first().unwrap();
        assert_eq!(record.title, "词库已保存");

        state.handle_event(
            &ctx,
            AppEvent::WildcardSaved {
                name: "styles".to_owned(),
                result: Err(WildcardSaveError::Conflict(
                    "词库已在其它窗口被修改".to_owned(),
                )),
            },
            2.0,
        );
        let record = state.notification_log.first().unwrap();
        assert_eq!(record.title, "词库已被其它窗口修改");
    }

    #[test]
    fn open_editor_resets_edit_state() {
        let mut state = seeded_state();
        let ctx = egui::Context::default();
        state.prompt.editor.positive_base = "old".to_owned();
        state.prompt.editor.positive_parts.push(EditorPart {
            key: "k".to_owned(),
            text: "x".to_owned(),
            ..Default::default()
        });
        state
            .prompt
            .editor
            .tag_blocks
            .translations
            .insert(0, "旧".to_owned());
        state.open_prompt_editor(&ctx);
        assert!(state.prompt.editor.positive_base.is_empty());
        assert!(state.prompt.editor.positive_parts.is_empty());
        assert!(state.prompt.editor.tag_blocks.translations.is_empty());
        assert!(state.prompt.prompts_loading);
    }

    #[test]
    fn dictionary_memory_footprint_within_budget() {
        let path = "../../assets/dist/data/prompt-library/all_prompts_merged.cleaned.json";
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        let mut entries: Vec<PromptEntry> = serde_json::from_str(&text).unwrap();
        strip_dictionary_search_text(&mut entries);
        assert!(
            entries.len() >= 55_000,
            "expected unified Obsidian KB (>=55k entries), got {}",
            entries.len()
        );
        let neg_count = entries
            .iter()
            .filter(|e| e.scope == "negative_default")
            .count();
        let r18_count = entries.iter().filter(|e| e.scope == "r18").count();
        assert!(neg_count > 0, "expected negative_default scope tags");
        assert!(r18_count > 0, "expected r18 scope tags");
        assert!(
            entries.iter().all(|e| !e.text_en.trim().is_empty()),
            "dictionary must not contain empty text_en entries"
        );
        assert!(
            entries.iter().all(|e| e.category != "Emoji表情"),
            "default dictionary must exclude Emoji表情 (renders as tofu without emoji font)"
        );
        let mut bytes = entries.capacity() * std::mem::size_of::<PromptEntry>();
        for entry in &entries {
            bytes += entry.id.capacity()
                + entry.source.capacity()
                + entry.category.capacity()
                + entry.subcategory.capacity()
                + entry.scope.capacity()
                + entry.text_en.capacity()
                + entry.text_zh.capacity()
                + entry
                    .search_text
                    .as_ref()
                    .map(|s| s.capacity())
                    .unwrap_or(0);
        }
        let mb = bytes as f64 / (1024.0 * 1024.0);
        eprintln!(
            "dictionary memory: {mb:.2} MB ({} entries, r18={r18_count}, neg={neg_count})",
            entries.len()
        );
        assert!(
            (10.0..=32.0).contains(&mb),
            "dictionary memory {mb:.2} MB out of 10-32 MB budget"
        );
    }

    #[test]
    fn sidebar_toggle_flips_open_flag() {
        let mut state = seeded_state();
        let ctx = egui::Context::default();
        assert!(!state.prompt.sidebar_open);
        state.toggle_prompt_sidebar(&ctx);
        assert!(state.prompt.sidebar_open);
        state.toggle_prompt_sidebar(&ctx);
        assert!(!state.prompt.sidebar_open);
    }

    #[test]
    fn tag_block_translations_are_per_target() {
        let mut state = seeded_state();
        let ctx = egui::Context::default();
        state
            .prompt
            .tab_tag_blocks
            .entry(TagBlockTarget::HighresPositive)
            .or_default()
            .translating
            .insert(1);
        state.handle_event(
            &ctx,
            AppEvent::TranslationDone {
                target: TranslationTarget::TagBlock {
                    target: TagBlockTarget::HighresPositive,
                    side: EditorSide::Positive,
                    index: 1,
                },
                result: Ok("长发".to_owned()),
            },
            1.0,
        );
        let highres = state
            .prompt
            .tab_tag_blocks
            .get(&TagBlockTarget::HighresPositive)
            .unwrap();
        assert!(!highres.translating.contains(&1));
        assert_eq!(
            highres.translations.get(&1).map(String::as_str),
            Some("长发")
        );
        assert!(!state
            .prompt
            .tab_tag_blocks
            .contains_key(&TagBlockTarget::Default));

        state
            .prompt
            .set_lint_expanded(TagBlockTarget::AnimaPositive, true);
        assert!(state.prompt.lint_expanded(TagBlockTarget::AnimaPositive));
        assert!(!state.prompt.lint_expanded(TagBlockTarget::Default));
        state
            .prompt
            .set_lint_expanded(TagBlockTarget::AnimaPositive, false);
        assert!(!state.prompt.lint_expanded(TagBlockTarget::AnimaPositive));
    }
}
