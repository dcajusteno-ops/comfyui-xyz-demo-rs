//! S2.2 外壳：侧栏三组 + 折叠 + 数字键 1–9、顶栏、进度条、工作区、输出面板、连接遮罩、主题面板、toast。

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

use eframe::egui;
use egui::{
    Align, Align2, Color32, Context, CornerRadius, Frame, Id, Layout, Margin, Order, Rect, Sense,
    Stroke, Ui, Vec2,
};
use xyz_platform::{dwm, window};
use xyz_ui::fonts;
use xyz_ui::glass;
use xyz_ui::icons::IconCache;
use xyz_ui::theme;
use xyz_ui::widgets::{
    self, action_group, checkbox, danger_icon_button, rounded_rect, ToastKind, UiCtx,
};

use crate::api::{spawn_connection_monitor, spawn_task};
use crate::screens;
use crate::state::{
    AppEvent, AppState, ConnectionStatus, KEY_SIDEBAR_COLLAPSED, KEY_SIDEBAR_GROUPS,
    KEY_WATERMARK_AUTO,
};
use crate::tabs::{TabId, DIGIT_TABS, NAV_GROUPS};

pub const APP_TITLE: &str = "ComfyUI XYZ Web";
pub const SIDEBAR_WIDTH: f32 = 220.0;
pub const SIDEBAR_COLLAPSED_WIDTH: f32 = 64.0;
/// 侧栏收起 / 展开过渡时长（对齐 TS `.app-sidebar { transition: width 0.3s cubic-bezier(0.4, 0, 0.2, 1) }`）。
pub const SIDEBAR_ANIM_SECS: f64 = 0.3;
pub const TOPBAR_HEIGHT: f32 = 54.0;
pub const OUTPUT_WIDTH: f32 = 330.0;
pub const STACK_BREAKPOINT: f32 = 1280.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModalKind {
    ThemePanel,
    Launcher,
    Notifications,
    Welcome,
    LoraSettings,
    PromptEditor,
    TranslationTool,
    Queue,
}

pub struct CaptureState {
    pub dir: PathBuf,
    pub steps: Vec<(&'static str, bool)>,
    pub stage: usize,
    pub frames: u32,
    pub requested: bool,
}

pub struct XyzApp {
    pub state: AppState,
    pub icons: IconCache,
    pub applier: Arc<dwm::Applier>,
    pub window_state_file: PathBuf,
    pub initial_size: (i32, i32),
    pub started: bool,
    pub trim_at: Option<f64>,
    pub modal: Option<ModalKind>,
    pub capture: Option<CaptureState>,
    pub capture_tx: Option<Sender<Arc<egui::ColorImage>>>,
    pub capture_rx: Option<Receiver<Arc<egui::ColorImage>>>,
    pub frames: u64,
    pub last_error: Option<String>,
    pub mem: MemStats,
    pub sidebar_anim: SidebarAnim,
    pub moss_editorial_shot_applied: bool,
}

/// 侧栏宽度过渡状态：目标变化时从当前宽度重新起动画（0.3s，cubic-bezier(0.4, 0, 0.2, 1)）。
#[derive(Debug, Clone, Copy)]
pub struct SidebarAnim {
    pub width: f32,
    pub from: f32,
    pub target: f32,
    pub start: f64,
    pub active: bool,
    pub initialized: bool,
}

impl Default for SidebarAnim {
    fn default() -> Self {
        Self {
            width: SIDEBAR_WIDTH,
            from: SIDEBAR_WIDTH,
            target: SIDEBAR_WIDTH,
            start: 0.0,
            active: false,
            initialized: false,
        }
    }
}

/// CSS `cubic-bezier(0.4, 0, 0.2, 1)`：输入时间进度 0..1，输出缓动后的进度。
pub fn cubic_bezier_ease(t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let x1 = 0.4f32;
    let x2 = 0.2f32;
    let mut lo = 0.0f32;
    let mut hi = 1.0f32;
    let mut u = t;
    for _ in 0..18 {
        let x = 3.0 * (1.0 - u) * (1.0 - u) * u * x1 + 3.0 * (1.0 - u) * u * u * x2 + u * u * u;
        if x < t {
            lo = u;
        } else {
            hi = u;
        }
        u = (lo + hi) * 0.5;
    }
    3.0 * (1.0 - u) * u * u + u * u * u
}

impl SidebarAnim {
    /// 推进过渡并返回当前宽度；首帧直接落到目标宽度（启动时不播动画）。
    pub fn tick(&mut self, target: f32, now: f64) -> f32 {
        if !self.initialized {
            self.initialized = true;
            self.width = target;
            self.from = target;
            self.target = target;
            return self.width;
        }
        if (target - self.target).abs() > 0.01 {
            self.from = self.width;
            self.target = target;
            self.start = now;
            self.active = true;
        }
        if self.active {
            let t = ((now - self.start) / SIDEBAR_ANIM_SECS).clamp(0.0, 1.0) as f32;
            self.width = self.from + (self.target - self.from) * cubic_bezier_ease(t);
            if t >= 1.0 {
                self.width = self.target;
                self.active = false;
            }
        }
        self.width
    }
}

/// 侧栏内存指示（RSS / 纹理 MB / 字体数），每秒刷新。
#[derive(Debug, Clone, Copy, Default)]
pub struct MemStats {
    pub rss_mb: f32,
    pub tex_mb: f32,
    pub fonts: usize,
    pub at: f64,
}

impl XyzApp {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        api: crate::api::LocalApi,
        runtime: tokio::runtime::Handle,
        initial_dark: bool,
        applier: Arc<dwm::Applier>,
        window_state_file: PathBuf,
        initial_size: (i32, i32),
        capture: Option<CaptureState>,
    ) -> Self {
        let loaded = fonts::install(&cc.egui_ctx);
        if loaded.is_empty() {
            eprintln!("[xyz] 系统字体未加载，使用 egui 内置字体");
        }
        let mut state = AppState::new(api, runtime.clone(), initial_dark);
        if let Some(dir) = window_state_file.parent() {
            state.data_dir = dir.to_path_buf();
        }
        state.theme.apply(&cc.egui_ctx);
        state.request_ui_state(&cc.egui_ctx);
        spawn_connection_monitor(
            &runtime,
            state.api.base().to_owned(),
            state.tx.clone(),
            cc.egui_ctx.clone(),
        );
        let (tx, rx) = channel();
        Self {
            state,
            icons: IconCache::new(),
            applier,
            window_state_file,
            initial_size,
            started: false,
            trim_at: None,
            modal: None,
            capture,
            capture_tx: Some(tx),
            capture_rx: Some(rx),
            frames: 0,
            last_error: None,
            mem: MemStats {
                at: -1.0,
                ..Default::default()
            },
            sidebar_anim: SidebarAnim::default(),
            moss_editorial_shot_applied: false,
        }
    }

    fn apply_moss_editorial_shot_hook(&mut self, mode: &str) {
        self.state.active_tab = TabId::Moss;
        let tab = std::env::var("XYZ_SHOTS_MOSS_EDITORIAL_TAB").unwrap_or_default();
        let target = if !tab.is_empty() { tab.as_str() } else { mode };
        match target {
            "chars" => {
                self.state.moss_tab.editorial.active_picker =
                    Some(crate::screens::moss_editorial::MossPicker::Chars);
            }
            "outfits" => {
                self.state.moss_tab.editorial.active_picker =
                    Some(crate::screens::moss_editorial::MossPicker::Outfits);
            }
            "motifs" => {
                self.state.moss_tab.editorial.active_picker =
                    Some(crate::screens::moss_editorial::MossPicker::Motifs);
            }
            "layout" => {
                let mut layout = xyz_core::moss_editorial::default_blank_layout("3:4");
                layout.items.push(xyz_core::moss_editorial::MossLayoutItem {
                    id: "txt_1".to_owned(),
                    label: "text".to_owned(),
                    caption: "画面标题文字，豪放毛笔书法字体，鎏金金属光泽".to_owned(),
                    text: "你好，世界".to_owned(),
                    bbox: [0.74, 0.06, 0.85, 0.34],
                });
                self.state.moss_tab.editorial.layout_selected = layout.items.len() - 1;
                self.state.moss_tab.editorial.layout = layout;
                self.state.moss_tab.editorial.active_picker =
                    Some(crate::screens::moss_editorial::MossPicker::Layout);
            }
            "pose" => {
                self.state.moss_tab.params.editorial.enabled = true;
                self.state.moss_tab.editorial.active_picker =
                    Some(crate::screens::moss_editorial::MossPicker::Pose);
            }
            "action" => {
                self.state.moss_tab.params.editorial.enabled = true;
                self.state.moss_tab.params.editorial.pose_id = "full_sexy_P001_front".to_owned();
                self.state.moss_tab.params.editorial.pose_mode = "精准深度".to_owned();
            }
            "bypass" => {
                self.state.moss_tab.params.editorial.enabled = true;
                self.state.moss_tab.params.editorial.pose_id = "full_sexy_P001_front".to_owned();
                self.state.moss_tab.params.editorial.pose_mode = "仅转画框".to_owned();
            }
            "json" => {
                let sample = xyz_core::moss_editorial::compile_layout_json(
                    &xyz_core::moss_editorial::default_blank_layout("3:4"),
                    880,
                    1184,
                );
                self.state.moss_tab.params.base.ensure_prompt_blocks();
                self.state
                    .moss_tab
                    .params
                    .base
                    .set_positive_edit_text(sample);
            }
            _ => {}
        }
    }

