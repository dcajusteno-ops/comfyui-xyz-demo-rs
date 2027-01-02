//! 多人工作流页签 v2（从头重写 · 极简 MOSS 式分层工作台 + 零串味两阶段 SDXL 分区）。
//!
//! 交互设计参考 MOSS 画框编辑器：
//! - 顶部紧凑构图模板栏（一键换场景/画框/画幅，保留画风与 LoRA）；
//! - 主体双栏工作台：左侧暗色哑光三分线画布（8 向边角缩放 + WYSIWYG 全出血遮罩预览），
//!   右侧聚焦当前选中图层的精简属性卡；
//! - 共享场景 / 背景 / 画风与触发词独立分区；
//! - 模型采样、LoRA/高级调度、反向提示词与编译预览默认紧凑折叠，保持工作台清爽高效。

use std::path::Path;
use std::time::SystemTime;

use egui::{
    Align, Align2, Color32, Context, CursorIcon, Id, Layout, Pos2, Rect, Sense, Stroke, StrokeKind,
    Ui, Vec2,
};
use serde_json::Value;
use xyz_core::multi::{
    self as core, BoxHandle, MultiGenerationParams, MultiLayoutPreset, MultiRegion, RegionKind,
};
use xyz_core::workflow::resolve_seed;
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, button_sized_w, checkbox, checkbox_field, divider, ellipsize, field,
    modal, modal_actions, muted_label, number_input, rounded_rect, select, slider_f32, text_area,
    text_input, text_width, ButtonKind, ButtonSize, UiCtx,
};

use crate::generation::JobMeta;
use crate::screens::default::{Preset, PresetModal, PATH_PRESETS};
use crate::screens::resolution_selector;
use crate::screens::text::{format_hex_color, parse_hex_color};
use crate::state::AppState;

pub const MULTI_PARAMS_KEY: &str = "comfyui_multi_params";

#[derive(Clone)]
pub struct CanvasDrag {
    pub id: String,
    pub handle: BoxHandle,
    pub start_pointer: Pos2,
    pub start_bbox: [f64; 4],
    pub stage_size: Vec2,
}

pub struct MultiTabState {
    pub params: MultiGenerationParams,
    pub selected_id: String,
    pub selected_preset: String,
    pub preset_modal: Option<PresetModal>,
    pub preset_draft: String,
    pub drag: Option<CanvasDrag>,
    pub status: String,
    pub status_until: f64,
    pub layout_presets: Vec<MultiLayoutPreset>,
    pub layout_preset_sig: Option<(u64, Option<SystemTime>)>,
    pub layout_category: String,
    // 紧凑折叠区开关（默认收起低频表单，突出画布与角色编辑）
    pub show_model_drawer: bool,
    pub show_engine_drawer: bool,
    pub show_negative: bool,
    pub show_coords: bool,
    pub show_preview_modal: bool,
    pub show_guide_modal: bool,
    pub show_quick_modal: bool,
    pub quick_cfg: core::QuickBuildConfig,
}

impl Default for MultiTabState {
    fn default() -> Self {
        let params = MultiGenerationParams::default();
        let selected_id = params
            .regions
            .iter()
            .find(|r| r.enabled)
            .map(|r| r.id.clone())
            .unwrap_or_default();
        Self {
            params,
            selected_id,
            selected_preset: String::new(),
            preset_modal: None,
            preset_draft: String::new(),
            drag: None,
            status: String::new(),
            status_until: 0.0,
            layout_presets: Vec::new(),
            layout_preset_sig: None,
            layout_category: "全部".to_owned(),
            show_model_drawer: false,
            show_engine_drawer: false,
            show_negative: false,
            show_coords: false,
            show_preview_modal: false,
            show_guide_modal: std::env::var("XYZ_SHOTS_MULTI_GUIDE").is_ok(),
            show_quick_modal: std::env::var("XYZ_SHOTS_MULTI_QUICK").is_ok(),
            quick_cfg: core::QuickBuildConfig::default(),
        }
    }
}

impl MultiTabState {
    pub fn flash(&mut self, text: impl Into<String>, now: f64) {
        self.status = text.into();
        self.status_until = now + 3.2;
    }

    pub fn refresh_layout_presets(&mut self, data_dir: &Path) {
        let path = data_dir.join("multi_layout_presets.json");
        let sig = std::fs::metadata(&path)
            .ok()
            .map(|m| (m.len(), m.modified().ok()));
        if !self.layout_presets.is_empty() && sig == self.layout_preset_sig {
            return;
        }
        self.layout_preset_sig = sig;
        self.layout_presets = core::load_multi_layout_presets(&path);
    }
}

pub fn multi_job_meta(params: &MultiGenerationParams) -> JobMeta {
    let base = &params.base;
    JobMeta {
        label: "多人工作流".to_owned(),
        width: base.width,
        height: base.height,
        steps: base.steps,
        seed: resolve_seed(base.seed, base.randomize_seed),
    }
}

/* ------------------------------------------------------------------ *
 * 画布几何与 8 向手柄命中
 * ------------------------------------------------------------------ */

pub fn bbox_to_rect(stage: Rect, bbox: [f64; 4]) -> Rect {
    Rect::from_min_max(
        Pos2::new(
            stage.left() + bbox[1] as f32 * stage.width(),
            stage.top() + bbox[0] as f32 * stage.height(),
        ),
        Pos2::new(
            stage.left() + bbox[3] as f32 * stage.width(),
            stage.top() + bbox[2] as f32 * stage.height(),
        ),
    )
}

pub fn handle_pos(rect: Rect, handle: BoxHandle) -> Pos2 {
    match handle {
        BoxHandle::Nw => rect.left_top(),
        BoxHandle::N => Pos2::new(rect.center().x, rect.top()),
        BoxHandle::Ne => rect.right_top(),
        BoxHandle::E => Pos2::new(rect.right(), rect.center().y),
        BoxHandle::Se => rect.right_bottom(),
        BoxHandle::S => Pos2::new(rect.center().x, rect.bottom()),
        BoxHandle::Sw => rect.left_bottom(),
        BoxHandle::W => Pos2::new(rect.left(), rect.center().y),
        BoxHandle::Move => rect.center(),
    }
}

const RESIZE_HANDLES: [BoxHandle; 8] = [
    BoxHandle::Nw,
    BoxHandle::Ne,
    BoxHandle::Sw,
    BoxHandle::Se,
    BoxHandle::N,
    BoxHandle::S,
    BoxHandle::W,
    BoxHandle::E,
];

fn hit_test_handles(rect: Rect, pos: Pos2) -> Option<BoxHandle> {
    let radius = 9.0;
    RESIZE_HANDLES
        .into_iter()
        .find(|&handle| (pos - handle_pos(rect, handle)).length() <= radius)
}

fn hit_test_regions(
    stage: Rect,
    regions: &[MultiRegion],
    selected_id: &str,
    pos: Pos2,
) -> Option<(String, BoxHandle)> {
    // 优先命中当前选中框的 8 向缩放手柄
    if let Some(sel) = regions.iter().find(|r| r.enabled && r.id == selected_id) {
        if let Some(h) = hit_test_handles(bbox_to_rect(stage, sel.bbox), pos) {
            return Some((sel.id.clone(), h));
        }
    }
    // 否则按面积升序挑最上层小框（防止大背景挡住角色）
    let mut candidates: Vec<(&MultiRegion, f64)> = regions
        .iter()
        .filter(|r| r.enabled && bbox_to_rect(stage, r.bbox).contains(pos))
        .map(|r| (r, core::bbox_area(r.bbox)))
        .collect();
    candidates.sort_by(|a, b| a.1.total_cmp(&b.1));
    candidates
        .first()
        .map(|(r, _)| (r.id.clone(), BoxHandle::Move))
}

fn cursor_for_handle(handle: Option<BoxHandle>, dragging: bool) -> Option<CursorIcon> {
    match handle {
        Some(BoxHandle::Nw | BoxHandle::Se) => Some(CursorIcon::ResizeNwSe),
        Some(BoxHandle::Ne | BoxHandle::Sw) => Some(CursorIcon::ResizeNeSw),
        Some(BoxHandle::N | BoxHandle::S) => Some(CursorIcon::ResizeVertical),
        Some(BoxHandle::W | BoxHandle::E) => Some(CursorIcon::ResizeHorizontal),
        Some(BoxHandle::Move) if dragging => Some(CursorIcon::Grabbing),
        Some(BoxHandle::Move) => Some(CursorIcon::Grab),
        None => None,
    }
}

/* ------------------------------------------------------------------ *
 * 轻量绘图辅助
 * ------------------------------------------------------------------ */

fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn dashed_line(painter: &egui::Painter, a: Pos2, b: Pos2, stroke: Stroke) {
    let delta = b - a;
    let len = delta.length();
    if len <= 1.0 {
        return;
    }
    let dir = delta / len;
    let mut pos = 0.0;
    while pos < len {
        let end = (pos + 5.0).min(len);
        painter.line_segment([a + dir * pos, a + dir * end], stroke);
        pos += 9.0;
    }
}

fn dashed_rect(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
    dashed_line(painter, rect.left_top(), rect.right_top(), stroke);
    dashed_line(painter, rect.right_top(), rect.right_bottom(), stroke);
    dashed_line(painter, rect.right_bottom(), rect.left_bottom(), stroke);
    dashed_line(painter, rect.left_bottom(), rect.left_top(), stroke);
}

fn card(ui: &mut Ui, theme: &Theme, body: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        });
}

fn grid_row(
    ui: &mut Ui,
    gap: f32,
    col_w: f32,
    row_h: f32,
    mut cell: impl FnMut(&mut Ui, usize, f32),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for col in 0..3 {
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, row_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(col_w);
                    cell(ui, col, col_w);
                },
            );
        }
    });
    ui.add_space(6.0);
}

fn f64_slider(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    width: f32,
) -> bool {
    let mut v = *value as f32;
    let changed = slider_f32(
        ui,
        theme,
        &mut v,
        (*range.start() as f32)..=(*range.end() as f32),
        "",
        width,
    )
    .changed();
    if changed {
        *value = (v as f64 * 100.0).round() / 100.0;
    }
    changed
}

fn f64_input(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    speed: f64,
    decimals: usize,
    width: f32,
) -> bool {
    ui.add_sized(
        [width, 30.0],
        egui::DragValue::new(value)
            .range(range)
            .speed(speed)
            .fixed_decimals(decimals)
            .update_while_editing(false),
    )
    .changed()
}

fn ensure_valid_selection(state: &mut AppState) {
    let ok = state
        .multi_tab
        .params
        .regions
        .iter()
        .any(|r| r.id == state.multi_tab.selected_id);
    if !ok {
        state.multi_tab.selected_id = state
            .multi_tab
            .params
            .regions
            .iter()
            .find(|r| r.enabled)
            .or_else(|| state.multi_tab.params.regions.first())
            .map(|r| r.id.clone())
            .unwrap_or_default();
    }
}

