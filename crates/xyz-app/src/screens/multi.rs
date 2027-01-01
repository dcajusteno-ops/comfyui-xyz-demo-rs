//! 多人工作流页签（S3.67 从头重写版 · 极简 MOSS 式分层构图 + 全出血无缝分区）。
//!
//! 参数仍存 `comfyui_multi_params`（与旧存档 / XYZ / 预设 100% 兼容）；
//! 后端 `build_multi_prompt` 自动把 `style_prefix + global + full_bg` 烘焙进每个分区并扩展为
//! 无缝全出血 Mask，彻底消除四周暗边导致的画框伪影与漏人。

use std::path::Path;
use std::time::SystemTime;

use egui::{
    Align, Align2, Color32, Context, Id, Layout, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use serde_json::Value;
use xyz_core::multi::{
    self as core, MaskHandle, MultiCharacter, MultiCharacterMask, MultiGenerationParams,
    MultiLayoutPreset,
};
use xyz_core::workflow::{compute_full_bleed_partitions, resolve_seed};
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, button_sized_w, checkbox, checkbox_field, divider, ellipsize, field,
    modal, modal_actions, muted_label, number_input, rounded_rect, select, slider_f32, text_input,
    text_width, ButtonKind, ButtonSize, UiCtx,
};

use crate::generation::JobMeta;
use crate::screens::default::{Preset, PresetModal, PATH_PRESETS};
use crate::screens::resolution_selector;
use crate::screens::text::parse_hex_color;
use crate::state::AppState;

pub const MULTI_PARAMS_KEY: &str = "comfyui_multi_params";

#[derive(Debug, Clone, PartialEq)]
pub enum DragMode {
    Move,
    Handle(MaskHandle),
}

#[derive(Clone)]
pub struct CanvasDrag {
    pub id: String,
    pub mode: DragMode,
    pub start_pointer: Pos2,
    pub start_mask: MultiCharacterMask,
    pub rect_size: Vec2,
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
    pub show_coords: bool,
    pub show_negative: bool,
}

impl Default for MultiTabState {
    fn default() -> Self {
        let params = MultiGenerationParams::default();
        let selected_id = params
            .characters
            .iter()
            .find(|c| c.enabled && !is_full_canvas_bg(c))
            .map(|c| c.id.clone())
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
            show_coords: false,
            show_negative: false,
        }
    }
}

impl MultiTabState {
    pub fn flash(&mut self, text: impl Into<String>, now: f64) {
        self.status = text.into();
        self.status_until = now + 3.2;
    }

    /// 从 `data/multi_layout_presets.json` 热加载构图模板。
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

fn is_full_canvas_bg(c: &MultiCharacter) -> bool {
    core::normalize_layer_kind(&c.kind) == core::LAYER_KIND_BACKGROUND
        && c.mask.x <= 0.001
        && c.mask.y <= 0.001
        && c.mask.width >= 0.999
        && c.mask.height >= 0.999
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

pub fn mask_rect(canvas: Rect, mask: &MultiCharacterMask) -> Rect {
    Rect::from_min_size(
        Pos2::new(
            canvas.left() + mask.x as f32 * canvas.width(),
            canvas.top() + mask.y as f32 * canvas.height(),
        ),
        Vec2::new(
            mask.width as f32 * canvas.width(),
            mask.height as f32 * canvas.height(),
        ),
    )
}

pub fn handle_pos(rect: Rect, handle: MaskHandle) -> Pos2 {
    match handle {
        MaskHandle::Nw => rect.left_top(),
        MaskHandle::Ne => rect.right_top(),
        MaskHandle::Sw => rect.left_bottom(),
        MaskHandle::Se => rect.right_bottom(),
    }
}

pub fn hit_test(
    canvas: Rect,
    characters: &[MultiCharacter],
    pos: Pos2,
) -> Option<(String, DragMode)> {
    let mut visible: Vec<&MultiCharacter> = characters.iter().filter(|c| c.enabled).collect();
    visible.sort_by_key(|c| core::layer_kind_order(&c.kind));
    for character in visible.into_iter().rev() {
        let rect = mask_rect(canvas, &character.mask);
        for handle in [
            MaskHandle::Nw,
            MaskHandle::Ne,
            MaskHandle::Sw,
            MaskHandle::Se,
        ] {
            if (pos - handle_pos(rect, handle)).length() <= 8.0 {
                return Some((character.id.clone(), DragMode::Handle(handle)));
            }
        }
        if rect.contains(pos) {
            return Some((character.id.clone(), DragMode::Move));
        }
    }
    None
}

pub fn apply_drag(
    start_mask: &MultiCharacterMask,
    mode: &DragMode,
    delta: Vec2,
    rect_size: Vec2,
) -> MultiCharacterMask {
    let dx = (delta.x / rect_size.x.max(1.0)) as f64;
    let dy = (delta.y / rect_size.y.max(1.0)) as f64;
    let next = match mode {
        DragMode::Move => core::move_mask_rect(start_mask, dx, dy),
        DragMode::Handle(handle) => core::resize_mask_rect(start_mask, *handle, dx, dy),
    };
    core::round_canvas_mask(&next)
}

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

fn card(ui: &mut Ui, theme: &Theme, body: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        });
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
        *value = (v as f64 * 1000.0).round() / 1000.0;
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
        [width, 32.0],
        egui::DragValue::new(value)
            .range(range)
            .speed(speed)
            .fixed_decimals(decimals)
            .update_while_editing(false),
    )
    .changed()
}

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
            if let Ok(mut parsed) =
                serde_json::from_value::<MultiGenerationParams>(preset.snapshot.clone())
            {
                parsed.ensure_resolution();
                state.multi_tab.params = parsed;
                ensure_valid_selection(state);
                state.persist_multi_params();
                state
                    .multi_tab
                    .flash(format!("已应用预设「{}」", preset.name), now);
            } else {
                state.multi_tab.flash("预设快照与多人工作流参数不兼容", now);
            }
        }
    });
    ui.add_space(4.0);
    divider(ui, &theme);
    ui.add_space(8.0);
}