    fn on_start(&mut self, ctx: &Context, now: f64) {
        if let Some(hwnd) = window::find_window_by_title(APP_TITLE) {
            self.state.hwnd = hwnd;
            self.applier.attach(hwnd);
            self.state.sync_window_appearance();
            window::watch_window_size(hwnd, self.window_state_file.clone(), self.initial_size);
        }
        match std::env::var("XYZ_SHOTS_MODAL").as_deref() {
            Ok("theme") => {
                self.state.theme_panel_open();
                if let Ok(tab) = std::env::var("XYZ_SHOTS_THEME_TAB") {
                    self.state.theme_panel.tab = match tab.as_str() {
                        "wallpaper" => crate::theme_panel::ThemeTab::Wallpaper,
                        "base" => crate::theme_panel::ThemeTab::Base,
                        _ => crate::theme_panel::ThemeTab::Palette,
                    };
                }
                self.modal = Some(ModalKind::ThemePanel);
            }
            Ok("launcher") => {
                self.state.open_launcher(ctx);
                self.modal = Some(ModalKind::Launcher);
            }
            Ok("welcome") => {
                self.modal = Some(ModalKind::Welcome);
            }
            Ok("handwriting") => {
                self.state.text_tab.board = Some(crate::screens::text::HandwritingBoard::default());
            }
            Ok("xyz-help") => {
                self.state.xyz_tab.show_help = true;
            }
            Ok("mobile-connect") => {
                self.state.tagging_tab.show_connect = true;
            }
            Ok("lora-settings") => {
                self.state.lora_open_settings(ctx);
                self.modal = Some(ModalKind::LoraSettings);
            }
            Ok("prompt-editor") => {
                self.state.open_prompt_editor(ctx);
                if std::env::var("XYZ_SHOTS_PROMPT_FILL").is_ok() {
                    self.state.prompt.editor.positive_base =
                        "masterpiece, (best quality:1.2), 1girl, long hair, blue eyes, {smile|gentle smile}"
                            .to_owned();
                    self.state.prompt.editor.negative_base =
                        "low quality, worst quality, blurry, low quality，bad anatomy".to_owned();
                    if std::env::var("XYZ_SHOTS_PROMPT_FILL").as_deref() == Ok("2") {
                        self.state.prompt.editor.active_editor =
                            crate::screens::prompt::EditorSide::Negative;
                        self.state.prompt.editor.lint_expanded = true;
                    }
                }
                self.modal = Some(ModalKind::PromptEditor);
            }
            Ok("prompt-sidebar") => {
                self.state.open_prompt_sidebar(ctx);
            }
            Ok("translation") => {
                self.state.open_translation_tool(ctx);
                self.modal = Some(ModalKind::TranslationTool);
            }
            Ok("wildcards") => {
                self.state.open_prompt_editor(ctx);
                self.state.wildcard_helper_open(ctx);
                self.modal = Some(ModalKind::PromptEditor);
            }
            Ok("queue") => {
                self.state.seed_queue_panel_for_shots();
                self.modal = Some(ModalKind::Queue);
            }
            Ok("simple-lora") => {
                let target = std::env::var("XYZ_SHOTS_SIMPLE_LORA_TARGET")
                    .unwrap_or_else(|_| "anima".to_owned());
                self.state.simple_lora.target = Some(target);
            }
            Ok("watermark") => {
                let source = std::env::var("XYZ_SHOTS_WATERMARK_SOURCE").unwrap_or_else(|_| {
                    "/comfy/api/view?filename=ComfyUI_00014_.png&type=output&subfolder=%E9%BB%98%E8%AE%A4%E7%94%9F%E5%9B%BE%5C2026-12-28".to_owned()
                });
                self.state.watermark_params = xyz_core::watermark::WatermarkParams {
                    text: "千 玖".to_owned(),
                    font_size: 72.0,
                    color: "#FFFFFF".to_owned(),
                    opacity: 80.0,
                    position: "bottom-right".to_owned(),
                    margin: 24.0,
                    rotation: 0.0,
                };
                self.state.open_watermark_modal(ctx, &source);
            }
            Ok("lightbox") => {
                let source = std::env::var("XYZ_SHOTS_WATERMARK_SOURCE").unwrap_or_else(|_| {
                    "/comfy/api/view?filename=ComfyUI_00014_.png&type=output&subfolder=%E9%BB%98%E8%AE%A4%E7%94%9F%E5%9B%BE%5C2026-12-28".to_owned()
                });
                self.state.lightbox = Some(source);
            }
            _ => {}
        }
        if std::env::var("XYZ_SHOTS_OFFLINE").is_ok() {
            self.state.connection.status = ConnectionStatus::Offline;
            self.state.connection.message = Some("无法连接 ComfyUI 后端服务".to_owned());
        }
        if std::env::var("XYZ_SHOTS_TIPO_OPEN").is_ok() {
            self.state.default_tab.tipo_panel_open = true;
            self.state.highres_tab.tipo_panel_open = true;
            self.state.anima_tab.tipo_panel_open = true;
        }
        if std::env::var("XYZ_SHOTS_TOAST").is_ok() {
            let now = ctx.input(|i| i.time);
            self.state.push_toast(
                ToastKind::Success,
                "已并入造型台上一轮",
                "内容分区已更新，画师与额外词保留",
                now,
            );
            self.state.push_toast(
                ToastKind::Info,
                "词库拼接台是空的",
                "先去 Anima 词库挑词 / 抽卡，或直接在这里手填",
                now,
            );
        }
        if std::env::var("XYZ_SHOTS_MOBILE_TASKS").is_ok() {
            self.state.seed_mobile_tasks_for_shots();
        }
        if std::env::var("XYZ_SHOTS_FOLDER_BROWSE").is_ok() {
            self.state.seed_folder_browse_for_shots();
        }
        if let Ok(file) = std::env::var("XYZ_SHOTS_RESULT") {
            let subfolder = std::env::var("XYZ_SHOTS_RESULT_SUBFOLDER").unwrap_or_default();
            let mut path = format!(
                "/comfy/api/view?filename={}&type=output",
                xyz_core::exampleimages::query_escape(&file)
            );
            if !subfolder.is_empty() {
                path.push_str(&format!(
                    "&subfolder={}",
                    xyz_core::exampleimages::query_escape(&subfolder)
                ));
            }
            self.state.results.push(crate::generation::JobResult {
                prompt_id: "shot-result".to_owned(),
                images: vec![crate::generation::JobImage {
                    filename: file.clone(),
                    subfolder: subfolder.clone(),
                    kind: "output".to_owned(),
                    path,
                    node_title: None,
                }],
                texts: Vec::new(),
                meta: Some(crate::generation::JobMeta {
                    label: "Anima 生图".to_owned(),
                    width: 1024,
                    height: 1536,
                    steps: 8,
                    seed: 60228420309234,
                }),
            });
        }
        self.trim_at = Some(now + 4.0);
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    fn pump_events(&mut self, ctx: &Context, now: f64) {
        while let Ok(event) = self.state.rx.try_recv() {
            self.state.handle_event(ctx, event, now);
        }
    }

    fn set_tab(&mut self, ctx: &Context, tab: TabId) {
        self.state.switch_tab(ctx, tab);
    }

    fn handle_shortcuts(&mut self, ctx: &Context) {
        if self.modal.is_none() && self.state.lightbox.is_none() {
            let (ctrl_enter, ctrl_s) = ctx.input(|i| {
                (
                    i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Enter),
                    i.modifiers.command && i.key_pressed(egui::Key::S),
                )
            });
            if ctrl_enter && !self.state.progress.running {
                match self.state.active_tab {
                    TabId::Default => self.state.start_default_generation(ctx),
                    TabId::Multi => self.state.start_multi_generation(ctx),
                    TabId::Highres => self.state.start_highres_generation(ctx),
                    TabId::Anima => self.state.start_anima_generation(ctx),
                    TabId::Moss => self.state.start_moss_generation(ctx),
                    _ => {}
                }
            }
            if ctrl_s {
                use crate::screens::default::PresetModal;
                match self.state.active_tab {
                    TabId::Default => {
                        self.state.default_tab.preset_draft.clear();
                        self.state.default_tab.preset_modal = Some(PresetModal::Save);
                    }
                    TabId::Multi => {
                        self.state.multi_tab.preset_draft.clear();
                        self.state.multi_tab.preset_modal = Some(PresetModal::Save);
                    }
                    TabId::Highres => {
                        self.state.highres_tab.preset_draft.clear();
                        self.state.highres_tab.preset_modal = Some(PresetModal::Save);
                    }
                    TabId::Anima => {
                        self.state.anima_tab.preset_draft.clear();
                        self.state.anima_tab.preset_modal = Some(PresetModal::Save);
                    }
                    TabId::Moss => {
                        self.state.moss_tab.preset_draft.clear();
                        self.state.moss_tab.preset_modal = Some(PresetModal::Save);
                    }
                    _ => {}
                }
            }
        }
        if ctx.egui_wants_keyboard_input() || self.modal.is_some() {
            return;
        }
        let keys: Vec<egui::Key> = ctx.input(|input| {
            input
                .events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } if !modifiers.ctrl
                        && !modifiers.alt
                        && !modifiers.command
                        && !modifiers.shift =>
                    {
                        Some(*key)
                    }
                    _ => None,
                })
                .collect()
        });
        for key in keys {
            if self.state.active_tab == TabId::Slots
                && matches!(key, egui::Key::Space | egui::Key::Enter)
            {
                let now = ctx.input(|i| i.time);
                self.state.spin_wheel_once(ctx, now);
                continue;
            }
            let digit = match key {
                egui::Key::Num1 => 1,
                egui::Key::Num2 => 2,
                egui::Key::Num3 => 3,
                egui::Key::Num4 => 4,
                egui::Key::Num5 => 5,
                egui::Key::Num6 => 6,
                egui::Key::Num7 => 7,
                egui::Key::Num8 => 8,
                egui::Key::Num9 => 9,
                _ => continue,
            };
            if let Some(tab) = DIGIT_TABS.get(digit - 1) {
                self.set_tab(ctx, *tab);
            }
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let theme = self.state.theme.clone();
        let now = ctx.input(|i| i.time);
        let target_width = if self.state.sidebar_collapsed {
            SIDEBAR_COLLAPSED_WIDTH
        } else {
            SIDEBAR_WIDTH
        };
        let width = self.sidebar_anim.tick(target_width, now);
        if self.sidebar_anim.active {
            ctx.request_repaint();
        }
        egui::Panel::left("sidebar")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(width)
            .frame(
                Frame::new()
                    .fill(theme.sidebar_bg())
                    .inner_margin(Margin::ZERO),
            )
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let painter = ui.painter().clone();
                painter.line_segment(
                    [rect.right_top(), rect.right_bottom()],
                    Stroke::new(1.0, theme.border()),
                );

                // 品牌区
                let header = Rect::from_min_size(rect.min, Vec2::new(width, TOPBAR_HEIGHT));
                painter.line_segment(
                    [header.left_bottom(), header.right_bottom()],
                    Stroke::new(1.0, theme.border()),
                );
                let mark =
                    Rect::from_min_size(header.min + Vec2::new(16.0, 11.0), Vec2::splat(32.0));
                rounded_rect(&painter, mark, 8, theme.accent(), None);
                self.icons
                    .draw(&ctx, &painter, "Sparkles", mark.shrink(5.0), theme.white());
                if !self.state.sidebar_collapsed {
                    painter.text(
                        header.min + Vec2::new(60.0, 27.0),
                        Align2::LEFT_CENTER,
                        "ComfyUI XYZ",
                        fonts::bold(18.0),
                        theme.text(),
                    );
                }

                // 导航区
                let nav_rect = Rect::from_min_max(
                    header.left_bottom(),
                    egui::pos2(rect.right(), rect.bottom() - 126.0),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(nav_rect)
                        .layout(Layout::top_down(Align::LEFT)),
                );
                let mut toggled_group: Option<String> = None;
                let mut clicked_tab: Option<TabId> = None;
                child.spacing_mut().item_spacing = Vec2::new(0.0, 4.0);
                // 滚动区撑满侧栏宽度、内容用 12px 内边距：浮动滚动条落在右侧边距里，不再压着导航高亮（对齐 TS `.sidebar-nav { padding: 12px }`）。
                egui::ScrollArea::vertical()
                    .id_salt("nav-scroll")
                    .content_margin(Margin::symmetric(12, 12))
                    .scroll_bar_visibility(
                        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
                    )
                    .show(&mut child, |ui| {
                        for group in NAV_GROUPS {
                            let folded = self.state.folded_groups.iter().any(|g| g == group.id);
                            if !self.state.sidebar_collapsed {
                                let (head_rect, head_resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 28.0),
                                    Sense::click(),
                                );
                                let p = ui.painter();
                                if head_resp.hovered() {
                                    rounded_rect(p, head_rect, 6, theme.surface_alt(), None);
                                }
                                p.text(
                                    head_rect.left_center() + Vec2::new(12.0, 0.0),
                                    Align2::LEFT_CENTER,
                                    group.label.to_uppercase(),
                                    fonts::bold(11.0),
                                    theme.muted(),
                                );
                                self.icons.draw(
                                    &ctx,
                                    p,
                                    if folded {
                                        "ChevronRight"
                                    } else {
                                        "ChevronDown"
                                    },
                                    Rect::from_center_size(
                                        head_rect.right_center() - Vec2::new(18.0, 0.0),
                                        Vec2::splat(11.0),
                                    ),
                                    theme.muted(),
                                );
                                if head_resp.clicked() {
                                    toggled_group = Some(group.id.to_owned());
                                }
                            }
                            if folded && !self.state.sidebar_collapsed {
                                continue;
                            }
                            for tab in group.tabs {
                                let active = self.state.active_tab == *tab;
                                let (row, resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 40.0),
                                    Sense::click(),
                                );
                                let p = ui.painter();
                                if active {
                                    rounded_rect(p, row, 8, theme.accent(), None);
                                } else if resp.hovered() {
                                    rounded_rect(p, row, 8, theme.surface_hover(), None);
                                }
                                let fg = if active { theme.white() } else { theme.muted() };
                                let icon_center = if self.state.sidebar_collapsed {
                                    row.center()
                                } else {
                                    row.left_center() + Vec2::new(22.0, 0.0)
                                };
                                let icon_rect =
                                    Rect::from_center_size(icon_center, Vec2::splat(20.0));
                                self.icons.draw(&ctx, p, tab.icon(), icon_rect, fg);
                                if !self.state.sidebar_collapsed {
                                    p.text(
                                        row.left_center() + Vec2::new(44.0, 0.0),
                                        Align2::LEFT_CENTER,
                                        tab.label(),
                                        fonts::regular(13.5),
                                        fg,
                                    );
                                    if group.accent && !active {
                                        p.circle_filled(
                                            row.right_center() - Vec2::new(14.0, 0.0),
                                            3.0,
                                            theme.success(),
                                        );
                                    }
                                }
                                if resp.clicked() {
                                    clicked_tab = Some(*tab);
                                }
                                if self.state.sidebar_collapsed {
                                    resp.on_hover_text(tab.label());
                                }
                            }
                            ui.add_space(2.0);
                        }
                    });
                if let Some(group_id) = toggled_group {
                    if let Some(pos) = self.state.folded_groups.iter().position(|g| *g == group_id)
                    {
                        self.state.folded_groups.remove(pos);
                    } else {
                        self.state.folded_groups.push(group_id);
                    }
                    self.state.persist(
                        KEY_SIDEBAR_GROUPS,
                        serde_json::json!(self.state.folded_groups),
                    );
                }
                if let Some(tab) = clicked_tab {
                    self.set_tab(&ctx, tab);
                }

                // 底部：主题 / 收起 / 内存指示
                let footer_top = rect.bottom() - 126.0;
                painter.line_segment(
                    [
                        egui::pos2(rect.left(), footer_top),
                        egui::pos2(rect.right(), footer_top),
                    ],
                    Stroke::new(1.0, theme.border()),
                );
                let footer_rect = Rect::from_min_max(
                    egui::pos2(rect.left() + 12.0, footer_top + 12.0),
                    egui::pos2(rect.right() - 12.0, rect.bottom() - 12.0),
                );
                let mut footer = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(footer_rect)
                        .layout(Layout::top_down(Align::LEFT)),
                );
                let (theme_row, theme_resp) = footer
                    .allocate_exact_size(Vec2::new(footer_rect.width(), 40.0), Sense::click());
                let p = footer.painter();
                let footer_icon_x = if self.state.sidebar_collapsed {
                    theme_row.center().x
                } else {
                    theme_row.left_center().x + 10.0
                };
                self.icons.draw(
                    &ctx,
                    p,
                    "Palette",
                    Rect::from_center_size(
                        egui::pos2(footer_icon_x, theme_row.center().y),
                        Vec2::splat(18.0),
                    ),
                    theme.muted(),
                );
                if !self.state.sidebar_collapsed {
                    p.text(
                        theme_row.left_center() + Vec2::new(32.0, 0.0),
                        Align2::LEFT_CENTER,
                        "主题",
                        fonts::regular(14.0),
                        theme.muted(),
                    );
                }
                let theme_resp = theme_resp.on_hover_text("主题（配色 / 壁纸 / 明暗）");
                if theme_resp.clicked() {
                    self.state.theme_panel_open();
                    self.modal = Some(ModalKind::ThemePanel);
                }
                let (collapse_row, collapse_resp) = footer
                    .allocate_exact_size(Vec2::new(footer_rect.width(), 40.0), Sense::click());
                let p = footer.painter();
                let collapse_icon_x = if self.state.sidebar_collapsed {
                    collapse_row.center().x
                } else {
                    collapse_row.left_center().x + 10.0
                };
                self.icons.draw(
                    &ctx,
                    p,
                    if self.state.sidebar_collapsed {
                        "ChevronRight"
                    } else {
                        "ChevronLeft"
                    },
                    Rect::from_center_size(
                        egui::pos2(collapse_icon_x, collapse_row.center().y),
                        Vec2::splat(18.0),
                    ),
                    theme.muted(),
                );
                if !self.state.sidebar_collapsed {
                    p.text(
                        collapse_row.left_center() + Vec2::new(32.0, 0.0),
                        Align2::LEFT_CENTER,
                        "收起",
                        fonts::regular(14.0),
                        theme.muted(),
                    );
                }
                let collapse_resp = collapse_resp.on_hover_text(if self.state.sidebar_collapsed {
                    "展开"
                } else {
                    "收起"
                });
                if collapse_resp.clicked() {
                    self.state.sidebar_collapsed = !self.state.sidebar_collapsed;
                    self.state.persist(
                        KEY_SIDEBAR_COLLAPSED,
                        serde_json::Value::Bool(self.state.sidebar_collapsed),
                    );
                }
                if !self.state.sidebar_collapsed {
                    let mem = self.mem;
                    footer.painter().text(
                        egui::pos2(rect.left() + 22.0, rect.bottom() - 18.0),
                        Align2::LEFT_CENTER,
                        format!(
                            "RSS {:.1} MB · 纹理 {:.1} MB · 字体 {}",
                            mem.rss_mb, mem.tex_mb, mem.fonts
                        ),
                        fonts::regular(10.5),
                        theme.muted(),
                    );
                }
            });
    }

    fn topbar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let theme = self.state.theme.clone();
        let mut action: Option<&'static str> = None;
        egui::Panel::top("topbar")
            .show_separator_line(false)
            .exact_size(TOPBAR_HEIGHT)
            .frame(
                Frame::new()
                    .fill(theme.topbar_bg())
                    .inner_margin(Margin::symmetric(18, 8)),
            )
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let painter = ui.painter().clone();
                painter.line_segment(
                    [
                        egui::pos2(rect.left() - 18.0, rect.bottom() + 8.0),
                        egui::pos2(rect.right() + 18.0, rect.bottom() + 8.0),
                    ],
                    Stroke::new(1.0, theme.border()),
                );

                ui.horizontal_centered(|ui| {
                    // 左：连接状态 + 显存徽标
                    let (dot_color, status_text) = match self.state.connection.status {
                        ConnectionStatus::Online => (
                            theme.success(),
                            format!(
                                "在线 {}",
                                self.state.connection.version.as_deref().unwrap_or("")
                            ),
                        ),
                        ConnectionStatus::Offline => (theme.danger(), "离线".to_owned()),
                        ConnectionStatus::Checking => (theme.warning(), "正在连接...".to_owned()),
                    };
                    let status_w =
                        14.0 + widgets::text_width(ui, &status_text, fonts::regular(12.0)) + 12.0;
                    let (status_rect, status_resp) =
                        ui.allocate_exact_size(Vec2::new(status_w, 28.0), Sense::hover());
                    let p = ui.painter();
                    p.circle_filled(
                        status_rect.left_center() + Vec2::new(4.0, 0.0),
                        4.0,
                        dot_color,
                    );
                    p.text(
                        status_rect.left_center() + Vec2::new(14.0, 0.0),
                        Align2::LEFT_CENTER,
                        &status_text,
                        fonts::regular(12.0),
                        theme.muted(),
                    );
                    let status_resp = status_resp.on_hover_text(
                        self.state
                            .connection
                            .message
                            .clone()
                            .unwrap_or_else(|| status_text.clone()),
                    );
                    let _ = status_resp;

                    let (vram_text, vram_color, vram_tight) = match &self.state.vram {
                        Some(info) => (
                            format!("显存 {:.1}/{:.1} GB", info.free_gb(), info.total_gb()),
                            if info.tight() {
                                theme.danger()
                            } else {
                                theme.muted()
                            },
                            info.tight(),
                        ),
                        None => ("显存 --".to_owned(), theme.muted(), false),
                    };
                    let vram_font = if vram_tight {
                        fonts::bold(12.0)
                    } else {
                        fonts::regular(12.0)
                    };
                    let vram_w = 20.0
                        + widgets::text_width(ui, &vram_text, vram_font.clone())
                        + if vram_tight { 20.0 } else { 0.0 }
                        + 12.0;
                    let (vram_rect, vram_resp) =
                        ui.allocate_exact_size(Vec2::new(vram_w, 28.0), Sense::hover());
                    let p = ui.painter();
                    self.icons.draw(
                        &ctx,
                        p,
                        "Gpu",
                        Rect::from_center_size(
                            vram_rect.left_center() + Vec2::new(8.0, 0.0),
                            Vec2::splat(14.0),
                        ),
                        vram_color,
                    );
                    let text_rect = p.text(
                        vram_rect.left_center() + Vec2::new(20.0, 0.0),
                        Align2::LEFT_CENTER,
                        &vram_text,
                        vram_font,
                        vram_color,
                    );
                    if vram_tight {
                        self.icons.draw(
                            &ctx,
                            p,
                            "AlertTriangle",
                            Rect::from_center_size(
                                egui::pos2(text_rect.right() + 10.0, vram_rect.center().y),
                                Vec2::splat(13.0),
                            ),
                            vram_color,
                        );
                    }
                    let vram_tip = match &self.state.vram {
                        Some(info) => format!(
                            "GPU：{}\n空闲 {:.1} / 共 {:.1} GB{}",
                            info.name,
                            info.free_gb(),
                            info.total_gb(),
                            if info.tight() {
                                "\n⚠️ 空闲显存偏低，大分辨率任务可能 OOM"
                            } else {
                                ""
                            }
                        ),
                        None => "无法读取显存信息（ComfyUI /system_stats 不可用）".to_owned(),
                    };
                    let _ = vram_resp.on_hover_text(vram_tip);

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut cx = UiCtx::new(&theme, &mut self.icons);
                        let cx = &mut cx;
                        let running = self.state.progress.running;
                        let interrupt = danger_icon_button(ui, cx, "PauseCircle", "中断", running);
                        if interrupt.clicked() {
                            action = Some("interrupt");
                        }
                        ui.add_space(10.0);
                        let group2 = action_group(
                            ui,
                            cx,
                            &[
                                (
                                    "ListOrdered",
                                    Some("队列"),
                                    "任务队列（查看 / 移除 / 清空）",
                                    false,
                                    true,
                                ),
                                ("ListFilter", None, "通知", false, true),
                                ("Settings", None, "设置", false, true),
                            ],
                        );
                        if group2[0].clicked() {
                            action = Some("queue");
                        }
                        if group2[1].clicked() {
                            action = Some("notifications");
                        }
                        if group2[2].clicked() {
                            action = Some("settings");
                        }
                        ui.add_space(10.0);
                        let group1 = action_group(
                            ui,
                            cx,
                            &[
                                ("Sparkles", Some("提示词"), "提示词编辑器", false, true),
                                ("Bookmark", Some("仓库"), "提示词仓库", false, true),
                                ("Languages", None, "翻译工具", false, true),
                                (
                                    "Wrench",
                                    None,
                                    "外部工具（一键启动本地程序/脚本）",
                                    false,
                                    true,
                                ),
                            ],
                        );
                        if group1[0].clicked() {
                            action = Some("prompt-editor");
                        }
                        if group1[1].clicked() {
                            action = Some("prompt-sidebar");
                        }
                        if group1[2].clicked() {
                            action = Some("translation");
                        }
                        if group1[3].clicked() {
                            action = Some("launcher");
                        }
                    });
                });
            });
        if let Some(action) = action {
            self.handle_topbar_action(&ctx, action);
        }
    }

    fn handle_topbar_action(&mut self, ctx: &Context, action: &str) {
        let now = ctx.input(|i| i.time);
        match action {
            "interrupt" => {
                let api = self.state.api.clone();
                let tx = self.state.tx.clone();
                spawn_task(ctx, &tx, move || {
                    let result = api.post_json("/comfy/api/interrupt", &serde_json::json!({}));
                    match result {
                        Ok(_) => {
                            AppEvent::Toast(ToastKind::Info, "已发送中断".to_owned(), String::new())
                        }
                        Err(err) => AppEvent::Toast(ToastKind::Error, "中断失败".to_owned(), err),
                    }
                });
            }
            "queue" => {
                self.state.queue_panel.last_poll = 0.0;
                self.state.queue_panel.loaded = false;
                self.modal = Some(ModalKind::Queue);
            }
            "notifications" => self.modal = Some(ModalKind::Notifications),
            "settings" => {
                self.state.lora_open_settings(ctx);
                self.modal = Some(ModalKind::LoraSettings);
            }
            "prompt-editor" => {
                self.state.open_prompt_editor(ctx);
                self.modal = Some(ModalKind::PromptEditor);
            }
            "prompt-sidebar" => self.state.toggle_prompt_sidebar(ctx),
            "translation" => {
                self.state.open_translation_tool(ctx);
                self.modal = Some(ModalKind::TranslationTool);
            }
            "launcher" => {
                self.state.open_launcher(ctx);
                self.modal = Some(ModalKind::Launcher);
            }
            _ => {
                let _ = now;
            }
        }
    }

    fn progress_strip(&mut self, ui: &mut Ui) {
        if !self.state.progress.visible() {
            return;
        }
        let theme = self.state.theme.clone();
        let progress = self.state.progress.clone();
        let has_batch = progress.batch.is_some();
        let panel_h = if has_batch { 80.0 } else { 52.0 };
        egui::Panel::top("run-progress-strip")
            .show_separator_line(false)
            .exact_size(panel_h)
            .frame(
                Frame::new()
                    .fill(theme.surface())
                    .inner_margin(Margin::symmetric(18, 8)),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let rect = ui.max_rect();
                let painter = ui.painter().clone();
                painter.line_segment(
                    [
                        egui::pos2(rect.left() - 18.0, rect.bottom() + 8.0),
                        egui::pos2(rect.right() + 18.0, rect.bottom() + 8.0),
                    ],
                    Stroke::new(1.0, theme.border()),
                );
                if let Some(batch) = &progress.batch {
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), 22.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let (badge_rect, _) =
                                ui.allocate_exact_size(Vec2::new(44.0, 20.0), Sense::hover());
                            let p = ui.painter();
                            rounded_rect(p, badge_rect, 6, theme.accent_soft(), None);
                            p.text(
                                badge_rect.center(),
                                Align2::CENTER_CENTER,
                                if batch.label.is_empty() {
                                    "XYZ"
                                } else {
                                    &batch.label
                                },
                                fonts::bold(11.0),
                                theme.accent(),
                            );
                            ui.label(
                                egui::RichText::new(format!("{}/{}", batch.current, batch.total))
                                    .font(fonts::bold(13.0))
                                    .color(theme.text()),
                            );
                            ui.label(
                                egui::RichText::new(if batch.item_label.is_empty() {
                                    if progress.running {
                                        "准备中"
                                    } else {
                                        "全部组合已处理"
                                    }
                                } else {
                                    &batch.item_label
                                })
                                .font(fonts::regular(12.0))
                                .color(theme.muted()),
                            );
                            let fraction = if batch.total > 0 {
                                batch.current as f32 / batch.total as f32
                            } else {
                                0.0
                            };
                            widgets::progress_bar(
                                ui,
                                &theme,
                                fraction,
                                ui.available_width().max(40.0),
                                6.0,
                            );
                        },
                    );
                }
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 22.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.label(
                            egui::RichText::new(&progress.label)
                                .font(fonts::bold(13.0))
                                .color(theme.text()),
                        );
                        let detail = if let Some(node) = &progress.node {
                            format!("节点 {node}")
                        } else if let Some(id) = &progress.prompt_id {
                            format!("任务 {}", &id[..id.len().min(8)])
                        } else if progress.running {
                            "等待提交".to_owned()
                        } else {
                            String::new()
                        };
                        ui.label(
                            egui::RichText::new(detail)
                                .font(fonts::regular(12.0))
                                .color(theme.muted()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let indeterminate = progress.running && progress.percent() <= 0.0;
                            ui.label(
                                egui::RichText::new(if indeterminate {
                                    "处理中".to_owned()
                                } else {
                                    format!("{:.0}%", progress.percent())
                                })
                                .font(fonts::bold(13.0))
                                .color(theme.text()),
                            );
                        });
                    },
                );
                let indeterminate = progress.running && progress.percent() <= 0.0;
                let fraction = if indeterminate {
                    0.34
                } else {
                    (progress.percent() / 100.0) as f32
                };
                widgets::progress_bar(ui, &theme, fraction, ui.available_width(), 6.0);
            });
    }

    fn content(&mut self, ui: &mut Ui, stacked: bool) {
        let ctx = ui.ctx().clone();
        let theme = self.state.theme.clone();
        let wallpaper_on = self.state.wallpaper.is_some();
        let fill = if wallpaper_on {
            Color32::TRANSPARENT
        } else {
            theme.surface_alt()
        };
        egui::CentralPanel::default()
            .frame(Frame::new().fill(fill).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let full_width = self.state.active_tab.is_full_width()
                    || (self.state.active_tab == TabId::Notes && self.state.notes.wide);
                let margin = if wallpaper_on { 12.0 } else { 0.0 };
                let inner = rect.shrink(margin);
                if stacked {
                    let top = inner.top() + 14.0;
                    let avail_h = (inner.bottom() - 14.0 - top).max(260.0);
                    let output_h = if self.state.results.is_empty() && self.state.preview.is_none()
                    {
                        146.0
                    } else {
                        220.0
                    };
                    let card_h = if full_width {
                        avail_h
                    } else {
                        (avail_h - 14.0 - output_h).max(260.0)
                    };
                    let card = Rect::from_min_max(
                        egui::pos2(inner.left() + 18.0, top),
                        egui::pos2(inner.right() - 18.0, top + card_h),
                    );
                    self.workspace_card(ui, card);
                    if !full_width {
                        let output = Rect::from_min_max(
                            egui::pos2(card.left(), card.bottom() + 14.0),
                            egui::pos2(card.right(), card.bottom() + 14.0 + output_h),
                        );
                        self.output_card(ui, output);
                    }
                } else if full_width {
                    let card = Rect::from_min_max(
                        egui::pos2(inner.left() + 18.0, inner.top() + 14.0),
                        egui::pos2(inner.right() - 18.0, inner.bottom() - 22.0),
                    );
                    self.workspace_card(ui, card);
                } else {
                    let output = Rect::from_min_max(
                        egui::pos2(inner.right() - 18.0 - OUTPUT_WIDTH, inner.top() + 14.0),
                        egui::pos2(inner.right() - 18.0, inner.bottom() - 22.0),
                    );
                    let card = Rect::from_min_max(
                        egui::pos2(inner.left() + 18.0, inner.top() + 14.0),
                        egui::pos2(output.left() - 14.0, inner.bottom() - 22.0),
                    );
                    self.workspace_card(ui, card);
                    self.output_card(ui, output);
                }
                let _ = ctx;
            });
    }

    fn workspace_card(&mut self, ui: &mut Ui, card: Rect) {
        let theme = self.state.theme.clone();
        let wallpaper_on = self.state.wallpaper.is_some();
        let fill = if wallpaper_on {
            theme.wallpaper_base()
        } else {
            theme.surface()
        };
        let painter = ui.painter().clone();
        rounded_rect(
            &painter,
            card,
            12,
            fill,
            Some(Stroke::new(1.0, theme.border())),
        );
        let inner = card.shrink(if wallpaper_on { 12.0 } else { 16.0 });
        let tab = self.state.active_tab;
        if tab == TabId::Noobai || tab == TabId::Notes {
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(inner)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            screens::show_body(&mut child, &mut self.state, &mut self.icons, tab);
            return;
        }

        // 1. 固定头部（对齐 TS `.panel-header`：不随正文滚动）
        let mut header_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(inner)
                .layout(Layout::top_down(Align::LEFT)),
        );
        screens::show_header(&mut header_ui, &mut self.state, &mut self.icons, tab);
        let header_h = header_ui.min_rect().height().clamp(0.0, inner.height());

        // 2. 固定底栏（对齐 TS `.panel-footer`：不随正文滚动）
        let footer_h = if screens::has_footer(tab) {
            screens::footer_height(tab).min((inner.height() - header_h).max(0.0))
        } else {
            0.0
        };
        let footer_top = inner.bottom() - footer_h;
        if footer_h > 0.0 {
            let footer_rect = Rect::from_min_max(egui::pos2(inner.left(), footer_top), inner.max);
            ui.painter().line_segment(
                [footer_rect.left_top(), footer_rect.right_top()],
                Stroke::new(1.0, theme.border()),
            );
            let mut footer_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(footer_rect)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            screens::show_footer(&mut footer_ui, &mut self.state, &mut self.icons, tab);
        }

        // 3. 正文滚动区
        let body_rect = Rect::from_min_max(
            egui::pos2(inner.left(), inner.top() + header_h),
            egui::pos2(inner.right(), footer_top),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(body_rect)
                .layout(Layout::top_down(Align::LEFT)),
        );
        let mut area = egui::ScrollArea::vertical()
            .id_salt(("workspace-scroll", tab.id()))
            .auto_shrink([false, false]);
        if self.capture.is_some() {
            if let Some(offset) = std::env::var("XYZ_SHOTS_SCROLL")
                .ok()
                .and_then(|v| v.parse::<f32>().ok())
            {
                area = area.vertical_scroll_offset(offset);
            }
        }
        area.show(&mut child, |ui| {
            screens::show_body(ui, &mut self.state, &mut self.icons, tab);
        });
    }

    fn output_card(&mut self, ui: &mut Ui, card: Rect) {
        let theme = self.state.theme.clone();
        let wallpaper_on = self.state.wallpaper.is_some();
        let fill = if wallpaper_on {
            theme.surface_glass()
        } else {
            theme.surface()
        };
        let painter = ui.painter().clone();
        rounded_rect(
            &painter,
            card,
            12,
            fill,
            Some(Stroke::new(1.0, theme.border())),
        );
        let header = Rect::from_min_size(card.min, Vec2::new(card.width(), 54.0));
        painter.line_segment(
            [header.left_bottom(), header.right_bottom()],
            Stroke::new(1.0, theme.border()),
        );
        let mut cx = UiCtx::new(&theme, &mut self.icons);
        cx.icon(
            ui,
            "GalleryHorizontalEnd",
            Rect::from_center_size(
                header.left_center() + Vec2::new(24.0, 0.0),
                Vec2::splat(18.0),
            ),
            theme.text(),
        );
        painter.text(
            header.left_center() + Vec2::new(40.0, 0.0),
            Align2::LEFT_CENTER,
            "输出",
            fonts::bold(16.0),
            theme.text(),
        );
        let mut watermark_auto = self.state.watermark_auto;
        let cb_rect = Rect::from_min_size(
            egui::pos2(header.right() - 108.0, header.center().y - 11.0),
            Vec2::new(96.0, 22.0),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(cb_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        if checkbox(&mut child, &theme, &mut watermark_auto, "自动水印").changed() {
            self.state.watermark_auto = watermark_auto;
            self.state
                .persist(KEY_WATERMARK_AUTO, serde_json::Value::Bool(watermark_auto));
            if watermark_auto && self.state.watermark_params.text.trim().is_empty() {
                let now = ui.input(|i| i.time);
                self.state.push_toast(
                    ToastKind::Info,
                    "自动水印已开启，但水印文字为空",
                    "点击输出图 → 顶部水印按钮设置文字后才会生效",
                    now,
                );
            }
        }
        let body = Rect::from_min_max(
            egui::pos2(card.left() + 16.0, header.bottom() + 16.0),
            egui::pos2(card.right() - 16.0, card.bottom() - 16.0),
        );
        let mut body_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(body)
                .layout(Layout::top_down(Align::LEFT)),
        );
        let ctx = ui.ctx().clone();
        let results = self.state.results.clone();
        let preview_id = self.state.preview.as_ref().map(|t| t.id());
        let running = self.state.progress.running;
        let state = &mut self.state;
        let mut open_lightbox: Option<String> = None;
        egui::ScrollArea::vertical()
            .id_salt("output-scroll")
            .auto_shrink([false, false])
            .show(&mut body_ui, |ui| {
                if results.is_empty() && preview_id.is_none() {
                    let empty =
                        Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), 60.0));
                    let p = ui.painter().clone();
                    rounded_rect(
                        &p,
                        empty,
                        8,
                        theme.surface_alt(),
                        Some(Stroke::new(1.0, theme.border())),
                    );
                    p.text(
                        empty.center(),
                        Align2::CENTER_CENTER,
                        "暂无输出",
                        fonts::regular(14.0),
                        theme.muted(),
                    );
                    ui.allocate_rect(empty, Sense::hover());
                }
                if running {
                    if let Some(tex_id) = preview_id {
                        ui.label(
                            egui::RichText::new("预览中...")
                                .font(fonts::regular(12.0))
                                .color(theme.muted()),
                        );
                        let w = ui.available_width().min(body.width());
                        let h = (w * 1.2).min(360.0);
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                        widgets::rounded_image(
                            ui.painter(),
                            tex_id,
                            rect,
                            egui::CornerRadius::same(8),
                            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        ui.add_space(10.0);
                    }
                }
                for result in &results {
                    ui.horizontal(|ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                        ui.painter()
                            .circle_filled(icon_rect.center(), 7.0, theme.success());
                        let title = widgets::ellipsize(
                            ui,
                            &result.title(),
                            fonts::regular(12.0),
                            ui.available_width(),
                        );
                        ui.label(
                            egui::RichText::new(title)
                                .font(fonts::regular(12.0))
                                .color(theme.text()),
                        );
                    });
                    for image in &result.images {
                        state.ensure_image(&ctx, &image.path);
                        let overlay = state.watermark_overlay_active();
                        let display_key = if overlay {
                            state.ensure_watermarked_image(&ctx, &image.path);
                            state.watermark_overlay_key(&image.path)
                        } else {
                            image.path.clone()
                        };
                        let w = ui.available_width().min(body.width());
                        let tex_info = state
                            .textures
                            .get(&display_key)
                            .map(|tex| (tex.id(), tex.resolution_vec2()))
                            .or_else(|| {
                                if overlay {
                                    None
                                } else {
                                    state
                                        .textures
                                        .get(&image.path)
                                        .map(|tex| (tex.id(), tex.resolution_vec2()))
                                }
                            });
                        if let Some((tex_id, size)) = tex_info {
                            let full_h = if size.x > 0.0 { w * size.y / size.x } else { w };
                            let h = full_h.min(440.0);
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
                            let draw_w = if full_h > h && size.y > 0.0 {
                                h * size.x / size.y
                            } else {
                                w
                            };
                            let img_rect =
                                Rect::from_center_size(rect.center(), Vec2::new(draw_w, h));
                            widgets::rounded_image(
                                ui.painter(),
                                tex_id,
                                img_rect,
                                egui::CornerRadius::same(6),
                                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                            if resp.clicked() {
                                open_lightbox = Some(image.path.clone());
                            }
                        } else {
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(w, 120.0), Sense::hover());
                            rounded_rect(
                                ui.painter(),
                                rect,
                                8,
                                theme.surface_alt(),
                                Some(Stroke::new(1.0, theme.border())),
                            );
                            ui.painter().text(
                                rect.center(),
                                Align2::CENTER_CENTER,
                                "加载中…",
                                fonts::regular(12.0),
                                theme.muted(),
                            );
                        }
                        ui.add_space(8.0);
                    }
                    if !result.texts.is_empty() {
                        ui.label(
                            egui::RichText::new(result.texts.join("\n"))
                                .font(fonts::mono(12.0))
                                .color(theme.text()),
                        );
                    }
                    ui.add_space(10.0);
                }
            });
        if let Some(path) = open_lightbox {
            self.state.lightbox = Some(path);
        }
    }

    fn connection_overlay(&mut self, ctx: &Context) {
        let status = self.state.connection.status;
        if status == ConnectionStatus::Online || status == ConnectionStatus::Checking {
            return;
        }
        let theme = self.state.theme.clone();
        let message = self.state.connection.message.clone();
        let api_base = self.state.api.base().to_owned();
        let mut action: Option<&'static str> = None;
        let screen = ctx.content_rect();
        let card_w = 500.0_f32.min((screen.width() - 48.0).max(320.0));
        let inner_w = card_w - 80.0;
        let title_color = Color32::from_rgb(248, 250, 252);
        let muted_color = Color32::from_rgb(148, 163, 184);
        let text_color = Color32::from_rgb(226, 232, 240);
        let danger_color = Color32::from_rgb(248, 113, 113);

        // 全屏遮罩（对齐 TS `.connection-overlay`：rgba(7, 10, 16, 0.85)），拦截底层交互
        egui::Area::new(Id::unique("connection-overlay-backdrop"))
            .order(Order::Middle)
            .fixed_pos(screen.min)
            .interactable(true)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
                ui.painter().rect_filled(
                    rect,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(7, 10, 16, 217),
                );
            });

        // 居中卡片（对齐 TS `.overlay-content`：480 宽、深色卡、圆角 16、40 内边距、阴影）
        egui::Area::new(Id::unique("connection-overlay-card"))
            .order(Order::Foreground)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let mut cx = UiCtx::new(&theme, &mut self.icons);
                Frame::new()
                    .fill(Color32::from_rgb(16, 23, 34))
                    .stroke(Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                    ))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::same(40))
                    .shadow(egui::Shadow {
                        offset: [0, 24],
                        blur: 64,
                        spread: 0,
                        color: Color32::from_black_alpha(153),
                    })
                    .show(ui, |ui| {
                        ui.set_width(inner_w);
                        ui.with_layout(Layout::top_down(Align::Center), |ui| {
                            let (icon_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                            cx.icon(ui, "RefreshCw", icon_rect, theme.accent());
                            ui.add_space(24.0);
                            ui.label(
                                egui::RichText::new("ComfyUI 连接已断开")
                                    .font(fonts::bold(24.0))
                                    .color(title_color),
                            );
                            ui.add_space(16.0);
                            ui.label(
                                egui::RichText::new("无法连接到 ComfyUI 后端服务，请确保：")
                                    .font(fonts::regular(14.0))
                                    .color(muted_color),
                            );
                            ui.add_space(20.0);

                            // 左对齐提示列表（行高 1.8，API 地址强调色加粗）
                            let list_w = inner_w;
                            let text_w = (list_w - 62.0).max(120.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(list_w, 0.0),
                                Layout::top_down(Align::LEFT),
                                |ui| {
                                    ui.set_width(list_w);
                                    ui.spacing_mut().item_spacing.y = 4.0;
                                    let bullet_row = |ui: &mut Ui, text: egui::WidgetText| {
                                        ui.horizontal_top(|ui| {
                                            ui.add_space(24.0);
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            ui.label(
                                                egui::RichText::new("•")
                                                    .font(fonts::regular(14.0))
                                                    .color(muted_color),
                                            );
                                            ui.add(egui::Label::new(text).wrap());
                                        });
                                    };
                                    let line =
                                        |font_id: egui::FontId, color: Color32| egui::TextFormat {
                                            font_id,
                                            color,
                                            line_height: Some(25.0),
                                            ..Default::default()
                                        };
                                    let mut job = egui::text::LayoutJob::default();
                                    job.wrap.max_width = text_w;
                                    job.append(
                                        "ComfyUI 服务已经在 ",
                                        0.0,
                                        line(fonts::regular(14.0), text_color),
                                    );
                                    job.append(
                                        &api_base,
                                        0.0,
                                        line(fonts::bold(14.0), theme.accent()),
                                    );
                                    job.append(
                                        " 启动",
                                        0.0,
                                        line(fonts::regular(14.0), text_color),
                                    );
                                    bullet_row(ui, job.into());
                                    bullet_row(
                                        ui,
                                        egui::RichText::new("如果使用了插件，请确保插件已正确安装")
                                            .font(fonts::regular(14.0))
                                            .color(text_color)
                                            .into(),
                                    );
                                    bullet_row(
                                        ui,
                                        egui::RichText::new("尝试手动刷新页面或重启 ComfyUI")
                                            .font(fonts::regular(14.0))
                                            .color(text_color)
                                            .into(),
                                    );
                                },
                            );
                            ui.add_space(32.0);

                            // 操作按钮：42px 高、图标 18、居中排布（对齐 TS `.overlay-actions button`）
                            let buttons: [(&str, &str, bool); 3] = [
                                ("重新连接", "RefreshCw", true),
                                ("外部工具", "Wrench", false),
                                ("修改 API 地址", "Settings", false),
                            ];
                            let gap = 10.0;
                            let widths: Vec<f32> = buttons
                                .iter()
                                .map(|(label, _, primary)| {
                                    let font = if *primary {
                                        fonts::bold(14.0)
                                    } else {
                                        fonts::regular(14.0)
                                    };
                                    let pad = if *primary { 22.0 } else { 14.0 };
                                    pad * 2.0 + 18.0 + 8.0 + widgets::text_width(ui, label, font)
                                })
                                .collect();
                            let total: f32 = widths.iter().sum::<f32>() + gap * 2.0;
                            let (row_rect, _) =
                                ui.allocate_exact_size(Vec2::new(inner_w, 42.0), Sense::hover());
                            let mut x = row_rect.center().x - total / 2.0;
                            for (entry, width) in buttons.iter().zip(widths.iter()) {
                                let (label, icon, primary) = *entry;
                                let width = *width;
                                let rect = Rect::from_min_size(
                                    egui::pos2(x, row_rect.top()),
                                    Vec2::new(width, 42.0),
                                );
                                let response = ui
                                    .interact(
                                        rect,
                                        Id::unique(("overlay-action", label)),
                                        Sense::click(),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                                let hovered = response.hovered();
                                let (fill, stroke, fg) = if primary {
                                    (
                                        if hovered {
                                            theme.accent_hover()
                                        } else {
                                            theme.accent()
                                        },
                                        None,
                                        theme.white(),
                                    )
                                } else {
                                    (
                                        if hovered {
                                            theme.surface_hover()
                                        } else {
                                            theme.surface_alt()
                                        },
                                        Some(Stroke::new(
                                            1.0,
                                            if hovered {
                                                theme.border_strong()
                                            } else {
                                                theme.border()
                                            },
                                        )),
                                        theme.text(),
                                    )
                                };
                                let painter = ui.painter().clone();
                                rounded_rect(&painter, rect, 8, fill, stroke);
                                let font = if primary {
                                    fonts::bold(14.0)
                                } else {
                                    fonts::regular(14.0)
                                };
                                let text_w = widgets::text_width(ui, label, font.clone());
                                let mut text_x =
                                    rect.left() + (rect.width() - (18.0 + 8.0 + text_w)) / 2.0;
                                let icon_rect = Rect::from_center_size(
                                    egui::pos2(text_x + 9.0, rect.center().y),
                                    Vec2::splat(18.0),
                                );
                                cx.icon(ui, icon, icon_rect, fg);
                                text_x += 18.0 + 8.0;
                                painter.text(
                                    egui::pos2(text_x, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    label,
                                    font,
                                    fg,
                                );
                                if response.clicked() {
                                    action = Some(match label {
                                        "重新连接" => "reload",
                                        "外部工具" => "launcher",
                                        _ => "settings",
                                    });
                                }
                                x += width + gap;
                            }

                            if let Some(message) = &message {
                                ui.add_space(24.0);
                                Frame::new()
                                    .fill(Color32::from_rgba_unmultiplied(0, 0, 0, 77))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::same(12))
                                    .show(ui, |ui| {
                                        ui.set_width((inner_w - 26.0).max(120.0));
                                        ui.with_layout(Layout::top_down(Align::LEFT), |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(message)
                                                        .font(fonts::mono(12.0))
                                                        .color(danger_color),
                                                )
                                                .wrap(),
                                            );
                                        });
                                    });
                            }
                        });
                    });
            });
        if let Some(action) = action {
            let now = ctx.input(|i| i.time);
            match action {
                "reload" => {
                    self.state
                        .push_toast(ToastKind::Info, "正在重新连接", "每 5 秒自动重试", now);
                }
                "launcher" => {
                    self.state.open_launcher(ctx);
                    self.modal = Some(ModalKind::Launcher);
                }
                "settings" => {
                    self.state.lora_open_settings(ctx);
                    self.modal = Some(ModalKind::LoraSettings);
                }
                _ => {}
            }
        }
    }

    fn modals(&mut self, ctx: &Context) {
        if self.state.watermark_modal.is_some() {
            let theme = self.state.theme.clone();
            let mut cx = UiCtx::new(&theme, &mut self.icons);
            crate::screens::watermark_modal::show(ctx, &mut cx, &mut self.state);
            return;
        }
        if let Some(path) = self.state.lightbox.clone() {
            let theme = self.state.theme.clone();
            let mut cx = UiCtx::new(&theme, &mut self.icons);
            let close = crate::screens::lightbox::show(ctx, &mut cx, &mut self.state, &path);
            if close {
                self.state.lightbox = None;
            }
            return;
        }
        let theme = self.state.theme.clone();
        {
            let mut cx = UiCtx::new(&theme, &mut self.icons);
            crate::screens::lora::detail_modal(ctx, &mut cx, &mut self.state);
            crate::screens::lora_chips::simple_lora_modal(ctx, &mut cx, &mut self.state);
        }
        let Some(kind) = self.modal.clone() else {
            return;
        };
        let mut cx = UiCtx::new(&theme, &mut self.icons);
        let cx = &mut cx;
        match kind {
            ModalKind::ThemePanel => {
                if crate::theme_panel::show(ctx, cx, &mut self.state) {
                    self.modal = None;
                }
            }
            ModalKind::Launcher => {
                if crate::modals::show_launcher(ctx, cx, &mut self.state) {
                    self.modal = None;
                }
            }
            ModalKind::Notifications => {
                if crate::modals::show_notifications(ctx, cx, &mut self.state) {
                    self.modal = None;
                }
            }
            ModalKind::Welcome => {
                if crate::modals::show_welcome(ctx, cx, &mut self.state) {
                    self.modal = None;
                }
            }
            ModalKind::LoraSettings => {
                if crate::screens::lora::settings_modal(ctx, cx, &mut self.state) {
                    self.modal = None;
                }
            }
            ModalKind::PromptEditor => {
                if crate::screens::prompt::show_editor(ctx, cx, &mut self.state) {
                    self.modal = None;
                }
            }
            ModalKind::TranslationTool => {
                if crate::screens::prompt::show_translation_tool(ctx, cx, &mut self.state) {
                    self.modal = None;
                }
            }
            ModalKind::Queue => {
                if crate::modals::show_queue(ctx, cx, &mut self.state) {
                    self.modal = None;
                }
            }
        }
    }

    fn advance_capture(&mut self, ctx: &Context) {
        let received = self.capture_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        let Some(config) = &mut self.capture else {
            return;
        };
        if let Some(image) = received {
            if let Some((file, _)) = config.steps.get(config.stage) {
                let path = config.dir.join(file);
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let [width, height] = image.resolution();
                let mut rgba = Vec::with_capacity(width * height * 4);
                for pixel in image.pixels() {
                    rgba.extend_from_slice(&pixel.to_srgba_unmultiplied());
                }
                match image::save_buffer(
                    &path,
                    &rgba,
                    width as u32,
                    height as u32,
                    image::ColorType::Rgba8,
                ) {
                    Ok(()) => eprintln!("[shots] saved {} ({width}x{height})", path.display()),
                    Err(error) => eprintln!("[shots] failed {}: {error}", path.display()),
                }
            }
            config.stage += 1;
            config.frames = 0;
            config.requested = false;
        }
        let Some((_, dark)) = config.steps.get(config.stage).copied() else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        };
        let want_dark = dark;
        if self.state.theme.is_dark() != want_dark {
            self.state.toggle_theme(ctx);
        }
        config.frames += 1;
        let moss_editorial_shot = std::env::var("XYZ_SHOTS_MOSS_EDITORIAL").is_ok();
        let ready = match self.state.active_tab {
            TabId::Default | TabId::Highres | TabId::Multi | TabId::Anima => {
                self.state.default_tab.options_loaded || config.frames >= 120
            }
            TabId::Moss => {
                let options_ready = self.state.default_tab.options_loaded || config.frames >= 120;
                if !moss_editorial_shot {
                    options_ready
                } else {
                    let ed = &self.state.moss_tab.editorial;
                    let picker_ready = match ed.active_picker {
                        Some(crate::screens::moss_editorial::MossPicker::Chars) => {
                            !ed.chars.loading
                                && (!ed.chars.loaded_key.is_empty() || ed.chars.error.is_some())
                        }
                        Some(crate::screens::moss_editorial::MossPicker::Outfits) => {
                            !ed.outfits.loading
                                && (ed.outfits.data.is_some() || ed.outfits.error.is_some())
                        }
                        Some(crate::screens::moss_editorial::MossPicker::Motifs)
                        | Some(crate::screens::moss_editorial::MossPicker::Layout) => true,
                        Some(crate::screens::moss_editorial::MossPicker::Pose) => {
                            !ed.poses.loading
                                && (!ed.poses.items.is_empty() || ed.poses.error.is_some())
                        }
                        None => true,
                    };
                    options_ready
                        && ed.manifest_loaded
                        && !ed.manifest_loading
                        && (ed.char_detail.is_some()
                            || ed.char_error.is_some()
                            || self.state.moss_tab.params.editorial.character_is_keep())
                        && picker_ready
                        && (!self.state.moss_tab.params.editorial.enabled
                            || !self.state.moss_tab.params.editorial.uses_pose_control()
                            || (!ed.pose_preview.loading
                                && (ed.pose_preview.has_image || ed.pose_preview.error.is_some())))
                        && (!self.state.moss_tab.params.editorial.enabled
                            || !self.state.moss_tab.params.editorial.uses_pose_control()
                            || (!ed.depth_lora_lookup
                                && (xyz_core::moss_editorial::MossEditorialParams::has_depth_lora(
                                    &self.state.moss_tab.params.base.loras,
                                ) || ed.depth_lora_error.is_some())))
                }
            }
            TabId::Notes => self.state.notes.loaded,
            TabId::Slots => self.state.wheel.loaded || self.state.wheel.error.is_some(),
            TabId::AnimaLibrary => self.state.anima_library_ready(),
            TabId::Workbench => self.state.workbench_ready(),
            TabId::Wardrobe => {
                self.state.wardrobe_ready()
                    && (self.state.wardrobe.pending_thumbs.is_empty() || config.frames >= 240)
            }
            TabId::Loras => {
                self.state.lora_tab.loaded_once
                    && !self.state.lora_tab.loading
                    && (self.state.pending_images.is_empty() || config.frames >= 240)
            }
            TabId::Dataset => self.state.dataset_ready(),
            TabId::Noobai => {
                self.state.noobai.data_loaded
                    && (std::env::var("XYZ_SHOTS_NOOBAI_MODAL").as_deref() != Ok("settings")
                        || (self.state.noobai.gen_loaded && self.state.noobai.gen_settings_open))
            }
            _ => true,
        } && !(self.state.simple_lora.target.is_some()
            && (!self.state.lora_tab.loaded_once || self.state.lora_tab.loading))
            && !(matches!(self.modal, Some(ModalKind::Launcher))
                && self.state.modals.launcher.loading)
            && !(matches!(self.modal, Some(ModalKind::LoraSettings))
                && self.state.lora_tab.settings.loading)
            && !(matches!(self.modal, Some(ModalKind::PromptEditor))
                && (self.state.prompt.dictionary_loading
                    || self.state.prompt.prompts_loading
                    || self.state.prompt.wildcards.loading))
            && !(self.state.prompt.sidebar_open
                && (self.state.prompt.dictionary_loading || self.state.prompt.prompts_loading))
            && !self
                .state
                .lora_tab
                .detail
                .as_ref()
                .is_some_and(|detail| detail.loading)
            && (self
                .state
                .watermark_modal
                .as_ref()
                .is_none_or(|modal| modal.preview.is_some() || modal.error.is_some())
                || config.frames >= 240)
            && (self.state.pending_images.is_empty()
                || config.frames
                    >= if self.state.active_tab == TabId::AnimaLibrary {
                        600
                    } else {
                        240
                    });
        if config.frames >= 3 && ready && !config.requested {
            if let Some(sender) = &self.capture_tx {
                let sender = sender.clone();
                let ctx_clone = ctx.clone();
                ctx.request_screenshot(move |image| {
                    let _ = sender.send(image);
                    ctx_clone.request_repaint();
                });
                config.requested = true;
            }
        }
        ctx.request_repaint();
    }
}