/* ------------------------------------------------------------------ *
 * 页头 / 主体 / 页脚入口
 * ------------------------------------------------------------------ */

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let now = ui.input(|i| i.time);
    if state.multi_tab.status_until > 0.0 && now > state.multi_tab.status_until {
        state.multi_tab.status.clear();
        state.multi_tab.status_until = 0.0;
    }
    ensure_valid_selection(state);

    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        cx.icon(ui, "UserRound", rect, theme.accent());
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("多人工作流")
                .font(fonts::bold(17.0))
                .color(theme.text()),
        );
        ui.add_space(10.0);
        let action = crate::screens::preset_bar::preset_bar(
            ui,
            cx,
            state,
            crate::screens::preset_bar::PresetTarget::Multi,
            now,
        );
        if let crate::screens::preset_bar::PresetBarAction::Apply(preset) = action {
            if preset.snapshot.get("regions").is_none() {
                state
                    .multi_tab
                    .flash("旧版预设与 v2 多人工作流不兼容，请重新保存", now);
            } else if let Ok(mut parsed) =
                serde_json::from_value::<MultiGenerationParams>(preset.snapshot.clone())
            {
                parsed.normalize();
                state.multi_tab.params = parsed;
                ensure_valid_selection(state);
                state.persist_multi_params();
                state
                    .multi_tab
                    .flash(format!("已应用预设「{}」", preset.name), now);
            } else {
                state.multi_tab.flash("预设快照与新版多人参数不兼容", now);
            }
        }
    });
    ui.add_space(4.0);
    divider(ui, &theme);
    ui.add_space(8.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let mut changed = false;

    // 1. 构图模板栏（紧凑单卡：分类 + 一键切换）
    layout_presets_card(ui, cx, &theme, state, &mut changed);

    // 2. 核心双栏工作台（左：MOSS 式暗色三分线画布；右：聚焦图层检查器）
    ui.add_space(10.0);
    workbench_section(ui, cx, &theme, state, &mut changed);

    // 2.5 智能检查提示条（发现 solo / 人数词冲突 / 道具遮挡 / 竖屏过窄等并提供一键修复）
    smart_lint_banner(ui, cx, &theme, state, &mut changed);

    // 3. 共享场景 / 背景 / 画风与触发词
    ui.add_space(10.0);
    scene_and_style_card(ui, cx, &theme, state, &mut changed);

    // 4. 紧凑折叠抽屉：模型与采样（含 ResolutionSelector / Img2Img）
    ui.add_space(8.0);
    model_drawer(ui, cx, &theme, &ctx, state, &mut changed);

    // 5. 紧凑折叠抽屉：LoRA 芯片与分区调度引擎
    ui.add_space(8.0);
    lora_and_engine_drawer(ui, cx, &theme, state, &mut changed);

    // 6. 紧凑折叠抽屉：反向提示词
    ui.add_space(8.0);
    negative_drawer(ui, cx, &theme, state, &mut changed);

    // 底部留白，避免最后一张卡片贴住固定底栏
    ui.add_space(16.0);

    if changed {
        state.persist_multi_params();
    }
}

pub fn show_footer(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ui.input(|i| i.time);
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let running = state.progress.running;
        let guide_w = 96.0;
        let preview_w = 96.0;
        let lora_w = 108.0;
        let run_w = (ui.available_width() - guide_w - preview_w - lora_w - 24.0).max(140.0);
        if button_sized_w(
            ui,
            cx,
            ButtonKind::Primary,
            ButtonSize::Md,
            if running {
                "生成中…"
            } else {
                "运行多人工作流"
            },
            Some("UserRound"),
            !running,
            run_w,
        )
        .clicked()
        {
            state.start_multi_generation(&ctx);
        }
        if button_sized_w(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Md,
            "添加 LoRA",
            Some("Plus"),
            true,
            lora_w,
        )
        .clicked()
        {
            state.simple_lora.target = Some("multi".to_owned());
        }
        if button_sized_w(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Md,
            "编译预览",
            Some("Eye"),
            true,
            preview_w,
        )
        .clicked()
        {
            state.multi_tab.show_preview_modal = true;
        }
        if button_sized_w(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Md,
            "使用规则",
            Some("CircleHelp"),
            true,
            guide_w,
        )
        .clicked()
        {
            state.multi_tab.show_guide_modal = true;
        }
    });
    if !state.multi_tab.status.is_empty() {
        ui.add_space(4.0);
        muted_label(ui, &theme, &state.multi_tab.status);
    }

    preset_modal(&ctx, cx, state, now);
    if state.multi_tab.show_preview_modal {
        compiled_preview_modal(&ctx, cx, state);
    }
    if state.multi_tab.show_guide_modal {
        guide_modal(&ctx, cx, state);
    }
    if state.multi_tab.show_quick_modal {
        quick_build_modal(&ctx, cx, state, now);
    }
}

/* ------------------------------------------------------------------ *
 * 1. 构图模板栏
 * ------------------------------------------------------------------ */

/// 构图模板按钮显示名：去掉末尾的 `（NSFW）` 缩短按钮宽度，完整名称保留在悬停提示里。
fn preset_button_label(label: &str) -> &str {
    label.strip_suffix("（NSFW）").unwrap_or(label)
}

/// 构图模板悬停提示：完整名称、分类、推荐比例、图层数、共享场景；NSFW 模板追加成年人确认提示。
fn preset_tooltip(preset: &MultiLayoutPreset) -> String {
    let mut tip = format!(
        "{}（{}）\n推荐比例：{}\n图层数：{}\n{}",
        preset.label,
        preset.effective_category(),
        if preset.suggested_aspect.is_empty() {
            "保持当前"
        } else {
            &preset.suggested_aspect
        },
        preset.items.len(),
        preset.summary
    );
    if preset.label.ends_with("（NSFW）") {
        tip.push_str("\n\nNSFW 成人向模板：请确认已成年并遵守当地法律法规。");
    }
    tip
}

fn layout_presets_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    let data_dir = state.data_dir.clone();
    state.multi_tab.refresh_layout_presets(&data_dir);
    let presets = state.multi_tab.layout_presets.clone();
    if presets.is_empty() {
        return;
    }
    let now = ui.input(|i| i.time);
    let mut categories = vec!["全部".to_owned()];
    for preset in &presets {
        let cat = preset.effective_category();
        if !categories.iter().any(|c| c == cat) {
            categories.push(cat.to_owned());
        }
    }
    if !categories
        .iter()
        .any(|c| c == &state.multi_tab.layout_category)
    {
        state.multi_tab.layout_category = "全部".to_owned();
    }

    let mut reload = false;
    let mut picked: Option<MultiLayoutPreset> = None;

    card(ui, theme, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            ui.label(
                egui::RichText::new("构图模板")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Ghost,
                    ButtonSize::Sm,
                    "刷新",
                    Some("RefreshCw"),
                    true,
                )
                .on_hover_text("从 data/multi_layout_presets.json 热重载")
                .clicked()
                {
                    reload = true;
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Ghost,
                    ButtonSize::Sm,
                    "使用规则",
                    Some("CircleHelp"),
                    true,
                )
                .on_hover_text("打开多人工作流 v2 写法与调参速查手册")
                .clicked()
                {
                    state.multi_tab.show_guide_modal = true;
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Primary,
                    ButtonSize::Sm,
                    "一键填充",
                    Some("Sparkles"),
                    true,
                )
                .on_hover_text(
                    "从零快速搭建人数、互动、景别、背景与角色朝向骨架（保留画风与 LoRA）",
                )
                .clicked()
                {
                    state.multi_tab.show_quick_modal = true;
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            for cat in &categories {
                let count = if cat == "全部" {
                    presets.len()
                } else {
                    presets
                        .iter()
                        .filter(|p| p.effective_category() == cat)
                        .count()
                };
                let active = &state.multi_tab.layout_category == cat;
                if button_sized(
                    ui,
                    cx,
                    if active {
                        ButtonKind::Primary
                    } else {
                        ButtonKind::Ghost
                    },
                    ButtonSize::Sm,
                    &format!("{cat} {count}"),
                    None,
                    true,
                )
                .clicked()
                {
                    state.multi_tab.layout_category = cat.clone();
                }
            }
        });
        ui.add_space(6.0);
        let active_cat = state.multi_tab.layout_category.clone();
        egui::ScrollArea::vertical()
            .id_salt("multi_layout_presets_scroll")
            .max_height(140.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                    for preset in presets
                        .iter()
                        .filter(|p| active_cat == "全部" || p.effective_category() == active_cat)
                    {
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Secondary,
                            ButtonSize::Sm,
                            preset_button_label(&preset.label),
                            None,
                            true,
                        )
                        .on_hover_text(preset_tooltip(preset))
                        .clicked()
                        {
                            picked = Some(preset.clone());
                        }
                    }
                });
            });
    });

    if reload {
        state.multi_tab.layout_preset_sig = None;
        state.multi_tab.refresh_layout_presets(&data_dir);
        state.multi_tab.flash("已重新加载构图模板", now);
    }
    if let Some(preset) = picked {
        let synced = core::apply_multi_layout_preset(&mut state.multi_tab.params, &preset);
        ensure_valid_selection(state);
        let msg = if synced {
            format!(
                "已套用「{}」（{}×{}，已保留画风与 LoRA）",
                preset.label,
                state.multi_tab.params.canvas_width,
                state.multi_tab.params.canvas_height
            )
        } else {
            format!("已套用「{}」（已保留画风与 LoRA）", preset.label)
        };
        state.multi_tab.flash(msg, now);
        *changed = true;
    }
}

/* ------------------------------------------------------------------ *
 * 2. MOSS 式双栏工作台（画布 + 图层检查器）
 * ------------------------------------------------------------------ */