fn ensure_valid_selection(state: &mut AppState) {
    let ok = state
        .multi_tab
        .params
        .characters
        .iter()
        .any(|c| c.id == state.multi_tab.selected_id && !is_full_canvas_bg(c));
    if !ok {
        state.multi_tab.selected_id = state
            .multi_tab
            .params
            .characters
            .iter()
            .find(|c| c.enabled && !is_full_canvas_bg(c))
            .or_else(|| {
                state
                    .multi_tab
                    .params
                    .characters
                    .iter()
                    .find(|c| !is_full_canvas_bg(c))
            })
            .map(|c| c.id.clone())
            .unwrap_or_default();
    }
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let mut changed = false;

    // 1. 图生图与基础模型参数
    img2img_row(ui, cx, state, &ctx, &mut changed);
    ui.add_space(8.0);
    model_params_card(ui, cx, &theme, state, &mut changed);

    // 2. LoRA 与独立「画风与触发词」（切模板永不覆盖）
    ui.add_space(8.0);
    lora_and_style_card(ui, cx, &theme, state, &mut changed);

    // 3. 构图模板（一键换景 + 换框 + 同步画幅比例）
    ui.add_space(8.0);
    layout_presets_card(ui, cx, &theme, state, &mut changed);

    // 4. 场景与背景（单处编辑，告别画布重叠）
    ui.add_space(8.0);
    scene_card(ui, cx, &theme, state, &mut changed);

    // 5. 角色布局工作台（左：WYSIWYG 全出血分区画布；右：精简角色卡）
    ui.add_space(10.0);
    workspace_card(ui, cx, &theme, state, &mut changed);

    // 6. 反向提示词（可折叠，不喧宾夺主）
    ui.add_space(8.0);
    negative_card(ui, cx, &theme, state, &mut changed);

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
        let add_char_w = text_width(ui, "新增角色", fonts::regular(13.0)) + 28.0 + 16.0 + 6.0;
        let flex_w = ((ui.available_width() - add_char_w - 16.0) / 2.0).max(120.0);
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
            flex_w,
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
            "新增角色",
            Some("Plus"),
            true,
            add_char_w,
        )
        .clicked()
        {
            state.multi_tab.params.characters = core::add_layer(
                &state.multi_tab.params.characters,
                core::LAYER_KIND_CHARACTER,
            );
            if let Some(last) = state.multi_tab.params.characters.last() {
                state.multi_tab.selected_id = last.id.clone();
            }
            state.persist_multi_params();
        }
        if button_sized_w(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Md,
            "添加 LoRA",
            Some("Plus"),
            true,
            flex_w,
        )
        .clicked()
        {
            state.simple_lora.target = Some("multi".to_owned());
        }
        if !state.multi_tab.status.is_empty() {
            muted_label(ui, &theme, &state.multi_tab.status);
        }
    });

    preset_modal(&ctx, cx, state, now);
}

fn img2img_row(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    ctx: &Context,
    changed: &mut bool,
) {
    let theme = cx.theme.clone();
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
        &theme,
        &mut img2img,
        &mut denoise,
        batch_size,
        &methods,
        "multi-i2i",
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
}

