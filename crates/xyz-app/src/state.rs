//! 应用状态：主题库、页签、侧栏、toast、连接、ui-state 持久化、壁纸加载、窗口外观。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use egui::{ColorImage, Context};
use serde_json::{json, Map, Value};
use xyz_media::decode_image;
use xyz_media::TextureCache;
use xyz_platform::dwm::{self, Appearance};
use xyz_ui::glass::{self, WallpaperTexture, WallpaperTone};
use xyz_ui::theme::{self, CaptionMode, Rgba, ThemeDefinition, ThemeLibraryState};
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{ToastKind, ToastStack};

use crate::api::{spawn_task, LocalApi};
use crate::generation::{self, GenEvent, JobResult, Options};
use crate::modals::{
    self, LauncherForm, LauncherTool, ModalsState, NotifierSettings, NOTIFIER_KEY, WELCOME_KEY,
};
use crate::screens::anima::{self as anima_screen, AnimaTabState, ANIMA_PARAMS_KEY};
use crate::screens::anima_library::{
    AnimaDataPayload, AnimaGachaOutcome, AnimaLibraryState, ANIMA_COMPOSER_KEY, ANIMA_DANBOORU_KEY,
    ANIMA_FAVORITES_KEY, ANIMA_GACHA_KEY, ANIMA_GALLERY_KEY, WORKBENCH_KEY,
};
use crate::screens::dataset::{DatasetTabState, DATASET_PARAMS_KEY, DATASET_RUN_KEY};
use crate::screens::default::DefaultTabState;
use crate::screens::highres::{self as highres_screen, HighresTabState, HIGHRES_PARAMS_KEY};
use crate::screens::lora::{
    ExtractOutcome, LoraListPayload, LoraTabState, PullOneOutcome, LORA_SIDEBAR_COLLAPSED_KEY,
};
use crate::screens::moss::{MossTabState, MOSS_PARAMS_KEY};
use crate::screens::multi::{self as multi_screen, MultiTabState, MULTI_PARAMS_KEY};
use crate::screens::noobai::{self as noobai_screen, NoobaiState};
use crate::screens::notes::{self, NoteItem, NotesSaveOutcome, NotesState};
use crate::screens::prompt::{
    PromptFieldKey, PromptState, PromptsData, TagBlockTarget, TranslationTarget, WildcardFile,
    WildcardSaveError,
};
use crate::screens::tagging::{
    self as tagging_screen, FolderBrowseData, MobileInfo, MobileTask, QrMatrix, TaggingJob,
    TaggingJobKind, TaggingTabState, CL_BATCH_PARAMS_KEY, CL_SINGLE_PARAMS_KEY, WD14_PARAMS_KEY,
    WD14_TAB_KEY, WD_BATCH_PARAMS_KEY, WD_TAGS_KEY,
};
use crate::screens::text::{self as text_screen, HwStroke, TextTabState};
use crate::screens::wardrobe::{self as wardrobe_screen, WardrobeState};
use crate::screens::wheel::{self as wheel_screen, WheelState, WHEEL_STATE_KEY};
use crate::screens::workbench::{WorkbenchConfirm, WARDROBE_STATE_KEY};
use crate::screens::xyz::{
    self as xyz_screen, XyzQueueState, XyzReviewOutcome, XyzRunItem, XyzStatus, XyzTabState,
    XYZ_AXES_KEY, XYZ_TARGET_KEY,
};
use crate::tabs::TabId;
use crate::theme_panel::ThemePanelState;
use xyz_core::lora_manager::{LoraExampleMedia, LoraManagerSettings};
use xyz_core::prompt::PromptEntry;
use xyz_core::tagging::{append_prompt_text, split_tags};
use xyz_core::watermark::{normalize_watermark_auto, normalize_watermark_params, WatermarkParams};
use xyz_core::wheel::PromptRecord;
use xyz_core::xyz::{build_xyz_combinations, template_label, XyzAxis, XyzCombination, XyzLoraRef};