fn workbench_section(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    let avail = ui.available_width();
    let gap = 14.0;
    let stacked = avail < 760.0;
    if stacked {
        canvas_panel(ui, cx, theme, state, changed);
        ui.add_space(10.0);
        inspector_panel(ui, cx, theme, state, changed);
    } else {
        let canvas_w = ((avail - gap) * 0.54).clamp(320.0, 720.0);
        let right_w = (avail - gap - canvas_w).max(280.0);
        ui.allocate_ui_with_layout(
            Vec2::new(avail, 0.0),
            Layout::left_to_right(Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(
                    Vec2::new(canvas_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(canvas_w);
                        canvas_panel(ui, cx, theme, state, changed);
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(right_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(right_w);
                        inspector_panel(ui, cx, theme, state, changed);
                    },
                );
            },
        );
    }
}

fn canvas_panel(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    let cw = state.multi_tab.params.canvas_width.max(64);
    let ch = state.multi_tab.params.canvas_height.max(64);
    let cw_f = cw as f32;
    let ch_f = ch as f32;

    let mut visible: Vec<(usize, MultiRegion)> = state
        .multi_tab
        .params
        .regions
        .iter()
        .enumerate()
        .filter(|(_, r)| r.enabled)
        .map(|(i, r)| (i, r.clone()))
        .collect();
    visible.sort_by_key(|(_, r)| r.kind.order());

    let region_refs: Vec<&MultiRegion> = visible.iter().map(|(_, r)| r).collect();
    let mask_rects = core::compute_region_mask_rects(
        &region_refs,
        cw,
        ch,
        state.multi_tab.params.schedule.auto_full_bleed,
    );

    card(ui, theme, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("分层画布")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                muted_label(
                    ui,
                    theme,
                    &format!(
                        "{cw}×{ch} · {}",
                        if state.multi_tab.params.schedule.auto_full_bleed {
                            "全出血防框"
                        } else {
                            "自由坐标"
                        }
                    ),
                );
            });
        });
        ui.add_space(6.0);

        let avail_w = ui.available_width();
        let max_h = 390.0_f32;
        let outer_h = ((avail_w / (cw_f / ch_f).clamp(0.35, 2.8)).min(max_h)).max(220.0);
        let (outer, _) = ui.allocate_exact_size(Vec2::new(avail_w, outer_h), Sense::hover());
        rounded_rect(
            ui.painter(),
            outer,
            8,
            theme.surface(),
            Some(Stroke::new(1.0, theme.border())),
        );

        let pad = 10.0;
        let box_avail = outer.size() - Vec2::splat(pad * 2.0);
        let ratio = (cw_f / ch_f).clamp(0.35, 2.8);
        let (sw, sh) = if box_avail.x / box_avail.y > ratio {
            (box_avail.y * ratio, box_avail.y)
        } else {
            (box_avail.x, box_avail.x / ratio)
        };
        let stage = Rect::from_center_size(outer.center(), Vec2::new(sw.max(120.0), sh.max(120.0)));
        let painter = ui.painter().clone();

        // 暗色哑光画布底（沿用 MOSS 布局编辑器视觉）
        painter.rect_filled(stage, 4.0, Color32::from_rgb(24, 24, 28));
        painter.rect_stroke(
            stage,
            4.0,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 38)),
            StrokeKind::Inside,
        );

        // 三分线辅助网格
        let grid_col = Color32::from_rgba_unmultiplied(255, 255, 255, 26);
        for t in [1.0 / 3.0_f32, 2.0 / 3.0_f32] {
            let x = egui::lerp(stage.left()..=stage.right(), t);
            let y = egui::lerp(stage.top()..=stage.bottom(), t);
            painter.line_segment(
                [Pos2::new(x, stage.top()), Pos2::new(x, stage.bottom())],
                Stroke::new(1.0, grid_col),
            );
            painter.line_segment(
                [Pos2::new(stage.left(), y), Pos2::new(stage.right(), y)],
                Stroke::new(1.0, grid_col),
            );
        }

        // 底层：真实下发像素 Mask 虚线参考（所见即所得）
        for ((_, region), mr) in visible.iter().zip(mask_rects.iter()) {
            let color = parse_hex_color(&region.color).unwrap_or(theme.accent());
            let pr = Rect::from_min_size(
                Pos2::new(
                    stage.left() + (mr.x as f32 / cw_f) * stage.width(),
                    stage.top() + (mr.y as f32 / ch_f) * stage.height(),
                ),
                Vec2::new(
                    (mr.w as f32 / cw_f) * stage.width(),
                    (mr.h as f32 / ch_f) * stage.height(),
                ),
            );
            painter.rect_filled(pr, 0.0, with_alpha(color, 0.11));
            dashed_rect(&painter, pr, Stroke::new(1.0, with_alpha(color, 0.36)));
        }

        // 顶层：可拖拽画框 + 深底编号胶囊 + 选中框 8 向手柄
        for (disp_idx, (_, region)) in visible.iter().enumerate() {
            let color = parse_hex_color(&region.color).unwrap_or(theme.accent());
            let selected = region.id == state.multi_tab.selected_id;
            let rect = bbox_to_rect(stage, region.bbox);

            painter.rect_filled(
                rect,
                5.0,
                with_alpha(color, if selected { 0.28 } else { 0.16 }),
            );
            let stroke = if selected {
                Stroke::new(2.2, Color32::from_rgb(248, 250, 252))
            } else {
                Stroke::new(1.4, color)
            };
            if region.kind == RegionKind::Character {
                painter.rect_stroke(rect, 5.0, stroke, StrokeKind::Inside);
            } else {
                dashed_rect(&painter, rect, stroke);
            }

            let title = format!(
                "{} · {}",
                disp_idx + 1,
                if region.name.trim().is_empty() {
                    region.kind.label_zh()
                } else {
                    region.name.trim()
                }
            );
            let max_w = (rect.width() - 12.0).max(28.0);
            let clipped = ellipsize(ui, &title, fonts::bold(11.5), max_w - 14.0);
            let tw = text_width(ui, &clipped, fonts::bold(11.5));
            let pill = Rect::from_min_size(
                Pos2::new(rect.left() + 6.0, rect.top() + 6.0),
                Vec2::new((tw + 14.0).min(max_w), 22.0),
            );
            painter.rect_filled(pill, 11.0, Color32::from_rgba_unmultiplied(15, 18, 24, 220));
            painter.rect_stroke(
                pill,
                11.0,
                Stroke::new(1.0, with_alpha(color, 0.90)),
                StrokeKind::Inside,
            );
            painter.text(
                pill.center(),
                Align2::CENTER_CENTER,
                clipped,
                fonts::bold(11.5),
                Color32::from_rgb(248, 250, 252),
            );

            if selected {
                for handle in RESIZE_HANDLES {
                    let hp = handle_pos(rect, handle);
                    let hr = Rect::from_center_size(hp, Vec2::splat(8.0));
                    painter.rect_filled(hr, 2.0, Color32::WHITE);
                    painter.rect_stroke(hr, 2.0, Stroke::new(1.3, color), StrokeKind::Inside);
                }
            }
        }

        if visible.is_empty() {
            painter.text(
                stage.center(),
                Align2::CENTER_CENTER,
                "点上方构图模板，或点下方「均分 2 人」开始",
                fonts::regular(13.0),
                Color32::from_rgb(161, 161, 170),
            );
        }

        // 画布交互（命中、光标、8 向缩放、移动）
        let layers: Vec<MultiRegion> = visible.iter().map(|(_, r)| r.clone()).collect();
        let resp = ui.interact(stage, Id::unique("multi-v2-stage"), Sense::click_and_drag());
        if let Some(pos) = resp.hover_pos().or_else(|| resp.interact_pointer_pos()) {
            let hover_handle = state.multi_tab.drag.as_ref().map(|d| d.handle).or_else(|| {
                hit_test_regions(stage, &layers, &state.multi_tab.selected_id, pos).map(|(_, h)| h)
            });
            if let Some(icon) = cursor_for_handle(hover_handle, state.multi_tab.drag.is_some()) {
                ui.ctx().set_cursor_icon(icon);
            }
        }
        let pointer = resp.interact_pointer_pos();
        let down = ui.input(|i| i.pointer.primary_down());
        if resp.is_pointer_button_down_on() && state.multi_tab.drag.is_none() {
            if let Some(pos) = pointer {
                if let Some((id, handle)) =
                    hit_test_regions(stage, &layers, &state.multi_tab.selected_id, pos)
                {
                    state.multi_tab.selected_id = id.clone();
                    if let Some(r) = state.multi_tab.params.regions.iter().find(|r| r.id == id) {
                        state.multi_tab.drag = Some(CanvasDrag {
                            id,
                            handle,
                            start_pointer: pos,
                            start_bbox: r.bbox,
                            stage_size: stage.size(),
                        });
                    }
                }
            }
        }
        if let Some(drag) = state.multi_tab.drag.clone() {
            if down {
                if let Some(pos) = pointer {
                    let dx = ((pos.x - drag.start_pointer.x) / drag.stage_size.x.max(1.0)) as f64;
                    let dy = ((pos.y - drag.start_pointer.y) / drag.stage_size.y.max(1.0)) as f64;
                    let next = core::apply_bbox_drag(drag.start_bbox, drag.handle, dx, dy);
                    if let Some(r) = state
                        .multi_tab
                        .params
                        .regions
                        .iter_mut()
                        .find(|r| r.id == drag.id)
                    {
                        if r.bbox != next {
                            r.bbox = next;
                            *changed = true;
                        }
                    }
                }
            } else {
                state.multi_tab.drag = None;
            }
        }

        // 重叠提示（仅警告，不阻塞）
        for warn in state.multi_tab.params.overlap_warnings() {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(format!("提示：{warn}"))
                    .font(fonts::regular(11.5))
                    .color(theme.warning()),
            );
        }

        // 画布工具栏（紧凑单行排布，无孤儿换行）
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
            for (kind, label) in [
                (RegionKind::Character, "角色"),
                (RegionKind::Object, "道具"),
                (RegionKind::Background, "背景"),
            ] {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    label,
                    Some("Plus"),
                    true,
                )
                .clicked()
                {
                    let new_id = state.multi_tab.params.add_region(kind);
                    state.multi_tab.selected_id = new_id;
                    *changed = true;
                }
            }
            for n in [2_usize, 3, 4] {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Ghost,
                    ButtonSize::Sm,
                    &format!("均分{n}"),
                    None,
                    true,
                )
                .on_hover_text("一键将画面横向均分给多位角色")
                .clicked()
                {
                    state.multi_tab.params.distribute_characters_even(n);
                    ensure_valid_selection(state);
                    *changed = true;
                }
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Ghost,
                ButtonSize::Sm,
                "居中",
                None,
                !state.multi_tab.selected_id.is_empty(),
            )
            .clicked()
            {
                let id = state.multi_tab.selected_id.clone();
                if let Some(r) = state
                    .multi_tab
                    .params
                    .regions
                    .iter_mut()
                    .find(|r| r.id == id)
                {
                    r.bbox = core::center_bbox(r.bbox);
                    *changed = true;
                }
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Ghost,
                ButtonSize::Sm,
                "铺满",
                None,
                !state.multi_tab.selected_id.is_empty(),
            )
            .clicked()
            {
                let id = state.multi_tab.selected_id.clone();
                if let Some(r) = state
                    .multi_tab
                    .params
                    .regions
                    .iter_mut()
                    .find(|r| r.id == id)
                {
                    r.bbox = [0.0, 0.0, 1.0, 1.0];
                    *changed = true;
                }
            }
        });
    });
}