fn model_params_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    let options = state.default_tab.options.clone();
    let gap = 14.0;
    let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(160.0);

    let mut checkpoint = state.multi_tab.params.base.checkpoint.clone();
    let checkpoints = options.checkpoints.clone();
    let resolution_available = options.resolution_selector_available;
    let mut resolution_changed = false;

    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, theme, "大模型", |ui| {
                let opts: Vec<(String, &str)> = checkpoints
                    .iter()
                    .map(|c| (c.clone(), c.as_str()))
                    .collect();
                if select(ui, theme, "multi-ckpt", &mut checkpoint, &opts, w) {
                    state.multi_tab.params.base.checkpoint = checkpoint.clone();
                    *changed = true;
                }
            });
        }
        1 => {
            if resolution_selector::aspect_ratio_field(
                ui,
                theme,
                &mut state.multi_tab.params.base,
                "multi-ratio",
                w,
            ) {
                resolution_changed = true;
            }
        }
        _ => {
            if resolution_selector::megapixels_field(ui, theme, &mut state.multi_tab.params.base, w)
            {
                resolution_changed = true;
            }
        }
    });

    let mut batch = state.multi_tab.params.base.batch_size;
    let mut flip = false;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            if resolution_selector::multiple_field(
                ui,
                theme,
                &mut state.multi_tab.params.base,
                "multi-multiple",
                w,
            ) {
                resolution_changed = true;
            }
        }
        1 => {
            field(ui, theme, "宽高", |ui| {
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
            });
        }
        _ => {
            field(ui, theme, "批量", |ui| {
                if number_input(ui, theme, &mut batch, 1..=64, w).changed() {
                    state.multi_tab.params.base.batch_size = batch;
                    *changed = true;
                }
            });
        }
    });
    if flip && resolution_selector::flip_resolution(&mut state.multi_tab.params.base) {
        resolution_changed = true;
    }
    if resolution_changed {
        state.multi_tab.params.ensure_resolution();
        *changed = true;
    }
    resolution_selector::resolution_hint(
        ui,
        theme,
        &state.multi_tab.params.base,
        resolution_available,
    );

    let mut seed = state.multi_tab.params.base.seed as i64;
    let mut randomize = state.multi_tab.params.base.randomize_seed;
    let mut steps = state.multi_tab.params.base.steps;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(
                ui,
                theme,
                if randomize {
                    "Seed（随机生成）"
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
            );
        }
        1 => {
            if checkbox_field(ui, theme, &mut randomize, "随机 seed", w) {
                state.multi_tab.params.base.randomize_seed = randomize;
                *changed = true;
            }
        }
        _ => {
            field(ui, theme, "Steps", |ui| {
                if number_input(ui, theme, &mut steps, 1..=200, w).changed() {
                    state.multi_tab.params.base.steps = steps;
                    *changed = true;
                }
            });
        }
    });

    let mut cfg = state.multi_tab.params.base.cfg;
    let mut denoise = state.multi_tab.params.base.denoise;
    let mut sampler = state.multi_tab.params.base.sampler_name.clone();
    let samplers = options.samplers.clone();
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, theme, "CFG", |ui| {
                if f64_slider(ui, theme, &mut cfg, 0.0..=30.0, w) {
                    state.multi_tab.params.base.cfg = cfg;
                    *changed = true;
                }
            });
        }
        1 => {
            field(ui, theme, "降噪", |ui| {
                if f64_slider(ui, theme, &mut denoise, 0.0..=1.0, w) {
                    state.multi_tab.params.base.denoise = denoise;
                    *changed = true;
                }
            });
        }
        _ => {
            field(ui, theme, "采样器", |ui| {
                let opts: Vec<(String, &str)> =
                    samplers.iter().map(|s| (s.clone(), s.as_str())).collect();
                if select(ui, theme, "multi-sampler", &mut sampler, &opts, w) {
                    state.multi_tab.params.base.sampler_name = sampler.clone();
                    *changed = true;
                }
            });
        }
    });

    let mut scheduler = state.multi_tab.params.base.scheduler.clone();
    let mut prefix = state.multi_tab.params.base.filename_prefix.clone();
    let mut path_label = PATH_PRESETS
        .iter()
        .find(|(_, v)| *v == prefix)
        .map(|(l, _)| (*l).to_owned())
        .unwrap_or_else(|| "custom".to_owned());
    let schedulers = options.schedulers.clone();
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, theme, "调度器", |ui| {
                let opts: Vec<(String, &str)> =
                    schedulers.iter().map(|s| (s.clone(), s.as_str())).collect();
                if select(ui, theme, "multi-scheduler", &mut scheduler, &opts, w) {
                    state.multi_tab.params.base.scheduler = scheduler.clone();
                    *changed = true;
                }
            });
        }
        1 => {
            field(ui, theme, "输出路径预设", |ui| {
                let mut opts: Vec<(String, &str)> = PATH_PRESETS
                    .iter()
                    .map(|(label, _)| ((*label).to_owned(), *label))
                    .collect();
                opts.push(("custom".to_owned(), "custom"));
                if select(ui, theme, "multi-path", &mut path_label, &opts, w) {
                    if let Some((_, value)) = PATH_PRESETS.iter().find(|(l, _)| *l == path_label) {
                        state.multi_tab.params.base.filename_prefix = (*value).to_owned();
                        *changed = true;
                    }
                }
            });
        }
        _ => {
            field(ui, theme, "输出前缀", |ui| {
                if text_input(ui, theme, &mut prefix, "多人/%date:yyyy-MM-dd%/ComfyUI", w).changed()
                {
                    state.multi_tab.params.base.filename_prefix = prefix.clone();
                    *changed = true;
                }
            });
        }
    });
}

