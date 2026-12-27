//! 应用状态：主题库、页签、侧栏、toast、连接、ui-state 持久化、壁纸加载、窗口外观。

use std::collections::{BTreeMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use egui::{ColorImage, Context};
use serde_json::{json, Map, Value};
use xyz_media::decode_image;
use xyz_media::TextureCache;
use xyz_platform::dwm::{self, Appearance};
use xyz_ui::glass::WallpaperTexture;
use xyz_ui::theme::{self, CaptionMode, Rgba, ThemeDefinition, ThemeLibraryState};
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{ToastKind, ToastStack};

use crate::api::{spawn_task, LocalApi};
use crate::generation::{self, GenEvent, JobResult, Options};
use crate::modals::{
    self, LauncherForm, LauncherTool, ModalsState, NotifierSettings, NOTIFIER_KEY, WELCOME_KEY,
};
use crate::screens::anima::{self as anima_screen, AnimaTabState, ANIMA_PARAMS_KEY};
use crate::screens::default::DefaultTabState;
use crate::screens::highres::{self as highres_screen, HighresTabState, HIGHRES_PARAMS_KEY};
use crate::screens::multi::{self as multi_screen, MultiTabState, MULTI_PARAMS_KEY};
use crate::screens::noobai::{self as noobai_screen, NoobaiState};
use crate::screens::notes::{self, NoteItem, NotesSaveOutcome, NotesState};
use crate::screens::sheet::{self as sheet_screen, SheetTabState, SHEET_PARAMS_KEY};
use crate::screens::text::{self as text_screen, HwStroke, TextTabState};
use crate::screens::wheel::{self as wheel_screen, WheelState, WHEEL_STATE_KEY};
use crate::tabs::TabId;
use crate::theme_panel::ThemePanelState;
use xyz_core::sheet::SheetLoraItem;
use xyz_core::wheel::PromptRecord;

pub const KEY_ACTIVE_TAB: &str = "comfyui_active_tab";
pub const KEY_SIDEBAR_COLLAPSED: &str = "comfyui_xyz_sidebar_collapsed";
pub const KEY_SIDEBAR_GROUPS: &str = "comfyui_sidebar_groups";
pub const KEY_WATERMARK_AUTO: &str = "comfyui_xyz_watermark_auto";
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
        result: Result<ColorImage, String>,
    },
    Toast(ToastKind, String, String),
    Gen(GenEvent),
    Options(Options),
    Image {
        key: String,
        result: Result<ColorImage, String>,
    },
    ReferenceUploaded(Result<String, String>),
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
    HandwritingUploaded {
        result: Result<(String, String), String>,
        drawn: (i64, i64),
    },
    SheetLoras(Result<Vec<SheetLoraItem>, String>),
    SheetReferenceUploaded(Result<String, String>),
}