fn inspector_panel(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    let regions = state.multi_tab.params.regions.clone();
    card(ui, theme, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("图层编辑")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            muted_label(ui, theme, &format!("（{} 个）", regions.len()));
        });
        ui.add_space(6.0);

        if regions.is_empty() {
            muted_label(
                ui,
                theme,
                "暂无图层，请在左侧画布点击「+ 角色」或套用模板。",
            );
            return;
        }

        // 图层切换胶囊
        let mut pick_id: Option<String> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            for (idx, r) in regions.iter().enumerate() {
                let color = parse_hex_color(&r.color).unwrap_or(theme.accent());
                let active = r.id == state.multi_tab.selected_id;
                let title = format!(
                    "{} · {}",
                    idx + 1,
                    if r.name.trim().is_empty() {
                        r.kind.label_zh()
                    } else {
                        r.name.trim()
                    }
                );
                let font = fonts::regular(12.0);
                let tw = text_width(ui, &title, font.clone()).min(130.0);
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(tw + 28.0, 28.0), Sense::click());
                let painter = ui.painter().clone();
                rounded_rect(
                    &painter,
                    rect,
                    8,
                    if active {
                        theme.accent_soft()
                    } else {
                        theme.surface()
                    },
                    Some(Stroke::new(
                        1.0,
                        if active {
                            theme.accent()
                        } else {
                            theme.border()
                        },
                    )),
                );
                painter.circle_filled(
                    Pos2::new(rect.left() + 10.0, rect.center().y),
                    4.0,
                    if r.enabled { color } else { theme.muted() },
                );
                painter.text(
                    Pos2::new(rect.left() + 19.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    ellipsize(ui, &title, font, 120.0),
                    fonts::regular(12.0),
                    if active { theme.text() } else { theme.muted() },
                );
                if resp.clicked() {
                    pick_id = Some(r.id.clone());
                }
            }
        });
        if let Some(id) = pick_id {
            state.multi_tab.selected_id = id;
        }

        ui.add_space(6.0);
        divider(ui, theme);
        ui.add_space(8.0);

        let active_idx = state
            .multi_tab
            .params
            .regions
            .iter()
            .position(|r| r.id == state.multi_tab.selected_id)
            .unwrap_or(0);
        let mut next = state.multi_tab.params.regions[active_idx].clone();
        let mut local = false;
        let mut duplicate = false;
        let mut remove = false;

        ui.horizontal(|ui| {
            if checkbox(ui, theme, &mut next.enabled, "启用").changed() {
                local = true;
            }
            let name_w = (ui.available_width() - 66.0).max(80.0);
            if text_input(ui, theme, &mut next.name, "图层名称", name_w).changed() {
                local = true;
            }
            let mut col = parse_hex_color(&next.color).unwrap_or(theme.accent());
            if egui::color_picker::color_edit_button_srgba(
                ui,
                &mut col,
                egui::color_picker::Alpha::Opaque,
            )
            .changed()
            {
                next.color = format_hex_color(col);
                local = true;
            }
        });

        ui.add_space(8.0);
        let prompt_w = (ui.available_width() - 4.0).max(120.0);
        let area_w = (ui.available_width() - 24.0).max(120.0);
        let field_label = match next.kind {
            RegionKind::Character => "角色特征（外貌 / 服装）",
            RegionKind::Object => "道具描述（物体 / 材质 / 摆放）",
            RegionKind::Background => "局部背景描述（环境 / 光影）",
        };
        if crate::screens::prompt::prompt_field_with_label(
            ui,
            cx,
            state,
            crate::screens::prompt::PromptFieldKey::MultiCharacter(active_idx),
            field_label,
            &mut next.prompt,
            match next.kind {
                RegionKind::Character => {
                    "例如：1girl, crimson red hair, long wavy hair, amber eyes, white blouse"
                }
                RegionKind::Object => "例如：wooden desk, open notebook, coffee mug",
                RegionKind::Background => "例如：sunlit window, sheer curtains, warm bokeh",
            },
            if next.kind == RegionKind::Character {
                2
            } else {
                4
            },
            prompt_w,
        ) {
            local = true;
        }
        if next.kind == RegionKind::Character {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("角色行为（朝向 / 姿态 / 表情）")
                        .font(fonts::bold(12.0))
                        .color(theme.text()),
                );
                muted_label(ui, theme, "编译时自动拼在特征后");
            });
            ui.add_space(2.0);
            if text_area(
                ui,
                theme,
                &mut next.action,
                "例如：facing right, smiling, eyes closed, leaning forward, holding teacup",
                2,
                area_w,
            )
            .changed()
            {
                local = true;
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                let action_low = next.action.to_ascii_lowercase();
                for (zh, tag) in core::QUICK_ACTION_CHIPS {
                    let active = action_low
                        .split(',')
                        .any(|part| part.trim().eq_ignore_ascii_case(tag));
                    if button_sized(
                        ui,
                        cx,
                        if active {
                            ButtonKind::Primary
                        } else {
                            ButtonKind::Ghost
                        },
                        ButtonSize::Sm,
                        zh,
                        None,
                        true,
                    )
                    .on_hover_text(tag)
                    .clicked()
                    {
                        next.action = core::toggle_prompt_tag(&next.action, tag);
                        local = true;
                    }
                }
            });

            // 专属角色 LoRA 选择（仅在开启「分角色独立 LoRA 精修」两步模式时生效）
            ui.add_space(6.0);
            let mut lora_opts: Vec<(String, String)> =
                vec![(String::new(), "无（不单独挂载）".to_owned())];
            for l in &state.multi_tab.params.base.loras {
                let n = l.name.trim();
                if !n.is_empty() && !lora_opts.iter().any(|(k, _)| k.eq_ignore_ascii_case(n)) {
                    let short = n.rsplit(['\\', '/']).next().unwrap_or(n).to_owned();
                    lora_opts.push((n.to_owned(), short));
                }
            }
            if !next.lora_name.trim().is_empty()
                && !lora_opts
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case(next.lora_name.trim()))
            {
                let short = next
                    .lora_name
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap_or(&next.lora_name)
                    .to_owned();
                lora_opts.push((next.lora_name.clone(), short));
            }
            let opt_refs: Vec<(String, &str)> = lora_opts
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str()))
                .collect();
            let avail_l = ui.available_width();
            field(
                ui,
                theme,
                "专属角色 LoRA（可选：仅在开启「两步精修」时生效；默认推荐关闭两步精修、直接用上方全局 LoRA 0.65）",
                |ui| {
                    if select(
                        ui,
                        theme,
                        format!("multi-v2-char-lora-{active_idx}"),
                        &mut next.lora_name,
                        &opt_refs,
                        avail_l,
                    ) {
                        local = true;
                    }
                },
            );
            if !next.lora_name.trim().is_empty() {
                ui.add_space(4.0);
                field(
                    ui,
                    theme,
                    &format!("专属 LoRA 强度 {:.2}", next.lora_strength),
                    |ui| {
                        if f64_slider(
                            ui,
                            theme,
                            &mut next.lora_strength,
                            0.0..=1.5,
                            (avail_l - 4.0).max(40.0),
                        ) {
                            local = true;
                        }
                    },
                );
            }
        }

        ui.add_space(6.0);
        let gap = 10.0;
        let half = ((ui.available_width() - gap) * 0.5).max(90.0);
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), 60.0),
            Layout::left_to_right(Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(
                    Vec2::new(half, 60.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(half);
                        field(ui, theme, "图层类型", |ui| {
                            let mut kind_str = match next.kind {
                                RegionKind::Background => "background".to_owned(),
                                RegionKind::Character => "character".to_owned(),
                                RegionKind::Object => "object".to_owned(),
                            };
                            let opts = [
                                ("character".to_owned(), "角色"),
                                ("object".to_owned(), "道具"),
                                ("background".to_owned(), "局部背景"),
                            ];
                            if select(ui, theme, "multi-v2-kind", &mut kind_str, &opts, half) {
                                next.kind = match kind_str.as_str() {
                                    "background" => RegionKind::Background,
                                    "object" => RegionKind::Object,
                                    _ => RegionKind::Character,
                                };
                                local = true;
                            }
                        });
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(half, 60.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(half);
                        field(ui, theme, &format!("权重 {:.2}", next.weight), |ui| {
                            if f64_slider(
                                ui,
                                theme,
                                &mut next.weight,
                                0.0..=2.0,
                                (half - 4.0).max(40.0),
                            ) {
                                local = true;
                            }
                        });
                    },
                );
            },
        );

        ui.add_space(6.0);
        field(
            ui,
            theme,
            &format!("内侧羽化 {} px（贴外边自动归零防画框）", next.feather),
            |ui| {
                let mut f = next.feather as f32;
                if slider_f32(
                    ui,
                    theme,
                    &mut f,
                    0.0..=128.0,
                    "",
                    (ui.available_width() - 4.0).max(80.0),
                )
                .changed()
                {
                    next.feather = f.round() as i64;
                    local = true;
                }
            },
        );

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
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
                duplicate = true;
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "删除",
                Some("Trash2"),
                true,
            )
            .clicked()
            {
                remove = true;
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Ghost,
                ButtonSize::Sm,
                if state.multi_tab.show_coords {
                    "收起坐标"
                } else {
                    "坐标微调"
                },
                None,
                true,
            )
            .clicked()
            {
                state.multi_tab.show_coords = !state.multi_tab.show_coords;
            }
        });

        if state.multi_tab.show_coords {
            ui.add_space(6.0);
            let avail_c = ui.available_width();
            let gap_c = 6.0;
            let col_w = ((avail_c - gap_c * 3.0) / 4.0).max(52.0);
            ui.allocate_ui_with_layout(
                Vec2::new(avail_c, 58.0),
                Layout::left_to_right(Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = gap_c;
                    for (lbl, i) in [("y1", 0), ("x1", 1), ("y2", 2), ("x2", 3)] {
                        ui.allocate_ui_with_layout(
                            Vec2::new(col_w, 58.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(col_w);
                                field(ui, theme, lbl, |ui| {
                                    if f64_input(
                                        ui,
                                        &mut next.bbox[i],
                                        0.0..=1.0,
                                        0.01,
                                        3,
                                        (col_w - 2.0).max(46.0),
                                    ) {
                                        local = true;
                                    }
                                });
                            },
                        );
                    }
                },
            );
            let cw = state.multi_tab.params.canvas_width as f64;
            let ch = state.multi_tab.params.canvas_height as f64;
            muted_label(
                ui,
                theme,
                &format!(
                    "像素：x {:.0}..{:.0}，y {:.0}..{:.0}",
                    next.bbox[1] * cw,
                    next.bbox[3] * cw,
                    next.bbox[0] * ch,
                    next.bbox[2] * ch
                ),
            );
        }

        if duplicate {
            if let Some(new_id) = state.multi_tab.params.duplicate_region(active_idx) {
                state.multi_tab.selected_id = new_id;
                *changed = true;
            }
        } else if remove {
            state.multi_tab.params.remove_region(active_idx);
            ensure_valid_selection(state);
            *changed = true;
        } else if local {
            next.normalize();
            if let Some(r) = state.multi_tab.params.regions.get_mut(active_idx) {
                *r = next;
            }
            *changed = true;
        }
    });
}

/* ------------------------------------------------------------------ *
 * 3. 共享场景 / 背景 / 画风与触发词
 * ------------------------------------------------------------------ */

fn scene_and_style_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    card(ui, theme, |ui| {
        let w = (ui.available_width() - 4.0).max(160.0);
        let mut summary = state.multi_tab.params.summary.clone();
        if crate::screens::prompt::prompt_field(
            ui,
            cx,
            state,
            crate::screens::prompt::PromptFieldKey::MultiGlobal,
            &mut summary,
            "共享场景与互动（如：2girls, yuri, cafe by sunlit window, upper body）",
            2,
            w,
        ) {
            state.multi_tab.params.summary = summary;
            *changed = true;
        }

        ui.add_space(6.0);
        let input_w = (ui.available_width() - 24.0).max(160.0);
        let mut bg = state.multi_tab.params.schedule.background_prompt.clone();
        let mut style = state.multi_tab.params.style_prefix.clone();
        field(
            ui,
            theme,
            "背景环境（互补填充，不压角色）",
            |ui| {
                if text_input(
                    ui,
                    theme,
                    &mut bg,
                    "例如：cozy cafe interior, sunlit window, warm golden bokeh",
                    input_w,
                )
                .changed()
                {
                    state.multi_tab.params.schedule.background_prompt = bg.clone();
                    *changed = true;
                }
            },
        );
        ui.add_space(6.0);
        field(
            ui,
            theme,
            "画风与触发词（切模板不覆盖，自动置于最前）",
            |ui| {
                if text_input(
                    ui,
                    theme,
                    &mut style,
                    "例如：masterpiece, best quality, artist:ze_style",
                    input_w,
                )
                .changed()
                {
                    state.multi_tab.params.style_prefix = style.clone();
                    *changed = true;
                }
            },
        );

        // 缺失 LoRA 触发词提醒 + 一键插入
        let lower_all = format!(
            "{} {}",
            state.multi_tab.params.style_prefix.to_ascii_lowercase(),
            state.multi_tab.params.summary.to_ascii_lowercase()
        );
        let mut missing: Vec<String> = Vec::new();
        for lora in state
            .multi_tab
            .params
            .base
            .loras
            .iter()
            .filter(|l| l.active)
        {
            for raw in &lora.trigger_words {
                let tw = raw.trim();
                if !tw.is_empty()
                    && !lower_all.contains(&tw.to_ascii_lowercase())
                    && !missing.iter().any(|x| x.eq_ignore_ascii_case(tw))
                {
                    missing.push(tw.to_owned());
                }
            }
        }
        if !missing.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                let joined = missing.join(", ");
                ui.label(
                    egui::RichText::new(format!("缺失 LoRA 触发词：{joined}"))
                        .font(fonts::regular(11.5))
                        .color(theme.warning()),
                );
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "一键插入",
                    Some("Plus"),
                    true,
                )
                .clicked()
                {
                    let cur = state.multi_tab.params.style_prefix.trim();
                    state.multi_tab.params.style_prefix = if cur.is_empty() {
                        joined
                    } else {
                        format!("{joined}, {cur}")
                    };
                    *changed = true;
                }
            });
        }
    });
}

/* ------------------------------------------------------------------ *
 * 4. 模型与采样折叠抽屉
 * ------------------------------------------------------------------ */