fn lora_and_style_card(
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
    card(ui, theme, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("画风与触发词")
                    .font(fonts::bold(12.5))
                    .color(theme.text()),
            );
            muted_label(ui, theme, "切构图模板不会覆盖，自动拼在每个角色前");
        });
        ui.add_space(4.0);
        let mut style = state.multi_tab.params.style_prefix.clone();
        let w = (ui.available_width() - 4.0).max(160.0);
        if text_input(
            ui,
            theme,
            &mut style,
            "例如：artist:ze_style, crisp lighting, rich contrast",
            w,
        )
        .changed()
        {
            state.multi_tab.params.style_prefix = style;
            *changed = true;
        }
        let lower_all = format!(
            "{} {}",
            state.multi_tab.params.style_prefix.to_ascii_lowercase(),
            state.multi_tab.params.global_prompt.to_ascii_lowercase()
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
            for raw_tw in &lora.trigger_words {
                let tw = raw_tw.trim();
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
    let mut categories: Vec<String> = vec!["全部".to_owned()];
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
    let mut selected_preset: Option<MultiLayoutPreset> = None;

    card(ui, theme, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("构图模板")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            muted_label(
                ui,
                theme,
                "一键切换场景、角色框与推荐画幅（保留画风与 LoRA）",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Ghost,
                    ButtonSize::Sm,
                    "刷新",
                    Some("RefreshCw"),
                    true,
                )
                .clicked()
                {
                    reload = true;
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            for cat in &categories {
                let count = if cat == "全部" {
                    presets.len()
                } else {
                    presets
                        .iter()
                        .filter(|p| p.effective_category() == cat)
                        .count()
                };
                let kind = if &state.multi_tab.layout_category == cat {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                };
                if button_sized(
                    ui,
                    cx,
                    kind,
                    ButtonSize::Sm,
                    &format!("{cat} ({count})"),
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
        divider(ui, theme);
        ui.add_space(6.0);
        let active_cat = state.multi_tab.layout_category.clone();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            for preset in presets
                .iter()
                .filter(|p| active_cat == "全部" || p.effective_category() == active_cat)
            {
                let tip = format!(
                    "推荐比例：{}\n角色数：{}\n{}",
                    if preset.suggested_aspect.is_empty() {
                        "保持当前"
                    } else {
                        &preset.suggested_aspect
                    },
                    preset.chars.len(),
                    preset.global_prompt
                );
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    &preset.label,
                    None,
                    true,
                )
                .on_hover_text(tip)
                .clicked()
                {
                    selected_preset = Some(preset.clone());
                }
            }
        });
    });

    if reload {
        state.multi_tab.layout_preset_sig = None;
        state.multi_tab.refresh_layout_presets(&data_dir);
        state.multi_tab.flash("已重新加载构图模板", now);
    }
    if let Some(preset) = selected_preset {
        let synced = core::apply_multi_layout_preset(&mut state.multi_tab.params, &preset);
        ensure_valid_selection(state);
        let msg = if synced {
            format!(
                "已套用「{}」（{}×{}）",
                preset.label,
                state.multi_tab.params.canvas_width,
                state.multi_tab.params.canvas_height
            )
        } else {
            format!("已套用「{}」", preset.label)
        };
        state.multi_tab.flash(msg, now);
        *changed = true;
    }
}

fn scene_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    card(ui, theme, |ui| {
        let mut global = state.multi_tab.params.global_prompt.clone();
        let w = (ui.available_width() - 4.0).max(160.0);
        if crate::screens::prompt::prompt_field(
            ui,
            cx,
            state,
            crate::screens::prompt::PromptFieldKey::MultiGlobal,
            &mut global,
            "场景与互动（如：2girls, kiss, side view, sunset window）",
            2,
            w,
        ) {
            state.multi_tab.params.global_prompt = global;
            *changed = true;
        }
        ui.add_space(6.0);
        // 把全画幅背景框从画布抽出来，在这里单独编辑，彻底告别文字叠在一起
        let bg_idx = state
            .multi_tab
            .params
            .characters
            .iter()
            .position(is_full_canvas_bg);
        let mut bg_text = bg_idx
            .map(|i| state.multi_tab.params.characters[i].prompt.clone())
            .unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("背景补充")
                    .font(fonts::regular(12.0))
                    .color(theme.muted()),
            );
            muted_label(ui, theme, "（可选 · 自动融入每个角色分区，不再遮挡画布）");
        });
        ui.add_space(2.0);
        if text_input(
            ui,
            theme,
            &mut bg_text,
            "例如：warm sunset window light, cinematic bokeh, cozy interior",
            w,
        )
        .changed()
        {
            if let Some(idx) = bg_idx {
                state.multi_tab.params.characters[idx].prompt = bg_text;
                state.multi_tab.params.characters[idx].enabled = true;
            } else if !bg_text.trim().is_empty() {
                let mut bg = core::create_character(state.multi_tab.params.characters.len(), None);
                bg.kind = core::LAYER_KIND_BACKGROUND.to_owned();
                bg.name = "背景".to_owned();
                bg.color = "#64748b".to_owned();
                bg.prompt = bg_text;
                bg.weight = 1.0;
                bg.feather = 0.0;
                core::set_full_canvas(&mut bg.mask);
                state.multi_tab.params.characters.insert(0, bg);
            }
            *changed = true;
        }
    });
}