pub const KEY_ACTIVE_TAB: &str = "comfyui_active_tab";
pub const KEY_SIDEBAR_COLLAPSED: &str = "comfyui_xyz_sidebar_collapsed";
pub const KEY_SIDEBAR_GROUPS: &str = "comfyui_sidebar_groups";
pub const KEY_WATERMARK_AUTO: &str = "comfyui_xyz_watermark_auto";
pub const KEY_WATERMARK_PARAMS: &str = "comfyui_xyz_watermark_params";
pub const KEY_WELCOME_SEEN: &str = "comfyui_xyz_welcome_seen";
pub const KEY_WINDOW_APPEARANCE: &str = "comfyui_xyz_window_appearance";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionStatus {
    Checking,
    Online,
    Offline,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionInfo {
    pub status: ConnectionStatus,
    pub version: Option<String>,
    pub message: Option<String>,
}

impl Default for ConnectionInfo {
    fn default() -> Self {
        Self {
            status: ConnectionStatus::Checking,
            version: None,
            message: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VramInfo {
    pub name: String,
    pub total: u64,
    pub free: u64,
}

impl VramInfo {
    pub fn tight(&self) -> bool {
        self.total > 0 && (self.free as f64 / self.total as f64) < 0.15
    }

    pub fn free_gb(&self) -> f64 {
        self.free as f64 / 1024.0 / 1024.0 / 1024.0
    }

    pub fn total_gb(&self) -> f64 {
        self.total as f64 / 1024.0 / 1024.0 / 1024.0
    }
}

#[derive(Debug, Clone, Default)]
pub struct BatchProgress {
    pub label: String,
    pub current: usize,
    pub total: usize,
    pub item_label: String,
}

#[derive(Debug, Clone)]
pub struct ProgressState {
    pub running: bool,
    pub value: f64,
    pub max: f64,
    pub node: Option<String>,
    pub label: String,
    pub prompt_id: Option<String>,
    pub batch: Option<BatchProgress>,
}

impl Default for ProgressState {
    fn default() -> Self {
        Self {
            running: false,
            value: 0.0,
            max: 0.0,
            node: None,
            label: String::new(),
            prompt_id: None,
            batch: None,
        }
    }
}

impl ProgressState {
    pub fn percent(&self) -> f64 {
        if self.max > 0.0 {
            (self.value / self.max * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        }
    }

    pub fn visible(&self) -> bool {
        self.running || self.label == "完成" || self.batch.is_some()
    }
}

pub enum AppEvent {
    UiState(Result<Value, String>),
    UiStateSaved(Result<Value, String>),
    Connection(ConnectionInfo),
    Vram(Option<VramInfo>),
    Wallpaper {
        url: String,
        blur: bool,
        result: Result<ColorImage, String>,
    },
    Toast(ToastKind, String, String),
    Gen(GenEvent),
    Options(Box<Options>),
    MossEditorial(crate::screens::moss_editorial::MossEditorialEvent),
    Image {
        key: String,
        result: Result<ColorImage, String>,
    },
    ReferenceUploaded {
        target: String,
        result: Result<String, String>,
    },
    Wildcards(BTreeMap<String, Vec<String>>),
    NotesLoaded(Result<Value, String>),
    NotesSaved {
        silent: bool,
        edit_seq: u64,
        outcome: NotesSaveOutcome,
    },
    NoteImage(Result<String, String>),
    WheelLibrary(Result<Vec<PromptRecord>, String>),
    WallpaperUploaded(Result<String, String>),
    LauncherTools(Result<Vec<LauncherTool>, String>),
    LauncherSaved(Result<(), String>),
    LauncherDeleted(Result<(), String>),
    LauncherRan {
        name: String,
        result: Result<(), String>,
    },
    LauncherIcon(Result<String, String>),
    NoobaiService(Result<String, String>),
    Noobai {
        key: String,
        result: Result<Value, String>,
    },
    HandwritingUploaded {
        result: Result<(String, String), String>,
        drawn: (i64, i64),
    },
    HandwritingBase(Result<Vec<u8>, String>),
    WatermarkBaked {
        key: String,
        result: Result<(String, String), String>,
    },
    WatermarkSource {
        source: String,
        result: Result<ColorImage, String>,
    },
    WatermarkPreview {
        key: String,
        result: Result<ColorImage, String>,
    },
    XyzLibrary(Result<Vec<String>, String>),
    XyzReviewProgress {
        done: usize,
        total: usize,
    },
    XyzReviewDone(Result<XyzReviewOutcome, String>),
    TaggingUploaded {
        kind: TaggingJobKind,
        result: Result<String, String>,
    },
    MobileTasks(Result<Vec<MobileTask>, String>),
    MobileInfo(Result<MobileInfo, String>),
    MobileTaskDeleted(Result<(), String>),
    MobileTasksCleared(Result<(), String>),
    FolderBrowse {
        key: String,
        result: Result<FolderBrowseData, String>,
    },
    LoraList {
        model_type: String,
        append: bool,
        reload_facets: bool,
        result: Result<LoraListPayload, String>,
    },
    LoraExampleFiles {
        result: Result<HashMap<String, Vec<LoraExampleMedia>>, String>,
    },
    LoraExampleInfo {
        status: Result<xyz_core::lora_manager::ExampleImagesStatus, String>,
        pending: Result<xyz_core::lora_manager::ExampleImagesPending, String>,
    },
    LoraExampleStatus(Result<xyz_core::lora_manager::ExampleImagesStatus, String>),
    LoraDetailLoaded {
        file_path: String,
        metadata: Result<Option<Value>, String>,
        local_files: Vec<LoraExampleMedia>,
        recipes: Result<Vec<Value>, String>,
        resolved_path: Option<String>,
        resolved_sha: Option<String>,
    },
    LoraRecipes {
        file_path: String,
        result: Result<Vec<Value>, String>,
    },
    LoraTriggerRead {
        key: String,
        result: Result<Vec<String>, String>,
    },
    LoraTriggerExtracted {
        key: String,
        file_path: String,
        result: Result<ExtractOutcome, String>,
    },
    LoraTriggerSaved {
        key: String,
        file_path: String,
        words: Vec<String>,
        result: Result<(), String>,
    },
    LoraRecipeSyntax {
        recipe_id: String,
        title: String,
        result: Result<String, String>,
    },
    LoraRenamed {
        file_path: String,
        result: Result<(), String>,
    },
    LoraPullAll(Result<xyz_core::lora_manager::ExampleImagesStatus, String>),
    LoraPullOne {
        hash: String,
        file_path: String,
        result: Result<PullOneOutcome, String>,
    },
    LoraSettingsLoaded(Result<LoraManagerSettings, String>),
    LoraSettingsSaved {
        result: Result<LoraManagerSettings, String>,
        translation: xyz_core::translation::TranslationSettings,
    },
    AnimaData {
        kind: xyz_core::anima_library::AnimaDataKind,
        result: Result<AnimaDataPayload, String>,
    },
    AnimaGachaDone(Result<Box<AnimaGachaOutcome>, String>),
    AnimaDanbooruDone(Result<xyz_core::anima_library::DanbooruSnapshot, String>),
    AnimaDanbooruUploaded(Result<String, String>),
    DatasetCaptionDone(Result<(), String>),
    DatasetRecovered(Vec<(String, Vec<xyz_core::dataset::DatasetFile>)>),
    DatasetImageService(Result<String, String>),
    DatasetReferenceUploaded(Result<String, String>),
    PromptDictionary(Result<Vec<PromptEntry>, String>),
    PromptsLoaded(Result<PromptsData, String>),
    PromptsSaved(Result<i64, String>),
    TranslationDone {
        target: TranslationTarget,
        result: Result<String, String>,
    },
    WildcardFiles(Result<Vec<WildcardFile>, String>),
    WildcardSaved {
        name: String,
        result: Result<i64, WildcardSaveError>,
    },
    PromptImportDone(Result<Vec<PromptEntry>, String>),
    WardrobeData(Result<Box<xyz_core::wardrobe::WardrobeData>, String>),
    WardrobeThumb {
        key: String,
        result: Result<ColorImage, String>,
    },
    WardrobeImageService(Result<String, String>),
    QueuePanel(Result<Value, String>),
    QueueAction {
        message: String,
        result: Result<Value, String>,
    },
}

/// 任务队列面板状态（`QueuePanel.tsx`：4s 轮询 `/api/queue`，运行中 / 等待中，移除 pending、清空等待队列）。
#[derive(Debug, Clone, Default)]
pub struct QueuePanelState {
    pub loading: bool,
    pub busy: bool,
    pub running: Vec<(String, i64)>,
    pub pending: Vec<(String, i64)>,
    pub last_poll: f64,
    pub loaded: bool,
}

#[derive(Debug, Clone)]
pub struct NotificationRecord {
    pub kind: ToastKind,
    pub title: String,
    pub message: String,
}

/// 自动水印烙入状态（不持久化：每次启动按当前参数重新烘焙）。
#[derive(Debug, Clone, Default)]
pub struct WatermarkBakeState {
    pub pending_key: Option<String>,
    pub pending_since: f64,
    pub uploading: bool,
    pub baked_key: Option<String>,
}

/// 文字水印弹窗状态（灯箱入口，手动对单张图操作）。
pub struct WatermarkModalState {
    pub source: String,
    pub base: Option<ColorImage>,
    pub loading: bool,
    pub error: Option<String>,
    pub preview: Option<egui::TextureHandle>,
    pub preview_key: Option<String>,
    pub rendering: bool,
    pub pending_key: Option<String>,
    pub pending_since: f64,
}

pub struct AppState {
    pub api: LocalApi,
    pub runtime: tokio::runtime::Handle,
    pub tx: Sender<AppEvent>,
    pub rx: Receiver<AppEvent>,
    pub theme_library: ThemeLibraryState,
    pub theme: Arc<Theme>,
    pub wallpaper: Option<WallpaperTexture>,
    pub wallpaper_url: String,
    pub wallpaper_blur: bool,
    pub wallpaper_loading: bool,
    pub wallpaper_tint: Option<Rgba>,
    pub wallpaper_tone: Option<WallpaperTone>,
    pub active_tab: TabId,
    pub sidebar_collapsed: bool,
    pub folded_groups: Vec<String>,
    pub toasts: ToastStack,
    pub connection: ConnectionInfo,
    pub vram: Option<VramInfo>,
    pub progress: ProgressState,
    pub ui_state_loaded: bool,
    pub ui_state_load_failed: bool,
    pub pending_writes: Map<String, Value>,
    pub last_write_flush: f64,
    pub welcome_seen: bool,
    pub watermark_auto: bool,
    pub watermark_params: WatermarkParams,
    pub watermark_baked: bool,
    pub watermark_bake: WatermarkBakeState,
    pub watermark_modal: Option<WatermarkModalState>,
    pub hwnd: isize,
    pub last_appearance: Option<Appearance>,
    pub default_tab: DefaultTabState,
    pub results: Vec<JobResult>,
    pub preview: Option<egui::TextureHandle>,
    pub textures: TextureCache,
    pub pending_images: HashSet<String>,
    pub failed_images: HashSet<String>,
    pub lightbox: Option<String>,
    pub wildcards: BTreeMap<String, Vec<String>>,
    pub notes: NotesState,
    pub wheel: WheelState,
    pub theme_panel: ThemePanelState,
    pub highres_tab: HighresTabState,
    pub multi_tab: MultiTabState,
    pub anima_tab: AnimaTabState,
    pub moss_tab: MossTabState,
    pub xyz_tab: XyzTabState,
    pub xyz_queue: XyzQueueState,
    pub tagging_tab: TaggingTabState,
    pub lora_tab: LoraTabState,
    pub anima_library: AnimaLibraryState,
    pub workbench: xyz_core::anima_library::AnimaComposerState,
    pub workbench_confirm: Option<WorkbenchConfirm>,
    pub wardrobe_state: Option<Value>,
    pub wardrobe: WardrobeState,
    pub queue_panel: QueuePanelState,
    pub dataset_tab: DatasetTabState,
    pub prompt: PromptState,
    pub noobai: NoobaiState,
    pub text_tab: TextTabState,
    pub modals: ModalsState,
    pub notification_log: Vec<NotificationRecord>,
    pub pending_welcome: bool,
    pub simple_lora: crate::screens::lora_chips::SimpleLoraState,
    pub data_dir: std::path::PathBuf,
}

pub type QueueEntry = (String, i64);

/// 解析 `/comfy/api/queue` 响应：`queue_running` / `queue_pending` 的每项为 `[number, prompt_id, ...]`。
pub fn parse_queue_panel(value: &Value) -> (Vec<QueueEntry>, Vec<QueueEntry>) {
    let parse = |key: &str| -> Vec<QueueEntry> {
        value
            .get(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|entry| {
                        let arr = entry.as_array()?;
                        let number = arr.first().and_then(Value::as_i64).unwrap_or(0);
                        let id = arr.get(1).and_then(Value::as_str).unwrap_or("");
                        if id.is_empty() {
                            None
                        } else {
                            Some((id.to_owned(), number))
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    (parse("queue_running"), parse("queue_pending"))
}

fn is_silent_image_key(key: &str) -> bool {
    key.starts_with("http://")
        || key.starts_with("https://")
        || key.starts_with("/xyz/anima/image")
        || key.starts_with("/comfy/api/lm/previews")
        || key.starts_with("/xyz/example")
}

impl AppState {
    pub fn new(api: LocalApi, runtime: tokio::runtime::Handle, initial_dark: bool) -> Self {
        let (tx, rx) = channel();
        let mut library = theme::create_default_library();
        if initial_dark {
            library.active_theme_id = theme::BUILTIN_DARK_ID.to_owned();
        }
        let theme = Arc::new(Theme::from_definition(theme::get_active_theme(&library)));
        Self {
            api,
            runtime,
            tx,
            rx,
            theme_library: library,
            theme,
            wallpaper: None,
            wallpaper_url: String::new(),
            wallpaper_blur: false,
            wallpaper_loading: false,
            wallpaper_tint: None,
            wallpaper_tone: None,
            active_tab: TabId::Default,
            sidebar_collapsed: false,
            folded_groups: Vec::new(),
            toasts: ToastStack::new(),
            connection: ConnectionInfo::default(),
            vram: None,
            progress: ProgressState::default(),
            ui_state_loaded: false,
            ui_state_load_failed: false,
            pending_writes: Map::new(),
            last_write_flush: 0.0,
            welcome_seen: false,
            watermark_auto: false,
            watermark_params: WatermarkParams::default(),
            watermark_baked: false,
            watermark_bake: WatermarkBakeState::default(),
            watermark_modal: None,
            hwnd: 0,
            last_appearance: None,
            default_tab: DefaultTabState::default(),
            results: Vec::new(),
            preview: None,
            textures: TextureCache::default(),
            pending_images: HashSet::new(),
            failed_images: HashSet::new(),
            lightbox: None,
            wildcards: BTreeMap::new(),
            notes: NotesState::default(),
            wheel: WheelState::default(),
            theme_panel: ThemePanelState::default(),
            highres_tab: HighresTabState::default(),
            multi_tab: MultiTabState::default(),
            anima_tab: AnimaTabState::default(),
            moss_tab: MossTabState::default(),
            xyz_tab: XyzTabState::default(),
            xyz_queue: XyzQueueState::default(),
            tagging_tab: TaggingTabState::default(),
            lora_tab: LoraTabState::default(),
            anima_library: AnimaLibraryState::default(),
            workbench: xyz_core::anima_library::AnimaComposerState::default(),
            workbench_confirm: None,
            wardrobe_state: None,
            wardrobe: WardrobeState::default(),
            queue_panel: QueuePanelState::default(),
            dataset_tab: DatasetTabState::default(),
            prompt: PromptState::default(),
            noobai: NoobaiState::default(),
            text_tab: TextTabState::default(),
            modals: ModalsState::default(),
            notification_log: Vec::new(),
            pending_welcome: false,
            simple_lora: crate::screens::lora_chips::SimpleLoraState::default(),
            data_dir: std::path::PathBuf::from("data"),
        }
    }

    pub fn request_ui_state(&self, ctx: &Context) {
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            AppEvent::UiState(api.get_json("/api/ui-state"))
        });
    }

    pub fn apply_ui_state(&mut self, ctx: &Context, value: &Value) {
        if !self.ui_state_loaded {
            self.pending_writes.clear();
        }
        let data = value.get("data").and_then(Value::as_object);
        if let Some(data) = data {
            if let Some(tab) = data.get(KEY_ACTIVE_TAB).and_then(Value::as_str) {
                if let Some(tab) = TabId::from_id(tab) {
                    self.active_tab = tab;
                }
            }
            if let Some(collapsed) = data.get(KEY_SIDEBAR_COLLAPSED).and_then(Value::as_bool) {
                self.sidebar_collapsed = collapsed;
            }
            if let Some(groups) = data.get(KEY_SIDEBAR_GROUPS).and_then(Value::as_array) {
                let known: Vec<&str> = crate::tabs::NAV_GROUPS.iter().map(|g| g.id).collect();
                self.folded_groups = groups
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|id| known.contains(id))
                    .map(str::to_owned)
                    .collect();
            }
            for (key, value) in data {
                if key.starts_with("comfyui_prompt_collapsed:") {
                    if let Some(flag) = value.as_bool() {
                        self.prompt.collapsed_prompts.insert(key.clone(), flag);
                    }
                }
            }
            if let Some(auto) = data.get(KEY_WATERMARK_AUTO) {
                self.watermark_auto = normalize_watermark_auto(auto);
            }
            if let Some(params) = data.get(KEY_WATERMARK_PARAMS) {
                self.watermark_params = normalize_watermark_params(params);
            }
            if let Some(seen) = data.get(KEY_WELCOME_SEEN).and_then(Value::as_bool) {
                self.welcome_seen = seen;
            }
            let legacy_base = data.get("comfyui_xyz_theme");
            let raw_library = data.get(theme::THEME_LIBRARY_KEY);
            let allow_legacy = raw_library.is_none_or(Value::is_null);
            let library = theme::normalize_theme_library(raw_library, legacy_base, allow_legacy);
            self.set_theme_library(ctx, library, false);
            if let Some(params) = data.get("comfyui_default_params") {
                match serde_json::from_value::<xyz_core::workflow::BaseGenerationParams>(
                    params.clone(),
                ) {
                    Ok(mut parsed) => {
                        parsed.ensure_resolution();
                        if parsed.tipo_enabled() {
                            parsed.ensure_prompt_blocks();
                        }
                        self.default_tab.params = parsed;
                    }
                    Err(err) => {
                        eprintln!("[ui-state] 解析 comfyui_default_params 失败: {err}");
                    }
                }
            }
            if let Some(presets) = data.get("comfyui_presets") {
                self.default_tab.load_presets(presets);
            }
            if let Some(params) = data.get(HIGHRES_PARAMS_KEY) {
                if let Ok(mut parsed) =
                    serde_json::from_value::<xyz_core::workflow::HighresParams>(params.clone())
                {
                    parsed.base.ensure_resolution();
                    if parsed.base.tipo_enabled() {
                        parsed.base.ensure_prompt_blocks();
                    }
                    self.highres_tab.params = parsed;
                }
            }
            if let Some(params) = data.get(MULTI_PARAMS_KEY) {
                // 仅加载包含 `regions` 的 v2 多人工作流存档；旧版 v1 存档自动回退干净默认双人工作台
                if params.get("regions").is_some() {
                    if let Ok(mut parsed) = serde_json::from_value::<
                        xyz_core::multi::MultiGenerationParams,
                    >(params.clone())
                    {
                        parsed.normalize();
                        self.multi_tab.params = parsed;
                    }
                }
            }
            if let Some(params) = data.get(ANIMA_PARAMS_KEY) {
                if let Ok(mut parsed) =
                    serde_json::from_value::<xyz_core::anima::AnimaGenerationParams>(params.clone())
                {
                    parsed.base.ensure_resolution();
                    if parsed.base.tipo_enabled() {
                        parsed.base.ensure_prompt_blocks();
                    }
                    self.anima_tab.params = parsed;
                }
            }
            if let Some(params) = data.get(MOSS_PARAMS_KEY) {
                if let Ok(mut parsed) =
                    serde_json::from_value::<xyz_core::moss::MossGenerationParams>(params.clone())
                {
                    parsed.normalize();
                    self.moss_tab.params = parsed;
                }
            }
            if let Some(params) = data.get(WD14_PARAMS_KEY) {
                if let Ok(parsed) =
                    serde_json::from_value::<xyz_core::tagging::Wd14Params>(params.clone())
                {
                    self.tagging_tab.wd14 = parsed;
                }
            }
            if let Some(tags) = data.get(WD_TAGS_KEY).and_then(Value::as_str) {
                self.tagging_tab.wd_tags = tags.to_owned();
            }
            if let Some(tab) = data.get(WD14_TAB_KEY).and_then(Value::as_str) {
                if xyz_core::tagging::is_tagging_tab(tab) {
                    self.tagging_tab.tab = tab.to_owned();
                }
            }
            if let Some(params) = data.get(CL_SINGLE_PARAMS_KEY) {
                if let Ok(parsed) =
                    serde_json::from_value::<xyz_core::tagging::ClSingleParams>(params.clone())
                {
                    self.tagging_tab.cl_single = parsed;
                }
            }
            if let Some(params) = data.get(CL_BATCH_PARAMS_KEY) {
                if let Ok(parsed) =
                    serde_json::from_value::<xyz_core::tagging::ClBatchParams>(params.clone())
                {
                    self.tagging_tab.cl_batch = parsed;
                }
            }
            if let Some(params) = data.get(WD_BATCH_PARAMS_KEY) {
                if let Ok(parsed) =
                    serde_json::from_value::<xyz_core::tagging::WdBatchParams>(params.clone())
                {
                    self.tagging_tab.wd_batch = parsed;
                }
            }
            if let Some(target) = data.get(XYZ_TARGET_KEY).and_then(Value::as_str) {
                if xyz_core::xyz::XYZ_TARGETS
                    .iter()
                    .any(|(id, _)| *id == target)
                {
                    self.xyz_tab.target = target.to_owned();
                }
            }
            if let Some(axes) = data.get(XYZ_AXES_KEY) {
                if let Ok(parsed) = serde_json::from_value::<Vec<XyzAxis>>(axes.clone()) {
                    if !parsed.is_empty() {
                        self.xyz_tab.axes = parsed;
                    }
                }
            }
            if let Some(wheel) = data.get(WHEEL_STATE_KEY) {
                self.wheel.load_persisted(wheel);
            }
            if let Some(notifier) = data.get(NOTIFIER_KEY) {
                self.modals.load_notifier(notifier);
            }
            if let Some(collapsed) = data
                .get(LORA_SIDEBAR_COLLAPSED_KEY)
                .and_then(Value::as_array)
            {
                self.lora_tab.sidebar_collapsed = collapsed
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
            }
            if let Some(value) = data.get(ANIMA_GALLERY_KEY) {
                self.anima_library.gallery =
                    xyz_core::anima_library::normalize_gallery_state(value);
            }
            if let Some(value) = data.get(ANIMA_FAVORITES_KEY) {
                self.anima_library.favorites = xyz_core::anima_library::normalize_favorites(value);
            }
            if let Some(value) = data.get(ANIMA_COMPOSER_KEY) {
                self.anima_library.composer =
                    xyz_core::anima_library::normalize_composer_state(value);
            }
            if let Some(value) = data.get(ANIMA_GACHA_KEY) {
                self.anima_library.gacha = xyz_core::anima_library::normalize_gacha_state(value);
            }
            if let Some(value) = data.get(ANIMA_DANBOORU_KEY) {
                self.anima_library.danbooru =
                    xyz_core::anima_library::normalize_danbooru_state(value);
            }
            if let Some(value) = data.get(WORKBENCH_KEY) {
                self.workbench = xyz_core::anima_library::normalize_composer_state(value);
            }
            if let Some(value) = data.get(WARDROBE_STATE_KEY) {
                self.wardrobe_state = Some(value.clone());
            }
            wardrobe_screen::load_persisted(self, data);
            let dataset_defaults = xyz_core::dataset::default_dataset_params(
                &self.anima_tab.params,
                &self.default_tab.params,
                &self.highres_tab.params,
            );
            self.dataset_tab.params = match data.get(DATASET_PARAMS_KEY) {
                Some(value) => {
                    xyz_core::dataset::normalize_dataset_params(value, &dataset_defaults)
                }
                None => dataset_defaults,
            };
            if let Some(value) = data.get(DATASET_RUN_KEY) {
                self.dataset_tab.run = xyz_core::dataset::normalize_dataset_run(value);
            }
        }
        self.default_tab.params.ensure_resolution();
        self.highres_tab.params.base.ensure_resolution();
        self.multi_tab.params.ensure_resolution();
        self.anima_tab.params.base.ensure_resolution();
        self.moss_tab.params.normalize();
        self.ui_state_loaded = true;
        self.ui_state_load_failed = false;
        let api = self.api.clone();
        let tx = self.tx.clone();
        spawn_task(ctx, &tx, move || {
            AppEvent::Options(Box::new(generation::fetch_options_blocking(api.base())))
        });
        let api = self.api.clone();
        let tx = self.tx.clone();
        spawn_task(ctx, &tx, move || {
            let map = api
                .get_json("/xyz/wildcards")
                .map(|value| parse_wildcards(&value))
                .unwrap_or_default();
            AppEvent::Wildcards(map)
        });
    }

    /// 切换页签（与 `XyzApp::set_tab` 同语义：离开记事本落盘、进入记事本拉取）。
    pub fn switch_tab(&mut self, ctx: &Context, tab: TabId) {
        if self.active_tab == tab {
            return;
        }
        if self.active_tab == TabId::Notes {
            self.leave_notes(ctx);
        }
        self.active_tab = tab;
        self.persist(KEY_ACTIVE_TAB, Value::String(tab.id().to_owned()));
        if tab == TabId::Notes {
            self.open_notes(ctx);
        }
    }

    pub fn persist_default_params(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.default_tab.params) {
            self.persist("comfyui_default_params", value);
        }
    }

    pub fn persist_presets(&mut self) {
        self.persist(
            crate::screens::default::PRESETS_KEY,
            self.default_tab.presets_json(),
        );
    }

    /// 文字特效 / 手写层提交前归一化：字体为空时回退到 ComfyUI 字体列表第一项
    /// （`DrawTextAdvanced.font` 是枚举，空串会被 ComfyUI 400 拒绝）。
    fn normalized_draw_text(&self) -> Option<xyz_core::workflow::DrawTextParams> {
        let mut dt = self.default_tab.params.draw_text.clone()?;
        if dt.font.trim().is_empty() {
            if let Some(first) = self.default_tab.options.fonts.first() {
                dt.font = first.clone();
            }
        }
        Some(dt)
    }

    pub fn start_default_generation(&mut self, ctx: &Context) {
        if self.progress.running {
            return;
        }
        let mut params = self.default_tab.params.clone();
        if !self.default_tab.options.resolution_selector_available {
            params.clear_resolution_keep_size();
        }
        params.draw_text = self.normalized_draw_text();
        let prompt = xyz_core::workflow::build_default_prompt(&params, &self.wildcards);
        let meta = crate::screens::default::default_job_meta(&params);
        self.progress = ProgressState {
            running: true,
            value: 0.0,
            max: 1.0,
            node: None,
            label: "已进入队列".to_owned(),
            prompt_id: None,
            batch: None,
        };
        self.preview = None;
        generation::spawn_generation(
            &self.runtime,
            self.api.base().to_owned(),
            prompt,
            meta,
            self.tx.clone(),
            ctx.clone(),
        );
    }

    pub fn open_noobai(&mut self, ctx: &Context) {
        if self.noobai.loading {
            return;
        }
        self.noobai.loading = true;
        self.noobai.error = None;
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            let result = api
                .get_json("/xyz/noobai/service")
                .and_then(|value| noobai_screen::parse_service_url(&value));
            AppEvent::NoobaiService(result)
        });
    }

    pub fn tick_noobai(&mut self, ctx: &Context) {
        if self.active_tab == TabId::Noobai && !self.noobai.loaded && !self.noobai.loading {
            self.open_noobai(ctx);
        }
    }

    /// 默认生图「送到高修」：复制正向/反向提示词与 LoRA 列表到高清修复并切页（对齐 `sendDefaultToHighres`）。
    pub fn send_default_to_highres(&mut self, ctx: &Context) {
        self.highres_tab.params.base.positive_prompt =
            self.default_tab.params.positive_prompt.clone();
        self.highres_tab.params.base.negative_prompt =
            self.default_tab.params.negative_prompt.clone();
        self.highres_tab.params.base.loras = self.default_tab.params.loras.clone();
        self.highres_tab.params.base.prompt_blocks = self.default_tab.params.prompt_blocks.clone();
        self.highres_tab.params.base.tipo = self.default_tab.params.tipo.clone();
        self.persist_highres_params();
        self.switch_tab(ctx, TabId::Highres);
    }

    pub fn persist_highres_params(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.highres_tab.params) {
            self.persist(HIGHRES_PARAMS_KEY, value);
        }
    }

    pub fn persist_multi_params(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.multi_tab.params) {
            self.persist(MULTI_PARAMS_KEY, value);
        }
    }

    pub fn persist_anima_params(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.anima_tab.params) {
            self.persist(ANIMA_PARAMS_KEY, value);
        }
    }

    pub fn persist_moss_params(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.moss_tab.params) {
            self.persist(MOSS_PARAMS_KEY, value);
        }
    }

    pub fn start_moss_generation(&mut self, ctx: &Context) {
        if self.progress.running {
            return;
        }
        let mut params = self.moss_tab.params.clone();
        params.editorial.normalize();
        if let Some(reason) = self.moss_editorial_block_reason(&params) {
            let now = ctx.input(|i| i.time);
            self.push_toast(ToastKind::Error, "无法开始生成", reason.clone(), now);
            self.moss_tab.flash(reason, now);
            return;
        }
        if !self.default_tab.options.resolution_selector_available {
            params.base.clear_resolution_keep_size();
        }
        params.base.draw_text = self.normalized_draw_text();
        let show_text = self.default_tab.options.show_text_available;
        let prompt = xyz_core::workflow::build_moss_prompt(&params, &self.wildcards, show_text);
        let meta = crate::screens::moss::moss_job_meta(&params);
        self.progress = ProgressState {
            running: true,
            value: 0.0,
            max: 1.0,
            node: None,
            label: "已进入队列".to_owned(),
            prompt_id: None,
            batch: None,
        };
        self.preview = None;
        generation::spawn_generation(
            &self.runtime,
            self.api.base().to_owned(),
            prompt,
            meta,
            self.tx.clone(),
            ctx.clone(),
        );
    }

    /// 文字特效页签「Moss」：把文字特效配置注入 Moss 参数后提交（含手写/水印层）。
    pub fn start_moss_generation_with_text(&mut self, ctx: &Context) {
        self.start_moss_generation(ctx);
    }

    /// 把来源页签的 TIPO 设置复制到其他生成工作流（默认生图 / 高清修复 / Anima 生图 / Moss 生图）。
    pub fn copy_tipo_to_other_tabs(&mut self, ctx: &Context, source: TabId) {
        let tipo = match source {
            TabId::Default => self.default_tab.params.tipo.clone(),
            TabId::Highres => self.highres_tab.params.base.tipo.clone(),
            TabId::Anima => self.anima_tab.params.base.tipo.clone(),
            TabId::Moss => self.moss_tab.params.base.tipo.clone(),
            _ => None,
        };
        let Some(tipo) = tipo else {
            return;
        };
        let mut touched: Vec<&str> = Vec::new();
        if source != TabId::Default {
            self.default_tab.params.tipo = Some(tipo.clone());
            self.persist_default_params();
            touched.push("默认生图");
        }
        if source != TabId::Highres {
            self.highres_tab.params.base.tipo = Some(tipo.clone());
            self.persist_highres_params();
            touched.push("高清修复");
        }
        if source != TabId::Anima {
            self.anima_tab.params.base.tipo = Some(tipo.clone());
            self.persist_anima_params();
            touched.push("Anima 生图");
        }
        if source != TabId::Moss {
            self.moss_tab.params.base.tipo = Some(tipo);
            self.persist_moss_params();
            touched.push("Moss 生图");
        }
        let now = ctx.input(|i| i.time);
        self.push_toast(
            ToastKind::Success,
            "TIPO 设置已复制",
            format!("已复制到 {}", touched.join(" / ")),
            now,
        );
    }

    pub fn persist_wd14_params(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.tagging_tab.wd14) {
            self.persist(WD14_PARAMS_KEY, value);
        }
    }

    pub fn persist_wd_tags(&mut self) {
        self.persist(WD_TAGS_KEY, Value::String(self.tagging_tab.wd_tags.clone()));
    }

    pub fn persist_wd14_tab(&mut self) {
        self.persist(WD14_TAB_KEY, Value::String(self.tagging_tab.tab.clone()));
    }

    pub fn persist_cl_single_params(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.tagging_tab.cl_single) {
            self.persist(CL_SINGLE_PARAMS_KEY, value);
        }
    }

    pub fn persist_cl_batch_params(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.tagging_tab.cl_batch) {
            self.persist(CL_BATCH_PARAMS_KEY, value);
        }
    }

    pub fn persist_wd_batch_params(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.tagging_tab.wd_batch) {
            self.persist(WD_BATCH_PARAMS_KEY, value);
        }
    }

    pub fn start_anima_generation(&mut self, ctx: &Context) {
        if self.progress.running {
            return;
        }
        let mut params = self.anima_tab.params.clone();
        anima_screen::normalize_model_stack(&mut params.model_stack, &self.default_tab.options);
        if !self.default_tab.options.resolution_selector_available {
            params.base.clear_resolution_keep_size();
        }
        params.base.draw_text = self.normalized_draw_text();
        let prompt = xyz_core::workflow::build_anima_prompt(
            &params,
            &BTreeMap::new(),
            self.default_tab.options.anima_caps,
        );
        let meta = anima_screen::anima_job_meta(&params);
        self.progress = ProgressState {
            running: true,
            value: 0.0,
            max: 1.0,
            node: None,
            label: "已进入队列".to_owned(),
            prompt_id: None,
            batch: None,
        };
        self.preview = None;
        generation::spawn_generation(
            &self.runtime,
            self.api.base().to_owned(),
            prompt,
            meta,
            self.tx.clone(),
            ctx.clone(),
        );
    }

    pub fn start_multi_generation(&mut self, ctx: &Context) {
        if self.progress.running {
            return;
        }
        let mut params = self.multi_tab.params.clone();
        if self.default_tab.options.resolution_selector_available {
            params.sync_resolution_canvas();
        } else {
            let (width, height) = params.base.resolved_size();
            params.base.clear_resolution_keep_size();
            params.canvas_width = width;
            params.canvas_height = height;
        }
        let prompt = xyz_core::workflow::build_multi_prompt(&params, &self.wildcards);
        let meta = multi_screen::multi_job_meta(&params);
        self.progress = ProgressState {
            running: true,
            value: 0.0,
            max: 1.0,
            node: None,
            label: "已进入队列".to_owned(),
            prompt_id: None,
            batch: None,
        };
        self.preview = None;
        generation::spawn_generation(
            &self.runtime,
            self.api.base().to_owned(),
            prompt,
            meta,
            self.tx.clone(),
            ctx.clone(),
        );
    }

    /// 文字特效页签「多人」：把文字特效配置注入多人参数后提交（对齐 `runTextMulti`）。
    pub fn start_multi_generation_with_text(&mut self, ctx: &Context) {
        if self.progress.running {
            return;
        }
        let mut params = self.multi_tab.params.clone();
        if self.default_tab.options.resolution_selector_available {
            params.sync_resolution_canvas();
        } else {
            let (width, height) = params.base.resolved_size();
            params.base.clear_resolution_keep_size();
            params.canvas_width = width;
            params.canvas_height = height;
        }
        params.base.draw_text = self.normalized_draw_text();
        let prompt = xyz_core::workflow::build_multi_prompt(&params, &self.wildcards);
        let meta = multi_screen::multi_job_meta(&params);
        self.progress = ProgressState {
            running: true,
            value: 0.0,
            max: 1.0,
            node: None,
            label: "已进入队列".to_owned(),
            prompt_id: None,
            batch: None,
        };
        self.preview = None;
        generation::spawn_generation(
            &self.runtime,
            self.api.base().to_owned(),
            prompt,
            meta,
            self.tx.clone(),
            ctx.clone(),
        );
    }

    /// 文字特效页签「高清」：把文字特效配置注入高清参数后提交（对齐 `runTextHighres`）。
    pub fn start_highres_generation_with_text(&mut self, ctx: &Context) {
        if self.progress.running {
            return;
        }
        let mut params = self.highres_tab.params.clone();
        if !self.default_tab.options.resolution_selector_available {
            params.base.clear_resolution_keep_size();
        }
        params.base.draw_text = self.normalized_draw_text();
        let prompt = xyz_core::workflow::build_highres_prompt(&params, &self.wildcards);
        let meta = highres_screen::highres_job_meta(&params);
        self.progress = ProgressState {
            running: true,
            value: 0.0,
            max: 1.0,
            node: None,
            label: "已进入队列".to_owned(),
            prompt_id: None,
            batch: None,
        };
        self.preview = None;
        generation::spawn_generation(
            &self.runtime,
            self.api.base().to_owned(),
            prompt,
            meta,
            self.tx.clone(),
            ctx.clone(),
        );
    }

    pub fn start_highres_generation(&mut self, ctx: &Context) {
        if self.progress.running {
            return;
        }
        let mut params = self.highres_tab.params.clone();
        if !self.default_tab.options.resolution_selector_available {
            params.base.clear_resolution_keep_size();
        }
        let prompt = xyz_core::workflow::build_highres_prompt(&params, &self.wildcards);
        let meta = highres_screen::highres_job_meta(&params);
        self.progress = ProgressState {
            running: true,
            value: 0.0,
            max: 1.0,
            node: None,
            label: "已进入队列".to_owned(),
            prompt_id: None,
            batch: None,
        };
        self.preview = None;
        generation::spawn_generation(
            &self.runtime,
            self.api.base().to_owned(),
            prompt,
            meta,
            self.tx.clone(),
            ctx.clone(),
        );
    }

    pub fn upload_handwriting(
        &mut self,
        ctx: &Context,
        drawn: (i64, i64),
        strokes: Vec<HwStroke>,
        base: Option<egui::ColorImage>,
    ) {
        self.text_tab.uploading = true;
        text_screen::spawn_upload_handwriting(ctx, self, drawn, strokes, base);
    }

    /// 自动水印参数指纹（文字 / 字号 / 颜色 / 不透明度 / 位置 / 边距 / 旋转 / 渲染尺寸）。
    pub fn watermark_bake_key(&self) -> String {
        let p = &self.watermark_params;
        format!(
            "{}|{}|{}|{}|{}|{}|{}|{}x{}",
            p.text,
            p.font_size,
            p.color,
            p.opacity,
            p.position,
            p.margin,
            p.rotation,
            self.default_tab.params.width.max(1),
            self.default_tab.params.height.max(1),
        )
    }

    fn watermark_bake_config(
        &self,
        uploaded: Option<(String, String)>,
    ) -> xyz_core::workflow::WatermarkBakeConfig {
        let p = &self.watermark_params;
        let (enabled, image_name, mask_name, render_width, render_height) = match uploaded {
            Some((image_name, mask_name)) => (
                true,
                image_name,
                mask_name,
                Some(self.default_tab.params.width as f64),
                Some(self.default_tab.params.height as f64),
            ),
            None => (false, String::new(), String::new(), None, None),
        };
        xyz_core::workflow::WatermarkBakeConfig {
            enabled,
            text: p.text.clone(),
            image_name,
            mask_name,
            font_size: p.font_size,
            color: p.color.clone(),
            opacity: p.opacity,
            position: p.position.clone(),
            margin: p.margin,
            rotation: p.rotation,
            render_width,
            render_height,
        }
    }

    /// 把水印烙入配置写进默认 / 多人 / 高修参数（Anima 与 XYZ 构建时借用默认的 drawText）。
    fn write_watermark_config(&mut self, uploaded: Option<(String, String)>) {
        let config = self.watermark_bake_config(uploaded);
        let patch = |dt: &mut Option<xyz_core::workflow::DrawTextParams>| {
            let entry = dt.get_or_insert_with(xyz_core::workflow::DrawTextParams::default);
            entry.watermark = Some(config.clone());
        };
        patch(&mut self.default_tab.params.draw_text);
        patch(&mut self.multi_tab.params.base.draw_text);
        patch(&mut self.highres_tab.params.base.draw_text);
        self.persist_default_params();
        self.persist_multi_params();
        self.persist_highres_params();
    }

    /// 自动水印烘焙：auto 开且文字非空时渲染双图上传并写进工作流配置；关闭 / 失败写 disabled。
    pub fn tick_watermark_bake(&mut self, ctx: &Context, now: f64) {
        let desired = self.watermark_auto && !self.watermark_params.text.trim().is_empty();
        if !desired {
            if self.watermark_baked
                || self.watermark_bake.uploading
                || self.watermark_bake.pending_key.is_some()
                || self.watermark_bake.baked_key.is_some()
            {
                self.watermark_bake = WatermarkBakeState::default();
                self.watermark_baked = false;
                self.write_watermark_config(None);
            }
            return;
        }
        if self.watermark_bake.uploading {
            return;
        }
        let key = self.watermark_bake_key();
        if self.watermark_baked && self.watermark_bake.baked_key.as_deref() == Some(key.as_str()) {
            return;
        }
        if self.watermark_bake.pending_key.as_deref() != Some(key.as_str()) {
            self.watermark_bake.pending_key = Some(key);
            self.watermark_bake.pending_since = now;
            return;
        }
        if now - self.watermark_bake.pending_since < 0.6 {
            return;
        }
        if self.connection.status != ConnectionStatus::Online {
            return;
        }
        let width = self.default_tab.params.width.max(1) as u32;
        let height = self.default_tab.params.height.max(1) as u32;
        let params = self.watermark_params.clone();
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.watermark_bake.uploading = true;
        self.watermark_bake.pending_key = None;
        std::thread::spawn(move || {
            let result = crate::watermark::bake_layers(&api, width, height, &params);
            let _ = tx.send(AppEvent::WatermarkBaked { key, result });
            ctx.request_repaint();
        });
    }

    /// 前端叠加回退：auto 开但尚未烙入（烘焙中 / 失败 / 离线）时，输出图在显示层叠加水印。
    pub fn watermark_overlay_active(&self) -> bool {
        self.watermark_auto
            && !self.watermark_baked
            && !self.watermark_params.text.trim().is_empty()
    }

    pub fn watermark_overlay_key(&self, path: &str) -> String {
        let key = self.watermark_bake_key();
        let mut hash: u64 = 0xcbf29ce484222325;
        for byte in key.as_bytes() {
            hash ^= *byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        format!("{path}#wm-{hash:016x}")
    }

    pub fn ensure_watermarked_image(&mut self, ctx: &Context, path: &str) {
        let key = self.watermark_overlay_key(path);
        if self.textures.contains(&key)
            || self.pending_images.contains(&key)
            || self.failed_images.contains(&key)
        {
            return;
        }
        self.pending_images.insert(key.clone());
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let source = path.to_owned();
        let params = self.watermark_params.clone();
        std::thread::spawn(move || {
            let bytes = if source.starts_with("http://") || source.starts_with("https://") {
                api.get_url_status(&source, 20).and_then(|(status, bytes)| {
                    if (200..300).contains(&status) {
                        Ok(bytes)
                    } else {
                        Err(format!("{source} HTTP {status}"))
                    }
                })
            } else {
                api.get_bytes(&source)
            };
            let result = bytes
                .and_then(|bytes| decode_image(&bytes))
                .and_then(|image| crate::watermark::apply_watermark_to_color_image(&image, &params))
                .map(xyz_media::cap_texture_size);
            let _ = tx.send(AppEvent::Image { key, result });
            ctx.request_repaint();
        });
    }

    /// 打开文字水印弹窗（灯箱入口）：读取源图并准备预览。
    pub fn open_watermark_modal(&mut self, ctx: &Context, source: &str) {
        self.watermark_modal = Some(WatermarkModalState {
            source: source.to_owned(),
            base: None,
            loading: true,
            error: None,
            preview: None,
            preview_key: None,
            rendering: false,
            pending_key: None,
            pending_since: 0.0,
        });
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let url = source.to_owned();
        std::thread::spawn(move || {
            let bytes = if url.starts_with("http://") || url.starts_with("https://") {
                api.get_url_status(&url, 20).and_then(|(status, bytes)| {
                    if (200..300).contains(&status) {
                        Ok(bytes)
                    } else {
                        Err(format!("读取图片失败：{status}"))
                    }
                })
            } else {
                api.get_bytes(&url)
            };
            let result = bytes.and_then(|bytes| decode_image(&bytes));
            let _ = tx.send(AppEvent::WatermarkSource {
                source: url,
                result,
            });
            ctx.request_repaint();
        });
    }

    pub fn close_watermark_modal(&mut self) {
        self.watermark_modal = None;
    }

    /// 水印弹窗预览：参数变化后防抖 120ms 在后台合成，结果通过 `WatermarkPreview` 回传。
    pub fn tick_watermark_modal(&mut self, ctx: &Context, now: f64) {
        let key = self.watermark_bake_key();
        let Some(modal) = self.watermark_modal.as_mut() else {
            return;
        };
        let Some(base) = modal.base.clone() else {
            return;
        };
        if modal.rendering {
            return;
        }
        if modal.preview_key.as_deref() == Some(key.as_str()) {
            return;
        }
        if modal.pending_key.as_deref() != Some(key.as_str()) {
            modal.pending_key = Some(key);
            modal.pending_since = now;
            return;
        }
        if now - modal.pending_since < 0.12 {
            return;
        }
        let params = self.watermark_params.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        modal.rendering = true;
        modal.pending_key = None;
        let key2 = key.clone();
        std::thread::spawn(move || {
            let result = crate::watermark::apply_watermark_to_color_image(&base, &params);
            let _ = tx.send(AppEvent::WatermarkPreview { key: key2, result });
            ctx.request_repaint();
        });
    }

    pub fn start_wd14(&mut self, ctx: &Context) {
        if self.progress.running {
            return;
        }
        let params = self.tagging_tab.wd14.clone();
        let file = self.tagging_tab.wd_file.clone();
        if file.is_none() && params.image_name.is_empty() {
            let now = ctx.input(|i| i.time);
            self.push_toast(ToastKind::Error, "WD1.4 识别失败", "请先选择一张图片", now);
            return;
        }
        self.tagging_tab.wd_tags.clear();
        self.persist_wd_tags();
        self.tagging_tab.job = Some(TaggingJob {
            kind: TaggingJobKind::Wd14,
            total: 1,
            index: 0,
            success: 0,
        });
        self.progress = ProgressState {
            running: true,
            value: 0.0,
            max: 1.0,
            node: None,
            label: "上传图片中…".to_owned(),
            prompt_id: None,
            batch: None,
        };
        self.preview = None;
        if let Some(path) = file {
            tagging_screen::spawn_upload_tagging_image(ctx, self, TaggingJobKind::Wd14, path);
        } else {
            self.submit_wd14(ctx, params.image_name);
        }
    }

    fn submit_wd14(&mut self, ctx: &Context, image_name: String) {
        let mut params = self.tagging_tab.wd14.clone();
        params.image_name = image_name;
        let prompt = xyz_core::tagging::build_wd14_prompt(&params);
        self.progress.running = true;
        self.progress.value = 0.0;
        self.progress.max = 1.0;
        self.progress.node = None;
        self.progress.prompt_id = None;
        self.progress.label = "已进入队列".to_owned();
        generation::spawn_generation(
            &self.runtime,
            self.api.base().to_owned(),
            prompt,
            tagging_screen::job_meta("WD1.4 识别"),
            self.tx.clone(),
            ctx.clone(),
        );
    }

    pub fn start_cl_single(&mut self, ctx: &Context) {
        if self.progress.running {
            return;
        }
        let params = self.tagging_tab.cl_single.clone();
        let file = self.tagging_tab.cl_file.clone();
        if file.is_none() && params.image_name.is_empty() {
            let now = ctx.input(|i| i.time);
            self.push_toast(ToastKind::Error, "CL 单图识别失败", "请先选择一张图片", now);
            return;
        }
        self.tagging_tab.wd_tags.clear();
        self.persist_wd_tags();
        self.tagging_tab.job = Some(TaggingJob {
            kind: TaggingJobKind::ClSingle,
            total: 1,
            index: 0,
            success: 0,
        });
        self.progress = ProgressState {
            running: true,
            value: 0.0,
            max: 1.0,
            node: None,
            label: "上传图片中…".to_owned(),
            prompt_id: None,
            batch: None,
        };
        self.preview = None;
        if let Some(path) = file {
            tagging_screen::spawn_upload_tagging_image(ctx, self, TaggingJobKind::ClSingle, path);
        } else {
            self.submit_cl_single(ctx, params.image_name);
        }
    }

    fn submit_cl_single(&mut self, ctx: &Context, image_name: String) {
        let mut params = self.tagging_tab.cl_single.clone();
        params.image_name = image_name;
        let prompt = xyz_core::tagging::build_cl_single_prompt(&params);
        self.progress.running = true;
        self.progress.value = 0.0;
        self.progress.max = 1.0;
        self.progress.node = None;
        self.progress.prompt_id = None;
        self.progress.label = "已进入队列".to_owned();
        generation::spawn_generation(
            &self.runtime,
            self.api.base().to_owned(),
            prompt,
            tagging_screen::job_meta("CL 单图识别"),
            self.tx.clone(),
            ctx.clone(),
        );
    }

    pub fn start_batch_tagger(&mut self, ctx: &Context, kind: TaggingJobKind) {
        if self.progress.running || !kind.is_batch() {
            return;
        }
        let (total, label) = match kind {
            TaggingJobKind::BatchCl => (
                self.tagging_tab.cl_batch.run_count.max(1) as usize,
                "CL 批量打标",
            ),
            TaggingJobKind::BatchWd => (
                self.tagging_tab.wd_batch.run_count.max(1) as usize,
                "WD 批量打标",
            ),
            _ => return,
        };
        let now = ctx.input(|i| i.time);
        self.push_toast(
            ToastKind::Info,
            "批量打标已启动",
            format!("计划处理 {total} 张"),
            now,
        );
        self.tagging_tab.job = Some(TaggingJob {
            kind,
            total,
            index: 0,
            success: 0,
        });
        self.progress = ProgressState {
            running: true,
            value: 0.0,
            max: 1.0,
            node: None,
            label: format!("{label} 1/{total}"),
            prompt_id: None,
            batch: Some(BatchProgress {
                label: label.to_owned(),
                current: 1,
                total,
                item_label: String::new(),
            }),
        };
        self.preview = None;
        self.submit_batch_item(ctx, 0);
    }

    fn submit_batch_item(&mut self, ctx: &Context, index: usize) {
        let Some(job) = self.tagging_tab.job.clone() else {
            return;
        };
        let (prompt, label) = match job.kind {
            TaggingJobKind::BatchCl => (
                xyz_core::tagging::build_cl_batch_prompt(&self.tagging_tab.cl_batch, index as i64),
                "CL 批量打标",
            ),
            TaggingJobKind::BatchWd => (
                xyz_core::tagging::build_wd_batch_prompt(&self.tagging_tab.wd_batch, index as i64),
                "WD 批量打标",
            ),
            _ => return,
        };
        self.progress.running = true;
        self.progress.label = format!("{label} {}/{}", index + 1, job.total);
        self.progress.value = 0.0;
        self.progress.max = 1.0;
        self.progress.node = None;
        self.progress.prompt_id = None;
        if let Some(batch) = self.progress.batch.as_mut() {
            batch.current = index + 1;
            batch.total = job.total;
        }
        generation::spawn_generation(
            &self.runtime,
            self.api.base().to_owned(),
            prompt,
            tagging_screen::job_meta(label),
            self.tx.clone(),
            ctx.clone(),
        );
    }

    pub fn apply_mobile_tags(&mut self, ctx: &Context, tags_text: &str, target: &str) {
        let clean = split_tags(tags_text);
        if clean.is_empty() {
            return;
        }
        let text = clean.join(", ");
        match target {
            "multi" => {
                if let Some(next) = append_prompt_text(&self.multi_tab.params.summary, &text, true)
                {
                    self.multi_tab.params.summary = next;
                    self.persist_multi_params();
                }
            }
            "highres" => {
                let current = self.highres_tab.params.base.positive_edit_text();
                if let Some(next) = append_prompt_text(&current, &text, true) {
                    self.highres_tab.params.base.set_positive_edit_text(next);
                    self.persist_highres_params();
                }
            }
            "anima" => {
                let current = self.anima_tab.params.base.positive_edit_text();
                if let Some(next) = append_prompt_text(&current, &text, true) {
                    self.anima_tab.params.base.set_positive_edit_text(next);
                    self.persist_anima_params();
                }
            }
            _ => {
                let current = self.default_tab.params.positive_edit_text();
                if let Some(next) = append_prompt_text(&current, &text, true) {
                    self.default_tab.params.set_positive_edit_text(next);
                    self.persist_default_params();
                }
            }
        }
        let now = ctx.input(|i| i.time);
        self.push_toast(
            ToastKind::Success,
            "标签已应用",
            format!(
                "已追加 {} 个标签到 {} 正向提示词",
                clean.len(),
                template_label(target)
            ),
            now,
        );
    }

    pub fn refresh_mobile_tasks(&mut self, ctx: &Context) {
        if self.tagging_tab.mobile_loading {
            return;
        }
        self.tagging_tab.mobile_loading = true;
        tagging_screen::spawn_fetch_mobile_tasks(ctx, self);
    }

    pub fn fetch_mobile_info(&mut self, ctx: &Context) {
        if self.tagging_tab.mobile_info_loading {
            return;
        }
        self.tagging_tab.mobile_info_loading = true;
        tagging_screen::spawn_fetch_mobile_info(ctx, self);
    }

    pub fn remove_mobile_task(&mut self, ctx: &Context, id: &str) {
        self.tagging_tab.mobile_tasks.retain(|task| task.id != id);
        tagging_screen::spawn_delete_mobile_task(ctx, self, id.to_owned());
    }

    pub fn clear_mobile_tasks(&mut self, ctx: &Context) {
        self.tagging_tab.mobile_tasks.clear();
        tagging_screen::spawn_clear_mobile_tasks(ctx, self);
    }

    pub fn browse_folder(&mut self, ctx: &Context, key: &str, path: &str) {
        {
            let entry = self
                .tagging_tab
                .folder_browse
                .entry(key.to_owned())
                .or_default();
            if entry.loading {
                return;
            }
            entry.loading = true;
            entry.error.clear();
        }
        tagging_screen::spawn_browse_folder(ctx, self, key.to_owned(), path.to_owned());
    }

    pub fn tick_tagging(&mut self, ctx: &Context, now: f64) {
        if self.active_tab != TabId::Wd14 {
            return;
        }
        if !self.tagging_tab.mobile_seeded
            && (!self.tagging_tab.mobile_loaded || now - self.tagging_tab.mobile_last_poll >= 1.0)
            && !self.tagging_tab.mobile_loading
        {
            self.tagging_tab.mobile_last_poll = now;
            self.refresh_mobile_tasks(ctx);
        }
        if (self.tagging_tab.tab == "mobile_sync" || self.tagging_tab.show_connect)
            && self.tagging_tab.mobile_info.is_none()
            && self.tagging_tab.mobile_info_error.is_empty()
            && !self.tagging_tab.mobile_info_loading
        {
            self.fetch_mobile_info(ctx);
        }
    }

    pub fn seed_folder_browse_for_shots(&mut self) {
        use crate::screens::tagging::FolderBrowse;
        self.tagging_tab.folder_browse.insert(
            "cl_image".to_owned(),
            FolderBrowse {
                path: Some(r"F:\AI_lora\lora-data-img\tag-cs".to_owned()),
                parent: Some(r"F:\AI_lora\lora-data-img".to_owned()),
                folders: vec!["2026-12".to_owned(), "anime".to_owned(), "real".to_owned()],
                error: String::new(),
                loading: false,
            },
        );
        self.tagging_tab.folder_browse.insert(
            "cl_output".to_owned(),
            FolderBrowse {
                path: Some(r".\ComfyUI-tag\cs".to_owned()),
                parent: Some(r".\ComfyUI-tag".to_owned()),
                folders: Vec::new(),
                error: String::new(),
                loading: false,
            },
        );
    }

    /// 截图种子：任务队列弹窗（`XYZ_SHOTS_MODAL=queue`），避免截图期间轮询真实 ComfyUI 队列。
    pub fn seed_queue_panel_for_shots(&mut self) {
        self.queue_panel.running = vec![("8f3c1a2b-4d5e-6f70-8192-a3b4c5d6e7f8".to_owned(), 0)];
        self.queue_panel.pending = vec![
            ("1a2b3c4d-5e6f-7081-92a3-b4c5d6e7f809".to_owned(), 1),
            ("9f8e7d6c-5b4a-3928-1706-f5e4d3c2b1a0".to_owned(), 2),
        ];
        self.queue_panel.loaded = true;
        self.queue_panel.loading = false;
        self.queue_panel.last_poll = 1e12;
    }

    pub fn seed_mobile_tasks_for_shots(&mut self) {
        let now_iso = xyz_core::mobile::now_iso();
        let mut done = MobileTask {
            id: "demo-done".to_owned(),
            image_name: "2026-12-27_101530_00001_.png".to_owned(),
            mime: "image/png".to_owned(),
            size: 1_234_567,
            status: "done".to_owned(),
            tags: "1girl, solo, long hair, smile, looking at viewer, school uniform, outdoors, cherry blossoms, blue sky".to_owned(),
            created_at: now_iso.clone(),
            ..Default::default()
        };
        done.params.insert(
            "model".to_owned(),
            Value::String("wd-v1-4-moat-tagger-v2".to_owned()),
        );
        let mut running = MobileTask {
            id: "demo-running".to_owned(),
            image_name: "2026-12-27_101545_00002_.png".to_owned(),
            mime: "image/png".to_owned(),
            size: 987_654,
            status: "running".to_owned(),
            created_at: now_iso.clone(),
            ..Default::default()
        };
        running.params.insert(
            "model".to_owned(),
            Value::String("wd-v1-4-moat-tagger-v2".to_owned()),
        );
        let mut queued = MobileTask {
            id: "demo-queued".to_owned(),
            image_name: "IMG_20261227_101600.jpg".to_owned(),
            mime: "image/jpeg".to_owned(),
            size: 2_345_678,
            status: "queued".to_owned(),
            created_at: now_iso.clone(),
            ..Default::default()
        };
        queued.params.insert(
            "model".to_owned(),
            Value::String("wd-v1-4-moat-tagger-v2".to_owned()),
        );
        let mut error = MobileTask {
            id: "demo-error".to_owned(),
            image_name: "broken.png".to_owned(),
            mime: "image/png".to_owned(),
            size: 1024,
            status: "error".to_owned(),
            error: Some("ComfyUI 执行失败：WD14 模型未安装".to_owned()),
            created_at: now_iso,
            ..Default::default()
        };
        error.params.insert(
            "model".to_owned(),
            Value::String("wd-v1-4-moat-tagger-v2".to_owned()),
        );
        self.tagging_tab.mobile_tasks = vec![done, running, queued, error];
        self.tagging_tab.mobile_loaded = true;
        self.tagging_tab.mobile_seeded = true;
    }

    pub fn persist_xyz_target(&mut self) {
        self.persist(XYZ_TARGET_KEY, Value::String(self.xyz_tab.target.clone()));
    }

    pub fn persist_xyz_axes(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.xyz_tab.axes) {
            self.persist(XYZ_AXES_KEY, value);
        }
    }

    pub fn xyz_loras(&self) -> Vec<XyzLoraRef> {
        let loras = match self.xyz_tab.target.as_str() {
            "multi" => &self.multi_tab.params.base.loras,
            "highres" => &self.highres_tab.params.base.loras,
            "anima" => &self.anima_tab.params.base.loras,
            _ => &self.default_tab.params.loras,
        };
        loras
            .iter()
            .map(|lora| XyzLoraRef {
                name: lora.name.clone(),
                display_name: lora.display_name.clone(),
            })
            .collect()
    }

    pub fn load_xyz_library(&mut self, ctx: &Context) {
        if self.xyz_tab.library_loading {
            return;
        }
        self.xyz_tab.library_loading = true;
        xyz_screen::spawn_load_xyz_library(ctx, self);
    }

    fn xyz_combos(&self, excluded: Option<&HashSet<usize>>) -> Vec<XyzCombination> {
        let loras = self.xyz_loras();
        build_xyz_combinations(
            &self.xyz_tab.axes,
            &loras,
            excluded,
            &self.xyz_tab.library_names,
        )
    }

    pub fn start_xyz_queue(&mut self, ctx: &Context) {
        if self.progress.running || self.xyz_queue.active {
            return;
        }
        let combos = self.xyz_combos(Some(&self.xyz_tab.excluded));
        if combos.is_empty() {
            let now = ctx.input(|i| i.time);
            self.push_toast(
                ToastKind::Error,
                "XYZ 无法运行",
                "至少需要启用一个轴并填写取值，且不能全部被排除",
                now,
            );
            return;
        }
        let items: Vec<XyzRunItem> = combos
            .iter()
            .map(|combo| XyzRunItem {
                id: uuid::Uuid::new_v4().to_string(),
                label: combo.label.clone(),
                patch: combo.patch.clone(),
                status: XyzStatus::Queued,
                result: None,
                error: None,
                combo_index: Some(combo.original_index),
            })
            .collect();
        let pending: std::collections::VecDeque<String> =
            items.iter().map(|item| item.id.clone()).collect();
        let total = items.len();
        self.xyz_tab.results = items;
        self.xyz_tab.review.clear();
        self.xyz_queue = XyzQueueState {
            active: true,
            target: self.xyz_tab.target.clone(),
            pending,
            current_id: None,
            total,
            done: 0,
            cancel_requested: false,
        };
        self.advance_xyz_queue(ctx);
    }

    pub fn advance_xyz_queue(&mut self, ctx: &Context) {
        if !self.xyz_queue.active {
            return;
        }
        let now = ctx.input(|i| i.time);
        if self.xyz_queue.cancel_requested {
            self.cancel_pending_xyz();
            return;
        }
        let Some(id) = self.xyz_queue.pending.pop_front() else {
            self.xyz_queue.active = false;
            self.xyz_queue.current_id = None;
            let total = self.xyz_queue.total;
            self.progress = ProgressState {
                running: false,
                value: 1.0,
                max: 1.0,
                node: None,
                label: "XYZ 完成".to_owned(),
                prompt_id: None,
                batch: Some(BatchProgress {
                    label: "XYZ".to_owned(),
                    current: total,
                    total,
                    item_label: String::new(),
                }),
            };
            self.preview = None;
            self.push_toast(
                ToastKind::Success,
                "XYZ 执行结束",
                format!("已处理 {total} 个组合"),
                now,
            );
            if self.modals.notifier.sound {
                xyz_platform::shell::beep();
            }
            return;
        };
        let Some(index) = self.xyz_tab.results.iter().position(|item| item.id == id) else {
            self.advance_xyz_queue(ctx);
            return;
        };
        self.xyz_tab.results[index].status = XyzStatus::Running;
        self.xyz_tab.results[index].error = None;
        let item = self.xyz_tab.results[index].clone();
        self.xyz_queue.current_id = Some(id);
        let done = self.xyz_queue.done;
        let total = self.xyz_queue.total;
        self.progress = ProgressState {
            running: true,
            value: done as f64,
            max: total as f64,
            node: None,
            label: format!("XYZ {}/{}", done + 1, total),
            prompt_id: None,
            batch: Some(BatchProgress {
                label: "XYZ".to_owned(),
                current: done + 1,
                total,
                item_label: item.label.clone(),
            }),
        };
        self.preview = None;
        let combo = XyzCombination {
            label: item.label.clone(),
            patch: item.patch.clone(),
            original_index: item.combo_index.unwrap_or(0),
        };
        let target = self.xyz_queue.target.clone();
        let prompt = xyz_core::xyz::build_xyz_prompt(
            &combo,
            &target,
            &self.default_tab.params,
            &self.multi_tab.params,
            &self.highres_tab.params,
            &self.anima_tab.params,
            self.default_tab.options.anima_caps,
        );
        let meta = xyz_screen::xyz_job_meta(
            &target,
            &combo,
            &self.default_tab.params,
            &self.multi_tab.params,
            &self.highres_tab.params,
            &self.anima_tab.params,
        );
        generation::spawn_generation(
            &self.runtime,
            self.api.base().to_owned(),
            prompt,
            meta,
            self.tx.clone(),
            ctx.clone(),
        );
    }

    fn cancel_pending_xyz(&mut self) {
        for item in &mut self.xyz_tab.results {
            if item.status == XyzStatus::Queued {
                item.status = XyzStatus::Cancelled;
            }
        }
        self.xyz_queue.active = false;
        self.xyz_queue.current_id = None;
        self.xyz_queue.pending.clear();
        self.xyz_queue.cancel_requested = false;
        self.progress.running = false;
        self.progress.label = "XYZ 已中断".to_owned();
        self.progress.node = None;
        self.preview = None;
    }

    pub fn stop_xyz_queue(&mut self, ctx: &Context) {
        if !self.xyz_queue.active {
            return;
        }
        self.xyz_queue.cancel_requested = true;
        self.xyz_queue.pending.clear();
        for item in &mut self.xyz_tab.results {
            if item.status == XyzStatus::Queued {
                item.status = XyzStatus::Cancelled;
            }
        }
        self.progress.running = false;
        self.progress.label = "XYZ 已中断".to_owned();
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            let _ = api.post_json("/comfy/api/interrupt", &json!({}));
            AppEvent::Toast(
                ToastKind::Info,
                "XYZ 队列已请求中断".to_owned(),
                String::new(),
            )
        });
    }

    pub fn rerun_xyz_item(&mut self, ctx: &Context, index: usize) {
        if self.progress.running || self.xyz_queue.active {
            return;
        }
        let Some(item) = self.xyz_tab.results.get(index).cloned() else {
            return;
        };
        let new_id = uuid::Uuid::new_v4().to_string();
        let rerun = XyzRunItem {
            id: new_id.clone(),
            status: XyzStatus::Queued,
            result: None,
            error: None,
            ..item
        };
        self.xyz_tab.results[index] = rerun;
        self.xyz_queue = XyzQueueState {
            active: true,
            target: self.xyz_tab.target.clone(),
            pending: std::collections::VecDeque::from([new_id]),
            current_id: None,
            total: 1,
            done: 0,
            cancel_requested: false,
        };
        self.advance_xyz_queue(ctx);
    }

    pub fn retry_failed_xyz(&mut self, ctx: &Context) {
        if self.progress.running || self.xyz_queue.active {
            return;
        }
        let now = ctx.input(|i| i.time);
        let failed: Vec<usize> = self
            .xyz_tab
            .results
            .iter()
            .enumerate()
            .filter(|(_, item)| item.status == XyzStatus::Failed)
            .map(|(index, _)| index)
            .collect();
        if failed.is_empty() {
            self.push_toast(
                ToastKind::Info,
                "没有失败组合",
                "当前 XYZ 结果里没有需要重试的组合",
                now,
            );
            return;
        }
        let mut pending = std::collections::VecDeque::new();
        for index in &failed {
            let new_id = uuid::Uuid::new_v4().to_string();
            let item = &mut self.xyz_tab.results[*index];
            item.id = new_id.clone();
            item.status = XyzStatus::Queued;
            item.result = None;
            item.error = None;
            pending.push_back(new_id);
        }
        let total = pending.len();
        self.xyz_queue = XyzQueueState {
            active: true,
            target: self.xyz_tab.target.clone(),
            pending,
            current_id: None,
            total,
            done: 0,
            cancel_requested: false,
        };
        self.advance_xyz_queue(ctx);
    }

    pub fn export_xyz_results(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        if self.xyz_tab.results.is_empty() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!(
                "xyz-results-{}.json",
                crate::screens::notes::now_ms()
            ))
            .add_filter("JSON", &["json"])
            .save_file()
        else {
            return;
        };
        let exported_at = time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default();
        let items: Vec<Value> = self
            .xyz_tab
            .results
            .iter()
            .map(|item| {
                json!({
                    "label": item.label,
                    "status": item.status.as_str(),
                    "patch": Value::Object(item.patch.clone()),
                    "error": item.error,
                    "promptId": item.result.as_ref().map(|result| result.prompt_id.clone()),
                    "images": item.result.as_ref().map(|result| result.images.iter().map(|image| json!({
                        "filename": image.filename,
                        "subfolder": image.subfolder,
                        "type": image.kind,
                        "url": image.path,
                        "nodeTitle": image.node_title,
                    })).collect::<Vec<_>>()).unwrap_or_default(),
                    "texts": item.result.as_ref().map(|result| result.texts.clone()).unwrap_or_default(),
                })
            })
            .collect();
        let payload = json!({
            "exportedAt": exported_at,
            "target": self.xyz_tab.target,
            "axes": self.xyz_tab.axes,
            "items": items,
        });
        let result = serde_json::to_string_pretty(&payload)
            .map_err(|err| err.to_string())
            .and_then(|text| std::fs::write(&path, text).map_err(|err| err.to_string()));
        match result {
            Ok(()) => self.push_toast(
                ToastKind::Success,
                "XYZ 结果已导出",
                "已生成 JSON manifest",
                now,
            ),
            Err(err) => self.push_toast(ToastKind::Error, "导出失败", err, now),
        }
    }

    pub fn export_xyz_grid(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        let drawable = self.xyz_tab.results.iter().any(|item| {
            item.status == XyzStatus::Success
                && item
                    .result
                    .as_ref()
                    .is_some_and(|result| !result.images.is_empty())
        });
        if !drawable {
            self.push_toast(
                ToastKind::Info,
                "没有可导出的结果",
                "网格中没有成功的生成图像",
                now,
            );
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("xyz-grid-{}.png", crate::screens::notes::now_ms()))
            .add_filter("PNG", &["png"])
            .save_file()
        else {
            return;
        };
        let api = self.api.clone();
        let items = self.xyz_tab.results.clone();
        let axes = self.xyz_tab.axes.clone();
        let loras = self.xyz_loras();
        let library = self.xyz_tab.library_names.clone();
        let target = self.xyz_tab.target.clone();
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        self.push_toast(ToastKind::Info, "正在生成网格", "请稍候...", now);
        std::thread::spawn(move || {
            let result = crate::xyz_grid::export_xyz_grid(
                &api, &items, &axes, &loras, &library, &target, &path,
            );
            let event = match result {
                Ok(()) => {
                    AppEvent::Toast(ToastKind::Success, "网格导出成功".to_owned(), String::new())
                }
                Err(err) => AppEvent::Toast(ToastKind::Error, "网格导出失败".to_owned(), err),
            };
            let _ = tx.send(event);
            ctx_clone.request_repaint();
        });
    }

    pub fn start_xyz_review(&mut self, ctx: &Context) {
        if self.xyz_tab.review.reviewing {
            return;
        }
        let candidates: Vec<(String, String, serde_json::Map<String, Value>)> = self
            .xyz_tab
            .results
            .iter()
            .filter(|item| item.status == XyzStatus::Success)
            .filter_map(|item| {
                let image = item.result.as_ref()?.images.first()?;
                Some((image.path.clone(), item.label.clone(), item.patch.clone()))
            })
            .collect();
        if candidates.is_empty() {
            return;
        }
        self.xyz_tab.review.reviewing = true;
        self.xyz_tab.review.progress = Some((0, candidates.len()));
        let axes = self.xyz_tab.axes.clone();
        let loras = self.xyz_loras();
        let library = self.xyz_tab.library_names.clone();
        xyz_screen::spawn_xyz_review(ctx, self, candidates, axes, loras, library);
    }

    pub fn apply_xyz_combo(&mut self, ctx: &Context, combo: &XyzCombination) {
        let now = ctx.input(|i| i.time);
        let target = self.xyz_tab.target.clone();
        if target == "multi" {
            let mut next = xyz_core::xyz::apply_special_xyz_patch(&self.multi_tab.params, combo);
            next.sync_resolution_canvas();
            let prompt_append = combo
                .patch
                .get("positivePrompt")
                .and_then(Value::as_str)
                .unwrap_or("");
            if !prompt_append.is_empty() {
                let joined: Vec<&str> = [self.multi_tab.params.summary.as_str(), prompt_append]
                    .into_iter()
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                    .collect();
                next.summary = joined.join("\n");
            }
            self.multi_tab.params = next;
            self.persist_multi_params();
        } else if target == "highres" {
            self.highres_tab.params =
                xyz_core::xyz::apply_special_xyz_patch(&self.highres_tab.params, combo);
            self.persist_highres_params();
        } else if target == "anima" {
            self.anima_tab.params =
                xyz_core::xyz::apply_special_xyz_patch(&self.anima_tab.params, combo);
            self.persist_anima_params();
        } else {
            self.default_tab.params =
                xyz_core::xyz::apply_special_xyz_patch(&self.default_tab.params, combo);
            self.persist_default_params();
        }
        self.push_toast(
            ToastKind::Success,
            "最优组合已回填",
            format!("{} ← {}", template_label(&target), combo.label),
            now,
        );
        if let Some(tab) = TabId::from_id(&target) {
            self.active_tab = tab;
            self.persist(KEY_ACTIVE_TAB, Value::String(tab.id().to_owned()));
        }
    }

    pub fn upload_reference_image(&mut self, ctx: &Context, path: std::path::PathBuf) {
        crate::screens::default::spawn_upload_reference(ctx, self, path, "default");
    }

    /// 进入记事本页签：拉取 `/api/notes`（每次进入都刷新，对齐前端 `useEffect([tab])`）。
    pub fn open_notes(&mut self, ctx: &Context) {
        self.notes.loading = true;
        self.notes.loaded = false;
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            AppEvent::NotesLoaded(api.get_json("/api/notes"))
        });
    }

    /// 保存笔记：空列表且服务端从未有过数据（revision 0）时跳过；409 走冲突分支。
    pub fn save_notes(&mut self, ctx: &Context, silent: bool) {
        if self.notes.notes.is_empty() && self.notes.revision == 0 {
            return;
        }
        let payload = json!({
            "notes": self.notes.notes.iter().map(NoteItem::to_value).collect::<Vec<_>>(),
            "baseRevision": self.notes.revision,
        });
        let edit_seq = self.notes.edit_seq;
        self.notes.saving = true;
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            let outcome = match api.post_json_status("/api/notes", &payload) {
                Ok((409, value)) => NotesSaveOutcome::Conflict {
                    revision: value.get("revision").and_then(Value::as_i64),
                },
                Ok((status, value)) if (200..300).contains(&status) => {
                    if value.get("success").and_then(Value::as_bool) == Some(false) {
                        NotesSaveOutcome::Failed(
                            value
                                .get("error")
                                .and_then(Value::as_str)
                                .unwrap_or("保存失败")
                                .to_owned(),
                        )
                    } else {
                        NotesSaveOutcome::Saved {
                            revision: value.get("revision").and_then(Value::as_i64),
                        }
                    }
                }
                Ok((status, value)) => NotesSaveOutcome::Failed(format!("HTTP {status}: {value}")),
                Err(err) => NotesSaveOutcome::Failed(err),
            };
            AppEvent::NotesSaved {
                silent,
                edit_seq,
                outcome,
            }
        });
    }

    /// 每帧调用：进入记事本页签时自动加载；2s 防抖自动保存；保存中状态超时复位。
    pub fn tick_notes(&mut self, ctx: &Context, now: f64) {
        if self.notes.saving && self.notes.saving_until > 0.0 && now > self.notes.saving_until {
            self.notes.saving = false;
            self.notes.saving_until = 0.0;
        }
        if self.active_tab == TabId::Notes && !self.notes.loaded && !self.notes.loading {
            self.open_notes(ctx);
        }
        if self.notes.dirty && now - self.notes.last_edit >= notes::AUTOSAVE_SECS {
            self.notes.dirty = false;
            self.save_notes(ctx, true);
        }
    }

    /// 离开记事本页签：立即落盘 2s 防抖窗口内的末次编辑。
    pub fn leave_notes(&mut self, ctx: &Context) {
        if self.notes.dirty {
            self.notes.dirty = false;
            self.save_notes(ctx, true);
        }
    }

    /// 压缩并追加附件图（最长边 400px JPEG data URL）。
    pub fn add_note_image(&mut self, ctx: &Context, path: std::path::PathBuf) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = std::fs::read(&path)
                .map_err(|err| err.to_string())
                .and_then(|bytes| {
                    xyz_media::compress_data_url(
                        &bytes,
                        notes::IMAGE_MAX_SIDE,
                        notes::IMAGE_QUALITY,
                    )
                });
            let _ = tx.send(AppEvent::NoteImage(result));
            ctx.request_repaint();
        });
    }

    /// 进入转盘页签：懒加载词库（内置 1.7 万条 + 我的词条）。
    pub fn open_wheel(&mut self, ctx: &Context) {
        if self.wheel.loading {
            return;
        }
        self.wheel.loading = true;
        self.wheel.error = None;
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            AppEvent::WheelLibrary(wheel_screen::load_wheel_library(&api))
        });
    }

    pub fn persist_wheel(&mut self) {
        self.persist(WHEEL_STATE_KEY, self.wheel.persisted_json());
    }

    /// 每帧调用：进入转盘页签时加载词库；转动动画推进与落点提交。
    pub fn tick_wheel(&mut self, ctx: &Context, now: f64) {
        if self.active_tab == TabId::Slots
            && !self.wheel.loaded
            && !self.wheel.loading
            && self.wheel.error.is_none()
        {
            self.open_wheel(ctx);
        }
        if self.wheel.spinning {
            let elapsed = now - self.wheel.spin_start;
            let t = if self.wheel.spin_duration <= 0.0 {
                1.0
            } else {
                (elapsed / self.wheel.spin_duration).clamp(0.0, 1.0)
            };
            let eased = 1.0 - (1.0 - t).powi(3);
            self.wheel.rotation =
                self.wheel.spin_from + (self.wheel.spin_to - self.wheel.spin_from) * eased as f32;
            if t >= 1.0 {
                self.finish_wheel_spin(ctx, now);
            } else {
                ctx.request_repaint();
            }
        }
    }

    pub fn spin_wheel_once(&mut self, ctx: &Context, now: f64) {
        if self.wheel.spinning || self.wheel.chaining {
            return;
        }
        self.wheel.cancel_spin = false;
        self.start_wheel_spin(ctx, now, false, wheel_screen::SPIN_SECS);
    }

    pub fn spin_wheel_all(&mut self, ctx: &Context, now: f64) {
        if self.wheel.spinning || self.wheel.chaining {
            return;
        }
        self.wheel.cancel_spin = false;
        self.wheel.chaining = true;
        self.wheel.chain_drawn = 0;
        if !self.start_wheel_spin(ctx, now, true, wheel_screen::CHAIN_SPIN_SECS) {
            self.wheel.chaining = false;
        }
    }

    pub fn stop_wheel_chain(&mut self) {
        if self.wheel.chaining {
            self.wheel.cancel_spin = true;
        }
    }

    fn start_wheel_spin(
        &mut self,
        ctx: &Context,
        now: f64,
        mode_empty: bool,
        duration: f64,
    ) -> bool {
        let candidates = xyz_core::wheel::pick_candidate_sectors(
            &self.wheel.sectors,
            &self.wheel.results,
            &self.wheel.records,
            mode_empty,
        );
        if candidates.is_empty() {
            return false;
        }
        let pick = (self.wheel.rng.next_f64() * candidates.len() as f64).floor() as usize;
        let sector_index = candidates[pick.min(candidates.len() - 1)];
        let sector = self.wheel.sectors[sector_index].clone();
        let active: Vec<&xyz_core::wheel::WheelSector> =
            self.wheel.sectors.iter().filter(|s| s.enabled).collect();
        let Some(winner_index) = active.iter().position(|s| s.id == sector.id) else {
            return false;
        };
        let mut exclude = std::collections::HashSet::new();
        let Some(tag) = xyz_core::wheel::draw_tag_for_sector(
            &sector,
            &self.wheel.records,
            &mut self.wheel.rng,
            &mut exclude,
        ) else {
            return false;
        };
        let target = xyz_core::wheel::compute_target_rotation(
            self.wheel.rotation,
            winner_index,
            active.len(),
            3,
            6,
            0.3,
            &mut self.wheel.rng,
        );
        self.wheel.spin_from = self.wheel.rotation;
        self.wheel.spin_to = target;
        self.wheel.spin_start = now;
        self.wheel.spin_duration = duration;
        self.wheel.spinning = true;
        self.wheel.pending = Some(wheel_screen::PendingSpin {
            sector_id: sector.id,
            tag,
        });
        ctx.request_repaint();
        true
    }

    fn finish_wheel_spin(&mut self, ctx: &Context, now: f64) {
        self.wheel.spinning = false;
        self.wheel.rotation = self.wheel.spin_to;
        let pending = self.wheel.pending.take();
        if self.wheel.cancel_spin {
            self.wheel.cancel_spin = false;
            self.wheel.chaining = false;
            if self.wheel.chain_drawn > 0 {
                self.push_wheel_history();
            }
            self.wheel.chain_drawn = 0;
            return;
        }
        if let Some(pending) = pending {
            self.wheel.results.insert(
                pending.sector_id.clone(),
                xyz_core::wheel::SectorResult {
                    sector_id: pending.sector_id,
                    tag: pending.tag,
                    locked: false,
                    at: notes::now_ms(),
                },
            );
            if self.wheel.chaining {
                self.wheel.chain_drawn += 1;
                if self.start_wheel_spin(ctx, now, true, wheel_screen::CHAIN_SPIN_SECS) {
                    return;
                }
                self.wheel.chaining = false;
            }
            self.push_wheel_history();
        }
    }

    fn push_wheel_history(&mut self) {
        self.wheel.history.insert(
            0,
            xyz_core::wheel::HistoryItem {
                time: notes::now_ms(),
                snapshot: self.wheel.results.clone(),
            },
        );
        self.wheel.history.truncate(xyz_core::wheel::HISTORY_LIMIT);
        self.persist_wheel();
    }

    /// 任务队列面板（`QueuePanel.tsx`）：打开期间 4s 轮询 `/comfy/api/queue`。
    pub fn tick_queue_panel(&mut self, ctx: &Context, now: f64) {
        if self.queue_panel.loading {
            return;
        }
        if !self.queue_panel.loaded || now - self.queue_panel.last_poll >= 4.0 {
            self.queue_panel.last_poll = now;
            self.queue_panel_refresh(ctx);
        }
    }

    pub fn queue_panel_refresh(&mut self, ctx: &Context) {
        if self.queue_panel.loading {
            return;
        }
        self.queue_panel.loading = true;
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = api.get_json("/comfy/api/queue");
            let _ = tx.send(AppEvent::QueuePanel(result));
            ctx.request_repaint();
        });
    }

    pub fn queue_panel_remove(&mut self, ctx: &Context, prompt_id: &str) {
        if self.queue_panel.busy {
            return;
        }
        self.queue_panel.busy = true;
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let body = json!({ "delete": [prompt_id] });
        std::thread::spawn(move || {
            let result = api.delete_json("/comfy/api/queue", &body);
            let _ = tx.send(AppEvent::QueueAction {
                message: "已从队列移除".to_owned(),
                result,
            });
            ctx.request_repaint();
        });
    }

    pub fn queue_panel_clear(&mut self, ctx: &Context) {
        if self.queue_panel.busy {
            return;
        }
        self.queue_panel.busy = true;
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let body = json!({ "queue_running": [], "queue_pending": [] });
        std::thread::spawn(move || {
            let result = api.post_json("/comfy/api/queue", &body);
            let _ = tx.send(AppEvent::QueueAction {
                message: "队列已清空".to_owned(),
                result,
            });
            ctx.request_repaint();
        });
    }

    fn handle_queue_panel_event(&mut self, ctx: &Context, event: AppEvent, now: f64) {
        match event {
            AppEvent::QueuePanel(result) => {
                self.queue_panel.loading = false;
                self.queue_panel.loaded = true;
                if let Ok(value) = result {
                    let (running, pending) = parse_queue_panel(&value);
                    self.queue_panel.running = running;
                    self.queue_panel.pending = pending;
                }
            }
            AppEvent::QueueAction { message, result } => {
                self.queue_panel.busy = false;
                match result {
                    Ok(_) => {
                        self.push_toast(ToastKind::Success, &message, String::new(), now);
                        self.queue_panel.last_poll = 0.0;
                        self.queue_panel_refresh(ctx);
                    }
                    Err(err) => self.push_toast(ToastKind::Error, "队列操作失败", err, now),
                }
            }
            _ => {}
        }
    }

    /// 应用转盘结果：追加到目标模板正向提示词（去重；多人写 globalPrompt，其余写 base.positivePrompt）。
    pub fn apply_wheel_prompt(&mut self, now: f64) {
        let tags: Vec<String> =
            xyz_core::wheel::collect_result_tags(&self.wheel.results, &self.wheel.sectors)
                .iter()
                .map(|r| r.text_en.trim().to_owned())
                .filter(|t| !t.is_empty())
                .collect();
        if tags.is_empty() {
            return;
        }
        let text = tags.join(", ");
        let target = self.wheel.target.clone();
        let label = wheel_screen::TARGETS
            .iter()
            .find(|(id, _)| *id == target)
            .map(|(_, l)| *l)
            .unwrap_or("默认生图");
        match target.as_str() {
            "multi" => {
                let current = self.multi_tab.params.summary.clone();
                self.multi_tab.params.summary =
                    xyz_core::wheel::append_prompt_dedup(&current, &text);
                self.persist_multi_params();
            }
            "highres" => {
                let current = self.highres_tab.params.base.positive_edit_text();
                let next = xyz_core::wheel::append_prompt_dedup(&current, &text);
                self.highres_tab.params.base.set_positive_edit_text(next);
                self.persist_highres_params();
            }
            "anima" => {
                let current = self.anima_tab.params.base.positive_edit_text();
                let next = xyz_core::wheel::append_prompt_dedup(&current, &text);
                self.anima_tab.params.base.set_positive_edit_text(next);
                self.persist_anima_params();
            }
            _ => {
                let current = self.default_tab.params.positive_edit_text();
                let next = xyz_core::wheel::append_prompt_dedup(&current, &text);
                self.default_tab.params.set_positive_edit_text(next);
                self.persist_default_params();
            }
        }
        self.push_toast(
            ToastKind::Success,
            "转盘结果已应用",
            format!("已追加 {} 个词条到 {label} 正向提示词", tags.len()),
            now,
        );
    }

    fn handle_notes_loaded(&mut self, result: Result<Value, String>, now: f64) {
        self.notes.loading = false;
        self.notes.loaded = true;
        match result.and_then(|value| notes::parse_notes_response(&value)) {
            Ok((list, revision)) => {
                self.notes.notes = list;
                self.notes.revision = revision;
                let active_valid = self
                    .notes
                    .active_id
                    .as_ref()
                    .is_some_and(|id| self.notes.notes.iter().any(|n| &n.id == id));
                if !active_valid {
                    self.notes.active_id = self.notes.notes.first().map(|n| n.id.clone());
                }
            }
            Err(err) => self.push_toast(ToastKind::Error, "加载笔记失败", err, now),
        }
    }

    fn handle_notes_saved(
        &mut self,
        silent: bool,
        edit_seq: u64,
        outcome: NotesSaveOutcome,
        now: f64,
    ) {
        match outcome {
            NotesSaveOutcome::Saved { revision } => {
                if let Some(rev) = revision {
                    self.notes.revision = rev;
                }
                if edit_seq == self.notes.edit_seq {
                    self.notes.dirty = false;
                }
                self.notes.saving_until = now + 0.8;
                if !silent {
                    self.push_toast(ToastKind::Success, "笔记已保存", "", now);
                }
            }
            NotesSaveOutcome::Conflict { revision } => {
                if let Some(rev) = revision {
                    self.notes.revision = rev;
                }
                self.notes.dirty = true;
                self.notes.last_edit = now;
                self.notes.saving_until = now + 0.8;
                if !silent || now - self.notes.last_conflict_toast > notes::CONFLICT_TOAST_INTERVAL
                {
                    self.notes.last_conflict_toast = now;
                    self.push_toast(
                        ToastKind::Error,
                        "笔记保存冲突",
                        "笔记已在其他窗口被修改；本窗口的下一次保存将覆盖远端内容",
                        now,
                    );
                }
            }
            NotesSaveOutcome::Failed(err) => {
                self.notes.dirty = true;
                self.notes.last_edit = now;
                self.notes.saving_until = now + 0.8;
                if !silent {
                    self.push_toast(ToastKind::Error, "保存笔记失败", err, now);
                }
            }
        }
    }

    pub fn ensure_image(&mut self, ctx: &Context, path: &str) {
        if self.textures.contains(path)
            || self.pending_images.contains(path)
            || self.failed_images.contains(path)
        {
            return;
        }
        self.pending_images.insert(path.to_owned());
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let key = path.to_owned();
        std::thread::spawn(move || {
            let bytes = if key.starts_with("http://") || key.starts_with("https://") {
                api.get_url_status(&key, 20).and_then(|(status, bytes)| {
                    if (200..300).contains(&status) {
                        Ok(bytes)
                    } else {
                        Err(format!("{key} HTTP {status}"))
                    }
                })
            } else {
                api.get_bytes(&key)
            };
            let max_edge = if key.starts_with("/comfy/mossed/thumb/")
                || key.starts_with("/comfy/mossed/pose/img/thumb/")
            {
                xyz_media::THUMB_MAX_EDGE
            } else {
                xyz_media::TEXTURE_MAX_EDGE
            };
            let result = bytes
                .and_then(|bytes| xyz_media::decode_image(&bytes))
                .map(|image| xyz_media::cap_texture_max_edge(image, max_edge));
            let _ = tx.send(AppEvent::Image { key, result });
            ctx.request_repaint();
        });
    }

    fn handle_tagging_completed(&mut self, ctx: &Context, result: JobResult, now: f64) {
        let Some(job) = self.tagging_tab.job.clone() else {
            return;
        };
        match job.kind {
            TaggingJobKind::Wd14 | TaggingJobKind::ClSingle => {
                let title = if job.kind == TaggingJobKind::Wd14 {
                    "WD1.4 识别完成"
                } else {
                    "CL 单图识别完成"
                };
                let message = if result.texts.is_empty() {
                    "任务已完成"
                } else {
                    "标签已写入输出框"
                };
                self.tagging_tab.wd_tags = result.texts.join("\n");
                self.persist_wd_tags();
                self.results.insert(0, result);
                self.tagging_tab.job = None;
                self.progress.running = false;
                self.progress.value = 1.0;
                self.progress.max = 1.0;
                self.progress.label = "完成".to_owned();
                self.progress.node = None;
                self.preview = None;
                if self.modals.notifier.sound {
                    xyz_platform::shell::beep();
                }
                self.push_toast(ToastKind::Success, title, message, now);
            }
            TaggingJobKind::BatchCl | TaggingJobKind::BatchWd => {
                let mut job = job;
                job.success += 1;
                job.index += 1;
                if job.index < job.total {
                    self.tagging_tab.job = Some(job.clone());
                    self.submit_batch_item(ctx, job.index);
                } else {
                    self.tagging_tab.job = None;
                    self.progress.running = false;
                    self.progress.value = 1.0;
                    self.progress.max = 1.0;
                    self.progress.label = "完成".to_owned();
                    self.progress.node = None;
                    self.progress.batch = None;
                    self.preview = None;
                    self.push_toast(
                        ToastKind::Success,
                        "批量打标完成",
                        format!("成功处理 {} 张", job.success),
                        now,
                    );
                }
            }
        }
    }

    fn handle_tagging_failed(&mut self, err: String, now: f64) {
        let Some(job) = self.tagging_tab.job.take() else {
            return;
        };
        self.progress.running = false;
        self.progress.label = "失败".to_owned();
        self.progress.batch = None;
        self.preview = None;
        self.push_toast(ToastKind::Error, job.kind.fail_title(), err, now);
    }

    fn handle_tagging_interrupted(&mut self, now: f64) {
        let Some(job) = self.tagging_tab.job.take() else {
            return;
        };
        self.progress.running = false;
        self.progress.label = "已中断".to_owned();
        self.progress.batch = None;
        self.preview = None;
        if job.kind.is_batch() {
            self.push_toast(
                ToastKind::Success,
                "批量打标完成",
                format!("成功处理 {} 张", job.success),
                now,
            );
        } else {
            self.push_toast(ToastKind::Error, job.kind.fail_title(), "已中断", now);
        }
    }

    fn handle_gen_event(&mut self, ctx: &Context, event: GenEvent, now: f64) {
        if self.dataset_tab.queue.active {
            self.handle_dataset_gen_event(ctx, event, now);
            return;
        }
        if self.handle_wardrobe_gen_event(ctx, event.clone(), now) {
            return;
        }
        match event {
            GenEvent::Submitted { prompt_id } => {
                self.progress.prompt_id = Some(prompt_id);
                self.progress.running = true;
                self.progress.label = "已进入队列".to_owned();
            }
            GenEvent::Progress {
                prompt_id,
                node,
                value,
                max,
                label,
            } => {
                self.progress.prompt_id = Some(prompt_id);
                self.progress.node = node;
                self.progress.value = value;
                self.progress.max = max;
                self.progress.label = label;
                self.progress.running = true;
            }
            GenEvent::Preview { image, .. } => {
                self.preview =
                    Some(ctx.load_texture("gen-preview", image, egui::TextureOptions::LINEAR));
            }
            GenEvent::Completed { result } => {
                if self.tagging_tab.job.is_some() {
                    self.handle_tagging_completed(ctx, result, now);
                    return;
                }
                if self.xyz_queue.active {
                    if let Some(id) = self.xyz_queue.current_id.clone() {
                        let cancelled = self.xyz_queue.cancel_requested;
                        if let Some(index) =
                            self.xyz_tab.results.iter().position(|item| item.id == id)
                        {
                            if cancelled {
                                self.xyz_tab.results[index].status = XyzStatus::Cancelled;
                            } else {
                                self.xyz_tab.results[index].status = XyzStatus::Success;
                                self.xyz_tab.results[index].result = Some(result.clone());
                                self.results.insert(0, result);
                            }
                        }
                        self.xyz_queue.done += 1;
                        self.xyz_queue.current_id = None;
                        self.preview = None;
                        self.progress.running = false;
                        self.advance_xyz_queue(ctx);
                        return;
                    }
                }
                self.results.insert(0, result);
                self.progress.running = false;
                self.progress.value = 1.0;
                self.progress.max = 1.0;
                self.progress.label = "完成".to_owned();
                self.progress.node = None;
                self.preview = None;
                if self.modals.notifier.sound {
                    xyz_platform::shell::beep();
                }
                self.push_toast(ToastKind::Success, "生成完成", "", now);
            }
            GenEvent::Interrupted => {
                if self.tagging_tab.job.is_some() {
                    self.handle_tagging_interrupted(now);
                    return;
                }
                if self.xyz_queue.active {
                    if let Some(id) = self.xyz_queue.current_id.clone() {
                        if let Some(index) =
                            self.xyz_tab.results.iter().position(|item| item.id == id)
                        {
                            self.xyz_tab.results[index].status = XyzStatus::Cancelled;
                        }
                    }
                    self.cancel_pending_xyz();
                    return;
                }
                self.progress.running = false;
                self.progress.label = "已中断".to_owned();
                self.progress.value = 0.0;
                self.preview = None;
            }
            GenEvent::Failed(err) => {
                if self.tagging_tab.job.is_some() {
                    self.handle_tagging_failed(err, now);
                    return;
                }
                if self.xyz_queue.active {
                    if let Some(id) = self.xyz_queue.current_id.clone() {
                        let cancelled = self.xyz_queue.cancel_requested;
                        let mut label = String::new();
                        if let Some(index) =
                            self.xyz_tab.results.iter().position(|item| item.id == id)
                        {
                            label = self.xyz_tab.results[index].label.clone();
                            if cancelled {
                                self.xyz_tab.results[index].status = XyzStatus::Cancelled;
                            } else {
                                self.xyz_tab.results[index].status = XyzStatus::Failed;
                                self.xyz_tab.results[index].error = Some(err.clone());
                            }
                        }
                        self.xyz_queue.done += 1;
                        self.xyz_queue.current_id = None;
                        self.preview = None;
                        self.progress.running = false;
                        if !cancelled {
                            self.push_toast(
                                ToastKind::Error,
                                format!("XYZ 组合失败：{label}"),
                                err,
                                now,
                            );
                        }
                        self.advance_xyz_queue(ctx);
                        return;
                    }
                }
                self.progress.running = false;
                self.progress.label = "失败".to_owned();
                self.preview = None;
                self.push_toast(ToastKind::Error, "生成失败", err, now);
            }
        }
    }

    pub fn persist(&mut self, key: &str, value: Value) {
        self.pending_writes.insert(key.to_owned(), value);
    }

    pub fn flush_writes(&mut self, ctx: &Context, now: f64) {
        if !self.ui_state_loaded
            || self.ui_state_load_failed
            || self.pending_writes.is_empty()
            || now - self.last_write_flush < 0.8
        {
            return;
        }
        self.last_write_flush = now;
        let entries = std::mem::take(&mut self.pending_writes);
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            let body = json!({ "entries": Value::Object(entries) });
            AppEvent::UiStateSaved(api.put_json("/api/ui-state", &body))
        });
    }

    pub fn set_theme_library(&mut self, ctx: &Context, library: ThemeLibraryState, persist: bool) {
        let library = theme::normalize_theme_library(
            Some(&serde_json::to_value(&library).unwrap_or(Value::Null)),
            None,
            false,
        );
        self.theme_library = library;
        let active = theme::get_active_theme(&self.theme_library).clone();
        self.theme = Arc::new(Theme::from_definition(&active));
        self.theme.apply(ctx);
        if persist {
            self.persist(
                theme::THEME_LIBRARY_KEY,
                serde_json::to_value(&self.theme_library).unwrap_or(Value::Null),
            );
        }
        self.load_wallpaper(ctx);
        self.sync_window_appearance();
    }

    pub fn toggle_theme(&mut self, ctx: &Context) {
        let mut library = self.theme_library.clone();
        let active = theme::get_active_theme(&library).clone();
        let next_dark = !self.theme.is_dark();
        if active.builtin {
            library.active_theme_id = if next_dark {
                theme::BUILTIN_DARK_ID.to_owned()
            } else {
                theme::BUILTIN_LIGHT_ID.to_owned()
            };
        } else {
            let base = if next_dark {
                xyz_ui::tokens::ThemeBase::Dark
            } else {
                xyz_ui::tokens::ThemeBase::Light
            };
            for item in &mut library.themes {
                if item.id == active.id {
                    item.base = base;
                }
            }
        }
        self.set_theme_library(ctx, library, true);
    }

    pub fn set_active_theme(&mut self, ctx: &Context, id: &str) {
        let mut library = self.theme_library.clone();
        if library.themes.iter().any(|t| t.id == id) {
            library.active_theme_id = id.to_owned();
            self.set_theme_library(ctx, library, true);
        }
    }

    pub fn open_launcher(&mut self, ctx: &Context) {
        self.modals.launcher.loading = true;
        self.modals.launcher.error = None;
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            AppEvent::LauncherTools(modals::fetch_launcher_tools(&api))
        });
    }

    pub fn launcher_save(&mut self, ctx: &Context, form: LauncherForm) {
        self.modals.launcher.saving = true;
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            AppEvent::LauncherSaved(modals::save_launcher_tool(&api, &form))
        });
    }

    pub fn launcher_delete(&mut self, ctx: &Context, id: &str) {
        let api = self.api.clone();
        let id = id.to_owned();
        spawn_task(ctx, &self.tx, move || {
            AppEvent::LauncherDeleted(modals::delete_launcher_tool(&api, &id))
        });
    }

    pub fn launcher_run(&mut self, ctx: &Context, id: &str, name: &str) {
        let api = self.api.clone();
        let id = id.to_owned();
        let name = name.to_owned();
        spawn_task(ctx, &self.tx, move || {
            let result = modals::run_launcher_tool(&api, &id);
            AppEvent::LauncherRan { name, result }
        });
    }

    pub fn launcher_extract_icon(&mut self, ctx: &Context, path: String) {
        self.modals.launcher.icon_busy = true;
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            AppEvent::LauncherIcon(modals::extract_launcher_icon(&api, &path))
        });
    }

    pub fn notifier_update(&mut self, settings: NotifierSettings) {
        self.modals.notifier = settings;
        if let Ok(value) = serde_json::to_value(&self.modals.notifier) {
            self.persist(NOTIFIER_KEY, value);
        }
    }

    pub fn request_welcome(&mut self) {
        self.pending_welcome = true;
    }

    pub fn close_welcome(&mut self) {
        self.welcome_seen = true;
        self.persist(WELCOME_KEY, Value::Bool(true));
    }

    pub fn theme_panel_open(&mut self) {
        self.theme_panel.open(&self.theme_library);
    }

    pub fn theme_panel_patch_active(
        &mut self,
        ctx: &Context,
        patch: impl FnOnce(&mut ThemeDefinition),
    ) {
        let mut library = self.theme_library.clone();
        let active_id = library.active_theme_id.clone();
        let Some(theme_def) = library.themes.iter_mut().find(|t| t.id == active_id) else {
            return;
        };
        patch(theme_def);
        theme_def.updated_at = notes::now_ms();
        self.set_theme_library(ctx, library, true);
    }

    /// 当前主题不可编辑（内置 / 预置）时，复制成一份可编辑副本并应用。
    /// 壁纸等编辑入口在只读主题上直接改动时调用，避免「点了没反应」。
    pub fn theme_panel_ensure_editable(&mut self, ctx: &Context) {
        let active = theme::get_active_theme(&self.theme_library).clone();
        if theme::is_theme_editable(&active) {
            return;
        }
        let now = notes::now_ms();
        let name = theme::next_theme_name(&self.theme_library.themes);
        let copy = theme::duplicate_theme(&active, &name, theme::new_theme_id(now), now);
        self.theme_panel_upsert(ctx, copy, true);
    }

    pub fn theme_panel_upsert(&mut self, ctx: &Context, theme_def: ThemeDefinition, apply: bool) {
        let mut library = self.theme_library.clone();
        if let Some(existing) = library.themes.iter_mut().find(|t| t.id == theme_def.id) {
            *existing = theme_def.clone();
        } else {
            library.themes.push(theme_def.clone());
        }
        if apply {
            library.active_theme_id = theme_def.id.clone();
        }
        self.set_theme_library(ctx, library, true);
    }

    pub fn theme_panel_remove(&mut self, ctx: &Context, id: &str) {
        let mut library = self.theme_library.clone();
        if !library
            .themes
            .iter()
            .any(|t| t.id == id && theme::is_theme_editable(t))
        {
            return;
        }
        library.themes.retain(|t| t.id != id);
        if library.active_theme_id == id {
            library.active_theme_id = theme::BUILTIN_LIGHT_ID.to_owned();
        }
        self.set_theme_library(ctx, library, true);
    }

    pub fn theme_panel_duplicate(&mut self, ctx: &Context, id: &str) {
        let Some(source) = self
            .theme_library
            .themes
            .iter()
            .find(|t| t.id == id)
            .cloned()
        else {
            return;
        };
        let now = notes::now_ms();
        let copy = theme::duplicate_theme(
            &source,
            &format!("{} 副本", source.name),
            theme::new_theme_id(now),
            now,
        );
        self.theme_panel_upsert(ctx, copy, true);
    }

    pub fn theme_panel_create(&mut self, ctx: &Context) {
        let active = theme::get_active_theme(&self.theme_library).clone();
        let now = notes::now_ms();
        let name = theme::next_theme_name(&self.theme_library.themes);
        let fresh = theme::duplicate_theme(&active, &name, theme::new_theme_id(now), now);
        self.theme_panel_upsert(ctx, fresh, true);
    }

    pub fn theme_panel_restore(&mut self, ctx: &Context) {
        if let Some(snapshot) = self.theme_panel.snapshot.clone() {
            self.set_theme_library(ctx, snapshot, true);
        }
    }

    pub fn theme_panel_set_base(&mut self, ctx: &Context, base: xyz_ui::tokens::ThemeBase) {
        let active = theme::get_active_theme(&self.theme_library).clone();
        if theme::is_theme_editable(&active) {
            self.theme_panel_patch_active(ctx, |t| t.base = base);
        } else if active.builtin {
            let id = if base == xyz_ui::tokens::ThemeBase::Dark {
                theme::BUILTIN_DARK_ID
            } else {
                theme::BUILTIN_LIGHT_ID
            };
            self.set_active_theme(ctx, id);
        }
    }

    pub fn theme_panel_set_window_chrome(&mut self, ctx: &Context, on: bool) {
        let mut library = self.theme_library.clone();
        library.window_chrome = on;
        self.set_theme_library(ctx, library, true);
    }

    pub fn theme_panel_set_caption(
        &mut self,
        ctx: &Context,
        mode: CaptionMode,
        color: Option<String>,
    ) {
        let mut library = self.theme_library.clone();
        library.caption_mode = mode;
        if let Some(color) = color {
            library.caption_color = Some(color);
        }
        self.set_theme_library(ctx, library, true);
    }

    pub fn theme_panel_upload_wallpaper(&mut self, ctx: &Context, path: std::path::PathBuf) {
        self.theme_panel.wallpaper_busy = true;
        self.theme_panel.wallpaper_error = None;
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = crate::theme_panel::upload_wallpaper(&api, &path);
            let _ = tx.send(AppEvent::WallpaperUploaded(result));
            ctx.request_repaint();
        });
    }

    pub fn load_wallpaper(&mut self, ctx: &Context) {
        let active = theme::get_active_theme(&self.theme_library).clone();
        let url = theme::wallpaper_url(&active.wallpaper);
        let blur = active.wallpaper.blur;
        if url == self.wallpaper_url
            && blur == self.wallpaper_blur
            && (self.wallpaper.is_some() || self.wallpaper_loading)
        {
            return;
        }
        let same_source = url == self.wallpaper_url;
        self.wallpaper_url = url.clone();
        self.wallpaper_blur = blur;
        if !same_source {
            self.wallpaper = None;
            self.wallpaper_tint = None;
            self.wallpaper_tone = None;
        }
        if url.is_empty() {
            self.wallpaper = None;
            self.wallpaper_tint = None;
            self.wallpaper_tone = None;
            self.wallpaper_loading = false;
            return;
        }
        self.wallpaper_loading = true;
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            let bytes = if url.starts_with("http://") || url.starts_with("https://") {
                api.get_external_bytes(&url)
            } else {
                api.get_bytes(&url)
            };
            let result = bytes.and_then(|bytes| decode_image(&bytes));
            AppEvent::Wallpaper { url, blur, result }
        });
    }

    pub fn sync_window_appearance(&mut self) {
        if self.hwnd == 0 {
            return;
        }
        let active = theme::get_active_theme(&self.theme_library).clone();
        let appearance = derive_appearance(
            &self.theme,
            &self.theme_library,
            &active,
            self.wallpaper_tint,
            self.wallpaper_tone,
        );
        if self.last_appearance.as_ref() == Some(&appearance) {
            return;
        }
        dwm::apply(self.hwnd, &appearance);
        self.last_appearance = Some(appearance.clone());
        self.persist(
            KEY_WINDOW_APPEARANCE,
            json!({
                "dark": appearance.dark,
                "captionColor": appearance.caption_color,
                "textColor": appearance.text_color,
                "borderColor": appearance.border_color,
            }),
        );
    }

    pub fn push_toast(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        message: impl Into<String>,
        now: f64,
    ) {
        let title = title.into();
        let message = message.into();
        self.notification_log.insert(
            0,
            NotificationRecord {
                kind,
                title: title.clone(),
                message: message.clone(),
            },
        );
        self.notification_log.truncate(50);
        self.toasts.push(kind, title, message, now);
    }

    pub fn handle_event(&mut self, ctx: &Context, event: AppEvent, now: f64) {
        match event {
            AppEvent::UiState(Ok(value)) => self.apply_ui_state(ctx, &value),
            AppEvent::UiState(Err(err)) => {
                self.ui_state_loaded = true;
                self.ui_state_load_failed = true;
                self.push_toast(ToastKind::Error, "读取界面状态失败", err, now);
            }
            AppEvent::UiStateSaved(Err(err)) => {
                eprintln!("[ui-state] 保存失败: {err}");
            }
            AppEvent::UiStateSaved(Ok(_)) => {}
            AppEvent::Connection(info) => self.connection = info,
            AppEvent::Vram(info) => self.vram = info,
            AppEvent::Wallpaper { url, blur, result } => {
                if url != self.wallpaper_url || blur != self.wallpaper_blur {
                    return;
                }
                self.wallpaper_loading = false;
                match result {
                    Ok(image) => {
                        self.wallpaper_tint = Some(top_band_tint(&image));
                        self.wallpaper_tone = Some(glass::wallpaper_tone(&image));
                        let texture =
                            WallpaperTexture::from_image(ctx, "xyz-wallpaper", image, blur);
                        self.wallpaper = Some(texture);
                        self.sync_window_appearance();
                    }
                    Err(err) => {
                        self.push_toast(ToastKind::Error, "壁纸加载失败", err, now);
                    }
                }
            }
            AppEvent::Toast(kind, title, message) => self.push_toast(kind, title, message, now),
            AppEvent::Gen(event) => self.handle_gen_event(ctx, event, now),
            AppEvent::MossEditorial(event) => self.handle_moss_editorial_event(ctx, event, now),
            AppEvent::Options(options) => {
                self.default_tab.options = *options;
                self.default_tab.options_loaded = true;
                if !self
                    .default_tab
                    .options
                    .checkpoints
                    .contains(&self.default_tab.params.checkpoint)
                {
                    if let Some(first) = self.default_tab.options.checkpoints.first() {
                        self.default_tab.params.checkpoint = first.clone();
                    }
                }
            }
            AppEvent::Image { key, result } => {
                self.pending_images.remove(&key);
                match result {
                    Ok(image) => {
                        self.textures.insert(ctx, &key, image);
                    }
                    Err(err) => {
                        let silent = is_silent_image_key(&key);
                        if silent
                            || err.contains("HTTP 404")
                            || err.contains("HTTP 403")
                            || err.contains("HTTP 400")
                        {
                            self.failed_images.insert(key.clone());
                        }
                        if !silent {
                            self.push_toast(ToastKind::Error, "图片加载失败", err, now);
                        }
                    }
                }
            }
            AppEvent::ReferenceUploaded { target, result } => match result {
                Ok(name) => {
                    match target.as_str() {
                        "multi" => {
                            let img2img = self
                                .multi_tab
                                .params
                                .base
                                .img2img
                                .get_or_insert_with(Default::default);
                            img2img.image_name = name.clone();
                            self.persist_multi_params();
                        }
                        "highres" => {
                            let img2img = self
                                .highres_tab
                                .params
                                .base
                                .img2img
                                .get_or_insert_with(Default::default);
                            img2img.image_name = name.clone();
                            self.persist_highres_params();
                        }
                        "anima" => {
                            self.anima_tab.params.img2img.image_name = name.clone();
                            self.persist_anima_params();
                        }
                        _ => {
                            let img2img = self
                                .default_tab
                                .params
                                .img2img
                                .get_or_insert_with(Default::default);
                            img2img.image_name = name.clone();
                            self.persist_default_params();
                        }
                    }
                    self.push_toast(ToastKind::Success, "参考图已上传", name, now);
                }
                Err(err) => self.push_toast(ToastKind::Error, "参考图上传失败", err, now),
            },
            AppEvent::XyzLibrary(result) => {
                self.xyz_tab.library_loading = false;
                self.xyz_tab.library_loaded = true;
                if let Ok(names) = result {
                    self.xyz_tab.library_names = names;
                }
            }
            AppEvent::XyzReviewProgress { done, total } => {
                self.xyz_tab.review.progress = Some((done, total));
            }
            AppEvent::XyzReviewDone(result) => {
                self.xyz_tab.review.reviewing = false;
                self.xyz_tab.review.progress = None;
                if let Ok(outcome) = result {
                    self.xyz_tab.review.scores_by_url = outcome.scores_by_url;
                    self.xyz_tab.review.best_urls = outcome.best_urls;
                    self.xyz_tab.review.insights = outcome.insights;
                    self.xyz_tab.review.samples = outcome.samples;
                    self.xyz_tab.review.reviewed_at = crate::screens::notes::now_ms() as u64;
                }
            }
            AppEvent::TaggingUploaded { kind, result } => match result {
                Ok(name) => match kind {
                    TaggingJobKind::Wd14 => self.submit_wd14(ctx, name),
                    TaggingJobKind::ClSingle => self.submit_cl_single(ctx, name),
                    _ => {}
                },
                Err(err) => {
                    self.tagging_tab.job = None;
                    self.progress.running = false;
                    self.progress.label = "失败".to_owned();
                    self.progress.batch = None;
                    self.preview = None;
                    self.push_toast(ToastKind::Error, kind.fail_title(), err, now);
                }
            },
            AppEvent::MobileTasks(result) => {
                self.tagging_tab.mobile_loading = false;
                self.tagging_tab.mobile_loaded = true;
                if let Ok(tasks) = result {
                    self.tagging_tab.mobile_tasks = tasks;
                }
            }
            AppEvent::MobileInfo(result) => {
                self.tagging_tab.mobile_info_loading = false;
                match result {
                    Ok(info) => {
                        self.tagging_tab.qr = if info.mobile_url.is_empty() {
                            None
                        } else {
                            QrMatrix::encode(&info.mobile_url)
                        };
                        self.tagging_tab.mobile_info = Some(info);
                        self.tagging_tab.mobile_info_error.clear();
                    }
                    Err(err) => {
                        self.tagging_tab.mobile_info = None;
                        self.tagging_tab.qr = None;
                        self.tagging_tab.mobile_info_error = err;
                    }
                }
            }
            AppEvent::MobileTaskDeleted(result) => {
                if let Err(err) = result {
                    self.push_toast(ToastKind::Error, "删除手机任务失败", err, now);
                    self.tagging_tab.mobile_last_poll = 0.0;
                }
            }
            AppEvent::MobileTasksCleared(result) => {
                if let Err(err) = result {
                    self.push_toast(ToastKind::Error, "清空手机任务失败", err, now);
                    self.tagging_tab.mobile_last_poll = 0.0;
                }
            }
            AppEvent::FolderBrowse { key, result } => {
                let entry = self.tagging_tab.folder_browse.entry(key).or_default();
                entry.loading = false;
                match result {
                    Ok(data) => {
                        entry.path = data.path;
                        entry.parent = data.parent;
                        entry.folders = data.folders;
                        entry.error.clear();
                    }
                    Err(err) => {
                        entry.path = None;
                        entry.parent = None;
                        entry.folders.clear();
                        entry.error = err;
                    }
                }
            }
            event @ (AppEvent::LoraList { .. }
            | AppEvent::LoraExampleFiles { .. }
            | AppEvent::LoraExampleInfo { .. }
            | AppEvent::LoraExampleStatus(_)
            | AppEvent::LoraDetailLoaded { .. }
            | AppEvent::LoraRecipes { .. }
            | AppEvent::LoraTriggerRead { .. }
            | AppEvent::LoraTriggerExtracted { .. }
            | AppEvent::LoraTriggerSaved { .. }
            | AppEvent::LoraRecipeSyntax { .. }
            | AppEvent::LoraRenamed { .. }
            | AppEvent::LoraPullAll(_)
            | AppEvent::LoraPullOne { .. }
            | AppEvent::LoraSettingsLoaded(_)
            | AppEvent::LoraSettingsSaved { .. }) => self.handle_lora_event(ctx, event, now),
            event @ (AppEvent::AnimaData { .. }
            | AppEvent::AnimaGachaDone(_)
            | AppEvent::AnimaDanbooruDone(_)
            | AppEvent::AnimaDanbooruUploaded(_)) => {
                self.handle_anima_library_event(ctx, event, now)
            }
            AppEvent::DatasetCaptionDone(result) => {
                self.handle_dataset_caption_done(ctx, result, now)
            }
            AppEvent::DatasetRecovered(recovered) => self.handle_dataset_recovered(recovered, now),
            AppEvent::DatasetImageService(result) => self.handle_dataset_image_service(result, now),
            AppEvent::DatasetReferenceUploaded(result) => {
                self.handle_dataset_reference_uploaded(result)
            }
            event @ (AppEvent::WardrobeData(_)
            | AppEvent::WardrobeThumb { .. }
            | AppEvent::WardrobeImageService(_)) => self.handle_wardrobe_event(ctx, event, now),
            event @ (AppEvent::QueuePanel(_) | AppEvent::QueueAction { .. }) => {
                self.handle_queue_panel_event(ctx, event, now)
            }
            AppEvent::Wildcards(map) => self.wildcards = map,
            AppEvent::NotesLoaded(result) => self.handle_notes_loaded(result, now),
            AppEvent::NotesSaved {
                silent,
                edit_seq,
                outcome,
            } => self.handle_notes_saved(silent, edit_seq, outcome, now),
            AppEvent::HandwritingUploaded { result, drawn } => {
                self.text_tab.uploading = false;
                match result {
                    Ok((image_name, mask_name)) => {
                        let dt = self
                            .default_tab
                            .params
                            .draw_text
                            .get_or_insert_with(Default::default);
                        let hw = dt.handwriting.get_or_insert_with(Default::default);
                        hw.enabled = true;
                        hw.image_name = image_name.clone();
                        hw.mask_name = mask_name;
                        hw.drawn_width = Some(drawn.0 as f64);
                        hw.drawn_height = Some(drawn.1 as f64);
                        self.text_tab.board = None;
                        let url = format!(
                            "/comfy/api/view?filename={}&type=input",
                            xyz_core::exampleimages::query_escape(&image_name)
                        );
                        self.textures.remove(&url);
                        self.failed_images.remove(&url);
                        self.persist_default_params();
                        self.push_toast(ToastKind::Success, "手写层已上传", image_name, now);
                    }
                    Err(err) => {
                        if let Some(board) = self.text_tab.board.as_mut() {
                            board.error = err.clone();
                        }
                        self.push_toast(ToastKind::Error, "手写层上传失败", err, now);
                    }
                }
            }
            AppEvent::HandwritingBase(result) => {
                if let Some(board) = self.text_tab.board.as_mut() {
                    match result {
                        Ok(bytes) => board.set_base(ctx, bytes),
                        Err(err) => {
                            board.base_loading = false;
                            board.error = err;
                        }
                    }
                }
            }
            AppEvent::WatermarkBaked { key, result } => {
                self.watermark_bake.uploading = false;
                let desired = self.watermark_auto && !self.watermark_params.text.trim().is_empty();
                if desired && self.watermark_bake_key() == key {
                    match result {
                        Ok((image_name, mask_name)) => {
                            self.watermark_baked = true;
                            self.watermark_bake.baked_key = Some(key);
                            self.write_watermark_config(Some((image_name, mask_name)));
                        }
                        Err(err) => {
                            self.watermark_baked = false;
                            self.watermark_bake.baked_key = None;
                            self.write_watermark_config(None);
                            self.push_toast(
                                ToastKind::Error,
                                "自动水印烙入失败",
                                format!(
                                    "回退为仅前端叠加；请检查 ComfyUI 连接后重新调整水印参数（{err}）"
                                ),
                                now,
                            );
                        }
                    }
                }
            }
            AppEvent::WatermarkSource { source, result } => {
                if let Some(modal) = self.watermark_modal.as_mut() {
                    if modal.source == source {
                        modal.loading = false;
                        match result {
                            Ok(image) => {
                                modal.base = Some(image);
                                modal.error = None;
                                modal.pending_key = None;
                                modal.preview_key = None;
                            }
                            Err(err) => modal.error = Some(err),
                        }
                    }
                }
            }
            AppEvent::WatermarkPreview { key, result } => {
                let current_key = self.watermark_bake_key();
                if let Some(modal) = self.watermark_modal.as_mut() {
                    modal.rendering = false;
                    if current_key == key {
                        match result {
                            Ok(image) => {
                                modal.preview = Some(ctx.load_texture(
                                    "watermark-preview",
                                    image,
                                    egui::TextureOptions::LINEAR,
                                ));
                                modal.preview_key = Some(key);
                                modal.error = None;
                            }
                            Err(err) => modal.error = Some(err),
                        }
                    }
                }
            }
            AppEvent::NoobaiService(result) => {
                self.noobai.loading = false;
                self.noobai.loaded = true;
                match result {
                    Ok(url) => {
                        self.noobai.url = Some(url);
                        self.noobai.error = None;
                    }
                    Err(err) => self.noobai.error = Some(err),
                }
            }
            AppEvent::Noobai { key, result } => {
                noobai_screen::handle_event(self, ctx, &key, result, now);
            }
            AppEvent::LauncherTools(result) => {
                self.modals.launcher.loading = false;
                self.modals.launcher.loaded = true;
                match result {
                    Ok(tools) => {
                        self.modals.launcher.tools = tools;
                        self.modals.launcher.error = None;
                    }
                    Err(err) => self.modals.launcher.error = Some(err),
                }
            }
            AppEvent::LauncherSaved(result) => {
                self.modals.launcher.saving = false;
                match result {
                    Ok(()) => {
                        self.modals.launcher.form = None;
                        self.push_toast(ToastKind::Success, "工具已保存", "", now);
                        self.open_launcher(ctx);
                    }
                    Err(err) => self.push_toast(ToastKind::Error, "保存失败", err, now),
                }
            }
            AppEvent::LauncherDeleted(result) => match result {
                Ok(()) => {
                    self.push_toast(ToastKind::Success, "工具已删除", "", now);
                    self.open_launcher(ctx);
                }
                Err(err) => self.push_toast(ToastKind::Error, "删除失败", err, now),
            },
            AppEvent::LauncherRan { name, result } => match result {
                Ok(()) => self.push_toast(ToastKind::Success, format!("已启动「{name}」"), "", now),
                Err(err) => self.push_toast(ToastKind::Error, "启动失败", err, now),
            },
            AppEvent::LauncherIcon(result) => {
                self.modals.launcher.icon_busy = false;
                match result {
                    Ok(icon) => {
                        if let Some(form) = self.modals.launcher.form.as_mut() {
                            form.icon = icon;
                        }
                    }
                    Err(err) => self.push_toast(ToastKind::Error, "图标提取失败", err, now),
                }
            }
            AppEvent::WallpaperUploaded(result) => {
                self.theme_panel.wallpaper_busy = false;
                match result {
                    Ok(reference) => {
                        self.theme_panel.wallpaper_error = None;
                        self.theme_panel_patch_active(ctx, |t| {
                            t.wallpaper.kind = theme::WallpaperKind::File;
                            t.wallpaper.reference = Some(reference);
                            t.wallpaper.url = None;
                        });
                    }
                    Err(err) => self.theme_panel.wallpaper_error = Some(err),
                }
            }
            AppEvent::WheelLibrary(result) => {
                self.wheel.loading = false;
                match result {
                    Ok(records) => {
                        self.wheel.records = records;
                        self.wheel.loaded = true;
                        self.wheel.error = None;
                        self.wheel.pools_dirty = true;
                    }
                    Err(err) => self.wheel.error = Some(err),
                }
            }
            AppEvent::NoteImage(result) => match result {
                Ok(data_url) => {
                    let mut added = false;
                    if let Some(note) = self.notes.active_mut() {
                        if note.images.len() < notes::MAX_IMAGES_PER_NOTE {
                            note.images.push(data_url);
                            added = true;
                        }
                    }
                    if added {
                        self.notes.touch(now);
                    }
                }
                Err(err) => self.push_toast(ToastKind::Error, "添加图片失败", err, now),
            },
            AppEvent::PromptDictionary(result) => {
                self.prompt.dictionary_loading = false;
                match result {
                    Ok(entries) => {
                        self.prompt.dictionary = Arc::new(entries);
                        self.prompt.dictionary_error = None;
                        self.prompt.editor.loading = false;
                        self.prompt.editor.error = None;
                    }
                    Err(err) => {
                        self.prompt.dictionary_error = Some(err.clone());
                        self.prompt.editor.loading = false;
                        self.prompt.editor.error = Some(err);
                    }
                }
            }
            AppEvent::PromptsLoaded(result) => {
                self.prompt.prompts_loading = false;
                match result {
                    Ok(data) => self.prompt.prompts = data,
                    Err(err) => eprintln!("[prompts] 读取失败: {err}"),
                }
            }
            AppEvent::PromptsSaved(result) => match result {
                Ok(revision) => self.prompt.prompts.revision = revision,
                Err(err) => eprintln!("[prompts] 保存失败: {err}"),
            },
            AppEvent::TranslationDone { target, result } => {
                self.handle_translation_done(target, result, now)
            }
            AppEvent::WildcardFiles(result) => {
                self.prompt.wildcards.loading = false;
                match result {
                    Ok(files) => {
                        self.prompt.wildcards.error = None;
                        for file in &files {
                            let entries = xyz_core::prompt::parse_wildcard_txt(&file.content);
                            if entries.is_empty() {
                                self.wildcards.remove(&file.name);
                            } else {
                                self.wildcards.insert(file.name.clone(), entries);
                            }
                        }
                        self.prompt.wildcards.files = files;
                    }
                    Err(_) => self.prompt.wildcards.error = Some("通配符词库加载失败".to_owned()),
                }
            }
            AppEvent::WildcardSaved { name, result } => {
                self.prompt.wildcards.saving = false;
                match result {
                    Ok(revision) => {
                        let draft = self.prompt.wildcards.draft.clone();
                        if let Some(file) = self
                            .prompt
                            .wildcards
                            .files
                            .iter_mut()
                            .find(|file| file.name == name)
                        {
                            file.revision = revision;
                            file.content = draft;
                            file.missing = false;
                        }
                        self.prompt.wildcards.editing = None;
                        self.push_toast(
                            ToastKind::Success,
                            "词库已保存",
                            format!("__{name}__ 已更新，引用即时生效"),
                            now,
                        );
                        self.wildcard_helper_refresh(ctx);
                    }
                    Err(WildcardSaveError::Conflict(message)) => {
                        self.push_toast(ToastKind::Error, "词库已被其它窗口修改", message, now)
                    }
                    Err(WildcardSaveError::Other(message)) => {
                        self.push_toast(ToastKind::Error, "词库保存失败", message, now)
                    }
                }
            }
            AppEvent::PromptImportDone(result) => {
                self.prompt.editor.importing_network = false;
                match result {
                    Ok(entries) => {
                        let count = entries.len();
                        self.prompt.prompts.custom_entries.splice(0..0, entries);
                        self.prompt.editor.import_url.clear();
                        self.persist_prompts(ctx);
                        self.push_toast(
                            ToastKind::Success,
                            "导入完成",
                            format!("成功导入 {count} 条网络词条"),
                            now,
                        );
                    }
                    Err(err) => self.push_toast(ToastKind::Error, "网络导入失败", err, now),
                }
            }
        }
    }

    fn handle_translation_done(
        &mut self,
        target: TranslationTarget,
        result: Result<String, String>,
        now: f64,
    ) {
        match target {
            TranslationTarget::Tool => {
                self.prompt.translation.translating = false;
                match result {
                    Ok(text) => self.prompt.translation.output = text,
                    Err(err) => self.push_toast(ToastKind::Error, "翻译失败", err, now),
                }
            }
            TranslationTarget::EditorBase(side) => {
                self.prompt.editor.translating = false;
                match result {
                    Ok(text) => *self.prompt.editor.base_mut(side) = text,
                    Err(err) => self.push_toast(ToastKind::Error, "翻译失败", err, now),
                }
            }
            TranslationTarget::TagBlock { target, index, .. } => {
                let blocks = match target {
                    TagBlockTarget::Editor => &mut self.prompt.editor.tag_blocks,
                    _ => self.prompt.tab_tag_blocks.entry(target).or_default(),
                };
                blocks.translating.remove(&index);
                match result {
                    Ok(text) => {
                        blocks.translations.insert(index, text);
                    }
                    Err(err) => self.push_toast(ToastKind::Error, "翻译失败", err, now),
                }
            }
            TranslationTarget::Field { key } => {
                self.prompt.translating_prompts.remove(&key.collapse_key());
                match result {
                    Ok(text) => self.apply_prompt_field_translation(key, text),
                    Err(err) => self.push_toast(ToastKind::Error, "翻译失败", err, now),
                }
            }
        }
    }

    /// 生成页签提示词输入框「翻译为英文」结果回填（对齐 TS `TextAreaField.handleTranslate`）。
    pub fn apply_prompt_field_translation(&mut self, key: PromptFieldKey, text: String) {
        let detailer_prompt = |detailer: &mut xyz_core::workflow::DetailerParams| {
            detailer.prompt = if text.is_empty() {
                None
            } else {
                Some(text.clone())
            };
        };
        match key {
            PromptFieldKey::DefaultPositive => {
                self.default_tab.params.positive_prompt = text;
                self.persist_default_params();
            }
            PromptFieldKey::DefaultNegative => {
                self.default_tab.params.negative_prompt = text;
                self.persist_default_params();
            }
            PromptFieldKey::DefaultBlock(kind) => {
                set_prompt_block(&mut self.default_tab.params, kind, text);
                self.persist_default_params();
            }
            PromptFieldKey::MultiNegative => {
                self.multi_tab.params.base.negative_prompt = text;
                self.persist_multi_params();
            }
            PromptFieldKey::MultiGlobal => {
                self.multi_tab.params.summary = text;
                self.persist_multi_params();
            }
            PromptFieldKey::HighresPositive => {
                self.highres_tab.params.base.positive_prompt = text;
                self.persist_highres_params();
            }
            PromptFieldKey::HighresNegative => {
                self.highres_tab.params.base.negative_prompt = text;
                self.persist_highres_params();
            }
            PromptFieldKey::HighresBlock(kind) => {
                set_prompt_block(&mut self.highres_tab.params.base, kind, text);
                self.persist_highres_params();
            }
            PromptFieldKey::HighresDetailer(index) => {
                let params = &mut self.highres_tab.params;
                match index {
                    0 => detailer_prompt(&mut params.segs_detailer),
                    1 => detailer_prompt(&mut params.hand_detailer),
                    2 => detailer_prompt(&mut params.face_detailer),
                    3 => detailer_prompt(&mut params.eyes_detailer),
                    4 => detailer_prompt(&mut params.nsfw_detailer),
                    _ => return,
                }
                self.persist_highres_params();
            }
            PromptFieldKey::AnimaPositive => {
                self.anima_tab.params.base.positive_prompt = text;
                self.persist_anima_params();
            }
            PromptFieldKey::AnimaNegative => {
                self.anima_tab.params.base.negative_prompt = text;
                self.persist_anima_params();
            }
            PromptFieldKey::AnimaBlock(kind) => {
                set_prompt_block(&mut self.anima_tab.params.base, kind, text);
                self.persist_anima_params();
            }
            PromptFieldKey::AnimaDetailer(index) => {
                let params = &mut self.anima_tab.params;
                match index {
                    0 => detailer_prompt(&mut params.segs_detailer),
                    1 => detailer_prompt(&mut params.hand_detailer),
                    2 => detailer_prompt(&mut params.face_detailer),
                    3 => detailer_prompt(&mut params.eyes_detailer),
                    4 => detailer_prompt(&mut params.nsfw_detailer),
                    _ => return,
                }
                self.persist_anima_params();
            }
            PromptFieldKey::MultiCharacter(index) => {
                if let Some(region) = self.multi_tab.params.regions.get_mut(index) {
                    region.prompt = text;
                    self.persist_multi_params();
                }
            }
            PromptFieldKey::MossNegative => {
                self.moss_tab.params.base.negative_prompt = text;
                self.persist_moss_params();
            }
            PromptFieldKey::MossBlock(kind) => {
                set_prompt_block(&mut self.moss_tab.params.base, kind, text);
                self.persist_moss_params();
            }
        }
    }
}