fn model_drawer(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    ctx: &Context,
    state: &mut AppState,
    changed: &mut bool,
) {
    let base = &state.multi_tab.params.base;
    let ckpt_short = base
        .checkpoint
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(&base.checkpoint);
    let summary = format!(
        "{} · {}×{} · {}步 · CFG {:.1} · {}",
        if ckpt_short.is_empty() {
            "未选模型"
        } else {
            ckpt_short
        },
        state.multi_tab.params.canvas_width,
        state.multi_tab.params.canvas_height,
        base.steps,
        base.cfg,
        base.sampler_name
    );

    card(ui, theme, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("模型与画幅")
                    .font(fonts::bold(12.5))
                    .color(theme.text()),
            );
            muted_label(
                ui,
                theme,
                &ellipsize(
                    ui,
                    &summary,
                    fonts::regular(11.5),
                    (ui.available_width() - 180.0).max(80.0),
                ),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Ghost,
                    ButtonSize::Sm,
                    if state.multi_tab.show_model_drawer {
                        "收起"
                    } else {
                        "展开"
                    },
                    None,
                    true,
                )
                .clicked()
                {
                    state.multi_tab.show_model_drawer = !state.multi_tab.show_model_drawer;
                }
            });
        });

        if !state.multi_tab.show_model_drawer {
            return;
        }
        ui.add_space(8.0);
        divider(ui, theme);
        ui.add_space(8.0);

        // 图生图
        let mut img2img = state
            .multi_tab
            .params
            .base
            .img2img
            .clone()
            .unwrap_or_default();
        let mut denoise = state.multi_tab.params.base.denoise;
        let batch_size = state.multi_tab.params.base.batch_size;
        let methods = state.default_tab.options.image_scale_methods.clone();
        let outcome = crate::screens::default::img2img_panel(
            ui,
            cx,
            theme,
            &mut img2img,
            &mut denoise,
            batch_size,
            &methods,
            "multi-v2-i2i",
        );
        if outcome.pick {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("图片", &["png", "jpg", "jpeg", "webp", "bmp"])
                .pick_file()
            {
                crate::screens::default::spawn_upload_reference(ctx, state, path, "multi");
            }
        }
        if outcome.changed {
            state.multi_tab.params.base.img2img = Some(img2img);
            state.multi_tab.params.base.denoise = denoise;
            *changed = true;
        }
        ui.add_space(8.0);

        let options = state.default_tab.options.clone();
        let gap = 12.0;
        let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(140.0);
        let mut res_changed = false;

        let mut ckpt = state.multi_tab.params.base.checkpoint.clone();
        grid_row(ui, gap, col_w, 60.0, |ui, col, w| match col {
            0 => field(ui, theme, "大模型", |ui| {
                let opts: Vec<(String, &str)> = options
                    .checkpoints
                    .iter()
                    .map(|c| (c.clone(), c.as_str()))
                    .collect();
                if select(ui, theme, "multi-v2-ckpt", &mut ckpt, &opts, w) {
                    state.multi_tab.params.base.checkpoint = ckpt.clone();
                    *changed = true;
                }
            }),
            1 => {
                if resolution_selector::aspect_ratio_field(
                    ui,
                    theme,
                    &mut state.multi_tab.params.base,
                    "multi-v2-ratio",
                    w,
                ) {
                    res_changed = true;
                }
            }
            _ => {
                if resolution_selector::megapixels_field(
                    ui,
                    theme,
                    &mut state.multi_tab.params.base,
                    w,
                ) {
                    res_changed = true;
                }
            }
        });

        let mut batch = state.multi_tab.params.base.batch_size;
        let mut flip = false;
        grid_row(ui, gap, col_w, 60.0, |ui, col, w| match col {
            0 => {
                if resolution_selector::multiple_field(
                    ui,
                    theme,
                    &mut state.multi_tab.params.base,
                    "multi-v2-multiple",
                    w,
                ) {
                    res_changed = true;
                }
            }
            1 => field(ui, theme, "宽高", |ui| {
                if button_sized_w(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Md,
                    "翻转宽高",
                    Some("RefreshCw"),
                    true,
                    w,
                )
                .clicked()
                {
                    flip = true;
                }
            }),
            _ => field(ui, theme, "批量", |ui| {
                if number_input(ui, theme, &mut batch, 1..=64, w).changed() {
                    state.multi_tab.params.base.batch_size = batch;
                    *changed = true;
                }
            }),
        });
        if flip && resolution_selector::flip_resolution(&mut state.multi_tab.params.base) {
            res_changed = true;
        }
        if res_changed {
            state.multi_tab.params.ensure_resolution();
            *changed = true;
        }
        resolution_selector::resolution_hint(
            ui,
            theme,
            &state.multi_tab.params.base,
            options.resolution_selector_available,
        );

        let mut seed = state.multi_tab.params.base.seed as i64;
        let mut randomize = state.multi_tab.params.base.randomize_seed;
        let mut steps = state.multi_tab.params.base.steps;
        grid_row(ui, gap, col_w, 60.0, |ui, col, w| match col {
            0 => field(
                ui,
                theme,
                if randomize {
                    "Seed（随机）"
                } else {
                    "Seed"
                },
                |ui| {
                    if number_input(
                        ui,
                        theme,
                        &mut seed,
                        0..=(xyz_core::workflow::MAX_SEED as i64),
                        w,
                    )
                    .changed()
                    {
                        state.multi_tab.params.base.seed = seed as f64;
                        *changed = true;
                    }
                },
            ),
            1 => {
                if checkbox_field(ui, theme, &mut randomize, "随机 seed", w) {
                    state.multi_tab.params.base.randomize_seed = randomize;
                    *changed = true;
                }
            }
            _ => field(ui, theme, "Steps", |ui| {
                if number_input(ui, theme, &mut steps, 1..=200, w).changed() {
                    state.multi_tab.params.base.steps = steps;
                    *changed = true;
                }
            }),
        });

        let mut cfg = state.multi_tab.params.base.cfg;
        let mut denoise = state.multi_tab.params.base.denoise;
        let mut sampler = state.multi_tab.params.base.sampler_name.clone();
        grid_row(ui, gap, col_w, 60.0, |ui, col, w| match col {
            0 => field(ui, theme, "CFG", |ui| {
                if f64_slider(ui, theme, &mut cfg, 0.0..=30.0, w) {
                    state.multi_tab.params.base.cfg = cfg;
                    *changed = true;
                }
            }),
            1 => field(ui, theme, "降噪", |ui| {
                if f64_slider(ui, theme, &mut denoise, 0.0..=1.0, w) {
                    state.multi_tab.params.base.denoise = denoise;
                    *changed = true;
                }
            }),
            _ => field(ui, theme, "采样器", |ui| {
                let opts: Vec<(String, &str)> = options
                    .samplers
                    .iter()
                    .map(|s| (s.clone(), s.as_str()))
                    .collect();
                if select(ui, theme, "multi-v2-sampler", &mut sampler, &opts, w) {
                    state.multi_tab.params.base.sampler_name = sampler.clone();
                    *changed = true;
                }
            }),
        });

        let mut scheduler = state.multi_tab.params.base.scheduler.clone();
        let mut prefix = state.multi_tab.params.base.filename_prefix.clone();
        let mut path_label = PATH_PRESETS
            .iter()
            .find(|(_, v)| *v == prefix)
            .map(|(l, _)| (*l).to_owned())
            .unwrap_or_else(|| "custom".to_owned());
        grid_row(ui, gap, col_w, 60.0, |ui, col, w| match col {
            0 => field(ui, theme, "调度器", |ui| {
                let opts: Vec<(String, &str)> = options
                    .schedulers
                    .iter()
                    .map(|s| (s.clone(), s.as_str()))
                    .collect();
                if select(ui, theme, "multi-v2-scheduler", &mut scheduler, &opts, w) {
                    state.multi_tab.params.base.scheduler = scheduler.clone();
                    *changed = true;
                }
            }),
            1 => field(ui, theme, "路径预设", |ui| {
                let mut opts: Vec<(String, &str)> = PATH_PRESETS
                    .iter()
                    .map(|(l, _)| ((*l).to_owned(), *l))
                    .collect();
                opts.push(("custom".to_owned(), "custom"));
                if select(ui, theme, "multi-v2-path", &mut path_label, &opts, w) {
                    if let Some((_, val)) = PATH_PRESETS.iter().find(|(l, _)| *l == path_label) {
                        state.multi_tab.params.base.filename_prefix = (*val).to_owned();
                        *changed = true;
                    }
                }
            }),
            _ => field(ui, theme, "输出前缀", |ui| {
                if text_input(ui, theme, &mut prefix, "多人/%date:yyyy-MM-dd%/ComfyUI", w).changed()
                {
                    state.multi_tab.params.base.filename_prefix = prefix.clone();
                    *changed = true;
                }
            }),
        });
    });
}

/* ------------------------------------------------------------------ *
 * 5. LoRA 芯片与分区调度引擎
 * ------------------------------------------------------------------ */

fn lora_and_engine_drawer(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    let mut loras = state.multi_tab.params.base.loras.clone();
    let outcome = crate::screens::lora_chips::lora_chips(ui, cx, state, &mut loras);
    if outcome.changed {
        state.multi_tab.params.base.loras = loras;
        *changed = true;
    }
    if let Some(detail) = outcome.detail {
        crate::screens::lora_chips::open_selection_detail(state, ui.ctx(), &detail);
    }
    if state
        .multi_tab
        .params
        .base
        .loras
        .iter()
        .any(|l| l.active && l.strength >= 0.85)
    {
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(
                "提示：当前有 LoRA 强度 ≥ 0.85，画风类建议 0.30–0.60 以免过曝或面部异常",
            )
            .font(fonts::regular(11.5))
            .color(theme.warning()),
        );
    }

    ui.add_space(6.0);
    let sch = state.multi_tab.params.schedule.clone();
    let isolated_count = state
        .multi_tab
        .params
        .regions
        .iter()
        .filter(|r| r.enabled && r.kind == RegionKind::Character && !r.lora_name.trim().is_empty())
        .count();
    card(ui, theme, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("分区调度")
                    .font(fonts::bold(12.5))
                    .color(theme.text()),
            );
            let mode_text = if sch.refine_per_char_lora && isolated_count > 0 {
                format!("两步精修·实验（已隔离 {isolated_count} 个，可能降还原）")
            } else if sch.refine_per_char_lora {
                "两步精修已开（待选专属 LoRA）".to_owned()
            } else {
                "单步+负向隔离（推荐，高还原 ~31s）".to_owned()
            };
            ui.label(
                egui::RichText::new(mode_text)
                    .font(fonts::bold(11.5))
                    .color(if sch.refine_per_char_lora {
                        theme.warning()
                    } else {
                        theme.accent()
                    }),
            );
            muted_label(
                ui,
                theme,
                &format!(
                    "锁位 0–{:.0}% · 桥接 {:.2} · {}",
                    sch.region_end * 100.0,
                    sch.bridge_strength,
                    if sch.auto_full_bleed {
                        "全出血吸附"
                    } else {
                        "严格自由框"
                    }
                ),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Ghost,
                    ButtonSize::Sm,
                    if state.multi_tab.show_engine_drawer {
                        "收起"
                    } else {
                        "调节"
                    },
                    None,
                    true,
                )
                .clicked()
                {
                    state.multi_tab.show_engine_drawer = !state.multi_tab.show_engine_drawer;
                }
            });
        });

        if !state.multi_tab.show_engine_drawer {
            return;
        }
        ui.add_space(8.0);
        divider(ui, theme);
        ui.add_space(8.0);
        let gap = 14.0;
        let avail = ui.available_width();
        let half = ((avail - gap) * 0.5).max(150.0);
        let mut next_sch = sch;
        let mut local = false;
        ui.allocate_ui_with_layout(
            Vec2::new(avail, 62.0),
            Layout::left_to_right(Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(
                    Vec2::new(half, 62.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(half);
                        field(
                            ui,
                            theme,
                            &format!("分区锁位比例 {:.2}（双人推荐 0.65）", next_sch.region_end),
                            |ui| {
                                if f64_slider(
                                    ui,
                                    theme,
                                    &mut next_sch.region_end,
                                    0.20..=0.90,
                                    (half - 4.0).max(40.0),
                                ) {
                                    local = true;
                                }
                            },
                        );
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(half, 62.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(half);
                        field(
                            ui,
                            theme,
                            &format!(
                                "全局桥接强度 {:.2}（推荐 0.00，亲吻/拥抱也最纯净）",
                                next_sch.bridge_strength
                            ),
                            |ui| {
                                if f64_slider(
                                    ui,
                                    theme,
                                    &mut next_sch.bridge_strength,
                                    0.0..=0.60,
                                    (half - 4.0).max(40.0),
                                ) {
                                    local = true;
                                }
                            },
                        );
                    },
                );
            },
        );
        ui.add_space(6.0);
        if checkbox(
            ui,
            theme,
            &mut next_sch.auto_full_bleed,
            "自动全出血吸附（消除画布四周暗边/木头画框伪影，并排角色中心线柔和羽化）",
        )
        .changed()
        {
            local = true;
        }
        ui.add_space(6.0);
        if checkbox(
            ui,
            theme,
            &mut next_sch.refine_per_char_lora,
            "实验性两步精修（Pass 1 剔除角色 LoRA → Pass 2 人脸重绘；实测约 60s 且易退化为通用脸，默认建议关闭）",
        )
        .changed()
        {
            local = true;
        }
        if next_sch.refine_per_char_lora {
            ui.add_space(6.0);
            ui.allocate_ui_with_layout(
                Vec2::new(avail, 62.0),
                Layout::left_to_right(Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    ui.allocate_ui_with_layout(
                        Vec2::new(half, 62.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_width(half);
                            field(
                                ui,
                                theme,
                                &format!(
                                    "精修重绘幅度 denoise {:.2}（推荐 0.50）",
                                    next_sch.refine_denoise
                                ),
                                |ui| {
                                    if f64_slider(
                                        ui,
                                        theme,
                                        &mut next_sch.refine_denoise,
                                        0.25..=0.70,
                                        (half - 4.0).max(40.0),
                                    ) {
                                        local = true;
                                    }
                                },
                            );
                        },
                    );
                    ui.allocate_ui_with_layout(
                        Vec2::new(half, 62.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_width(half);
                            let eff_steps = (next_sch.refine_steps as f64
                                * next_sch.refine_denoise)
                                .round()
                                .max(1.0);
                            field(
                                ui,
                                theme,
                                &format!(
                                    "精修步数 {}（有效约 {:.0} 步，推荐 14）",
                                    next_sch.refine_steps, eff_steps
                                ),
                                |ui| {
                                    let mut st = next_sch.refine_steps as f32;
                                    if slider_f32(
                                        ui,
                                        theme,
                                        &mut st,
                                        8.0..=28.0,
                                        "",
                                        (half - 4.0).max(40.0),
                                    )
                                    .changed()
                                    {
                                        next_sch.refine_steps = st.round() as i64;
                                        local = true;
                                    }
                                },
                            );
                        },
                    );
                },
            );
            let isolated: Vec<String> = state
                .multi_tab
                .params
                .regions
                .iter()
                .filter(|r| {
                    r.enabled && r.kind == RegionKind::Character && !r.lora_name.trim().is_empty()
                })
                .map(|r| {
                    let short = r
                        .lora_name
                        .rsplit(['\\', '/'])
                        .next()
                        .unwrap_or(&r.lora_name);
                    format!("{}→{short}", r.name)
                })
                .collect();
            muted_label(
                ui,
                theme,
                &if isolated.is_empty() {
                    "提示：请在上方「图层编辑」为各角色选择「专属角色 LoRA」（从下方已添加的 LoRA 中选）".to_owned()
                } else {
                    format!(
                        "已隔离角色 LoRA（Pass 1 自动跳过）：{}",
                        isolated.join(" · ")
                    )
                },
            );
        }
        if local {
            next_sch.normalize();
            state.multi_tab.params.schedule = next_sch;
            *changed = true;
        }
    });
}