impl eframe::App for XyzApp {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.ui_inner(ui, frame)));
        if let Err(payload) = result {
            let message = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "未知错误".to_owned());
            eprintln!("[error-boundary] {message}");
            self.last_error = Some(message);
        }
        if let Some(message) = self.last_error.clone() {
            self.error_fallback(ui, &message);
        }
    }
}

impl XyzApp {
    fn error_fallback(&mut self, ui: &mut Ui, message: &str) {
        let theme = self.state.theme.clone();
        let screen = ui.ctx().content_rect();
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            Id::unique("error-boundary-layer"),
        ));
        painter.rect_filled(
            screen,
            0.0,
            Color32::from_rgba_unmultiplied(10, 18, 32, 160),
        );
        let card = Rect::from_center_size(screen.center(), Vec2::new(520.0, 260.0));
        rounded_rect(
            &painter,
            card,
            12,
            theme.surface_solid(),
            Some(Stroke::new(1.0, theme.border())),
        );
        painter.text(
            egui::pos2(card.center().x, card.top() + 36.0),
            Align2::CENTER_CENTER,
            "界面渲染出错",
            fonts::bold(18.0),
            theme.text(),
        );
        painter.text(
            egui::pos2(card.center().x, card.top() + 78.0),
            Align2::CENTER_CENTER,
            xyz_ui::widgets::ellipsize(ui, message, fonts::mono(12.0), card.width() - 48.0),
            fonts::mono(12.0),
            theme.danger(),
        );
        painter.text(
            egui::pos2(card.center().x, card.top() + 108.0),
            Align2::CENTER_CENTER,
            "可以重试当前界面，或重新加载界面状态。",
            fonts::regular(12.0),
            theme.muted(),
        );
        let retry_rect = Rect::from_center_size(
            egui::pos2(card.center().x - 80.0, card.bottom() - 44.0),
            Vec2::new(120.0, 34.0),
        );
        let reload_rect = Rect::from_center_size(
            egui::pos2(card.center().x + 80.0, card.bottom() - 44.0),
            Vec2::new(120.0, 34.0),
        );
        let retry = ui.interact(retry_rect, Id::unique("error-retry"), Sense::click());
        let reload = ui.interact(reload_rect, Id::unique("error-reload"), Sense::click());
        for (rect, label, resp, primary) in [
            (retry_rect, "重试", retry, true),
            (reload_rect, "重新加载界面", reload, false),
        ] {
            rounded_rect(
                &painter,
                rect,
                8,
                if primary {
                    theme.accent()
                } else {
                    theme.surface_alt()
                },
                Some(Stroke::new(1.0, theme.border())),
            );
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                fonts::regular(13.0),
                if primary { theme.white() } else { theme.text() },
            );
            if resp.clicked() {
                self.last_error = None;
                if !primary {
                    self.modal = None;
                    self.state.lightbox = None;
                }
            }
        }
    }

    fn ui_inner(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let frame_started = std::time::Instant::now();
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        if !self.started {
            self.started = true;
            self.on_start(&ctx, now);
        }
        self.frames += 1;
        if now - self.mem.at >= 1.0 {
            let tex_bytes = self.state.textures.bytes() + self.state.wardrobe.thumbs.bytes();
            self.mem = MemStats {
                rss_mb: xyz_platform::window::process_rss_mb(),
                tex_mb: tex_bytes as f32 / (1024.0 * 1024.0),
                fonts: fonts::loaded_count(),
                at: now,
            };
        }
        self.pump_events(&ctx, now);
        if self.state.ui_state_loaded && !self.moss_editorial_shot_applied {
            self.moss_editorial_shot_applied = true;
            if let Ok(mode) = std::env::var("XYZ_SHOTS_MOSS_EDITORIAL") {
                self.apply_moss_editorial_shot_hook(&mode);
            }
        }
        self.state.tick_notes(&ctx, now);
        self.state.tick_wheel(&ctx, now);
        self.state.tick_noobai(&ctx);
        self.state.tick_tagging(&ctx, now);
        self.state.tick_lora(&ctx, now);
        self.state.tick_anima_library(&ctx, now);
        self.state.tick_workbench(&ctx, now);
        self.state.tick_wardrobe(&ctx, now);
        self.state.tick_dataset(&ctx, now);
        self.state.tick_moss_editorial(&ctx, now);
        self.state.tick_watermark_bake(&ctx, now);
        self.state.tick_watermark_modal(&ctx, now);
        if self.modal == Some(ModalKind::Queue) {
            self.state.tick_queue_panel(&ctx, now);
        }
        self.handle_shortcuts(&ctx);
        if self.state.ui_state_loaded
            && !self.state.welcome_seen
            && self.modal.is_none()
            && self.capture.is_none()
            && self.state.lightbox.is_none()
            && !self.state.pending_welcome
        {
            self.modal = Some(ModalKind::Welcome);
        }

        // 壁纸层（背景层，面板半透明叠在上面）
        if let Some(texture) = &self.state.wallpaper {
            let active = theme::get_active_theme(&self.state.theme_library);
            let painter = ctx.layer_painter(egui::LayerId::background());
            let screen = ctx.content_rect();
            glass::paint_wallpaper(
                &painter,
                screen,
                texture,
                active.wallpaper.fit,
                active.wallpaper.dim,
                &self.state.theme,
                self.state.wallpaper_tone,
            );
        }

        let viewport_width = ui.max_rect().width();
        let stacked = viewport_width <= STACK_BREAKPOINT;
        self.sidebar(ui);
        self.topbar(ui);
        self.progress_strip(ui);
        self.content(ui, stacked);
        if self.state.prompt.sidebar_open {
            let theme = self.state.theme.clone();
            let mut cx = UiCtx::new(&theme, &mut self.icons);
            crate::screens::prompt::show_sidebar(&ctx, &mut cx, &mut self.state);
        }
        self.connection_overlay(&ctx);
        self.modals(&ctx);
        if self.state.pending_welcome {
            self.state.pending_welcome = false;
            self.modal = Some(ModalKind::Welcome);
        }
        let theme = self.state.theme.clone();
        self.state.toasts.render(&ctx, &theme, &mut self.icons, now);
        self.state.flush_writes(&ctx, now);

        if let Some(at) = self.trim_at {
            if now >= at {
                window::trim_working_set();
                self.trim_at = None;
            }
        }
        if self.capture.is_some() {
            self.advance_capture(&ctx);
        }
        if self.state.toasts.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        static FRAME_LOG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *FRAME_LOG.get_or_init(|| std::env::var_os("XYZ_FRAME_LOG").is_some()) {
            use std::sync::atomic::{AtomicU64, Ordering};
            static COUNT: AtomicU64 = AtomicU64::new(0);
            static SUM_US: AtomicU64 = AtomicU64::new(0);
            static MAX_US: AtomicU64 = AtomicU64::new(0);
            let us = frame_started.elapsed().as_micros() as u64;
            let count = COUNT.fetch_add(1, Ordering::Relaxed) + 1;
            let sum = SUM_US.fetch_add(us, Ordering::Relaxed) + us;
            MAX_US.fetch_max(us, Ordering::Relaxed);
            if count.is_multiple_of(30) {
                let max = MAX_US.swap(0, Ordering::Relaxed);
                eprintln!(
                    "[frame] n={count} avg={:.1}ms max={:.1}ms tab={:?} modal={:?}",
                    sum as f64 / 30.0 / 1000.0,
                    max as f64 / 1000.0,
                    self.state.active_tab.id(),
                    self.modal
                );
                SUM_US.store(0, Ordering::Relaxed);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubic_bezier_ease_matches_ts_curve() {
        assert_eq!(cubic_bezier_ease(0.0), 0.0);
        assert_eq!(cubic_bezier_ease(1.0), 1.0);
        // cubic-bezier(0.4, 0, 0.2, 1)：起步快、收尾缓（参考值由同一曲线数值解算得）
        let mid = cubic_bezier_ease(0.5);
        assert!((mid - 0.7756).abs() < 0.005, "mid={mid}");
        let early = cubic_bezier_ease(0.1);
        assert!((early - 0.0259).abs() < 0.005, "early={early}");
        let late = cubic_bezier_ease(0.9);
        assert!((late - 0.9944).abs() < 0.005, "late={late}");
        let mut last = 0.0;
        for i in 0..=20 {
            let v = cubic_bezier_ease(i as f32 / 20.0);
            assert!(v >= last, "non-monotonic at {i}: {v} < {last}");
            last = v;
        }
    }

    #[test]
    fn sidebar_anim_animates_over_300ms_and_snaps_first_frame() {
        let mut anim = SidebarAnim::default();
        // 首帧直接落到目标宽度（启动不播动画）
        assert_eq!(
            anim.tick(SIDEBAR_COLLAPSED_WIDTH, 0.0),
            SIDEBAR_COLLAPSED_WIDTH
        );
        assert!(!anim.active);
        // 展开：0.3s 内从 64 过渡到 220
        let start = anim.tick(SIDEBAR_WIDTH, 10.0);
        assert!((start - SIDEBAR_COLLAPSED_WIDTH).abs() < 0.01);
        assert!(anim.active);
        let mid = anim.tick(SIDEBAR_WIDTH, 10.15);
        assert!(
            mid > SIDEBAR_COLLAPSED_WIDTH && mid < SIDEBAR_WIDTH,
            "mid={mid}"
        );
        assert!(anim.active);
        let end = anim.tick(SIDEBAR_WIDTH, 10.31);
        assert_eq!(end, SIDEBAR_WIDTH);
        assert!(!anim.active);
        // 中途反向：从当前宽度重新起动画
        let first = anim.tick(SIDEBAR_COLLAPSED_WIDTH, 20.0);
        assert_eq!(first, SIDEBAR_WIDTH);
        let mid = anim.tick(SIDEBAR_COLLAPSED_WIDTH, 20.15);
        assert!(
            mid < SIDEBAR_WIDTH && mid > SIDEBAR_COLLAPSED_WIDTH,
            "mid={mid}"
        );
        // 反向瞬间宽度不跳变，随后朝新目标移动
        let reversed = anim.tick(SIDEBAR_WIDTH, 20.2);
        assert!(
            (reversed - mid).abs() < 0.01,
            "reversed={reversed} mid={mid}"
        );
        let growing = anim.tick(SIDEBAR_WIDTH, 20.35);
        assert!(
            growing > mid && growing < SIDEBAR_WIDTH,
            "growing={growing} mid={mid}"
        );
    }
}