fn compute_even_split(characters: &[MultiCharacter], count: usize) -> Vec<MultiCharacter> {
    let mut non_bg: Vec<MultiCharacter> = characters
        .iter()
        .filter(|c| !is_full_canvas_bg(c))
        .cloned()
        .collect();
    let bg: Vec<MultiCharacter> = characters
        .iter()
        .filter(|c| is_full_canvas_bg(c))
        .cloned()
        .collect();
    while non_bg.len() < count {
        let mut ch = core::create_character(non_bg.len(), None);
        ch.kind = core::LAYER_KIND_CHARACTER.to_owned();
        ch.name = format!("角色 {}", non_bg.len() + 1);
        ch.color = core::palette_color(non_bg.len()).to_owned();
        non_bg.push(ch);
    }
    let slice_w = 1.0 / count as f64;
    for (i, ch) in non_bg.iter_mut().enumerate() {
        ch.enabled = i < count;
        if i < count {
            ch.mask.x = (slice_w * i as f64 * 1000.0).round() / 1000.0;
            ch.mask.y = 0.0;
            ch.mask.width = (slice_w * 1000.0).round() / 1000.0;
            ch.mask.height = 1.0;
            ch.mask = core::round_canvas_mask(&core::clamp_mask_rect(&ch.mask));
        }
    }
    let mut merged = bg;
    merged.extend(non_bg);
    core::normalize_characters(merged)
}

fn apply_even_split(state: &mut AppState, count: usize) {
    state.multi_tab.params.characters =
        compute_even_split(&state.multi_tab.params.characters, count);
    ensure_valid_selection(state);
}

fn workspace_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    let avail = ui.available_width();
    let gap = 14.0;
    let canvas_w = ((avail - gap) * 0.54).max(260.0);
    let panel_w = (avail - gap - canvas_w).max(250.0);

    ui.horizontal_top(|ui| {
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
            Vec2::new(panel_w, 0.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(panel_w);
                role_panel(ui, cx, theme, state, changed);
            },
        );
    });
}