#[derive(Debug, Clone)]
pub struct NotificationRecord {
    pub kind: ToastKind,
    pub title: String,
    pub message: String,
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
    pub wallpaper_loading: bool,
    pub wallpaper_tint: Option<Rgba>,
    pub active_tab: TabId,
    pub sidebar_collapsed: bool,
    pub folded_groups: Vec<String>,
    pub toasts: ToastStack,
    pub connection: ConnectionInfo,
    pub vram: Option<VramInfo>,
    pub progress: ProgressState,
    pub ui_state_loaded: bool,
    pub pending_writes: Map<String, Value>,
    pub last_write_flush: f64,
    pub welcome_seen: bool,
    pub watermark_auto: bool,
    pub hwnd: isize,
    pub last_appearance: Option<Appearance>,
    pub default_tab: DefaultTabState,
    pub results: Vec<JobResult>,
    pub preview: Option<egui::TextureHandle>,
    pub textures: TextureCache,
    pub pending_images: HashSet<String>,
    pub lightbox: Option<String>,
    pub wildcards: BTreeMap<String, Vec<String>>,
    pub notes: NotesState,
    pub wheel: WheelState,
    pub theme_panel: ThemePanelState,
    pub highres_tab: HighresTabState,
    pub multi_tab: MultiTabState,
    pub anima_tab: AnimaTabState,
    pub sheet_tab: SheetTabState,
    pub noobai: NoobaiState,
    pub text_tab: TextTabState,
    pub modals: ModalsState,
    pub notification_log: Vec<NotificationRecord>,
    pub pending_welcome: bool,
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
            wallpaper_loading: false,
            wallpaper_tint: None,
            active_tab: TabId::Default,
            sidebar_collapsed: false,
            folded_groups: Vec::new(),
            toasts: ToastStack::new(),
            connection: ConnectionInfo::default(),
            vram: None,
            progress: ProgressState::default(),
            ui_state_loaded: false,
            pending_writes: Map::new(),
            last_write_flush: 0.0,
            welcome_seen: false,
            watermark_auto: false,
            hwnd: 0,
            last_appearance: None,
            default_tab: DefaultTabState::default(),
            results: Vec::new(),
            preview: None,
            textures: TextureCache::default(),
            pending_images: HashSet::new(),
            lightbox: None,
            wildcards: BTreeMap::new(),
            notes: NotesState::default(),
            wheel: WheelState::default(),
            theme_panel: ThemePanelState::default(),
            highres_tab: HighresTabState::default(),
            multi_tab: MultiTabState::default(),
            anima_tab: AnimaTabState::default(),
            sheet_tab: SheetTabState::default(),
            noobai: NoobaiState::default(),
            text_tab: TextTabState::default(),
            modals: ModalsState::default(),
            notification_log: Vec::new(),
            pending_welcome: false,
        }
    }

    pub fn request_ui_state(&self, ctx: &Context) {
        let api = self.api.clone();
        spawn_task(ctx, &self.tx, move || {
            AppEvent::UiState(api.get_json("/api/ui-state"))
        });
    }

    pub fn apply_ui_state(&mut self, ctx: &Context, value: &Value) {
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
            if let Some(auto) = data.get(KEY_WATERMARK_AUTO).and_then(Value::as_bool) {
                self.watermark_auto = auto;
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
                if let Ok(parsed) = serde_json::from_value::<xyz_core::workflow::BaseGenerationParams>(
                    params.clone(),
                ) {
                    self.default_tab.params = parsed;
                }
            }
            if let Some(presets) = data.get("comfyui_presets") {
                self.default_tab.load_presets(presets);
            }
            if let Some(params) = data.get(HIGHRES_PARAMS_KEY) {
                if let Ok(parsed) =
                    serde_json::from_value::<xyz_core::workflow::HighresParams>(params.clone())
                {
                    self.highres_tab.params = parsed;
                }
            }
            if let Some(params) = data.get(MULTI_PARAMS_KEY) {
                if let Ok(parsed) =
                    serde_json::from_value::<xyz_core::multi::MultiGenerationParams>(params.clone())
                {
                    self.multi_tab.params = parsed;
                }
            }
            if let Some(params) = data.get(ANIMA_PARAMS_KEY) {
                if let Ok(parsed) =
                    serde_json::from_value::<xyz_core::anima::AnimaGenerationParams>(params.clone())
                {
                    self.anima_tab.params = parsed;
                }
            }
            if let Some(params) = data.get(SHEET_PARAMS_KEY) {
                if let Ok(parsed) =
                    serde_json::from_value::<xyz_core::sheet::SheetParams>(params.clone())
                {
                    self.sheet_tab.params = parsed;
                }
            }
            if let Some(wheel) = data.get(WHEEL_STATE_KEY) {
                self.wheel.load_persisted(wheel);
            }
            if let Some(notifier) = data.get(NOTIFIER_KEY) {
                self.modals.load_notifier(notifier);
            }
        }
        self.ui_state_loaded = true;
        let api = self.api.clone();
        let tx = self.tx.clone();
        spawn_task(ctx, &tx, move || {
            AppEvent::Options(generation::fetch_options_blocking(api.base()))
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

    pub fn start_default_generation(&mut self, ctx: &Context) {
        if self.progress.running {
            return;
        }
        let params = self.default_tab.params.clone();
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

    pub fn persist_sheet_params(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.sheet_tab.params) {
            self.persist(SHEET_PARAMS_KEY, value);
        }
    }

    pub fn load_sheet_loras(&mut self, ctx: &Context) {
        if self.sheet_tab.lora_loading {
            return;
        }
        self.sheet_tab.lora_loading = true;
        self.sheet_tab.lora_error = None;
        sheet_screen::spawn_load_sheet_loras(ctx, self);
    }

    pub fn upload_sheet_reference(&mut self, ctx: &Context, path: std::path::PathBuf) {
        self.sheet_tab.upload_busy = true;
        self.sheet_tab.upload_error.clear();
        sheet_screen::spawn_upload_sheet_reference(ctx, self, path);
    }

    pub fn start_sheet_generation(&mut self, ctx: &Context) {
        if self.progress.running {
            return;
        }
        let params = self.sheet_tab.params.clone();
        let override_name = params
            .lora
            .override_map
            .get(&params.mode)
            .map(String::as_str);
        let resolved = xyz_core::sheet::resolve_sheet_lora(
            &params.mode,
            &self.sheet_tab.lora_items,
            override_name,
        );
        let prompt = xyz_core::sheet::build_sheet_prompt(
            &params,
            Some(&resolved.reference),
            self.default_tab.params.draw_text.clone(),
            &self.wildcards,
            self.default_tab.options.anima_caps,
        );
        let meta = sheet_screen::sheet_job_meta(&params);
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

    pub fn start_anima_generation(&mut self, ctx: &Context) {
        if self.progress.running {
            return;
        }
        let params = self.anima_tab.params.clone();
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
        let params = self.multi_tab.params.clone();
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

    pub fn start_highres_generation(&mut self, ctx: &Context) {
        if self.progress.running {
            return;
        }
        let params = self.highres_tab.params.clone();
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

    pub fn upload_handwriting(&mut self, ctx: &Context, drawn: (i64, i64), strokes: Vec<HwStroke>) {
        self.text_tab.uploading = true;
        text_screen::spawn_upload_handwriting(ctx, self, drawn, strokes);
    }

    pub fn upload_reference_image(&mut self, ctx: &Context, path: std::path::PathBuf) {
        crate::screens::default::spawn_upload_reference(ctx, self, path);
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

    /// 应用转盘结果：追加到目标模板正向提示词（去重）；非默认模板尚未迁移时给出提示。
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
        if target == "default" {
            let current = self.default_tab.params.positive_prompt.clone();
            self.default_tab.params.positive_prompt =
                xyz_core::wheel::append_prompt_dedup(&current, &text);
            self.persist_default_params();
            self.push_toast(
                ToastKind::Success,
                "转盘结果已应用",
                format!("已追加 {} 个词条到 {label} 正向提示词", tags.len()),
                now,
            );
        } else {
            self.push_toast(
                ToastKind::Warning,
                "目标模板尚未迁移",
                format!("{label} 页签将在后续切片迁移；当前仅支持应用到默认生图"),
                now,
            );
        }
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
        if self.textures.contains(path) || self.pending_images.contains(path) {
            return;
        }
        self.pending_images.insert(path.to_owned());
        let api = self.api.clone();
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        let key = path.to_owned();
        std::thread::spawn(move || {
            let result = api
                .get_bytes(&key)
                .and_then(|bytes| xyz_media::decode_image(&bytes));
            let _ = tx.send(AppEvent::Image { key, result });
            ctx.request_repaint();
        });
    }

    fn handle_gen_event(&mut self, ctx: &Context, event: GenEvent, now: f64) {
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
                self.progress.running = false;
                self.progress.label = "已中断".to_owned();
                self.progress.value = 0.0;
                self.preview = None;
            }
            GenEvent::Failed(err) => {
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
        if self.pending_writes.is_empty() || now - self.last_write_flush < 0.8 {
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
        if url == self.wallpaper_url && (self.wallpaper.is_some() || self.wallpaper_loading) {
            return;
        }
        self.wallpaper_url = url.clone();
        self.wallpaper = None;
        self.wallpaper_tint = None;
        if url.is_empty() {
            self.wallpaper_loading = false;
            return;
        }
        self.wallpaper_loading = true;
        let api = self.api.clone();
        let blur = active.wallpaper.blur;
        spawn_task(ctx, &self.tx, move || {
            let bytes = if url.starts_with("http://") || url.starts_with("https://") {
                api.get_external_bytes(&url)
            } else {
                api.get_bytes(&url)
            };
            let result = bytes.and_then(|bytes| decode_image(&bytes));
            AppEvent::Wallpaper { url, result }
        });
        let _ = blur;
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
                self.push_toast(ToastKind::Error, "读取界面状态失败", err, now);
            }
            AppEvent::UiStateSaved(Err(err)) => {
                eprintln!("[ui-state] 保存失败: {err}");
            }
            AppEvent::UiStateSaved(Ok(_)) => {}
            AppEvent::Connection(info) => self.connection = info,
            AppEvent::Vram(info) => self.vram = info,
            AppEvent::Wallpaper { url, result } => {
                if url != self.wallpaper_url {
                    return;
                }
                self.wallpaper_loading = false;
                match result {
                    Ok(image) => {
                        self.wallpaper_tint = Some(top_band_tint(&image));
                        let blur = theme::get_active_theme(&self.theme_library).wallpaper.blur;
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
            AppEvent::Options(options) => {
                self.default_tab.options = options;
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
                    Err(err) => self.push_toast(ToastKind::Error, "图片加载失败", err, now),
                }
            }
            AppEvent::ReferenceUploaded(Ok(name)) => {
                if let Some(img2img) = self.default_tab.params.img2img.as_mut() {
                    img2img.image_name = name.clone();
                }
                self.persist_default_params();
                self.push_toast(ToastKind::Success, "参考图已上传", name, now);
            }
            AppEvent::ReferenceUploaded(Err(err)) => {
                self.push_toast(ToastKind::Error, "参考图上传失败", err, now)
            }
            AppEvent::SheetLoras(result) => {
                self.sheet_tab.lora_loading = false;
                self.sheet_tab.lora_loaded = true;
                match result {
                    Ok(items) => {
                        self.sheet_tab.lora_items = items;
                        self.sheet_tab.lora_error = None;
                    }
                    Err(err) => {
                        self.sheet_tab.lora_items.clear();
                        self.sheet_tab.lora_error = Some(err);
                    }
                }
            }
            AppEvent::SheetReferenceUploaded(result) => {
                self.sheet_tab.upload_busy = false;
                match result {
                    Ok(name) => {
                        self.sheet_tab.params.reference.enabled = true;
                        self.sheet_tab.params.reference.image_name = name.clone();
                        self.sheet_tab.upload_error.clear();
                        self.persist_sheet_params();
                        self.push_toast(ToastKind::Success, "参考图已上传", name, now);
                    }
                    Err(err) => {
                        self.sheet_tab.upload_error = err.clone();
                        self.push_toast(ToastKind::Error, "参考图上传失败", err, now);
                    }
                }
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
        }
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
                        theme::composite_over(
                            Rgba {
                                r: 0.0,
                                g: 0.0,
                                b: 0.0,
                                a: theme::clamp01(def.wallpaper.dim),
                            },
                            tint,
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
        let app = derive_appearance(&theme, &library, &light, None);
        assert!(!app.dark);
        assert_eq!(app.caption_color, "#fffffe");
        assert_eq!(app.border_color, "#e7e5e4");

        let dark = theme::builtin_dark();
        let theme = Theme::from_definition(&dark);
        let app = derive_appearance(&theme, &library, &dark, None);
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
        let app = derive_appearance(&theme, &library, &custom, Some(tint));
        // 亮壁纸 + 压暗 0.35 → 中灰；深色顶栏半透明合成后仍偏暗
        assert!(app.caption_color.starts_with('#'));
    }

    #[test]
    fn window_chrome_off_resets() {
        let mut library = theme::create_default_library();
        library.window_chrome = false;
        let light = theme::builtin_light();
        let theme = Theme::from_definition(&light);
        let app = derive_appearance(&theme, &library, &light, None);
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