/* ------------------------------------------------------------------ *
 * 6. 反向提示词折叠抽屉
 * ------------------------------------------------------------------ */

fn negative_drawer(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    card(ui, theme, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("反向提示词")
                    .font(fonts::bold(12.5))
                    .color(theme.text()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Ghost,
                    ButtonSize::Sm,
                    if state.multi_tab.show_negative {
                        "收起"
                    } else {
                        "展开编辑"
                    },
                    None,
                    true,
                )
                .clicked()
                {
                    state.multi_tab.show_negative = !state.multi_tab.show_negative;
                }
            });
        });
        if state.multi_tab.show_negative {
            ui.add_space(6.0);
            let mut negative = state.multi_tab.params.base.negative_prompt.clone();
            let w = (ui.available_width() - 4.0).max(160.0);
            if crate::screens::prompt::prompt_field(
                ui,
                cx,
                state,
                crate::screens::prompt::PromptFieldKey::MultiNegative,
                &mut negative,
                "输入反向提示词",
                3,
                w,
            ) {
                state.multi_tab.params.base.negative_prompt = negative;
                *changed = true;
            }
        } else {
            let raw = state.multi_tab.params.base.negative_prompt.trim();
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(if raw.is_empty() {
                        "（空）".to_owned()
                    } else {
                        raw.replace(['\r', '\n'], " ")
                    })
                    .font(fonts::regular(11.5))
                    .color(theme.muted()),
                )
                .truncate(),
            );
        }
    });
}

/* ------------------------------------------------------------------ *
 * 弹窗：预设保存/改名 + 编译预览
 * ------------------------------------------------------------------ */

fn preset_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let Some(modal_kind) = state.multi_tab.preset_modal.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let title = match &modal_kind {
        PresetModal::Save => "保存多人工作流预设",
        PresetModal::Rename(_) => "预设改名",
    };
    let mut draft = state.multi_tab.preset_draft.clone();
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("multi-v2-preset-modal"),
        title,
        380.0,
        |ui, cx| {
            field(ui, &theme, "预设名称", |ui| {
                text_input(ui, &theme, &mut draft, "输入预设名称", 320.0);
            });
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Secondary, "取消", None, true).clicked() {
                    return Some(false);
                }
                if button(ui, cx, ButtonKind::Primary, "确定", None, true).clicked() {
                    return Some(true);
                }
                None
            })
        },
    );
    state.multi_tab.preset_draft = draft.clone();
    let action = result.flatten();
    let confirmed = action == Some(true) && !draft.trim().is_empty();
    if outcome.closed || action.is_some() {
        state.multi_tab.preset_modal = None;
    }
    if confirmed {
        let name = draft.trim().to_owned();
        let now_ms = crate::screens::notes::now_ms();
        match modal_kind {
            PresetModal::Save => {
                let snapshot = serde_json::to_value(&state.multi_tab.params).unwrap_or(Value::Null);
                let preset = Preset {
                    id: format!("preset-{now_ms}"),
                    name: name.clone(),
                    target: "multi".to_owned(),
                    snapshot,
                    created_at: now_ms,
                    updated_at: now_ms,
                };
                state.multi_tab.selected_preset = preset.id.clone();
                state.default_tab.presets.push(preset);
                state.multi_tab.flash(format!("已保存预设「{name}」"), now);
            }
            PresetModal::Rename(id) => {
                if let Some(p) = state.default_tab.presets.iter_mut().find(|p| p.id == id) {
                    p.name = name.clone();
                    p.updated_at = now_ms;
                }
                state.multi_tab.flash(format!("已改名「{name}」"), now);
            }
        }
        state.persist_presets();
    }
}

fn compiled_preview_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let preview = core::compile_multi_preview(&state.multi_tab.params);
    let sch = &state.multi_tab.params.schedule;
    let (outcome, close_btn) = modal(
        ctx,
        cx,
        Id::unique("multi-v2-preview-modal"),
        "编译提示词预览（实际下发给 SDXL 分区节点）",
        (ctx.content_rect().width() - 80.0).clamp(480.0, 760.0),
        |ui, cx| {
            egui::ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 220.0).clamp(240.0, 520.0))
                .show(ui, |ui| {
                    let isolated_info: Vec<String> = state
                        .multi_tab
                        .params
                        .regions
                        .iter()
                        .filter(|r| {
                            r.enabled
                                && r.kind == RegionKind::Character
                                && !r.lora_name.trim().is_empty()
                        })
                        .map(|r| {
                            let short = r
                                .lora_name
                                .rsplit(['\\', '/'])
                                .next()
                                .unwrap_or(&r.lora_name);
                            format!("{}→{short}({:.2})", r.name, r.lora_strength)
                        })
                        .collect();
                    let mode_banner = if sch.refine_per_char_lora && !isolated_info.is_empty() {
                        let eff = (sch.refine_steps as f64 * sch.refine_denoise)
                            .round()
                            .max(1.0);
                        format!(
                            "当前模式：两步精修（实验，denoise {:.2} / {} 步，有效约 {:.0} 步；Pass 1 已剔除角色 LoRA）· 隔离：{}",
                            sch.refine_denoise,
                            sch.refine_steps,
                            eff,
                            isolated_info.join(" · ")
                        )
                    } else {
                        "当前模式：单步 + Pass 1 分区负向隔离（推荐：角色 LoRA 建议 0.65，约 31 s，高还原零串耳）".to_owned()
                    };
                    ui.label(
                        egui::RichText::new(mode_banner)
                            .font(fonts::bold(11.8))
                            .color(if sch.refine_per_char_lora {
                                theme.warning()
                            } else {
                                theme.accent()
                            }),
                    );
                    ui.add_space(4.0);
                    muted_label(
                        ui,
                        &theme,
                        &format!(
                            "前段 0–{:.0}%：分区独立锁位（已自动剥离人数词） · 后段 {:.0}–100%：仅用共享词统一光影（零串味）",
                            sch.region_end * 100.0,
                            sch.region_end * 100.0
                        ),
                    );
                    ui.add_space(8.0);
                    preview_block(ui, &theme, "共享场景 / 后段精修", &preview.global_text);
                    if !preview.background_text.is_empty() {
                        ui.add_space(6.0);
                        preview_block(ui, &theme, "互补背景遮罩", &preview.background_text);
                    }
                    for (name, kind, text) in &preview.regions {
                        ui.add_space(6.0);
                        preview_block(
                            ui,
                            &theme,
                            &format!("{}分区 · {name}", kind.label_zh()),
                            text,
                        );
                    }
                });
            ui.add_space(8.0);
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Primary, "关闭", None, true).clicked() {
                    return Some(true);
                }
                None
            })
        },
    );
    if outcome.closed || close_btn.flatten() == Some(true) {
        state.multi_tab.show_preview_modal = false;
    }
}

fn preview_block(ui: &mut Ui, theme: &Theme, title: &str, text: &str) {
    card(ui, theme, |ui| {
        ui.label(
            egui::RichText::new(title)
                .font(fonts::bold(12.0))
                .color(theme.accent()),
        );
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new(if text.trim().is_empty() {
                "（空）"
            } else {
                text
            })
            .font(fonts::regular(12.0))
            .color(theme.text()),
        );
    });
}

fn smart_lint_banner(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    let issues = core::multi_lint_issues(&state.multi_tab.params);
    if issues.is_empty() {
        return;
    }
    let mut fix_all = false;
    let mut fix_schedule = false;
    let mut fix_lora_iso = false;
    let mut fix_refine = false;
    let mut fix_char_strength = false;
    let mut fix_conflicts = false;
    let mut fix_props = false;
    let mut fix_bg = false;
    let mut fix_aspect = false;
    let mut fix_shot = false;
    let mut fix_prose = false;
    let mut fix_expr = false;
    ui.add_space(8.0);
    egui::Frame::new()
        .fill(theme.warning_soft())
        .stroke(Stroke::new(1.0, theme.warning()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "检测到 {} 项易导致「不听话」的设置",
                        issues.len()
                    ))
                    .font(fonts::bold(11.8))
                    .color(theme.warning()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Primary,
                        ButtonSize::Sm,
                        "一键按实测优化",
                        None,
                        true,
                    )
                    .clicked()
                    {
                        fix_all = true;
                    }
                });
            });
            ui.add_space(4.0);
            for issue in &issues {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                    ui.label(
                        egui::RichText::new(format!("• {}", issue.message))
                            .font(fonts::regular(11.8))
                            .color(theme.text()),
                    );
                    match issue.kind {
                        core::MultiLintKind::BridgeNonZero
                        | core::MultiLintKind::RegionEndLow
                        | core::MultiLintKind::RegionEndTooHigh
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "锁位0.65 / 桥接0",
                                None,
                                true,
                            )
                            .clicked() =>
                        {
                            fix_schedule = true;
                        }
                        core::MultiLintKind::RefineStepsTooLow
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "改为 14步/0.50",
                                None,
                                true,
                            )
                            .clicked() =>
                        {
                            fix_refine = true;
                        }
                        core::MultiLintKind::CharLoraStrengthHigh
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "角色LoRA降为0.80",
                                None,
                                true,
                            )
                            .clicked() =>
                        {
                            fix_char_strength = true;
                        }
                        core::MultiLintKind::TwoPassLowersLikeness
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "切回单步高还原(0.65)",
                                None,
                                true,
                            )
                            .clicked() =>
                        {
                            fix_lora_iso = true;
                        }
                        core::MultiLintKind::GlobalMultiLoraWithoutIsolation
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "高权重LoRA降为0.65",
                                None,
                                true,
                            )
                            .clicked() =>
                        {
                            fix_lora_iso = true;
                        }
                        core::MultiLintKind::SoloInMulti | core::MultiLintKind::CountInRegion
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "一键清理冲突词",
                                None,
                                true,
                            )
                            .clicked() =>
                        {
                            fix_conflicts = true;
                        }
                        core::MultiLintKind::ContradictingExpression
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "清理冲突表情",
                                None,
                                true,
                            )
                            .clicked() =>
                        {
                            fix_expr = true;
                        }
                        core::MultiLintKind::ShotPoseMismatch
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "改为 cowboy shot",
                                None,
                                true,
                            )
                            .clicked() =>
                        {
                            fix_shot = true;
                        }
                        core::MultiLintKind::ProseInAction
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "转为标准标签",
                                None,
                                true,
                            )
                            .clicked() =>
                        {
                            fix_prose = true;
                        }
                        core::MultiLintKind::PropOverlapsChars
                        | core::MultiLintKind::CrushedCharBox
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "恢复画框并规整道具",
                                None,
                                true,
                            )
                            .clicked() =>
                        {
                            fix_props = true;
                        }
                        core::MultiLintKind::InjectedBlanketBg
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "替换为清爽室内背景",
                                None,
                                true,
                            )
                            .clicked() =>
                        {
                            fix_bg = true;
                        }
                        core::MultiLintKind::TallAspectForMulti
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "切至 4:3 画幅",
                                None,
                                true,
                            )
                            .clicked() =>
                        {
                            fix_aspect = true;
                        }
                        _ => {}
                    }
                });
            }
        });
    if fix_all {
        core::fix_all_lint_issues(&mut state.multi_tab.params);
        *changed = true;
    } else {
        if fix_schedule {
            core::apply_recommended_schedule(&mut state.multi_tab.params);
            *changed = true;
        }
        if fix_lora_iso {
            state.multi_tab.params.schedule.refine_per_char_lora = false;
            for l in &mut state.multi_tab.params.base.loras {
                if l.active && l.strength >= 0.78 {
                    l.strength = 0.65;
                    l.clip_strength = 0.65;
                }
            }
            *changed = true;
        }
        if fix_refine {
            state.multi_tab.params.schedule.refine_steps = 14;
            if state.multi_tab.params.schedule.refine_denoise < 0.50 {
                state.multi_tab.params.schedule.refine_denoise = 0.50;
            }
            state.multi_tab.show_engine_drawer = true;
            *changed = true;
        }
        if fix_char_strength {
            for r in &mut state.multi_tab.params.regions {
                if r.enabled
                    && r.kind == RegionKind::Character
                    && !r.lora_name.trim().is_empty()
                    && r.lora_strength >= 0.90
                {
                    r.lora_strength = 0.80;
                }
            }
            *changed = true;
        }
        if fix_conflicts {
            core::clean_region_conflict_tags(&mut state.multi_tab.params);
            *changed = true;
        }
        if fix_expr {
            core::clean_contradicting_expressions(&mut state.multi_tab.params);
            *changed = true;
        }
        if fix_shot {
            core::fix_shot_for_pose(&mut state.multi_tab.params);
            *changed = true;
        }
        if fix_prose {
            core::normalize_prose_action_tags(&mut state.multi_tab.params);
            *changed = true;
        }
        if fix_props {
            core::lift_chars_above_bottom_props(&mut state.multi_tab.params);
            *changed = true;
        }
        if fix_bg {
            state.multi_tab.params.schedule.background_prompt = core::CLEAN_ROOM_BG.to_owned();
            *changed = true;
        }
        if fix_aspect {
            let ratio = xyz_core::resolution::ratio_for_moss_aspect("4:3");
            let res = state
                .multi_tab
                .params
                .base
                .resolution
                .get_or_insert_with(Default::default);
            res.aspect_ratio = ratio.to_owned();
            state.multi_tab.params.sync_resolution_canvas();
            *changed = true;
        }
    }
}