/// 翻译结果回填分块：写回对应块并重新拼接 `positive_prompt`。
fn set_prompt_block(
    params: &mut xyz_core::workflow::BaseGenerationParams,
    kind: xyz_core::prompt_blocks::PromptBlockKind,
    text: String,
) {
    if let Some(blocks) = params
        .prompt_blocks
        .as_mut()
        .filter(|blocks| blocks.enabled)
    {
        *blocks.get_mut(kind) = text;
        params.positive_prompt = blocks.compose();
    } else {
        params.positive_prompt = text;
    }
}

/// 解析 `/xyz/wildcards` 的 `files`（# 注释、空行忽略、逐行去重）。
fn parse_wildcards(value: &Value) -> BTreeMap<String, Vec<String>> {
    let mut map = BTreeMap::new();
    let Some(files) = value.get("files").and_then(Value::as_array) else {
        return map;
    };
    for file in files {
        let name = file.get("name").and_then(Value::as_str).unwrap_or("");
        let content = file.get("content").and_then(Value::as_str).unwrap_or("");
        if name.is_empty() || content.is_empty() {
            continue;
        }
        let mut seen: Vec<String> = Vec::new();
        for line in content.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || seen.iter().any(|s| s == line) {
                continue;
            }
            seen.push(line.to_owned());
        }
        if !seen.is_empty() {
            map.insert(name.to_owned(), seen);
        }
    }
    map
}