fn canvas_panel(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    let cw = state.multi_tab.params.canvas_width.max(1);
    let ch = state.multi_tab.params.canvas_height.max(1);
    let cw_f = cw as f32;
    let ch_f = ch as f32;

    // 仅展示非全画幅背景的角色/道具框
    let mut visible: Vec<(usize, MultiCharacter)> = state
        .multi_tab
        .params
        .characters
        .iter()
        .enumerate()
        .filter(|(_, c)| c.enabled && !is_full_canvas_bg(c))
        .map(|(i, c)| (i, c.clone()))
        .collect();
    visible.sort_by_key(|(_, c)| core::layer_kind_order(&c.kind));

    // 计算真实下发的全出血无缝切分预览，所见即所得
    let raw_masks: Vec<MultiCharacterMask> = visible.iter().map(|(_, c)| c.mask.clone()).collect();
    let partitions = compute_full_bleed_partitions(&raw_masks, cw, ch);

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("角色布局画布")
                .font(fonts::bold(13.0))
                .color(theme.text()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            muted_label(ui, theme, &format!("{cw}×{ch} · 自动全出血防画框"));
        });
    });
    ui.add_space(6.0);

    let avail_w = ui.available_width();
    let scale = (avail_w / cw_f).min(380.0 / ch_f);
    let size = Vec2::new((cw_f * scale).max(160.0), (ch_f * scale).max(140.0));
    let (outer, _) = ui.allocate_exact_size(Vec2::new(avail_w, size.y), Sense::hover());
    let rect = Rect::from_center_size(outer.center(), size);
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 8.0, theme.surface_alt());
    painter.rect_stroke(
        rect,
        8.0,
        Stroke::new(1.0, theme.border()),
        StrokeKind::Inside,
    );

    // 底层：真实全出血分区淡色底与虚线分割参考（零暗边！）
    for ((_, c), part) in visible.iter().zip(partitions.iter()) {
        let color = parse_hex_color(&c.color).unwrap_or(theme.accent());
        let p_rect = Rect::from_min_size(
            Pos2::new(
                rect.left() + (part.x as f32 / cw_f) * rect.width(),
                rect.top() + (part.y as f32 / ch_f) * rect.height(),
            ),
            Vec2::new(
                (part.w as f32 / cw_f) * rect.width(),
                (part.h as f32 / ch_f) * rect.height(),
            ),
        );
        painter.rect_filled(p_rect, 0.0, with_alpha(color, 0.10));
        dashed_rect(&painter, p_rect, Stroke::new(1.0, with_alpha(color, 0.35)));
    }

    // 顶层：用户可拖拽的编号画框 + 清晰深底胶囊标签（彻底告别文字互相重叠）
    for (display_idx, (_, character)) in visible.iter().enumerate() {
        let kind = core::normalize_layer_kind(&character.kind);
        let region = mask_rect(rect, &character.mask);
        let color = parse_hex_color(&character.color).unwrap_or(theme.accent());
        let selected = character.id == state.multi_tab.selected_id;
        painter.rect_filled(
            region,
            6.0,
            with_alpha(color, if selected { 0.30 } else { 0.18 }),
        );
        let stroke = if selected {
            Stroke::new(2.2, theme.accent())
        } else {
            Stroke::new(1.4, color)
        };
        if kind == core::LAYER_KIND_OBJECT {
            dashed_rect(&painter, region, stroke);
        } else {
            painter.rect_stroke(region, 6.0, stroke, StrokeKind::Inside);
        }

        let badge_text = format!(
            "{} · {}",
            display_idx + 1,
            if character.name.trim().is_empty() {
                core::layer_kind_label(kind)
            } else {
                character.name.trim()
            }
        );
        let max_badge_w = (region.width() - 12.0).max(28.0);
        let clipped = ellipsize(ui, &badge_text, fonts::bold(11.5), max_badge_w - 14.0);
        let tw = text_width(ui, &clipped, fonts::bold(11.5));
        let pill = Rect::from_min_size(
            Pos2::new(region.left() + 6.0, region.top() + 6.0),
            Vec2::new((tw + 14.0).min(max_badge_w), 22.0),
        );
        painter.rect_filled(pill, 11.0, Color32::from_rgba_unmultiplied(15, 18, 24, 215));
        painter.rect_stroke(
            pill,
            11.0,
            Stroke::new(1.0, with_alpha(color, 0.85)),
            StrokeKind::Inside,
        );
        painter.text(
            pill.center(),
            Align2::CENTER_CENTER,
            clipped,
            fonts::bold(11.5),
            Color32::from_rgb(248, 250, 252),
        );

        for handle in [
            MaskHandle::Nw,
            MaskHandle::Ne,
            MaskHandle::Sw,
            MaskHandle::Se,
        ] {
            let pos = handle_pos(region, handle);
            let hr = Rect::from_center_size(pos, Vec2::splat(8.0));
            painter.rect_filled(hr, 2.0, Color32::WHITE);
            painter.rect_stroke(hr, 2.0, Stroke::new(1.2, color), StrokeKind::Inside);
        }
    }

    if visible.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "点上方构图模板，或点下方「均分 2 人」开始",
            fonts::regular(13.0),
            theme.muted(),
        );
    }

    let interactive_layers: Vec<MultiCharacter> = visible.iter().map(|(_, c)| c.clone()).collect();
    let response = ui
        .interact(
            rect,
            ui.scope_id().with("multi-canvas-v2"),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::Crosshair);
    let pointer = response.interact_pointer_pos();
    let down = ui.input(|i| i.pointer.primary_down());
    if response.is_pointer_button_down_on() && state.multi_tab.drag.is_none() {
        if let Some(pos) = pointer {
            if let Some((id, mode)) = hit_test(rect, &interactive_layers, pos) {
                state.multi_tab.selected_id = id.clone();
                if let Some(c) = state
                    .multi_tab
                    .params
                    .characters
                    .iter()
                    .find(|c| c.id == id)
                {
                    state.multi_tab.drag = Some(CanvasDrag {
                        id,
                        mode,
                        start_pointer: pos,
                        start_mask: c.mask.clone(),
                        rect_size: size,
                    });
                }
            }
        }
    }
    if let Some(drag) = state.multi_tab.drag.clone() {
        if down {
            if let Some(pos) = pointer {
                let next = apply_drag(
                    &drag.start_mask,
                    &drag.mode,
                    pos - drag.start_pointer,
                    drag.rect_size,
                );
                if let Some(c) = state
                    .multi_tab
                    .params
                    .characters
                    .iter_mut()
                    .find(|c| c.id == drag.id)
                {
                    if c.mask != next {
                        c.mask = next;
                        *changed = true;
                    }
                }
            }
        } else {
            state.multi_tab.drag = None;
        }
    }

    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for (kind, label) in [
            (core::LAYER_KIND_CHARACTER, "角色"),
            (core::LAYER_KIND_OBJECT, "道具"),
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
                state.multi_tab.params.characters =
                    core::add_layer(&state.multi_tab.params.characters, kind);
                if let Some(last) = state.multi_tab.params.characters.last() {
                    state.multi_tab.selected_id = last.id.clone();
                }
                *changed = true;
            }
        }
        for n in [2_usize, 3, 4] {
            if button_sized(
                ui,
                cx,
                ButtonKind::Ghost,
                ButtonSize::Sm,
                &format!("均分 {n} 人"),
                None,
                true,
            )
            .on_hover_text("一键将画面按全出血比例均分给多人")
            .clicked()
            {
                apply_even_split(state, n);
                *changed = true;
            }
        }
    });
}