fn quick_build_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let theme = cx.theme.clone();
    let mut cfg = state.multi_tab.quick_cfg.clone();
    let modal_w = (ctx.content_rect().width() - 80.0).clamp(560.0, 820.0);
    let body_max_h = (ctx.content_rect().height() - 230.0).clamp(300.0, 560.0);
    let mut apply_now = false;
    let mut close_now = false;

    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("multi-v2-quick-modal"),
        "从零一键填充工作台（保留画风与 LoRA）",
        modal_w,
        |ui, cx| {
            let outer_w = ui.available_width().max(280.0);
            egui::ScrollArea::vertical()
                .id_salt("multi-v2-quick-scroll")
                .max_height(body_max_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let content_w = (outer_w - 14.0).max(260.0);
                    ui.set_width(content_w);

                    // 1. 人数组合
                    ui.label(
                        egui::RichText::new("1. 人数组合")
                            .font(fonts::bold(12.2))
                            .color(theme.accent()),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        for cast in core::QuickCast::ALL {
                            if button_sized(
                                ui,
                                cx,
                                if cfg.cast == cast {
                                    ButtonKind::Primary
                                } else {
                                    ButtonKind::Secondary
                                },
                                ButtonSize::Sm,
                                cast.label_zh(),
                                None,
                                true,
                            )
                            .clicked()
                            {
                                cfg.cast = cast;
                            }
                        }
                    });

                    // 2. 互动 / 姿势
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("2. 互动关系（自动填入左右朝向与推荐桥接/羽化）")
                            .font(fonts::bold(12.2))
                            .color(theme.accent()),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        for (idx, (label, tag, _, _, bridge, _)) in
                            core::QUICK_INTERACTIONS.iter().enumerate()
                        {
                            if button_sized(
                                ui,
                                cx,
                                if cfg.interaction_idx == idx {
                                    ButtonKind::Primary
                                } else {
                                    ButtonKind::Secondary
                                },
                                ButtonSize::Sm,
                                label,
                                None,
                                true,
                            )
                            .on_hover_text(format!("{tag}\n推荐桥接强度：{bridge:.2}"))
                            .clicked()
                            {
                                cfg.interaction_idx = idx;
                            }
                        }
                    });

                    // 3. 景别 / 机位 / 光影
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("3. 景别")
                            .font(fonts::bold(12.2))
                            .color(theme.accent()),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        for (idx, (label, tag)) in core::QUICK_SHOTS.iter().enumerate() {
                            if button_sized(
                                ui,
                                cx,
                                if cfg.shot_idx == idx {
                                    ButtonKind::Primary
                                } else {
                                    ButtonKind::Secondary
                                },
                                ButtonSize::Sm,
                                label,
                                None,
                                true,
                            )
                            .on_hover_text(*tag)
                            .clicked()
                            {
                                cfg.shot_idx = idx;
                            }
                        }
                    });

                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("4. 机位视角")
                            .font(fonts::bold(12.2))
                            .color(theme.accent()),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        for (idx, (label, tag)) in core::QUICK_ANGLES.iter().enumerate() {
                            if button_sized(
                                ui,
                                cx,
                                if cfg.angle_idx == idx {
                                    ButtonKind::Primary
                                } else {
                                    ButtonKind::Secondary
                                },
                                ButtonSize::Sm,
                                label,
                                None,
                                true,
                            )
                            .on_hover_text(*tag)
                            .clicked()
                            {
                                cfg.angle_idx = idx;
                            }
                        }
                    });

                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("5. 光影时间")
                            .font(fonts::bold(12.2))
                            .color(theme.accent()),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        for (idx, (label, tag)) in core::QUICK_LIGHTINGS.iter().enumerate() {
                            if button_sized(
                                ui,
                                cx,
                                if cfg.lighting_idx == idx {
                                    ButtonKind::Primary
                                } else {
                                    ButtonKind::Secondary
                                },
                                ButtonSize::Sm,
                                label,
                                None,
                                true,
                            )
                            .on_hover_text(*tag)
                            .clicked()
                            {
                                cfg.lighting_idx = idx;
                            }
                        }
                    });

                    // 6. 背景环境 + 自定义背景
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("6. 背景环境（16 套常用 + 支持自定义输入）")
                            .font(fonts::bold(12.2))
                            .color(theme.accent()),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        for (idx, (label, tag)) in core::QUICK_BACKGROUNDS.iter().enumerate() {
                            if button_sized(
                                ui,
                                cx,
                                if cfg.background_idx == idx
                                    && cfg.custom_background.trim().is_empty()
                                {
                                    ButtonKind::Primary
                                } else {
                                    ButtonKind::Secondary
                                },
                                ButtonSize::Sm,
                                label,
                                None,
                                true,
                            )
                            .on_hover_text(*tag)
                            .clicked()
                            {
                                cfg.background_idx = idx;
                                cfg.custom_background.clear();
                            }
                        }
                    });
                    ui.add_space(4.0);
                    text_input(
                        ui,
                        &theme,
                        &mut cfg.custom_background,
                        "自定义背景（留空则使用上面选中的背景预设，如：cozy bedroom, moonlight）",
                        (content_w - 24.0).max(160.0),
                    );

                    // 7. 可选底部道具框
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("7. 可选前景道具（自动抬高角色框底边避让）")
                            .font(fonts::bold(12.2))
                            .color(theme.accent()),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        for (idx, (label, tag)) in core::QUICK_PROPS.iter().enumerate() {
                            if button_sized(
                                ui,
                                cx,
                                if cfg.prop_idx == idx {
                                    ButtonKind::Primary
                                } else {
                                    ButtonKind::Secondary
                                },
                                ButtonSize::Sm,
                                label,
                                None,
                                true,
                            )
                            .on_hover_text(*tag)
                            .clicked()
                            {
                                cfg.prop_idx = idx;
                            }
                        }
                    });

                    // 保留策略
                    ui.add_space(10.0);
                    divider(ui, &theme);
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(14.0, 6.0);
                        checkbox(
                            ui,
                            &theme,
                            &mut cfg.keep_existing_features,
                            "保留已有角色外貌特征（自动清除 solo 冲突）",
                        );
                        checkbox(
                            ui,
                            &theme,
                            &mut cfg.fill_sample_features,
                            "新/空角色填入示例外貌",
                        );
                        checkbox(ui, &theme, &mut cfg.sync_aspect, "同步推荐画幅比例");
                    });

                    // 摘要预览
                    ui.add_space(8.0);
                    let (inter_lbl, inter_tag, _, _, bridge, feather) = core::QUICK_INTERACTIONS
                        [cfg.interaction_idx.min(core::QUICK_INTERACTIONS.len() - 1)];
                    let (shot_lbl, shot_tag) =
                        core::QUICK_SHOTS[cfg.shot_idx.min(core::QUICK_SHOTS.len() - 1)];
                    let (_, angle_tag) =
                        core::QUICK_ANGLES[cfg.angle_idx.min(core::QUICK_ANGLES.len() - 1)];
                    let (_, light_tag) =
                        core::QUICK_LIGHTINGS[cfg.lighting_idx.min(core::QUICK_LIGHTINGS.len() - 1)];
                    let (bg_lbl, _) = core::QUICK_BACKGROUNDS
                        [cfg.background_idx.min(core::QUICK_BACKGROUNDS.len() - 1)];
                    let (prop_lbl, _) =
                        core::QUICK_PROPS[cfg.prop_idx.min(core::QUICK_PROPS.len() - 1)];
                    let preview_summary = core::join_non_empty(&[
                        cfg.cast.summary_count_tags(),
                        inter_tag,
                        shot_tag,
                        angle_tag,
                        light_tag,
                    ]);
                    egui::Frame::new()
                        .fill(theme.accent_soft())
                        .stroke(Stroke::new(1.0, theme.accent()))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width((content_w - 26.0).max(160.0));
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(format!(
                                        "将生成：{} · {} · {} · {} · 道具：{}\n推荐画幅 {} · 桥接 {:.2} · 羽化 {} px\n共享场景：{preview_summary}",
                                        cfg.cast.label_zh(),
                                        inter_lbl,
                                        shot_lbl,
                                        if cfg.custom_background.trim().is_empty() {
                                            bg_lbl
                                        } else {
                                            "自定义背景"
                                        },
                                        prop_lbl,
                                        if cfg.sync_aspect {
                                            cfg.cast.suggested_aspect()
                                        } else {
                                            "保持当前"
                                        },
                                        if cfg.cast.count() == 1 { 0.0 } else { bridge },
                                        if cfg.cast.count() == 1 { 0 } else { feather },
                                    ))
                                    .font(fonts::regular(11.8))
                                    .color(theme.text()),
                                )
                                .wrap(),
                            );
                        });
                });

            ui.add_space(10.0);
            divider(ui, &theme);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                muted_label(ui, &theme, "填充后仍可自由改衣服、发色或拖拽画框");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if button(
                        ui,
                        cx,
                        ButtonKind::Primary,
                        "一键填充到工作台",
                        Some("Sparkles"),
                        true,
                    )
                    .clicked()
                    {
                        apply_now = true;
                    }
                    if button(ui, cx, ButtonKind::Secondary, "取消", None, true).clicked() {
                        close_now = true;
                    }
                });
            });
            None::<()>
        },
    );

    state.multi_tab.quick_cfg = cfg.clone();
    if apply_now {
        core::apply_quick_build(&mut state.multi_tab.params, &cfg);
        ensure_valid_selection(state);
        state.persist_multi_params();
        let (inter_lbl, _, _, _, _, _) =
            core::QUICK_INTERACTIONS[cfg.interaction_idx.min(core::QUICK_INTERACTIONS.len() - 1)];
        let (bg_lbl, _) =
            core::QUICK_BACKGROUNDS[cfg.background_idx.min(core::QUICK_BACKGROUNDS.len() - 1)];
        state.multi_tab.flash(
            format!(
                "已一键填充：{} · {} · {}（{}×{}，已保留画风与 LoRA）",
                cfg.cast.label_zh(),
                inter_lbl,
                bg_lbl,
                state.multi_tab.params.canvas_width,
                state.multi_tab.params.canvas_height
            ),
            now,
        );
        state.multi_tab.show_quick_modal = false;
    } else if outcome.closed || close_now {
        state.multi_tab.show_quick_modal = false;
    }
}