/// 壁纸顶部条带平均色（标题栏取色近似；对齐 `resolveWallpaperTint` 的取样思路）。
fn top_band_tint(image: &ColorImage) -> Rgba {
    let [w, h] = image.resolution();
    if w == 0 || h == 0 {
        return Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
    }
    let band = (h / 20).max(1).min(h);
    let x0 = w / 5;
    let x1 = (w * 4 / 5).max(x0 + 1).min(w);
    let mut acc = [0u64; 3];
    let mut count = 0u64;
    for y in 0..band {
        for x in x0..x1 {
            let p = image.pixels()[y * w + x];
            acc[0] += p.r() as u64;
            acc[1] += p.g() as u64;
            acc[2] += p.b() as u64;
            count += 1;
        }
    }
    let n = count.max(1) as f32;
    Rgba {
        r: acc[0] as f32 / n,
        g: acc[1] as f32 / n,
        b: acc[2] as f32 / n,
        a: 1.0,
    }
}

/// 由主题库推导 DWM 窗口外观（对齐 `deriveWindowAppearance` 的简化版）。
pub fn derive_appearance(
    theme: &Theme,
    library: &ThemeLibraryState,
    def: &ThemeDefinition,
    wallpaper_tint: Option<Rgba>,
    wallpaper_tone: Option<WallpaperTone>,
) -> Appearance {
    if !library.window_chrome {
        return Appearance::default();
    }
    let wallpaper_on = theme::is_wallpaper_active(&def.wallpaper);
    let alpha = theme::clamp01(def.wallpaper.surface_alpha);
    let caption_source = theme::effective_token(def, "topbar-bg").unwrap_or_else(|| {
        theme::base_fallback(def.base, "topbar-bg")
            .unwrap_or("#ffffff")
            .to_owned()
    });
    let caption = match library.caption_mode {
        CaptionMode::Custom => library.caption_color.clone().unwrap_or_default(),
        mode => {
            let topbar = theme::parse_rgba(&caption_source);
            let under = if mode == CaptionMode::Wallpaper && wallpaper_on {
                wallpaper_tint
                    .map(|tint| {
                        let dimmed = theme::composite_over(
                            Rgba {
                                r: 0.0,
                                g: 0.0,
                                b: 0.0,
                                a: theme::clamp01(def.wallpaper.dim),
                            },
                            tint,
                        );
                        glass::apply_wallpaper_scrim(
                            theme,
                            def.wallpaper.dim,
                            wallpaper_tone,
                            dimmed,
                        )
                    })
                    .or_else(|| {
                        theme::base_fallback(def.base, "surface-alt").and_then(theme::parse_rgba)
                    })
            } else if wallpaper_on {
                theme::base_fallback(def.base, "surface-alt").and_then(theme::parse_rgba)
            } else {
                None
            };
            match (topbar, under) {
                (Some(top), Some(under)) => theme::to_hex(theme::composite_over(
                    Rgba {
                        a: top.a * alpha,
                        ..top
                    },
                    under,
                )),
                _ => theme::resolve_solid_color(
                    &caption_source,
                    theme::base_fallback(def.base, "surface-alt").unwrap_or("#ffffff"),
                    def.base,
                ),
            }
        }
    };
    let preferred_text = theme::resolve_solid_color(
        &theme::effective_token(def, "text").unwrap_or_else(|| {
            theme::base_fallback(def.base, "text")
                .unwrap_or("#000000")
                .to_owned()
        }),
        theme::base_fallback(def.base, "text").unwrap_or("#000000"),
        def.base,
    );
    let dark = theme::parse_rgba(&caption)
        .map(|c| theme::relative_luminance(c) < 0.45)
        .unwrap_or(theme.is_dark());
    let text_color = pick_readable_text(&caption, &preferred_text);
    let border_color = theme::resolve_solid_color(
        &theme::effective_token(def, "border").unwrap_or_else(|| {
            theme::base_fallback(def.base, "border")
                .unwrap_or("#e7e5e4")
                .to_owned()
        }),
        theme::base_fallback(def.base, "border").unwrap_or("#e7e5e4"),
        def.base,
    );
    Appearance {
        dark,
        caption_color: caption,
        text_color,
        border_color,
    }
}