fn role_panel(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    ui.label(
        egui::RichText::new("角色详情")
            .font(fonts::bold(13.0))
            .color(theme.text()),
    );
    ui.add_space(6.0);

    let items: Vec<(usize, MultiCharacter)> = state
        .multi_tab
        .params
        .characters
        .iter()
        .enumerate()
        .filter(|(_, c)| !is_full_canvas_bg(c))
        .map(|(i, c)| (i, c.clone()))
        .collect();

    if items.is_empty() {
        card(ui, theme, |ui| {
            muted_label(ui, theme, "暂无角色，点击左侧「+ 角色」或套用模板添加。");
        });
        return;
    }

    let mut pick_id: Option<String> = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for (disp_idx, (_, c)) in items.iter().enumerate() {
            let color = parse_hex_color(&c.color).unwrap_or(theme.accent());
            let active = c.id == state.multi_tab.selected_id;
            let title = format!(
                "{} · {}",
                disp_idx + 1,
                if c.name.trim().is_empty() {
                    core::layer_kind_label(&c.kind)
                } else {
                    c.name.trim()
                }
            );
            let font = fonts::regular(12.0);
            let tw = text_width(ui, &title, font.clone()).min(130.0);
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(tw + 28.0, 28.0), Sense::click());
            let painter = ui.painter().clone();
            rounded_rect(
                &painter,
                rect,
                8,
                if active {
                    theme.accent_soft()
                } else {
                    theme.surface_alt()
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
                if c.enabled { color } else { theme.muted() },
            );
            painter.text(
                Pos2::new(rect.left() + 19.0, rect.center().y),
                Align2::LEFT_CENTER,
                ellipsize(ui, &title, font, 120.0),
                fonts::regular(12.0),
                if active { theme.text() } else { theme.muted() },
            );
            if resp.clicked() {
                pick_id = Some(c.id.clone());
            }
        }
    });
    if let Some(id) = pick_id {
        state.multi_tab.selected_id = id;
    }

    ui.add_space(6.0);
    let active_index = items
        .iter()
        .find(|(_, c)| c.id == state.multi_tab.selected_id)
        .map(|(idx, _)| *idx)
        .unwrap_or(items[0].0);
    let mut next = state.multi_tab.params.characters[active_index].clone();
    let mut local = false;
    let mut duplicate = false;
    let mut remove = false;
    let mut show_coords = state.multi_tab.show_coords;

    card(ui, theme, |ui| {
        ui.horizontal(|ui| {
            if checkbox(ui, theme, &mut next.enabled, "启用").changed() {
                local = true;
            }
            let name_w = (ui.available_width() - 40.0).max(80.0);
            if text_input(ui, theme, &mut next.name, "角色名称", name_w).changed() {
                local = true;
            }
            let mut color = parse_hex_color(&next.color).unwrap_or(theme.accent());
            if egui::color_picker::color_edit_button_srgba(
                ui,
                &mut color,
                egui::color_picker::Alpha::Opaque,
            )
            .changed()
            {
                next.color = crate::screens::text::format_hex_color(color);
                local = true;
            }
        });
        ui.add_space(6.0);
        let prompt_w = (ui.available_width() - 4.0).max(120.0);
        if crate::screens::prompt::prompt_field(
            ui,
            cx,
            state,
            crate::screens::prompt::PromptFieldKey::MultiCharacter(active_index),
            &mut next.prompt,
            "角色外貌、服装与朝向（英文标签）",
            3,
            prompt_w,
        ) {
            local = true;
        }
        ui.add_space(6.0);
        let gap = 10.0;
        let half = ((ui.available_width() - gap) * 0.5).max(90.0);
        let mut kind = core::normalize_layer_kind(&next.kind).to_owned();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(Vec2::new(half, 0.0), Layout::top_down(Align::LEFT), |ui| {
                field(ui, theme, "类型", |ui| {
                    let opts = [
                        (core::LAYER_KIND_CHARACTER.to_owned(), "角色"),
                        (core::LAYER_KIND_OBJECT.to_owned(), "道具"),
                    ];
                    if select(ui, theme, "multi-v2-kind", &mut kind, &opts, half) {
                        next.kind = kind.clone();
                        local = true;
                    }
                });
            });
            ui.allocate_ui_with_layout(Vec2::new(half, 0.0), Layout::top_down(Align::LEFT), |ui| {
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
            });
        });
        ui.add_space(6.0);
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
                if show_coords {
                    "收起坐标"
                } else {
                    "微调坐标"
                },
                None,
                true,
            )
            .clicked()
            {
                show_coords = !show_coords;
            }
        });
        if show_coords {
            ui.add_space(4.0);
            let col_w = ((ui.available_width() - 20.0) / 3.0).max(60.0);
            grid_row(ui, 10.0, col_w, 56.0, |ui, col, w| match col {
                0 => field(ui, theme, "x", |ui| {
                    if f64_input(ui, &mut next.mask.x, 0.0..=1.0, 0.01, 3, w) {
                        local = true;
                    }
                }),
                1 => field(ui, theme, "y", |ui| {
                    if f64_input(ui, &mut next.mask.y, 0.0..=1.0, 0.01, 3, w) {
                        local = true;
                    }
                }),
                _ => field(ui, theme, "w", |ui| {
                    if f64_input(ui, &mut next.mask.width, 0.0..=1.0, 0.01, 3, w) {
                        local = true;
                    }
                }),
            });
            field(ui, theme, "h", |ui| {
                if f64_input(ui, &mut next.mask.height, 0.0..=1.0, 0.01, 3, col_w) {
                    local = true;
                }
            });
        }
    });

    state.multi_tab.show_coords = show_coords;
    if duplicate {
        state.multi_tab.params.characters =
            core::duplicate_character(&state.multi_tab.params.characters, active_index);
        *changed = true;
    } else if remove {
        state.multi_tab.params.characters =
            core::remove_character(&state.multi_tab.params.characters, active_index);
        ensure_valid_selection(state);
        *changed = true;
    } else if local {
        if let Some(c) = state.multi_tab.params.characters.get_mut(active_index) {
            *c = next;
        }
        *changed = true;
    }
}