/* ------------------------------------------------------------------ *
 * 内嵌使用规则弹窗（单一事实源：docs/MULTI_WORKFLOW_GUIDE.md）
 * ------------------------------------------------------------------ */

const MULTI_GUIDE_MD: &str = include_str!("../../../../docs/MULTI_WORKFLOW_GUIDE.md");

fn strip_md_inline(raw: &str) -> String {
    raw.replace("<br>", "\n")
        .replace("**", "")
        .replace('`', "")
        .trim()
        .to_owned()
}

fn guide_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let modal_w = (ctx.content_rect().width() - 80.0).clamp(560.0, 920.0);
    let max_h = (ctx.content_rect().height() - 200.0).clamp(320.0, 620.0);
    let (outcome, close_btn) = modal(
        ctx,
        cx,
        Id::unique("multi-v2-guide-modal"),
        "多人工作流 v2 使用规则（速查手册）",
        modal_w,
        |ui, cx| {
            let mut close_clicked = false;
            egui::ScrollArea::vertical()
                .id_salt("multi-v2-guide-scroll")
                .auto_shrink([false, false])
                .max_height(max_h)
                .show(ui, |ui| {
                    let content_w = (ui.available_width() - 16.0).max(200.0);
                    ui.set_width(content_w);
                    render_guide_markdown(ui, &theme, MULTI_GUIDE_MD, content_w);
                    ui.add_space(10.0);
                });
            ui.add_space(10.0);
            divider(ui, &theme);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                muted_label(ui, &theme, "源文件：docs/MULTI_WORKFLOW_GUIDE.md");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, cx, ButtonKind::Primary, "关闭", None, true).clicked() {
                        close_clicked = true;
                    }
                });
            });
            if close_clicked {
                Some(true)
            } else {
                None
            }
        },
    );
    if outcome.closed || close_btn.flatten() == Some(true) {
        state.multi_tab.show_guide_modal = false;
    }
}

fn render_guide_markdown(ui: &mut Ui, theme: &Theme, md: &str, content_w: f32) {
    let lines: Vec<&str> = md.lines().collect();
    let mut i = 0;
    let mut skipped_top_h1 = false;
    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed.is_empty() {
            ui.add_space(4.0);
            i += 1;
            continue;
        }
        if trimmed == "---" {
            ui.add_space(6.0);
            divider(ui, theme);
            ui.add_space(6.0);
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("# ") {
            // 弹窗标题栏已显示主标题，跳过文档首行重复 H1
            if !skipped_top_h1 {
                skipped_top_h1 = true;
                i += 1;
                continue;
            }
            ui.label(
                egui::RichText::new(strip_md_inline(rest))
                    .font(fonts::bold(16.0))
                    .color(theme.text()),
            );
            ui.add_space(4.0);
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("## ") {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(strip_md_inline(rest))
                    .font(fonts::bold(14.5))
                    .color(theme.accent()),
            );
            ui.add_space(4.0);
            i += 1;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("### ") {
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(strip_md_inline(rest))
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            ui.add_space(2.0);
            i += 1;
            continue;
        }
        if trimmed.starts_with('>') {
            let mut quote_lines = Vec::new();
            while i < lines.len() && lines[i].trim().starts_with('>') {
                quote_lines.push(strip_md_inline(
                    lines[i].trim().trim_start_matches('>').trim(),
                ));
                i += 1;
            }
            egui::Frame::new()
                .fill(theme.accent_soft())
                .stroke(Stroke::new(1.0, theme.accent()))
                .corner_radius(8)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width((content_w - 26.0).max(160.0));
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(quote_lines.join("\n"))
                                .font(fonts::regular(12.2))
                                .color(theme.text()),
                        )
                        .wrap(),
                    );
                });
            ui.add_space(6.0);
            continue;
        }
        if trimmed.starts_with('|') {
            let mut rows: Vec<Vec<String>> = Vec::new();
            while i < lines.len() && lines[i].trim().starts_with('|') {
                let row_line = lines[i].trim();
                let cells: Vec<String> = row_line
                    .trim_matches('|')
                    .split('|')
                    .map(strip_md_inline)
                    .collect();
                let is_sep = cells
                    .iter()
                    .all(|c| !c.is_empty() && c.chars().all(|ch| ch == '-' || ch == ':'));
                if !is_sep {
                    rows.push(cells);
                }
                i += 1;
            }
            if !rows.is_empty() {
                render_guide_table(ui, theme, &rows, content_w);
                ui.add_space(6.0);
            }
            continue;
        }
        // 有序列表项标题加粗高亮
        let is_numbered = trimmed
            .split_once(". ")
            .is_some_and(|(num, _)| !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()));
        if let Some(rest) = trimmed.strip_prefix("- ") {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(format!("•  {}", strip_md_inline(rest)))
                        .font(fonts::regular(12.2))
                        .color(theme.text()),
                )
                .wrap(),
            );
        } else if is_numbered {
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    egui::RichText::new(strip_md_inline(trimmed))
                        .font(fonts::bold(12.5))
                        .color(theme.text()),
                )
                .wrap(),
            );
        } else {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(strip_md_inline(trimmed))
                        .font(fonts::regular(12.2))
                        .color(theme.text()),
                )
                .wrap(),
            );
        }
        i += 1;
    }
}

/// 精确预排版渲染 Markdown 表格：逐格 layout 测量真实换行高度，杜绝 egui::Grid 行重叠。
fn render_guide_table(ui: &mut Ui, theme: &Theme, rows: &[Vec<String>], content_w: f32) {
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(1);
    let inner_w = (content_w - 2.0).max(200.0);
    let pad_x = 10.0_f32;
    let pad_y = 8.0_f32;
    // 列宽按表头/内容自然比例分配（4 列表给示例列略宽，2 列表按 34%/66%）
    let weights: Vec<f32> = match cols {
        2 => vec![0.34, 0.66],
        3 => vec![0.24, 0.20, 0.56],
        4 => vec![0.21, 0.26, 0.23, 0.30],
        _ => vec![1.0 / cols as f32; cols],
    };
    let col_widths: Vec<f32> = weights.iter().map(|w| (inner_w * w).floor()).collect();
    let total_w: f32 = col_widths.iter().sum();

    // 预计算每一行所有单元格 galley 与行高
    let mut laid_rows: Vec<(Vec<std::sync::Arc<egui::Galley>>, f32)> =
        Vec::with_capacity(rows.len());
    for (r_idx, row) in rows.iter().enumerate() {
        let font = if r_idx == 0 {
            fonts::bold(12.0)
        } else {
            fonts::regular(11.8)
        };
        let color = if r_idx == 0 {
            theme.accent()
        } else {
            theme.text()
        };
        let mut galleys = Vec::with_capacity(cols);
        let mut max_h = 0.0_f32;
        for (c_idx, &cw) in col_widths.iter().enumerate() {
            let text = row.get(c_idx).map(String::as_str).unwrap_or("");
            let wrap_w = (cw - pad_x * 2.0).max(40.0);
            let galley = ui
                .painter()
                .layout(text.to_owned(), font.clone(), color, wrap_w);
            max_h = max_h.max(galley.size().y);
            galleys.push(galley);
        }
        laid_rows.push((galleys, max_h + pad_y * 2.0));
    }
    let total_h: f32 = laid_rows.iter().map(|(_, h)| *h).sum();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, total_h), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, theme.surface_alt());

    let mut y = rect.top();
    for (r_idx, (galleys, rh)) in laid_rows.into_iter().enumerate() {
        let row_rect = Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(total_w, rh));
        if r_idx == 0 {
            painter.rect_filled(
                row_rect,
                egui::CornerRadius {
                    nw: 8,
                    ne: 8,
                    sw: 0,
                    se: 0,
                },
                with_alpha(theme.accent(), 0.12),
            );
        } else if r_idx % 2 == 0 {
            painter.rect_filled(row_rect, 0.0, with_alpha(theme.text(), 0.035));
        }
        if r_idx > 0 {
            painter.line_segment(
                [row_rect.left_top(), row_rect.right_top()],
                Stroke::new(1.0, theme.border()),
            );
        }
        let mut x = rect.left();
        for (galley, &cw) in galleys.into_iter().zip(col_widths.iter()) {
            painter.galley(Pos2::new(x + pad_x, y + pad_y), galley, theme.text());
            x += cw;
        }
        y += rh;
    }
    painter.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, theme.border()),
        StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_job_meta_reflects_params() {
        let mut params = MultiGenerationParams::default();
        params.base.width = 1152;
        params.base.height = 864;
        params.base.steps = 20;
        params.base.seed = 42.0;
        params.base.randomize_seed = false;
        let meta = multi_job_meta(&params);
        assert_eq!(meta.label, "多人工作流");
        assert_eq!(meta.width, 1152);
        assert_eq!(meta.height, 864);
        assert_eq!(meta.steps, 20);
        assert_eq!(meta.seed, 42);
    }

    #[test]
    fn hit_test_prefers_selected_resize_handle_and_smaller_box() {
        let stage = Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 300.0));
        let regions = vec![
            MultiRegion {
                id: "big".into(),
                kind: RegionKind::Background,
                name: "BG".into(),
                prompt: String::new(),
                action: String::new(),
                bbox: [0.0, 0.0, 1.0, 1.0],
                weight: 1.0,
                feather: 0,
                color: "#64748b".into(),
                enabled: true,
                lora_name: String::new(),
                lora_strength: 0.85,
            },
            MultiRegion {
                id: "char".into(),
                kind: RegionKind::Character,
                name: "C1".into(),
                prompt: String::new(),
                action: String::new(),
                bbox: [0.1, 0.1, 0.9, 0.5],
                weight: 1.0,
                feather: 48,
                color: "#e17055".into(),
                enabled: true,
                lora_name: String::new(),
                lora_strength: 0.85,
            },
        ];
        // 点在角色框内部应命中角色而非大背景
        let hit = hit_test_regions(stage, &regions, "char", Pos2::new(100.0, 150.0));
        assert_eq!(hit, Some(("char".into(), BoxHandle::Move)));
        // 点在选中框右下角应命中 Se 手柄
        let handle_hit = hit_test_regions(stage, &regions, "char", Pos2::new(200.0, 270.0));
        assert_eq!(handle_hit, Some(("char".into(), BoxHandle::Se)));
    }

    #[test]
    fn preset_button_label_strips_nsfw_suffix_and_tooltip_keeps_full_label() {
        assert_eq!(preset_button_label("男女传教士（NSFW）"), "男女传教士");
        assert_eq!(preset_button_label("咖啡馆双人对坐"), "咖啡馆双人对坐");
        let presets = xyz_core::multi::parse_multi_layout_presets(
            xyz_core::multi::DEFAULT_MULTI_LAYOUT_PRESETS_JSON,
        );
        let nsfw = presets
            .iter()
            .find(|p| p.label == "男女传教士（NSFW）")
            .expect("missing NSFW preset");
        let tip = preset_tooltip(nsfw);
        assert!(tip.contains("男女传教士（NSFW）"));
        assert!(tip.contains("NSFW 成人向模板"));
        let sfw = presets
            .iter()
            .find(|p| !p.label.ends_with("（NSFW）"))
            .expect("missing SFW preset");
        assert!(!preset_tooltip(sfw).contains("NSFW 成人向模板"));
    }
}