fn pick_readable_text(bg_hex: &str, preferred: &str) -> String {
    let Some(bg) = theme::parse_rgba(bg_hex) else {
        return preferred.to_owned();
    };
    if let Some(prefer) = theme::parse_rgba(preferred) {
        if theme::contrast_ratio(bg, prefer) >= 4.5 {
            return preferred.to_owned();
        }
    }
    let white = Rgba {
        r: 255.0,
        g: 255.0,
        b: 255.0,
        a: 1.0,
    };
    let black = Rgba {
        r: 17.0,
        g: 17.0,
        b: 17.0,
        a: 1.0,
    };
    if theme::contrast_ratio(bg, white) >= theme::contrast_ratio(bg, black) {
        "#ffffff".to_owned()
    } else {
        "#111111".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_follows_theme_and_wallpaper() {
        let library = theme::create_default_library();
        let light = theme::builtin_light();
        let theme = Theme::from_definition(&light);
        let app = derive_appearance(&theme, &library, &light, None, None);
        assert!(!app.dark);
        assert_eq!(app.caption_color, "#fffffe");
        assert_eq!(app.border_color, "#e7e5e4");

        let dark = theme::builtin_dark();
        let theme = Theme::from_definition(&dark);
        let app = derive_appearance(&theme, &library, &dark, None, None);
        assert!(app.dark);
        assert_eq!(app.caption_color, "#1c1917");

        let mut custom = theme::builtin_dark();
        custom.wallpaper = theme::WallpaperConfig {
            kind: theme::WallpaperKind::File,
            reference: Some(format!("{}.png", "e".repeat(64))),
            ..theme::WallpaperConfig::default()
        };
        let theme = Theme::from_definition(&custom);
        let tint = Rgba {
            r: 240.0,
            g: 240.0,
            b: 240.0,
            a: 1.0,
        };
        let app = derive_appearance(&theme, &library, &custom, Some(tint), None);
        // 亮壁纸 + 压暗 0.35 → 中灰；深色顶栏半透明合成后仍偏暗
        assert!(app.caption_color.starts_with('#'));
    }

    #[test]
    fn window_chrome_off_resets() {
        let mut library = theme::create_default_library();
        library.window_chrome = false;
        let light = theme::builtin_light();
        let theme = Theme::from_definition(&light);
        let app = derive_appearance(&theme, &library, &light, None, None);
        assert_eq!(app, Appearance::default());
    }

    #[test]
    fn top_band_tint_averages_pixels() {
        let image = ColorImage::new([10, 10], vec![egui::Color32::from_rgb(100, 150, 200); 100]);
        let tint = top_band_tint(&image);
        assert_eq!(tint.r, 100.0);
        assert_eq!(tint.g, 150.0);
        assert_eq!(tint.b, 200.0);
    }
}

#[cfg(test)]
mod notes_tests {
    use super::*;
    use axum::routing::post;
    use axum::{Json, Router};
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn notes_save_handles_conflict_then_success() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let listener = runtime.block_on(async {
            tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .unwrap()
        });
        let port = listener.local_addr().unwrap().port();
        let calls = Arc::new(AtomicUsize::new(0));
        let calls2 = calls.clone();
        let router = Router::new().route(
            "/api/notes",
            post(move |Json(body): Json<Value>| {
                let calls = calls2.clone();
                async move {
                    let n = calls.fetch_add(1, Ordering::SeqCst);
                    let base = body
                        .get("baseRevision")
                        .and_then(Value::as_i64)
                        .unwrap_or(-1);
                    if n == 0 {
                        (
                            axum::http::StatusCode::CONFLICT,
                            Json(json!({"success": false, "error": "conflict", "revision": 5})),
                        )
                    } else {
                        assert_eq!(base, 5);
                        (
                            axum::http::StatusCode::OK,
                            Json(json!({"success": true, "revision": 6})),
                        )
                    }
                }
            }),
        );
        runtime.spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        let api = LocalApi::new(format!("http://127.0.0.1:{port}"));
        let mut state = AppState::new(api, runtime.handle().clone(), false);
        state.notes.notes.push(NoteItem {
            id: "n1".to_owned(),
            title: "标题".to_owned(),
            content: "正文".to_owned(),
            updated_at: 1,
            tags: vec!["工作".to_owned()],
            images: Vec::new(),
        });
        state.notes.dirty = true;
        state.notes.edit_seq = 1;
        let ctx = egui::Context::default();
        state.save_notes(&ctx, true);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut conflict_seen = false;
        while std::time::Instant::now() < deadline {
            match state.rx.try_recv() {
                Ok(event @ AppEvent::NotesSaved { .. }) => {
                    state.handle_event(&ctx, event, 10.0);
                    if !conflict_seen {
                        assert_eq!(state.notes.revision, 5);
                        assert!(state.notes.dirty);
                        conflict_seen = true;
                        state.notes.last_edit = 0.0;
                        state.save_notes(&ctx, true);
                    } else {
                        break;
                    }
                }
                Ok(_) => {}
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(10)),
            }
        }
        assert!(conflict_seen);
        assert_eq!(state.notes.revision, 6);
        assert!(!state.notes.dirty);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}