fn negative_card(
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
            let btn_label = if state.multi_tab.show_negative {
                "收起"
            } else {
                "展开编辑"
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Ghost,
                    ButtonSize::Sm,
                    btn_label,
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
            ui.add_space(4.0);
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
            let preview = ellipsize(
                ui,
                &state.multi_tab.params.base.negative_prompt,
                fonts::regular(11.5),
                (ui.available_width() - 8.0).max(120.0),
            );
            muted_label(
                ui,
                theme,
                if preview.trim().is_empty() {
                    "（空）"
                } else {
                    &preview
                },
            );
        }
    });
}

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
        Id::unique("multi-preset-modal"),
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
                if let Some(preset) = state.default_tab.presets.iter_mut().find(|p| p.id == id) {
                    preset.name = name.clone();
                    preset.updated_at = now_ms;
                }
                state.multi_tab.flash(format!("已改名「{name}」"), now);
            }
        }
        state.persist_presets();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas() -> Rect {
        Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(400.0, 400.0))
    }

    #[test]
    fn job_meta_uses_multi_base() {
        let mut params = MultiGenerationParams::default();
        params.base.seed = 42.0;
        params.base.randomize_seed = false;
        let meta = multi_job_meta(&params);
        assert_eq!(meta.label, "多人工作流");
        assert_eq!(meta.width, 1024);
        assert_eq!(meta.height, 1536);
        assert_eq!(meta.steps, 25);
        assert_eq!(meta.seed, 42);
    }

    #[test]
    fn mask_rect_and_handles_map_normalized_coords() {
        let canvas = canvas();
        let mask = MultiCharacterMask {
            x: 0.25,
            y: 0.5,
            width: 0.5,
            height: 0.25,
            ..Default::default()
        };
        let rect = mask_rect(canvas, &mask);
        assert_eq!(rect.left(), 200.0);
        assert_eq!(rect.top(), 250.0);
        assert_eq!(rect.width(), 200.0);
        assert_eq!(rect.height(), 100.0);
        assert_eq!(handle_pos(rect, MaskHandle::Nw), Pos2::new(200.0, 250.0));
        assert_eq!(handle_pos(rect, MaskHandle::Ne), Pos2::new(400.0, 250.0));
        assert_eq!(handle_pos(rect, MaskHandle::Sw), Pos2::new(200.0, 350.0));
        assert_eq!(handle_pos(rect, MaskHandle::Se), Pos2::new(400.0, 350.0));
    }

    #[test]
    fn hit_test_prefers_handles_then_topmost_region() {
        let canvas = canvas();
        let params = MultiGenerationParams::default();
        let characters = &params.characters;
        let first = &characters[2];
        let rect = mask_rect(canvas, &first.mask);
        let handle = handle_pos(rect, MaskHandle::Se);
        let hit = hit_test(canvas, characters, handle).unwrap();
        assert_eq!(hit.0, first.id);
        assert_eq!(hit.1, DragMode::Handle(MaskHandle::Se));

        let inside = rect.center();
        let hit = hit_test(canvas, characters, inside).unwrap();
        assert_eq!(hit.0, first.id);
        assert_eq!(hit.1, DragMode::Move);

        assert!(hit_test(canvas, characters, Pos2::new(105.0, 55.0)).is_none());
    }

    #[test]
    fn apply_drag_moves_and_resizes_with_rounding() {
        let mask = MultiCharacterMask {
            x: 0.25,
            y: 0.25,
            width: 0.5,
            height: 0.5,
            ..Default::default()
        };
        let size = Vec2::new(400.0, 400.0);
        let moved = apply_drag(&mask, &DragMode::Move, Vec2::new(40.0, -20.0), size);
        assert_eq!((moved.x, moved.y), (0.35, 0.2));
        assert_eq!((moved.width, moved.height), (0.5, 0.5));

        let resized = apply_drag(
            &mask,
            &DragMode::Handle(MaskHandle::Se),
            Vec2::new(40.0, 40.0),
            size,
        );
        assert_eq!((resized.width, resized.height), (0.6, 0.6));
        assert_eq!((resized.x, resized.y), (0.25, 0.25));

        let clamped = apply_drag(&mask, &DragMode::Move, Vec2::new(400.0, 400.0), size);
        assert_eq!((clamped.x, clamped.y), (0.5, 0.5));
    }

    #[test]
    fn even_split_sets_full_bleed_slots() {
        let params = MultiGenerationParams::default();
        let next = compute_even_split(&params.characters, 3);
        let active: Vec<&MultiCharacter> = next
            .iter()
            .filter(|c| c.enabled && !is_full_canvas_bg(c))
            .collect();
        assert_eq!(active.len(), 3);
        assert_eq!(active[0].mask.y, 0.0);
        assert_eq!(active[0].mask.height, 1.0);
    }
}