#[cfg(test)]
mod wallpaper_tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::routing::get;
    use axum::Router;

    fn wait_wallpaper_loaded(state: &mut AppState, ctx: &egui::Context) -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            while let Ok(event) = state.rx.try_recv() {
                state.handle_event(ctx, event, 10.0);
            }
            if state.wallpaper.is_some() && !state.wallpaper_loading {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn toggling_blur_reloads_wallpaper_texture() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let listener = runtime.block_on(async {
            tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .unwrap()
        });
        let port = listener.local_addr().unwrap().port();
        let mut png = Vec::new();
        let img = image::RgbaImage::from_fn(64, 40, |x, y| {
            image::Rgba([(x * 4) as u8, (y * 6) as u8, ((x + y) * 3) as u8, 255])
        });
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let png = Arc::new(png);
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_route = hits.clone();
        let png_route = png.clone();
        let router = Router::new().route(
            "/xyz/theme/wallpaper/{*rest}",
            get(move || {
                let hits = hits_route.clone();
                let png = png_route.clone();
                async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    png.as_ref().clone()
                }
            }),
        );
        runtime.spawn(async move {
            let _ = axum::serve(listener, router).await;
        });

        let api = LocalApi::new(format!("http://127.0.0.1:{port}"));
        let mut state = AppState::new(api, runtime.handle().clone(), false);
        let ctx = egui::Context::default();
        let mut library = state.theme_library.clone();
        let mut custom = theme::duplicate_theme(
            &theme::builtin_dark(),
            "测试壁纸",
            theme::new_theme_id(1),
            1,
        );
        custom.wallpaper = theme::WallpaperConfig {
            kind: theme::WallpaperKind::File,
            reference: Some(format!("{}.png", "a".repeat(64))),
            blur: false,
            ..theme::WallpaperConfig::default()
        };
        let custom_id = custom.id.clone();
        library.themes.push(custom);
        library.active_theme_id = custom_id;
        state.set_theme_library(&ctx, library, false);
        assert!(wait_wallpaper_loaded(&mut state, &ctx), "首屏壁纸未加载");
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert!(!state.wallpaper_blur);

        // 勾选「主面板毛玻璃」：同一张壁纸也要按 blur=true 重新生成纹理（回归「毛玻璃没有生效」）
        state.theme_panel_patch_active(&ctx, |t| t.wallpaper.blur = true);
        assert!(
            wait_wallpaper_loaded(&mut state, &ctx),
            "切换毛玻璃后壁纸未重载"
        );
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        assert!(state.wallpaper_blur);

        // 参数未变时重复调用不重复下载
        state.load_wallpaper(&ctx);
        assert_eq!(hits.load(Ordering::SeqCst), 2);

        // 关闭毛玻璃：再次重载回清晰纹理
        state.theme_panel_patch_active(&ctx, |t| t.wallpaper.blur = false);
        assert!(
            wait_wallpaper_loaded(&mut state, &ctx),
            "关闭毛玻璃后壁纸未重载"
        );
        assert_eq!(hits.load(Ordering::SeqCst), 3);
        assert!(!state.wallpaper_blur);
    }
}

#[cfg(test)]
mod xyz_tests {
    use super::*;
    use crate::generation::JobResult;

    fn test_state() -> AppState {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let api = LocalApi::new("http://127.0.0.1:1");
        AppState::new(api, runtime.handle().clone(), false)
    }

    fn sample_result(prompt_id: &str) -> JobResult {
        JobResult {
            prompt_id: prompt_id.to_owned(),
            images: Vec::new(),
            texts: Vec::new(),
            meta: None,
        }
    }

    #[test]
    fn theme_panel_ensure_editable_duplicates_builtin_theme() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let before = theme::get_active_theme(&state.theme_library).clone();
        assert!(!theme::is_theme_editable(&before));
        let count = state.theme_library.themes.len();
        state.theme_panel_ensure_editable(&ctx);
        let after = theme::get_active_theme(&state.theme_library).clone();
        assert_ne!(after.id, before.id);
        assert!(theme::is_theme_editable(&after));
        assert_eq!(state.theme_library.themes.len(), count + 1);
        // 已是可编辑主题时不再复制
        state.theme_panel_ensure_editable(&ctx);
        assert_eq!(state.theme_library.themes.len(), count + 1);
        assert_eq!(theme::get_active_theme(&state.theme_library).id, after.id);
    }

    #[test]
    fn apply_ui_state_reads_xyz_target_and_axes() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let value = json!({
            "data": {
                "comfyui_xyz_target": "anima",
                "comfyui_xyz_axes": [
                    {"enabled": true, "field": "cfg", "values": "5,7,9"},
                    {"enabled": false, "field": "seed", "values": "1,2"}
                ]
            }
        });
        state.apply_ui_state(&ctx, &value);
        assert_eq!(state.xyz_tab.target, "anima");
        assert_eq!(state.xyz_tab.axes.len(), 2);
        assert_eq!(state.xyz_tab.axes[0].field, "cfg");
        assert_eq!(state.xyz_tab.axes[0].values, "5,7,9");
        assert!(!state.xyz_tab.axes[1].enabled);
    }

    #[test]
    fn xyz_queue_advances_on_completed_and_failed() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.xyz_tab.axes = vec![XyzAxis::new(true, "cfg", "5,7")];
        state.start_xyz_queue(&ctx);
        assert_eq!(state.xyz_tab.results.len(), 2);
        assert_eq!(state.xyz_tab.results[0].status, XyzStatus::Running);
        assert_eq!(state.xyz_tab.results[1].status, XyzStatus::Queued);
        assert!(state.xyz_queue.active);
        assert_eq!(state.xyz_queue.total, 2);
        assert_eq!(state.progress.label, "XYZ 1/2");
        assert_eq!(
            state.progress.batch.as_ref().map(|b| (b.current, b.total)),
            Some((1, 2))
        );

        state.handle_gen_event(
            &ctx,
            GenEvent::Completed {
                result: sample_result("p1"),
            },
            1.0,
        );
        assert_eq!(state.xyz_tab.results[0].status, XyzStatus::Success);
        assert!(state.xyz_tab.results[0].result.is_some());
        assert_eq!(state.xyz_tab.results[1].status, XyzStatus::Running);
        assert_eq!(state.xyz_queue.done, 1);
        assert_eq!(state.results.len(), 1);
        assert_eq!(state.progress.label, "XYZ 2/2");

        state.handle_gen_event(&ctx, GenEvent::Failed("boom".to_owned()), 2.0);
        assert_eq!(state.xyz_tab.results[1].status, XyzStatus::Failed);
        assert_eq!(state.xyz_tab.results[1].error.as_deref(), Some("boom"));
        assert!(!state.xyz_queue.active);
        assert_eq!(state.progress.label, "XYZ 完成");
        assert!(!state.progress.running);
        assert_eq!(state.results.len(), 1);
    }

    #[test]
    fn xyz_queue_stop_marks_queued_and_current_cancelled() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.xyz_tab.axes = vec![XyzAxis::new(true, "cfg", "5,7,9")];
        state.start_xyz_queue(&ctx);
        assert_eq!(state.xyz_tab.results[0].status, XyzStatus::Running);
        state.stop_xyz_queue(&ctx);
        assert!(state.xyz_queue.cancel_requested);
        assert_eq!(state.xyz_tab.results[1].status, XyzStatus::Cancelled);
        assert_eq!(state.xyz_tab.results[2].status, XyzStatus::Cancelled);
        assert_eq!(state.progress.label, "XYZ 已中断");
        assert!(!state.progress.running);

        state.handle_gen_event(&ctx, GenEvent::Interrupted, 3.0);
        assert_eq!(state.xyz_tab.results[0].status, XyzStatus::Cancelled);
        assert!(!state.xyz_queue.active);
        assert!(!state.xyz_queue.cancel_requested);
        assert_eq!(state.progress.label, "XYZ 已中断");
    }

    #[test]
    fn xyz_retry_failed_and_rerun_item() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.xyz_tab.axes = vec![XyzAxis::new(true, "cfg", "5,7")];
        state.start_xyz_queue(&ctx);
        state.handle_gen_event(
            &ctx,
            GenEvent::Completed {
                result: sample_result("p1"),
            },
            1.0,
        );
        state.handle_gen_event(&ctx, GenEvent::Failed("boom".to_owned()), 2.0);
        assert_eq!(state.xyz_tab.results[1].status, XyzStatus::Failed);

        state.retry_failed_xyz(&ctx);
        assert_eq!(state.xyz_tab.results[1].status, XyzStatus::Running);
        assert!(state.xyz_tab.results[1].error.is_none());
        assert_eq!(state.xyz_queue.total, 1);
        assert_eq!(state.xyz_queue.done, 0);
        state.handle_gen_event(
            &ctx,
            GenEvent::Completed {
                result: sample_result("p2"),
            },
            3.0,
        );
        assert_eq!(state.xyz_tab.results[1].status, XyzStatus::Success);

        state.rerun_xyz_item(&ctx, 0);
        assert_eq!(state.xyz_tab.results[0].status, XyzStatus::Running);
        assert!(state.xyz_tab.results[0].result.is_none());
        assert_eq!(state.xyz_tab.results[1].status, XyzStatus::Success);
        assert_eq!(state.xyz_queue.total, 1);
    }

    #[test]
    fn xyz_apply_combo_patches_target_and_switches_tab() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.xyz_tab.target = "default".to_owned();
        let combo = XyzCombination {
            label: "CFG=5".to_owned(),
            patch: serde_json::from_value(json!({"cfg": 5})).unwrap(),
            original_index: 0,
        };
        state.apply_xyz_combo(&ctx, &combo);
        assert_eq!(state.default_tab.params.cfg, 5.0);
        assert_eq!(state.active_tab, TabId::Default);
        assert!(state.pending_writes.contains_key("comfyui_default_params"));

        state.xyz_tab.target = "anima".to_owned();
        let combo = XyzCombination {
            label: "阶段：手部修复=off".to_owned(),
            patch: serde_json::from_value(json!({"stages": {"handDetailer": false}})).unwrap(),
            original_index: 0,
        };
        state.apply_xyz_combo(&ctx, &combo);
        assert!(!state.anima_tab.params.stages.hand_detailer);
        assert_eq!(state.active_tab, TabId::Anima);
    }

    #[test]
    fn xyz_review_events_update_state() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.xyz_tab.review.reviewing = true;
        state.handle_event(&ctx, AppEvent::XyzReviewProgress { done: 1, total: 3 }, 1.0);
        assert_eq!(state.xyz_tab.review.progress, Some((1, 3)));
        let outcome = XyzReviewOutcome {
            scores_by_url: [("u1".to_owned(), 88.0)].into_iter().collect(),
            best_urls: vec!["u1".to_owned()],
            insights: Vec::new(),
            samples: Vec::new(),
        };
        state.handle_event(&ctx, AppEvent::XyzReviewDone(Ok(outcome)), 2.0);
        assert!(!state.xyz_tab.review.reviewing);
        assert!(state.xyz_tab.review.progress.is_none());
        assert_eq!(state.xyz_tab.review.scores_by_url.get("u1"), Some(&88.0));
        assert_eq!(state.xyz_tab.review.best_urls, vec!["u1".to_owned()]);
        assert!(state.xyz_tab.review.reviewed_at > 0);
    }

    #[test]
    fn apply_ui_state_reads_tagging_keys() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let value = json!({
            "data": {
                "comfyui_wd14_params": {
                    "imageName": "a.png",
                    "model": "m1",
                    "threshold": 0.5,
                    "characterThreshold": 0.9,
                    "replaceUnderscore": false,
                    "trailingComma": false,
                    "excludeTags": "bad",
                    "device": "CPU"
                },
                "comfyui_wd_tags": "1girl, solo",
                "comfyui_wd14_tab": "mobile_sync",
                "comfyui_cl_single_params": {
                    "imageName": "b.png",
                    "modelName": "cl2.onnx",
                    "general": 0.4,
                    "character": 0.7,
                    "replaceSpace": false,
                    "categories": "general",
                    "excludeTags": "x",
                    "sessionMethod": "CPU"
                },
                "comfyui_cl_batch_params": {
                    "imageFolder": "F:\\imgs",
                    "outputFolder": "./out",
                    "prependText": "pre",
                    "runCount": 5,
                    "modelName": "cl2.onnx",
                    "general": 0.4,
                    "character": 0.7,
                    "replaceSpace": false,
                    "categories": "general",
                    "excludeTags": "x",
                    "sessionMethod": "CPU"
                },
                "comfyui_wd_batch_params": {
                    "imageFolder": "F:\\imgs",
                    "outputFolder": "./out",
                    "prependText": "pre",
                    "runCount": 7,
                    "model": "m2",
                    "threshold": 0.3,
                    "characterThreshold": 0.8,
                    "replaceUnderscore": true,
                    "trailingComma": true,
                    "excludeTags": "y",
                    "device": "CPU"
                }
            }
        });
        state.apply_ui_state(&ctx, &value);
        assert_eq!(state.tagging_tab.wd14.image_name, "a.png");
        assert_eq!(state.tagging_tab.wd14.model, "m1");
        assert_eq!(state.tagging_tab.wd14.threshold, 0.5);
        assert!(!state.tagging_tab.wd14.replace_underscore);
        assert_eq!(state.tagging_tab.wd14.device, "CPU");
        assert_eq!(state.tagging_tab.wd_tags, "1girl, solo");
        assert_eq!(state.tagging_tab.tab, "mobile_sync");
        assert_eq!(state.tagging_tab.cl_single.model_name, "cl2.onnx");
        assert_eq!(state.tagging_tab.cl_single.general, 0.4);
        assert!(!state.tagging_tab.cl_single.replace_space);
        assert_eq!(state.tagging_tab.cl_batch.image_folder, "F:\\imgs");
        assert_eq!(state.tagging_tab.cl_batch.run_count, 5);
        assert_eq!(state.tagging_tab.wd_batch.run_count, 7);
        assert_eq!(state.tagging_tab.wd_batch.model, "m2");
        assert!(state.tagging_tab.wd_batch.replace_underscore);
        assert!(state.tagging_tab.wd_batch.trailing_comma);

        let invalid = json!({"data": {"comfyui_wd14_tab": "bogus"}});
        state.apply_ui_state(&ctx, &invalid);
        assert_eq!(state.tagging_tab.tab, "mobile_sync");
    }

    #[test]
    fn tagging_single_completion_writes_tags_and_persists() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.tagging_tab.wd14.image_name = "a.png".to_owned();
        state.tagging_tab.wd_tags = "old".to_owned();
        state.start_wd14(&ctx);
        assert!(state.tagging_tab.job.is_some());
        assert!(state.progress.running);
        assert!(state.tagging_tab.wd_tags.is_empty());
        assert_eq!(
            state.pending_writes.get("comfyui_wd_tags"),
            Some(&json!(""))
        );

        let mut result = sample_result("p1");
        result.texts = vec!["1girl, solo".to_owned(), "smile".to_owned()];
        state.handle_gen_event(&ctx, GenEvent::Completed { result }, 1.0);
        assert!(state.tagging_tab.job.is_none());
        assert!(!state.progress.running);
        assert_eq!(state.tagging_tab.wd_tags, "1girl, solo\nsmile");
        assert_eq!(
            state.pending_writes.get("comfyui_wd_tags"),
            Some(&json!("1girl, solo\nsmile"))
        );
        assert_eq!(state.results.len(), 1);
        assert_eq!(
            state.notification_log.first().map(|t| t.title.as_str()),
            Some("WD1.4 识别完成")
        );
    }

    #[test]
    fn tagging_single_requires_image() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.start_wd14(&ctx);
        assert!(state.tagging_tab.job.is_none());
        assert!(!state.progress.running);
        assert_eq!(
            state.notification_log.first().map(|t| t.message.as_str()),
            Some("请先选择一张图片")
        );
    }

    #[test]
    fn tagging_batch_advances_and_finishes() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.tagging_tab.cl_batch.run_count = 2;
        state.start_batch_tagger(&ctx, TaggingJobKind::BatchCl);
        assert_eq!(
            state.tagging_tab.job.as_ref().map(|j| (j.index, j.total)),
            Some((0, 2))
        );
        assert_eq!(
            state.progress.batch.as_ref().map(|b| (b.current, b.total)),
            Some((1, 2))
        );
        assert_eq!(state.progress.label, "CL 批量打标 1/2");
        assert_eq!(
            state.notification_log.first().map(|t| t.title.as_str()),
            Some("批量打标已启动")
        );

        state.handle_gen_event(
            &ctx,
            GenEvent::Completed {
                result: sample_result("p1"),
            },
            1.0,
        );
        assert_eq!(
            state.tagging_tab.job.as_ref().map(|j| (j.index, j.success)),
            Some((1, 1))
        );
        assert_eq!(state.progress.batch.as_ref().map(|b| b.current), Some(2));
        assert!(state.results.is_empty());

        state.handle_gen_event(
            &ctx,
            GenEvent::Completed {
                result: sample_result("p2"),
            },
            2.0,
        );
        assert!(state.tagging_tab.job.is_none());
        assert!(!state.progress.running);
        assert!(state.progress.batch.is_none());
        assert_eq!(
            state
                .notification_log
                .first()
                .map(|t| (t.title.as_str(), t.message.as_str())),
            Some(("批量打标完成", "成功处理 2 张"))
        );
    }

    #[test]
    fn tagging_batch_failure_and_interrupt() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.tagging_tab.wd_batch.run_count = 3;
        state.start_batch_tagger(&ctx, TaggingJobKind::BatchWd);
        state.handle_gen_event(&ctx, GenEvent::Failed("boom".to_owned()), 1.0);
        assert!(state.tagging_tab.job.is_none());
        assert!(!state.progress.running);
        assert_eq!(
            state
                .notification_log
                .first()
                .map(|t| (t.title.as_str(), t.message.as_str())),
            Some(("批量打标失败", "boom"))
        );

        state.start_batch_tagger(&ctx, TaggingJobKind::BatchWd);
        state.handle_gen_event(
            &ctx,
            GenEvent::Completed {
                result: sample_result("p1"),
            },
            2.0,
        );
        state.handle_gen_event(&ctx, GenEvent::Interrupted, 3.0);
        assert!(state.tagging_tab.job.is_none());
        assert_eq!(
            state
                .notification_log
                .first()
                .map(|t| (t.title.as_str(), t.message.as_str())),
            Some(("批量打标完成", "成功处理 1 张"))
        );
    }

    #[test]
    fn apply_mobile_tags_appends_to_target() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.default_tab.params.positive_prompt = "1girl, solo".to_owned();
        state.apply_mobile_tags(&ctx, "solo, smile", "default");
        assert_eq!(
            state.default_tab.params.positive_prompt,
            "1girl, solo, smile"
        );
        assert!(state.pending_writes.contains_key("comfyui_default_params"));
        assert_eq!(
            state
                .notification_log
                .first()
                .map(|t| (t.title.as_str(), t.message.as_str())),
            Some(("标签已应用", "已追加 2 个标签到 默认生图 正向提示词"))
        );

        state.multi_tab.params.summary = "global".to_owned();
        state.apply_mobile_tags(&ctx, "a, b", "multi");
        assert_eq!(state.multi_tab.params.summary, "global, a, b");
        assert!(state.pending_writes.contains_key("comfyui_multi_params"));

        state.highres_tab.params.base.positive_prompt = String::new();
        state.apply_mobile_tags(&ctx, "h1", "highres");
        assert_eq!(state.highres_tab.params.base.positive_prompt, "h1");
        assert!(state.pending_writes.contains_key("comfyui_highres_params"));

        state.anima_tab.params.base.positive_prompt = "anima".to_owned();
        state.apply_mobile_tags(&ctx, "ANIMA, x", "anima");
        assert_eq!(state.anima_tab.params.base.positive_prompt, "anima, x");
        assert!(state.pending_writes.contains_key("comfyui_anima_params"));

        let before = state.notification_log.len();
        state.apply_mobile_tags(&ctx, " , ", "default");
        assert_eq!(state.notification_log.len(), before);
    }

    #[test]
    fn mobile_events_update_state() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.tagging_tab.mobile_loading = true;
        let task = MobileTask {
            id: "t1".to_owned(),
            image_name: "a.png".to_owned(),
            status: "done".to_owned(),
            tags: "1girl".to_owned(),
            created_at: "2026-12-27T10:00:00.000Z".to_owned(),
            ..Default::default()
        };
        state.handle_event(&ctx, AppEvent::MobileTasks(Ok(vec![task.clone()])), 1.0);
        assert!(!state.tagging_tab.mobile_loading);
        assert!(state.tagging_tab.mobile_loaded);
        assert_eq!(state.tagging_tab.mobile_tasks, vec![task]);

        state.tagging_tab.mobile_info_loading = true;
        state.handle_event(
            &ctx,
            AppEvent::MobileInfo(Ok(MobileInfo {
                mobile_url: "http://192.168.1.5:9999/#/mobile-tag".to_owned(),
                lan_ip: "192.168.1.5".to_owned(),
            })),
            2.0,
        );
        assert!(!state.tagging_tab.mobile_info_loading);
        assert!(state.tagging_tab.qr.is_some());
        assert!(state.tagging_tab.mobile_info_error.is_empty());

        state.handle_event(&ctx, AppEvent::MobileInfo(Err("无网络".to_owned())), 3.0);
        assert!(state.tagging_tab.qr.is_none());
        assert_eq!(state.tagging_tab.mobile_info_error, "无网络");

        state.handle_event(
            &ctx,
            AppEvent::MobileTaskDeleted(Err("404".to_owned())),
            4.0,
        );
        assert_eq!(state.tagging_tab.mobile_last_poll, 0.0);
        assert_eq!(
            state.notification_log.first().map(|t| t.title.as_str()),
            Some("删除手机任务失败")
        );
    }

    #[test]
    fn folder_browse_event_updates_entry() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.browse_folder(&ctx, "cl_image", "F:\\imgs");
        assert!(state.tagging_tab.folder_browse["cl_image"].loading);
        state.handle_event(
            &ctx,
            AppEvent::FolderBrowse {
                key: "cl_image".to_owned(),
                result: Ok(FolderBrowseData {
                    path: Some("F:\\imgs".to_owned()),
                    parent: Some("F:\\".to_owned()),
                    folders: vec!["a".to_owned(), "b".to_owned()],
                }),
            },
            1.0,
        );
        let entry = &state.tagging_tab.folder_browse["cl_image"];
        assert!(!entry.loading);
        assert_eq!(entry.path.as_deref(), Some("F:\\imgs"));
        assert_eq!(entry.parent.as_deref(), Some("F:\\"));
        assert_eq!(entry.folders, vec!["a".to_owned(), "b".to_owned()]);
        assert!(entry.error.is_empty());

        state.handle_event(
            &ctx,
            AppEvent::FolderBrowse {
                key: "cl_image".to_owned(),
                result: Err("open x: 找不到".to_owned()),
            },
            2.0,
        );
        let entry = &state.tagging_tab.folder_browse["cl_image"];
        assert_eq!(entry.error, "open x: 找不到");
        assert!(entry.path.is_none());
        assert!(entry.folders.is_empty());
    }

    fn sample_lora_item() -> xyz_core::lora_manager::LoraItem {
        xyz_core::lora_manager::LoraItem {
            model_name: "My LoRA".to_owned(),
            file_name: "my-lora.safetensors".to_owned(),
            folder: "anime".to_owned(),
            file_path: "anime/my-lora.safetensors".to_owned(),
            base_model: Some("SDXL".to_owned()),
            file_size: Some(2048.0),
            sha256: Some("ABC123".to_owned()),
            preview_url: Some("/api/lm/previews?path=x.png".to_owned()),
            ..Default::default()
        }
    }

    #[test]
    fn apply_ui_state_reads_prompt_collapsed_and_translation_writeback() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let value = json!({
            "data": {
                "comfyui_prompt_collapsed:default:反向提示词": false,
                "comfyui_prompt_collapsed:highres:反向提示词": true,
                "comfyui_prompt_collapsed:anima:全图修复参数:独立正向提示词": true,
                "comfyui_prompt_collapsed:not-a-bool": "x"
            }
        });
        state.apply_ui_state(&ctx, &value);
        assert!(!state
            .prompt
            .prompt_collapsed(PromptFieldKey::DefaultNegative));
        assert!(state
            .prompt
            .prompt_collapsed(PromptFieldKey::HighresNegative));
        assert!(state
            .prompt
            .prompt_collapsed(PromptFieldKey::AnimaDetailer(0)));
        // 未保存过的字段按 TS 默认：反向折叠、其余展开
        assert!(state.prompt.prompt_collapsed(PromptFieldKey::AnimaNegative));
        assert!(!state.prompt.prompt_collapsed(PromptFieldKey::AnimaPositive));
        assert!(!state
            .prompt
            .prompt_collapsed(PromptFieldKey::HighresPositive));

        state.apply_prompt_field_translation(
            PromptFieldKey::DefaultPositive,
            "1girl, solo".to_owned(),
        );
        assert_eq!(state.default_tab.params.positive_prompt, "1girl, solo");
        state.apply_prompt_field_translation(PromptFieldKey::MultiNegative, "lowres".to_owned());
        assert_eq!(state.multi_tab.params.base.negative_prompt, "lowres");
        state.apply_prompt_field_translation(PromptFieldKey::MultiGlobal, "global".to_owned());
        assert_eq!(state.multi_tab.params.summary, "global");
        state.apply_prompt_field_translation(
            PromptFieldKey::AnimaNegative,
            "low quality".to_owned(),
        );
        assert_eq!(state.anima_tab.params.base.negative_prompt, "low quality");
        state.apply_prompt_field_translation(
            PromptFieldKey::AnimaDetailer(2),
            "detailed face".to_owned(),
        );
        assert_eq!(
            state.anima_tab.params.face_detailer.prompt.as_deref(),
            Some("detailed face")
        );
        state.apply_prompt_field_translation(
            PromptFieldKey::HighresDetailer(1),
            "detailed hand".to_owned(),
        );
        assert_eq!(
            state.highres_tab.params.hand_detailer.prompt.as_deref(),
            Some("detailed hand")
        );
        state.apply_prompt_field_translation(PromptFieldKey::HighresDetailer(1), String::new());
        assert_eq!(state.highres_tab.params.hand_detailer.prompt, None);
        state.multi_tab.params.regions = vec![xyz_core::multi::MultiRegion {
            id: "c1".to_owned(),
            kind: xyz_core::multi::RegionKind::Character,
            name: String::new(),
            prompt: String::new(),
            action: String::new(),
            bbox: [0.0, 0.0, 1.0, 0.5],
            weight: 1.0,
            feather: 48,
            color: "#ffffff".to_owned(),
            enabled: true,
            lora_name: String::new(),
            lora_strength: 0.85,
        }];
        state.apply_prompt_field_translation(PromptFieldKey::MultiCharacter(0), "smile".to_owned());
        assert_eq!(state.multi_tab.params.regions[0].prompt, "smile");
    }

    #[test]
    fn apply_ui_state_reads_lora_sidebar_collapsed() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.apply_ui_state(
            &ctx,
            &json!({"data": {"comfyui_lora_sidebar_collapsed": ["anime", "style"]}}),
        );
        assert_eq!(
            state.lora_tab.sidebar_collapsed,
            vec!["anime".to_owned(), "style".to_owned()]
        );
    }

    #[test]
    fn apply_ui_state_ignores_legacy_v1_multi_params() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let default_count = state.multi_tab.params.regions.len();
        assert_eq!(default_count, 2);
        state.apply_ui_state(
            &ctx,
            &json!({"data": {"comfyui_multi_params": {"globalPrompt": "old", "characters": []}}}),
        );
        // 旧版 v1 存档无 `regions` 字段，应保留 v2 默认双人工作台而非静默清空画布
        assert_eq!(state.multi_tab.params.regions.len(), 2);
        assert!(!state.multi_tab.params.summary.is_empty());
    }

    #[test]
    fn lora_insert_merges_into_targets_and_persists() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let item = sample_lora_item();
        state.lora_insert(&ctx, &item, "default", 0.8);
        assert_eq!(state.default_tab.params.loras.len(), 1);
        let lora = &state.default_tab.params.loras[0];
        assert_eq!(lora.name, "anime/my-lora.safetensors");
        assert_eq!(lora.display_name.as_deref(), Some("My LoRA"));
        assert_eq!(lora.strength, 0.8);
        assert_eq!(lora.clip_strength, 0.8);
        assert!(lora.active);
        assert_eq!(lora.file_path.as_deref(), Some("anime/my-lora.safetensors"));
        assert_eq!(lora.sha256.as_deref(), Some("ABC123"));
        assert_eq!(
            lora.preview_url.as_deref(),
            Some("/api/lm/previews?path=x.png")
        );
        assert!(state.pending_writes.contains_key("comfyui_default_params"));
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("LoRA 已插入")
        );
        assert_eq!(
            state.notification_log.first().map(|r| r.message.as_str()),
            Some("My LoRA -> 默认生图")
        );

        state.lora_insert(&ctx, &item, "default", 1.0);
        assert_eq!(state.default_tab.params.loras.len(), 1);

        state.lora_insert(&ctx, &item, "multi", 1.0);
        state.lora_insert(&ctx, &item, "highres", 1.0);
        state.lora_insert(&ctx, &item, "anima", 1.0);
        assert_eq!(state.multi_tab.params.base.loras.len(), 1);
        assert_eq!(state.highres_tab.params.base.loras.len(), 1);
        assert_eq!(state.anima_tab.params.base.loras.len(), 1);

        state.lora_insert(&ctx, &item, "dataset", 1.0);
        assert_eq!(state.dataset_tab.params.anima.base.loras.len(), 1);
        assert!(state.dataset_tab.params.sdxl.base.loras.is_empty());
        assert!(state.pending_writes.contains_key("comfyui_dataset_params"));
        assert_eq!(
            state.notification_log.first().map(|r| r.message.as_str()),
            Some("My LoRA -> 数据集工作台")
        );
        state.dataset_tab.params.mode = "sdxl".to_owned();
        state.lora_insert(&ctx, &item, "dataset", 1.0);
        assert_eq!(state.dataset_tab.params.sdxl.base.loras.len(), 1);
        state.lora_insert(&ctx, &item, "wardrobe", 1.0);
        assert_eq!(state.wardrobe.generation.params.base.loras.len(), 1);
        assert_eq!(
            state.notification_log.first().map(|r| r.message.as_str()),
            Some("My LoRA -> 造型台")
        );
    }

    #[test]
    fn lora_apply_trigger_words_targets() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.default_tab.params.positive_prompt = "1girl".to_owned();
        state.lora_apply_trigger_words(&ctx, "default", &["a".to_owned(), "b".to_owned()]);
        assert_eq!(state.default_tab.params.positive_prompt, "1girl, a, b");
        assert_eq!(
            state.notification_log.first().map(|r| r.message.as_str()),
            Some("已追加到 默认生图 正向提示词")
        );

        state.active_tab = TabId::Multi;
        state.multi_tab.params.style_prefix.clear();
        state.lora_apply_trigger_words(&ctx, "multi", &["c".to_owned()]);
        assert_eq!(state.multi_tab.params.style_prefix, "c");
        state.active_tab = TabId::Default;
        state.lora_apply_trigger_words(&ctx, "multi", &["d".to_owned()]);
        assert_eq!(state.multi_tab.params.style_prefix, "c, d");

        state.lora_apply_trigger_words(&ctx, "highres", &["e".to_owned()]);
        state.lora_apply_trigger_words(&ctx, "anima", &["f".to_owned()]);
        assert_eq!(state.highres_tab.params.base.positive_prompt, "e");
        assert_eq!(state.anima_tab.params.base.positive_prompt, "f");

        state.lora_apply_trigger_words(&ctx, "dataset", &["h".to_owned()]);
        assert_eq!(state.dataset_tab.params.trigger, "h");
        assert_eq!(
            state.notification_log.first().map(|r| r.message.as_str()),
            Some("已写入 数据集工作台 的触发词")
        );
        state.lora_apply_trigger_words(&ctx, "dataset", &["i".to_owned()]);
        assert_eq!(state.dataset_tab.params.trigger, "h, i");
    }

    #[test]
    fn lora_list_event_merges_and_updates_facets() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let item = sample_lora_item();
        state.lora_tab.loading = true;
        state.handle_event(
            &ctx,
            AppEvent::LoraList {
                model_type: "loras".to_owned(),
                append: false,
                reload_facets: true,
                result: Ok(LoraListPayload {
                    list: xyz_core::lora_manager::LoraListResult {
                        items: vec![item.clone()],
                        total: 2,
                        page: 1,
                        page_size: 48,
                        total_pages: 2,
                    },
                    folders: vec!["anime".to_owned()],
                    base_models: vec![xyz_core::lora_manager::LoraBaseModel {
                        name: "SDXL".to_owned(),
                        count: 1,
                    }],
                    tags: vec!["style".to_owned()],
                }),
            },
            1.0,
        );
        assert!(!state.lora_tab.loading);
        assert!(state.lora_tab.loaded_once);
        assert_eq!(state.lora_tab.result.items.len(), 1);
        assert_eq!(state.lora_tab.result.total_pages, 2);
        assert_eq!(state.lora_tab.folders, vec!["anime".to_owned()]);
        assert_eq!(state.lora_tab.base_models[0].name, "SDXL");
        assert_eq!(state.lora_tab.tags, vec!["style".to_owned()]);

        let mut second = sample_lora_item();
        second.file_path = "anime/second.safetensors".to_owned();
        second.model_name = "Second".to_owned();
        state.lora_tab.loading = true;
        state.handle_event(
            &ctx,
            AppEvent::LoraList {
                model_type: "loras".to_owned(),
                append: true,
                reload_facets: false,
                result: Ok(LoraListPayload {
                    list: xyz_core::lora_manager::LoraListResult {
                        items: vec![item, second],
                        total: 2,
                        page: 2,
                        page_size: 48,
                        total_pages: 2,
                    },
                    folders: Vec::new(),
                    base_models: Vec::new(),
                    tags: Vec::new(),
                }),
            },
            2.0,
        );
        assert_eq!(state.lora_tab.result.items.len(), 2);
        assert_eq!(state.lora_tab.result.page, 2);
        assert_eq!(state.lora_tab.folders, vec!["anime".to_owned()]);

        state.handle_event(
            &ctx,
            AppEvent::LoraList {
                model_type: "embeddings".to_owned(),
                append: false,
                reload_facets: true,
                result: Err("ignored".to_owned()),
            },
            3.0,
        );
        assert!(state.notification_log.is_empty());
    }

    #[test]
    fn lora_detail_events_update_state() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let item = sample_lora_item();
        state.lora_tab.detail = Some(crate::screens::lora::LoraDetailState::new(item.clone()));
        state.handle_event(
            &ctx,
            AppEvent::LoraDetailLoaded {
                file_path: item.file_path.clone(),
                metadata: Ok(Some(json!({"name": "v1", "baseModel": "SDXL"}))),
                local_files: vec![xyz_core::lora_manager::LoraExampleMedia {
                    name: Some("image_0.png".to_owned()),
                    path: Some("/xyz/example-images/file/abc/image_0.png".to_owned()),
                    source: Some("local".to_owned()),
                    ..Default::default()
                }],
                recipes: Ok(vec![json!({"recipe_id": "r1", "title": "Recipe"})]),
                resolved_path: Some("anime/my-lora.safetensors".to_owned()),
                resolved_sha: Some("abc123".to_owned()),
            },
            1.0,
        );
        let detail = state.lora_tab.detail.as_ref().unwrap();
        assert!(!detail.loading);
        assert!(!detail.recipes_loading);
        assert_eq!(detail.metadata.as_deref().unwrap()["name"], "v1");
        assert_eq!(detail.local_files.len(), 1);
        assert_eq!(detail.recipes.as_ref().unwrap().len(), 1);
        assert_eq!(detail.item.sha256.as_deref(), Some("abc123"));
        assert!(state.lora_tab.example_files.contains_key("abc123"));

        state.handle_event(
            &ctx,
            AppEvent::LoraRecipes {
                file_path: item.file_path.clone(),
                result: Err("no plugin".to_owned()),
            },
            2.0,
        );
        let detail = state.lora_tab.detail.as_ref().unwrap();
        assert!(detail.recipes_failed);
        assert!(!detail.recipes_loading);
    }

    #[test]
    fn lora_trigger_events_update_words_and_items() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let item = sample_lora_item();
        state.lora_tab.result.items = vec![item.clone()];
        state.lora_tab.detail = Some(crate::screens::lora::LoraDetailState::new(item.clone()));

        state.handle_event(
            &ctx,
            AppEvent::LoraTriggerRead {
                key: "My LoRA".to_owned(),
                result: Ok(vec!["w1".to_owned(), "w2".to_owned()]),
            },
            1.0,
        );
        assert_eq!(
            state.lora_tab.trigger_words.get("My LoRA").cloned(),
            Some(vec!["w1".to_owned(), "w2".to_owned()])
        );
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("触发词已读取")
        );

        state.handle_event(
            &ctx,
            AppEvent::LoraTriggerSaved {
                key: "My LoRA".to_owned(),
                file_path: item.file_path.clone(),
                words: vec!["w3".to_owned()],
                result: Ok(()),
            },
            2.0,
        );
        assert_eq!(
            state.lora_tab.trigger_words.get("My LoRA").cloned(),
            Some(vec!["w3".to_owned()])
        );
        assert_eq!(
            state.lora_tab.result.items[0].civitai.as_ref().unwrap()["trainedWords"][0],
            "w3"
        );
        let detail = state.lora_tab.detail.as_ref().unwrap();
        assert!(!detail.trigger_editing);
        assert_eq!(detail.draft_words, vec!["w3".to_owned()]);
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("触发词已同步")
        );

        state.handle_event(
            &ctx,
            AppEvent::LoraTriggerExtracted {
                key: "My LoRA".to_owned(),
                file_path: item.file_path.clone(),
                result: Ok(ExtractOutcome {
                    words: vec!["e1".to_owned()],
                    save: Err("denied".to_owned()),
                }),
            },
            3.0,
        );
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("提取成功但保存失败")
        );
        assert_eq!(
            state.lora_tab.trigger_words.get("My LoRA").cloned(),
            Some(vec!["e1".to_owned()])
        );

        state.handle_event(
            &ctx,
            AppEvent::LoraTriggerExtracted {
                key: "My LoRA".to_owned(),
                file_path: item.file_path.clone(),
                result: Ok(ExtractOutcome {
                    words: Vec::new(),
                    save: Ok(()),
                }),
            },
            4.0,
        );
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("文件中未发现明显触发词元数据")
        );
    }

    #[test]
    fn lora_recipe_syntax_inserts_into_default_prompt() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.default_tab.params.positive_prompt = "1girl".to_owned();
        state.handle_event(
            &ctx,
            AppEvent::LoraRecipeSyntax {
                recipe_id: "r1".to_owned(),
                title: "Recipe".to_owned(),
                result: Ok("<lora:x:1>".to_owned()),
            },
            1.0,
        );
        assert_eq!(
            state.default_tab.params.positive_prompt,
            "1girl, <lora:x:1>"
        );
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("配方已插入")
        );
        state.handle_event(
            &ctx,
            AppEvent::LoraRecipeSyntax {
                recipe_id: "r2".to_owned(),
                title: "Empty".to_owned(),
                result: Ok("  ".to_owned()),
            },
            2.0,
        );
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("配方语法为空")
        );
    }

    #[test]
    fn lora_pull_one_and_status_events() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let item = sample_lora_item();
        state.lora_tab.pulling_hashes = vec!["abc123".to_owned()];
        state.lora_tab.detail = Some(crate::screens::lora::LoraDetailState::new(item.clone()));
        state.lora_tab.detail.as_mut().unwrap().pulling = true;
        state.handle_event(
            &ctx,
            AppEvent::LoraPullOne {
                hash: "abc123".to_owned(),
                file_path: item.file_path.clone(),
                result: Ok(PullOneOutcome {
                    files: vec![xyz_core::lora_manager::LoraExampleMedia {
                        name: Some("image_0.png".to_owned()),
                        path: Some("/xyz/example-images/file/abc123/image_0.png".to_owned()),
                        ..Default::default()
                    }],
                    metadata: Some(json!({"name": "v2"})),
                    refresh_warning: Some("civitai timeout".to_owned()),
                }),
            },
            1.0,
        );
        assert!(state.lora_tab.pulling_hashes.is_empty());
        let detail = state.lora_tab.detail.as_ref().unwrap();
        assert!(!detail.pulling);
        assert_eq!(detail.local_files.len(), 1);
        assert_eq!(detail.metadata.as_deref().unwrap()["name"], "v2");
        assert_eq!(state.lora_tab.example_files["abc123"].len(), 1);
        assert_eq!(
            state.lora_tab.example_status.as_ref().unwrap().status,
            "completed"
        );
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("单独拉取完成")
        );

        state.lora_tab.example_polling = true;
        state.handle_event(
            &ctx,
            AppEvent::LoraExampleStatus(Ok(xyz_core::lora_manager::ExampleImagesStatus {
                success: true,
                is_downloading: false,
                total: 4,
                completed: 4,
                current_model: String::new(),
                status: "completed".to_owned(),
                last_error: String::new(),
            })),
            2.0,
        );
        assert!(!state.lora_tab.example_polling);
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("示例图拉取完成")
        );
        assert_eq!(
            state.notification_log.first().map(|r| r.message.as_str()),
            Some("4/4 个模型已处理")
        );

        state.lora_tab.example_polling = true;
        state.handle_event(
            &ctx,
            AppEvent::LoraExampleStatus(Ok(xyz_core::lora_manager::ExampleImagesStatus {
                success: true,
                is_downloading: false,
                total: 1,
                completed: 0,
                current_model: String::new(),
                status: "error".to_owned(),
                last_error: "network down".to_owned(),
            })),
            3.0,
        );
        assert_eq!(
            state.notification_log.first().map(|r| r.message.as_str()),
            Some("network down")
        );
    }

    #[test]
    fn lora_rename_and_settings_events() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let item = sample_lora_item();
        state.lora_tab.detail = Some(crate::screens::lora::LoraDetailState::new(item.clone()));
        state.lora_tab.detail.as_mut().unwrap().rename_busy = true;
        state.handle_event(
            &ctx,
            AppEvent::LoraRenamed {
                file_path: item.file_path.clone(),
                result: Err("locked".to_owned()),
            },
            1.0,
        );
        assert!(!state.lora_tab.detail.as_ref().unwrap().rename_busy);
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("重命名失败")
        );
        state.handle_event(
            &ctx,
            AppEvent::LoraRenamed {
                file_path: item.file_path.clone(),
                result: Ok(()),
            },
            2.0,
        );
        assert!(state.lora_tab.detail.is_none());
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("LoRA 已重命名")
        );

        state.lora_tab.settings_open = true;
        state.lora_tab.settings.saving = true;
        state.handle_event(
            &ctx,
            AppEvent::LoraSettingsLoaded(Ok(xyz_core::lora_manager::LoraManagerSettings {
                blur_mature_content: false,
                mature_blur_level: "X".to_owned(),
                example_images_path: "E:/previews".to_owned(),
                lora_syntax_format: "full".to_owned(),
                onboarding_completed: true,
                raw: serde_json::Map::new(),
            })),
            3.0,
        );
        assert!(!state.lora_tab.settings.loading);
        assert!(!state.lora_tab.settings.blur_mature_content);
        assert_eq!(state.lora_tab.settings.mature_blur_level, "X");
        assert_eq!(state.lora_tab.settings.example_images_path, "E:/previews");

        let translation = xyz_core::translation::TranslationSettings {
            provider: "baidu".to_owned(),
            baidu_app_id: Some("app".to_owned()),
            ..Default::default()
        };
        state.handle_event(
            &ctx,
            AppEvent::LoraSettingsSaved {
                result: Ok(xyz_core::lora_manager::LoraManagerSettings {
                    blur_mature_content: true,
                    mature_blur_level: "R".to_owned(),
                    example_images_path: "E:/new".to_owned(),
                    lora_syntax_format: String::new(),
                    onboarding_completed: true,
                    raw: serde_json::Map::new(),
                }),
                translation: translation.clone(),
            },
            4.0,
        );
        assert!(!state.lora_tab.settings.saving);
        assert!(!state.lora_tab.settings_open);
        assert_eq!(
            state.default_tab.options.lora_settings.example_images_path,
            "E:/new"
        );
        assert_eq!(state.default_tab.options.translation, translation);
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("设置已保存")
        );
    }

    #[test]
    fn lora_sidebar_toggle_and_reveal() {
        let mut state = test_state();
        state.lora_toggle_folder("anime");
        assert_eq!(state.lora_tab.sidebar_collapsed, vec!["anime".to_owned()]);
        assert!(state
            .pending_writes
            .contains_key(LORA_SIDEBAR_COLLAPSED_KEY));
        state.lora_toggle_folder("anime");
        assert!(state.lora_tab.sidebar_collapsed.is_empty());

        state.lora_toggle_reveal("/comfy/api/lm/previews?path=x.png");
        assert!(state.lora_is_revealed("/comfy/api/lm/previews?path=x.png"));
        state.lora_toggle_reveal("/comfy/api/lm/previews?path=x.png");
        assert!(!state.lora_is_revealed("/comfy/api/lm/previews?path=x.png"));
    }

    #[test]
    fn parse_queue_panel_reads_running_and_pending() {
        let value = json!({
            "queue_running": [[0, "run-1234-5678", {"prompt": {}}, {}, ["9"]]],
            "queue_pending": [
                [1, "pend-aaaa-bbbb", {}, {}, ["10"]],
                [2, "pend-cccc-dddd", {}, {}, ["11"]],
                [3, "", {}, {}, ["12"]],
                "garbage"
            ]
        });
        let (running, pending) = parse_queue_panel(&value);
        assert_eq!(running, vec![("run-1234-5678".to_owned(), 0)]);
        assert_eq!(
            pending,
            vec![
                ("pend-aaaa-bbbb".to_owned(), 1),
                ("pend-cccc-dddd".to_owned(), 2)
            ]
        );
        let (running, pending) = parse_queue_panel(&json!({}));
        assert!(running.is_empty());
        assert!(pending.is_empty());
    }

    #[test]
    fn queue_panel_events_update_state_and_toast() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.queue_panel.loading = true;
        state.handle_event(
            &ctx,
            AppEvent::QueuePanel(Ok(json!({
                "queue_running": [[0, "run-1", {}, {}, []]],
                "queue_pending": [[1, "pend-1", {}, {}, []]]
            }))),
            10.0,
        );
        assert!(!state.queue_panel.loading);
        assert!(state.queue_panel.loaded);
        assert_eq!(state.queue_panel.running.len(), 1);
        assert_eq!(state.queue_panel.pending.len(), 1);

        state.queue_panel.busy = true;
        state.handle_event(
            &ctx,
            AppEvent::QueueAction {
                message: "已从队列移除".to_owned(),
                result: Ok(json!({"ok": true})),
            },
            11.0,
        );
        assert!(!state.queue_panel.busy);
        assert_eq!(
            state
                .notification_log
                .first()
                .map(|t| (t.kind, t.title.as_str(), t.message.as_str())),
            Some((ToastKind::Success, "已从队列移除", ""))
        );

        state.queue_panel.busy = true;
        state.handle_event(
            &ctx,
            AppEvent::QueueAction {
                message: "队列已清空".to_owned(),
                result: Err("boom".to_owned()),
            },
            12.0,
        );
        assert!(!state.queue_panel.busy);
        assert_eq!(
            state
                .notification_log
                .first()
                .map(|t| (t.kind, t.title.as_str(), t.message.as_str())),
            Some((ToastKind::Error, "队列操作失败", "boom"))
        );
    }

    #[test]
    fn apply_wheel_prompt_targets_four_prompts() {
        let mut state = test_state();
        state.wheel.sectors = vec![
            xyz_core::wheel::WheelSector {
                id: "s1".to_owned(),
                label: "角色".to_owned(),
                categories: Vec::new(),
                extra_tags: Vec::new(),
                enabled: true,
                allow_r18: false,
            },
            xyz_core::wheel::WheelSector {
                id: "s2".to_owned(),
                label: "场景".to_owned(),
                categories: Vec::new(),
                extra_tags: Vec::new(),
                enabled: true,
                allow_r18: false,
            },
        ];
        let tag = |text: &str| xyz_core::wheel::PromptRecord {
            text_en: text.to_owned(),
            text_zh: None,
            category: None,
            scope: None,
        };
        state.wheel.results.insert(
            "s1".to_owned(),
            xyz_core::wheel::SectorResult {
                sector_id: "s1".to_owned(),
                tag: tag("1girl"),
                locked: false,
                at: 1,
            },
        );
        state.wheel.results.insert(
            "s2".to_owned(),
            xyz_core::wheel::SectorResult {
                sector_id: "s2".to_owned(),
                tag: tag("beach"),
                locked: false,
                at: 1,
            },
        );

        state.default_tab.params.positive_prompt = "masterpiece".to_owned();
        state.wheel.target = "default".to_owned();
        state.apply_wheel_prompt(20.0);
        assert_eq!(
            state.default_tab.params.positive_prompt,
            "masterpiece, 1girl, beach"
        );
        assert!(state.pending_writes.contains_key("comfyui_default_params"));

        state.multi_tab.params.summary = "global".to_owned();
        state.wheel.target = "multi".to_owned();
        state.apply_wheel_prompt(21.0);
        assert_eq!(state.multi_tab.params.summary, "global, 1girl, beach");
        assert!(state.pending_writes.contains_key("comfyui_multi_params"));

        state.highres_tab.params.base.positive_prompt = "1girl".to_owned();
        state.wheel.target = "highres".to_owned();
        state.apply_wheel_prompt(22.0);
        assert_eq!(
            state.highres_tab.params.base.positive_prompt,
            "1girl, beach"
        );
        assert!(state.pending_writes.contains_key("comfyui_highres_params"));

        state.anima_tab.params.base.positive_prompt = String::new();
        state.wheel.target = "anima".to_owned();
        state.apply_wheel_prompt(23.0);
        assert_eq!(state.anima_tab.params.base.positive_prompt, "1girl, beach");
        assert!(state.pending_writes.contains_key("comfyui_anima_params"));
        assert_eq!(
            state
                .notification_log
                .first()
                .map(|t| (t.title.as_str(), t.message.as_str())),
            Some(("转盘结果已应用", "已追加 2 个词条到 Anima 生图 正向提示词"))
        );
    }

    #[test]
    fn send_default_to_highres_copies_prompts_and_loras() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.default_tab.params.positive_prompt = "1girl, beach".to_owned();
        state.default_tab.params.negative_prompt = "lowres".to_owned();
        state.default_tab.params.loras = vec![xyz_core::workflow::LoraSelection::new("a", 0.8)];
        state.highres_tab.params.base.positive_prompt = "old".to_owned();
        state.highres_tab.params.base.negative_prompt = "old-neg".to_owned();
        state.highres_tab.params.base.loras =
            vec![xyz_core::workflow::LoraSelection::new("b", 1.0)];
        state.send_default_to_highres(&ctx);
        assert_eq!(
            state.highres_tab.params.base.positive_prompt,
            "1girl, beach"
        );
        assert_eq!(state.highres_tab.params.base.negative_prompt, "lowres");
        assert_eq!(state.highres_tab.params.base.loras.len(), 1);
        assert_eq!(state.highres_tab.params.base.loras[0].name, "a");
        assert!(state.pending_writes.contains_key("comfyui_highres_params"));
        assert_eq!(state.active_tab, TabId::Highres);
    }

    #[test]
    fn apply_ui_state_reads_moss_params_and_persists() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let value = json!({
            "data": {
                "comfyui_moss_params": {
                    "positivePrompt": "1girl",
                    "negativePrompt": "lowres",
                    "width": 832,
                    "height": 1216,
                    "steps": 8,
                    "tipo": { "enabled": false, "temperature": 0.7 },
                    "skipLayer": { "enabled": true, "doubleLayers": "5, 6", "singleLayers": "22" }
                }
            }
        });
        state.apply_ui_state(&ctx, &value);
        let params = &state.moss_tab.params;
        assert_eq!(params.base.positive_prompt, "1girl");
        assert_eq!(params.base.width, 816);
        assert_eq!(params.base.height, 1216);
        let resolution = params
            .base
            .resolution
            .as_ref()
            .expect("旧宽高迁移到 ResolutionSelector");
        assert_eq!(resolution.aspect_ratio, "2:3 (Portrait Photo)");
        assert_eq!(resolution.megapixels, 0.95);
        assert_eq!(resolution.multiple, 16);
        assert_eq!(params.base.steps, 8);
        assert_eq!(params.base.sampler_name, "euler_ancestral");
        assert_eq!(params.base.negative_prompt, "lowres");
        assert!(params.base.blocks_enabled());
        let tipo = params.base.tipo.as_ref().expect("TIPO 归一化补齐");
        assert!(!tipo.enabled);
        assert_eq!(tipo.temperature, 0.7);
        assert_eq!(tipo.tag_length, "short");
        assert!(params.skip_layer.enabled);
        assert_eq!(params.skip_layer.double_layers, "5, 6");
        assert_eq!(params.skip_layer.single_layers, "22");
        assert_eq!(
            params.model_stack.unet_name,
            xyz_core::moss::MOSS_DEFAULT_UNET
        );

        state.moss_tab.params.base.positive_prompt = "beach".to_owned();
        state.persist_moss_params();
        let saved = state
            .pending_writes
            .get("comfyui_moss_params")
            .expect("Moss 参数应写盘");
        assert_eq!(saved["positivePrompt"], "beach");
        assert_eq!(saved["skipLayer"]["enabled"], true);
        assert_eq!(saved["tipo"]["temperature"], 0.7);
    }

    #[test]
    fn apply_ui_state_enables_prompt_blocks_when_tipo_enabled() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let value = json!({
            "data": {
                "comfyui_default_params": {
                    "positivePrompt": "1girl, solo",
                    "promptBlocks": { "enabled": false, "prompt": "old" },
                    "tipo": { "enabled": true }
                },
                "comfyui_highres_params": {
                    "positivePrompt": "beach",
                    "tipo": { "enabled": true }
                },
                "comfyui_anima_params": {
                    "positivePrompt": "night",
                    "promptBlocks": { "enabled": false },
                    "tipo": { "enabled": false }
                }
            }
        });
        state.apply_ui_state(&ctx, &value);
        let default = &state.default_tab.params;
        assert!(default.blocks_enabled());
        assert_eq!(default.positive_prompt, "1girl, solo");
        assert_eq!(
            default.prompt_blocks.as_ref().unwrap().prompt,
            "1girl, solo"
        );
        let highres = &state.highres_tab.params.base;
        assert!(highres.blocks_enabled());
        assert_eq!(highres.positive_prompt, "beach");
        assert!(!state.anima_tab.params.base.blocks_enabled());
    }

    #[test]
    fn prompt_block_translation_recomposes_positive_prompt() {
        let mut state = test_state();
        state.default_tab.params.prompt_blocks = Some(xyz_core::prompt_blocks::PromptBlocks {
            enabled: true,
            prompt: "1girl".to_owned(),
            quality: "best quality".to_owned(),
            ..Default::default()
        });
        state.default_tab.params.positive_prompt = "1girl, best quality".to_owned();
        state.apply_prompt_field_translation(
            PromptFieldKey::DefaultBlock(xyz_core::prompt_blocks::PromptBlockKind::Quality),
            "masterpiece".to_owned(),
        );
        let blocks = state.default_tab.params.prompt_blocks.as_ref().unwrap();
        assert_eq!(blocks.quality, "masterpiece");
        assert_eq!(
            state.default_tab.params.positive_prompt,
            "1girl, masterpiece"
        );
        assert!(state.pending_writes.contains_key("comfyui_default_params"));

        state.moss_tab.params.base.prompt_blocks = Some(xyz_core::prompt_blocks::PromptBlocks {
            enabled: true,
            prompt: "1girl".to_owned(),
            ..Default::default()
        });
        state.moss_tab.params.base.positive_prompt = "1girl".to_owned();
        state.apply_prompt_field_translation(
            PromptFieldKey::MossBlock(xyz_core::prompt_blocks::PromptBlockKind::Artists),
            "artist:foo".to_owned(),
        );
        assert_eq!(
            state.moss_tab.params.base.positive_prompt,
            "artist:foo, 1girl"
        );
        state.apply_prompt_field_translation(PromptFieldKey::MossNegative, "lowres".to_owned());
        assert_eq!(state.moss_tab.params.base.negative_prompt, "lowres");
        assert!(state.pending_writes.contains_key("comfyui_moss_params"));
    }

    #[test]
    fn lora_insert_and_trigger_words_support_moss_and_blocks() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let item = sample_lora_item();
        state.lora_insert(&ctx, &item, "moss", 0.8);
        assert_eq!(state.moss_tab.params.base.loras.len(), 1);
        assert_eq!(
            state.moss_tab.params.base.loras[0].name,
            "anime/my-lora.safetensors"
        );
        assert!(state.pending_writes.contains_key("comfyui_moss_params"));
        assert_eq!(
            state.notification_log.first().map(|r| r.message.as_str()),
            Some("My LoRA -> Moss 生图")
        );

        state.lora_apply_trigger_words(&ctx, "moss", &["a".to_owned(), "b".to_owned()]);
        let blocks = state.moss_tab.params.base.prompt_blocks.as_ref().unwrap();
        assert_eq!(blocks.lora_triggers, "a, b");
        assert_eq!(state.moss_tab.params.base.positive_prompt, "a, b");
        assert_eq!(
            state.notification_log.first().map(|r| r.message.as_str()),
            Some("已追加到 Moss 生图 LoRA 触发词")
        );

        state.default_tab.params.prompt_blocks = Some(xyz_core::prompt_blocks::PromptBlocks {
            enabled: true,
            prompt: "1girl".to_owned(),
            ..Default::default()
        });
        state.default_tab.params.positive_prompt = "1girl".to_owned();
        state.lora_apply_trigger_words(&ctx, "default", &["c".to_owned()]);
        let blocks = state.default_tab.params.prompt_blocks.as_ref().unwrap();
        assert_eq!(blocks.lora_triggers, "c");
        assert_eq!(state.default_tab.params.positive_prompt, "c, 1girl");
        assert_eq!(
            state.notification_log.first().map(|r| r.message.as_str()),
            Some("已追加到 默认生图 LoRA 触发词")
        );
        state.lora_apply_trigger_words(&ctx, "default", &["d".to_owned()]);
        assert_eq!(state.default_tab.params.positive_prompt, "c, d, 1girl");
    }

    #[test]
    fn copy_tipo_to_other_tabs_and_send_default_to_highres() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        let tipo = xyz_core::tipo::TipoParams {
            temperature: 0.7,
            nl_prompt: "smile".to_owned(),
            ..Default::default()
        };
        state.moss_tab.params.base.tipo = Some(tipo.clone());
        state.copy_tipo_to_other_tabs(&ctx, TabId::Moss);
        assert_eq!(state.default_tab.params.tipo.as_ref(), Some(&tipo));
        assert_eq!(state.highres_tab.params.base.tipo.as_ref(), Some(&tipo));
        assert_eq!(state.anima_tab.params.base.tipo.as_ref(), Some(&tipo));
        assert_eq!(state.moss_tab.params.base.tipo.as_ref(), Some(&tipo));
        for key in [
            "comfyui_default_params",
            "comfyui_highres_params",
            "comfyui_anima_params",
        ] {
            assert!(state.pending_writes.contains_key(key), "缺少 {key}");
        }
        assert!(!state.pending_writes.contains_key("comfyui_moss_params"));
        assert_eq!(
            state
                .notification_log
                .first()
                .map(|r| (r.title.as_str(), r.message.as_str())),
            Some((
                "TIPO 设置已复制",
                "已复制到 默认生图 / 高清修复 / Anima 生图"
            ))
        );

        state.default_tab.params.prompt_blocks = Some(xyz_core::prompt_blocks::PromptBlocks {
            enabled: true,
            prompt: "1girl".to_owned(),
            ..Default::default()
        });
        let other = xyz_core::tipo::TipoParams {
            temperature: 0.9,
            ..Default::default()
        };
        state.default_tab.params.tipo = Some(other.clone());
        state.send_default_to_highres(&ctx);
        assert_eq!(state.highres_tab.params.base.tipo.as_ref(), Some(&other));
        assert_eq!(
            state.highres_tab.params.base.prompt_blocks,
            state.default_tab.params.prompt_blocks
        );
        assert_eq!(state.active_tab, TabId::Highres);
    }

    #[test]
    fn apply_wheel_prompt_writes_prompt_block_when_blocks_enabled() {
        let mut state = test_state();
        state.wheel.sectors = vec![xyz_core::wheel::WheelSector {
            id: "s1".to_owned(),
            label: "角色".to_owned(),
            categories: Vec::new(),
            extra_tags: Vec::new(),
            enabled: true,
            allow_r18: false,
        }];
        state.wheel.results.insert(
            "s1".to_owned(),
            xyz_core::wheel::SectorResult {
                sector_id: "s1".to_owned(),
                tag: xyz_core::wheel::PromptRecord {
                    text_en: "1girl".to_owned(),
                    text_zh: None,
                    category: None,
                    scope: None,
                },
                locked: false,
                at: 1,
            },
        );
        state.default_tab.params.prompt_blocks = Some(xyz_core::prompt_blocks::PromptBlocks {
            enabled: true,
            prompt: "masterpiece".to_owned(),
            ..Default::default()
        });
        state.default_tab.params.positive_prompt = "masterpiece".to_owned();
        state.wheel.target = "default".to_owned();
        state.apply_wheel_prompt(20.0);
        let blocks = state.default_tab.params.prompt_blocks.as_ref().unwrap();
        assert_eq!(blocks.prompt, "masterpiece, 1girl");
        assert_eq!(
            state.default_tab.params.positive_prompt,
            "masterpiece, 1girl"
        );
        assert!(state.pending_writes.contains_key("comfyui_default_params"));

        state.highres_tab.params.base.prompt_blocks = Some(xyz_core::prompt_blocks::PromptBlocks {
            enabled: true,
            prompt: "1girl".to_owned(),
            quality: "best quality".to_owned(),
            ..Default::default()
        });
        state.highres_tab.params.base.positive_prompt = "1girl, best quality".to_owned();
        state.wheel.target = "highres".to_owned();
        state.apply_wheel_prompt(21.0);
        let blocks = state
            .highres_tab
            .params
            .base
            .prompt_blocks
            .as_ref()
            .unwrap();
        assert_eq!(blocks.prompt, "1girl");
        assert_eq!(
            state.highres_tab.params.base.positive_prompt,
            "1girl, best quality"
        );
    }

    #[test]
    fn lora_preview_404_is_silent_and_cached_as_failed() {
        let mut state = test_state();
        let ctx = Context::default();
        let preview = "/comfy/api/lm/previews?path=F%3A%2Fmissing.jpeg";
        state.pending_images.insert(preview.to_owned());
        state.handle_event(
            &ctx,
            AppEvent::Image {
                key: preview.to_owned(),
                result: Err(format!("{preview} HTTP 404")),
            },
            1.0,
        );
        assert!(state.failed_images.contains(preview));
        assert!(state.pending_images.is_empty());
        assert!(state.toasts.is_empty());

        let example = "/xyz/example-images/file/abc/image_0.png";
        state.pending_images.insert(example.to_owned());
        state.handle_event(
            &ctx,
            AppEvent::Image {
                key: example.to_owned(),
                result: Err(format!("{example} HTTP 404")),
            },
            1.5,
        );
        assert!(state.failed_images.contains(example));
        assert!(state.toasts.is_empty());

        let local = "/comfy/api/view?filename=missing.png";
        state.pending_images.insert(local.to_owned());
        state.handle_event(
            &ctx,
            AppEvent::Image {
                key: local.to_owned(),
                result: Err(format!("{local} HTTP 404")),
            },
            2.0,
        );
        assert!(state.failed_images.contains(local));
        assert_eq!(state.toasts.len(), 1);
    }

    #[test]
    fn flush_writes_guards_before_load_and_on_load_failure() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.persist(
            "comfyui_default_params",
            json!({ "positivePrompt": "stale" }),
        );
        assert!(!state.ui_state_loaded);
        state.flush_writes(&ctx, 10.0);
        assert!(state.pending_writes.contains_key("comfyui_default_params"));

        state.apply_ui_state(
            &ctx,
            &json!({
                "data": {
                    "comfyui_default_params": {
                        "checkpoint": "saved.safetensors",
                        "positivePrompt": "kept",
                        "width": 1024,
                        "height": 1536,
                        "resolution": { "aspectRatio": "2:3 (Portrait Photo)", "megapixels": 1.5, "multiple": 16 }
                    }
                }
            }),
        );
        assert!(state.ui_state_loaded);
        assert!(!state.ui_state_load_failed);
        assert!(state.pending_writes.is_empty());
        assert_eq!(state.default_tab.params.checkpoint, "saved.safetensors");
        assert_eq!(state.default_tab.params.positive_prompt, "kept");

        let mut failed = test_state();
        failed.handle_event(&ctx, AppEvent::UiState(Err("read failed".to_owned())), 1.0);
        assert!(failed.ui_state_loaded);
        assert!(failed.ui_state_load_failed);
        failed.persist(
            "comfyui_default_params",
            json!({ "positivePrompt": "wipe" }),
        );
        failed.flush_writes(&ctx, 10.0);
        assert!(failed.pending_writes.contains_key("comfyui_default_params"));
    }

    #[test]
    fn legacy_default_params_shape_deserializes_cleanly() {
        let raw = json!({
            "batchSize": 1,
            "cfg": 5.0,
            "checkpoint": "catTowerNoobaiXL_chenkinnoobV12.safetensors",
            "denoise": 1.0,
            "drawText": {
                "backgroundColor": "#00000000",
                "color": "#FFFFFF",
                "color2": "#FFFFFF",
                "decoration": "none",
                "direction": "ltr",
                "enabled": false,
                "font": "",
                "glowBlur": 0.0,
                "glowColor": "#FFFFFF",
                "gradientAngle": 0.0,
                "gradientColors": ["#FFFFFF", "#000000"],
                "gradientDirection": "none",
                "height": 0.0,
                "horizontalAlign": "left",
                "layoutDirection": "horizontal",
                "letterSpacing": 0.0,
                "lineSpacing": 0.0,
                "maxWidth": 0.0,
                "offsetX": 0.0,
                "offsetY": 0.0,
                "rotation": 0.0,
                "shadowBlur": 3.0,
                "shadowColor": "#000000",
                "shadowDistance": 5.0,
                "size": 56.0,
                "strokeColor": "#00000000",
                "strokeWidth": 0.0,
                "syncWithImage": true,
                "text": "测试文本",
                "verticalAlign": "top",
                "width": 0.0
            },
            "filenamePrefix": "%date:yyyy-MM-dd%/ComfyUI",
            "height": 1536,
            "img2img": { "enabled": false, "fit": "stretch", "imageName": "", "upscaleMethod": "lanczos" },
            "loras": [{
                "active": false,
                "clipStrength": 1.0,
                "displayName": "Queen-000009",
                "filePath": "F:/AIimg/ComfyUI-aki-v3.2/ComfyUI/models/loras/SDXL/cs/Queen/Queen-000009.safetensors",
                "name": "SDXL/cs/Queen/Queen-000009",
                "sha256": "011a25b4c9926f8e85f636b5c0f6ead3425b68a85003da19b3b74b57111c0ea0",
                "strength": 1.0
            }],
            "negativePrompt": "worst quality",
            "positivePrompt": "Queen, 1girl",
            "promptBlocks": {
                "artists": "",
                "enabled": true,
                "loraTriggers": "Queen",
                "prompt": "1girl",
                "quality": "masterpiece",
                "requirement": ""
            },
            "randomizeSeed": false,
            "resolution": { "aspectRatio": "2:3 (Portrait Photo)", "megapixels": 1.5, "multiple": 16 },
            "samplerName": "euler_ancestral",
            "scheduler": "simple",
            "seed": 6343665054205621.0,
            "steps": 20,
            "tipo": { "enabled": false },
            "width": 1024
        });
        let parsed: xyz_core::workflow::BaseGenerationParams =
            serde_json::from_value(raw).expect("deserialize legacy default params");
        assert_eq!(
            parsed.checkpoint,
            "catTowerNoobaiXL_chenkinnoobV12.safetensors"
        );
        assert_eq!(parsed.positive_prompt, "Queen, 1girl");
        assert_eq!(parsed.width, 1024);
        assert_eq!(parsed.height, 1536);
        assert_eq!(parsed.seed, 6343665054205621.0);
        assert!(parsed.prompt_blocks.is_some());
        assert!(parsed.tipo.is_some());
    }
}
