//! S2.5 多人工作流页签（对齐 `MultiGenerationPanel.tsx` + `MultiWorkspace.tsx` + `lib/multiCanvas.ts`）。
//!
//! 参数存 `comfyui_multi_params`（与前端 `MultiGenerationParams` 同 JSON）；预设复用 `comfyui_presets`（target=multi）。

use egui::{
    Align, Align2, Color32, Context, Id, Layout, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use serde_json::Value;
use xyz_core::multi::{
    self as core, MaskHandle, MultiCharacter, MultiCharacterMask, MultiGenerationParams,
};
use xyz_core::workflow::{resolve_seed, LoraSelection};
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, button_sized_w, checkbox, checkbox_field, divider, field, modal,
    modal_actions, muted_label, number_input, rounded_rect, segmented_fill_cols, select,
    slider_f32, text_area, text_input, text_width, ButtonKind, ButtonSize, UiCtx,
};

use crate::generation::JobMeta;
use crate::screens::default::{Preset, PresetModal};
use crate::screens::default::{PATH_PRESETS, RESOLUTION_PRESETS};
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
}

impl Default for MultiTabState {
    fn default() -> Self {
        let params = MultiGenerationParams::default();
        let selected_id = params
            .characters
            .iter()
            .find(|c| c.enabled)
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
        }
    }
}

impl MultiTabState {
    pub fn flash(&mut self, text: impl Into<String>, now: f64) {
        self.status = text.into();
        self.status_until = now + 3.2;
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
    for character in characters.iter().filter(|c| c.enabled).rev() {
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

fn dashed_line(painter: &egui::Painter, from: Pos2, to: Pos2, stroke: Stroke, dash: f32, gap: f32) {
    let delta = to - from;
    let len = delta.length();
    if len <= 0.0 {
        return;
    }
    let dir = delta / len;
    let mut t = 0.0;
    while t < len {
        let end = (t + dash).min(len);
        painter.line_segment([from + dir * t, from + dir * end], stroke);
        t += dash + gap;
    }
}

fn dashed_rect(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
    dashed_line(painter, rect.left_top(), rect.right_top(), stroke, 5.0, 4.0);
    dashed_line(
        painter,
        rect.right_top(),
        rect.right_bottom(),
        stroke,
        5.0,
        4.0,
    );
    dashed_line(
        painter,
        rect.right_bottom(),
        rect.left_bottom(),
        stroke,
        5.0,
        4.0,
    );
    dashed_line(
        painter,
        rect.left_bottom(),
        rect.left_top(),
        stroke,
        5.0,
        4.0,
    );
}

fn grid_row(
    ui: &mut Ui,
    gap: f32,
    col_w: f32,
    height: f32,
    mut add: impl FnMut(&mut Ui, usize, f32),
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for col in 0..3 {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(col_w, height), Sense::hover());
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            add(&mut child, col, col_w);
        }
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
        [width, 34.0],
        egui::DragValue::new(value)
            .range(range)
            .speed(speed)
            .max_decimals(decimals)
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
    if !state
        .multi_tab
        .params
        .characters
        .iter()
        .any(|c| c.id == state.multi_tab.selected_id)
    {
        state.multi_tab.selected_id = state
            .multi_tab
            .params
            .characters
            .iter()
            .find(|c| c.enabled)
            .map(|c| c.id.clone())
            .unwrap_or_default();
    }

    header(ui, cx, state, now);
    ui.add_space(4.0);
    divider(ui, &theme);
    ui.add_space(8.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();

    let mut changed = false;
    img2img_row(ui, cx, state, &ctx, &mut changed);
    ui.add_space(8.0);

    let options = state.default_tab.options.clone();
    let gap = 14.0;
    let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(160.0);

    // 行 1：大模型 / 宽高预设 / 宽
    let mut checkpoint = state.multi_tab.params.base.checkpoint.clone();
    let mut width = state.multi_tab.params.base.width;
    let mut height = state.multi_tab.params.base.height;
    let mut resolution_label = RESOLUTION_PRESETS
        .iter()
        .find(|(_, w, h)| *w == width && *h == height)
        .map(|(label, _, _)| (*label).to_owned())
        .unwrap_or_else(|| "custom".to_owned());
    let checkpoints = options.checkpoints.clone();
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "大模型", |ui| {
                let opts: Vec<(String, &str)> = checkpoints
                    .iter()
                    .map(|c| (c.clone(), c.as_str()))
                    .collect();
                if select(ui, &theme, "multi-ckpt", &mut checkpoint, &opts, w) {
                    changed = true;
                }
            });
        }
        1 => {
            field(ui, &theme, "宽高预设", |ui| {
                let mut opts: Vec<(String, &str)> = RESOLUTION_PRESETS
                    .iter()
                    .map(|(label, _, _)| ((*label).to_owned(), *label))
                    .collect();
                opts.push(("custom".to_owned(), "custom"));
                if select(ui, &theme, "multi-res", &mut resolution_label, &opts, w) {
                    if let Some((_, pw, ph)) = RESOLUTION_PRESETS
                        .iter()
                        .find(|(l, _, _)| *l == resolution_label)
                    {
                        width = *pw;
                        height = *ph;
                        changed = true;
                    }
                }
            });
        }
        _ => {
            field(ui, &theme, "宽", |ui| {
                if number_input(ui, &theme, &mut width, 64..=8192, w).changed() {
                    changed = true;
                }
            });
        }
    });
    if changed {
        state.multi_tab.params.base.checkpoint = checkpoint;
        state.multi_tab.params.base.width = width;
        state.multi_tab.params.base.height = height;
    }

    // 行 2：高 / 翻转宽高 / 批量
    let mut batch = state.multi_tab.params.base.batch_size;
    let mut flip = false;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "高", |ui| {
                if number_input(ui, &theme, &mut height, 64..=8192, w).changed() {
                    changed = true;
                }
            });
        }
        1 => {
            field(ui, &theme, "宽高", |ui| {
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
            field(ui, &theme, "批量", |ui| {
                if number_input(ui, &theme, &mut batch, 1..=64, w).changed() {
                    changed = true;
                }
            });
        }
    });
    if flip {
        std::mem::swap(&mut width, &mut height);
        changed = true;
    }
    if changed {
        state.multi_tab.params.base.width = width;
        state.multi_tab.params.base.height = height;
        state.multi_tab.params.base.batch_size = batch;
    }

    // 行 3：Seed / 随机 seed / Steps
    let mut seed = state.multi_tab.params.base.seed as i64;
    let mut randomize = state.multi_tab.params.base.randomize_seed;
    let mut steps = state.multi_tab.params.base.steps;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(
                ui,
                &theme,
                if randomize {
                    "Seed（随机生成）"
                } else {
                    "Seed"
                },
                |ui| {
                    if number_input(ui, &theme, &mut seed, 0..=1_000_000_000, w).changed() {
                        changed = true;
                    }
                },
            );
        }
        1 => {
            if checkbox_field(ui, &theme, &mut randomize, "随机 seed", w) {
                changed = true;
            }
        }
        _ => {
            field(ui, &theme, "Steps", |ui| {
                if number_input(ui, &theme, &mut steps, 1..=200, w).changed() {
                    changed = true;
                }
            });
        }
    });
    if changed {
        let base = &mut state.multi_tab.params.base;
        base.seed = seed as f64;
        base.randomize_seed = randomize;
        base.steps = steps;
    }

    // 行 4：CFG / 降噪 / 采样器
    let mut cfg = state.multi_tab.params.base.cfg;
    let mut denoise = state.multi_tab.params.base.denoise;
    let mut sampler = state.multi_tab.params.base.sampler_name.clone();
    let samplers = options.samplers.clone();
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "CFG", |ui| {
                if f64_slider(ui, &theme, &mut cfg, 0.0..=30.0, w) {
                    changed = true;
                }
            });
        }
        1 => {
            field(ui, &theme, "降噪", |ui| {
                if f64_slider(ui, &theme, &mut denoise, 0.0..=1.0, w) {
                    changed = true;
                }
            });
        }
        _ => {
            field(ui, &theme, "采样器", |ui| {
                let opts: Vec<(String, &str)> =
                    samplers.iter().map(|s| (s.clone(), s.as_str())).collect();
                if select(ui, &theme, "multi-sampler", &mut sampler, &opts, w) {
                    changed = true;
                }
            });
        }
    });
    if changed {
        let base = &mut state.multi_tab.params.base;
        base.cfg = cfg;
        base.denoise = denoise;
        base.sampler_name = sampler;
    }

    // 行 5：调度器 / 输出路径预设 / 输出前缀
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
            field(ui, &theme, "调度器", |ui| {
                let opts: Vec<(String, &str)> =
                    schedulers.iter().map(|s| (s.clone(), s.as_str())).collect();
                if select(ui, &theme, "multi-scheduler", &mut scheduler, &opts, w) {
                    changed = true;
                }
            });
        }
        1 => {
            field(ui, &theme, "输出路径预设", |ui| {
                let mut opts: Vec<(String, &str)> = PATH_PRESETS
                    .iter()
                    .map(|(label, _)| ((*label).to_owned(), *label))
                    .collect();
                opts.push(("custom".to_owned(), "custom"));
                if select(ui, &theme, "multi-path", &mut path_label, &opts, w) {
                    if let Some((_, value)) = PATH_PRESETS.iter().find(|(l, _)| *l == path_label) {
                        prefix = (*value).to_owned();
                        changed = true;
                    }
                }
            });
        }
        _ => {
            field(ui, &theme, "输出前缀", |ui| {
                if text_input(ui, &theme, &mut prefix, "多人/%date:yyyy-MM-dd%/ComfyUI", w)
                    .changed()
                {
                    changed = true;
                }
            });
        }
    });
    if changed {
        let base = &mut state.multi_tab.params.base;
        base.scheduler = scheduler;
        base.filename_prefix = prefix;
    }

    ui.add_space(6.0);
    let mut negative = state.multi_tab.params.base.negative_prompt.clone();
    field(ui, &theme, "反向提示词", |ui| {
        if text_area(
            ui,
            &theme,
            &mut negative,
            "输入反向提示词",
            3,
            (ui.available_width() - 8.0).max(160.0),
        )
        .changed()
        {
            changed = true;
        }
    });
    if changed {
        state.multi_tab.params.base.negative_prompt = negative;
    }
    let lint_ctx =
        crate::screens::prompt::lint_context(&state.multi_tab.params.base.loras, &state.wildcards);
    let mut negative = state.multi_tab.params.base.negative_prompt.clone();
    if let Some(next) = crate::screens::prompt::prompt_tag_blocks(
        ui,
        cx,
        state,
        crate::screens::prompt::TagBlockTarget::MultiNegative,
        crate::screens::prompt::EditorSide::Negative,
        &negative,
    ) {
        state.multi_tab.params.base.negative_prompt = next.clone();
        negative = next;
        changed = true;
    }
    let mut expanded = state
        .prompt
        .lint_expanded(crate::screens::prompt::TagBlockTarget::MultiNegative);
    if let Some(next) =
        crate::screens::prompt::prompt_lint_badge(ui, cx, &negative, &lint_ctx, &mut expanded, None)
    {
        state.multi_tab.params.base.negative_prompt = next;
        changed = true;
    }
    state.prompt.set_lint_expanded(
        crate::screens::prompt::TagBlockTarget::MultiNegative,
        expanded,
    );

    ui.add_space(8.0);
    lora_list(ui, cx, state, &mut changed);

    ui.add_space(8.0);
    multi_settings(ui, cx, &theme, state, &mut changed);

    ui.add_space(8.0);
    workspace(ui, cx, &theme, state, &mut changed);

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
            state.multi_tab.params.characters =
                core::add_character(&state.multi_tab.params.characters);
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
            state
                .multi_tab
                .params
                .base
                .loras
                .push(LoraSelection::new("", 1.0));
            state.persist_multi_params();
        }
        if !state.multi_tab.status.is_empty() {
            muted_label(ui, &theme, &state.multi_tab.status);
        }
    });

    preset_modal(&ctx, cx, state, now);
}

fn header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let theme = cx.theme.clone();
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
            if let Ok(parsed) =
                serde_json::from_value::<MultiGenerationParams>(preset.snapshot.clone())
            {
                state.multi_tab.params = parsed;
                state.persist_multi_params();
                state
                    .multi_tab
                    .flash(format!("已应用预设「{}」", preset.name), now);
            } else {
                state.multi_tab.flash("预设快照与多人工作流参数不兼容", now);
            }
        }
    });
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
    let mut local_changed = false;
    let mut enabled = img2img.enabled;
    ui.horizontal(|ui| {
        if segmented_fill_cols(ui, &theme, &mut enabled, &[(true, "图生图")], 1, 150.0) {
            img2img.enabled = enabled;
            local_changed = true;
        }
    });
    if img2img.enabled {
        ui.add_space(8.0);
        egui::Frame::new()
            .fill(theme.surface_alt())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("图生图参数")
                        .font(fonts::bold(13.0))
                        .color(theme.text()),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let name = if img2img.image_name.is_empty() {
                        "未选择参考图".to_owned()
                    } else {
                        img2img.image_name.clone()
                    };
                    muted_label(ui, &theme, &name);
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "选择参考图",
                        Some("ImagePlus"),
                        true,
                    )
                    .clicked()
                    {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("图片", &["png", "jpg", "jpeg", "webp", "bmp"])
                            .pick_file()
                        {
                            crate::screens::default::spawn_upload_reference(ctx, state, path);
                        }
                    }
                    let mut fit = img2img.fit.clone();
                    let options = [("stretch".to_owned(), "拉伸"), ("crop".to_owned(), "裁剪")];
                    if select(ui, &theme, "multi-i2i-fit", &mut fit, &options, 100.0) {
                        img2img.fit = fit;
                        local_changed = true;
                    }
                });
            });
    }
    if local_changed {
        state.multi_tab.params.base.img2img = Some(img2img);
        *changed = true;
    }
}

fn lora_list(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, changed: &mut bool) {
    let theme = cx.theme.clone();
    let mut loras = state.multi_tab.params.base.loras.clone();
    let mut local_changed = false;
    let mut remove: Option<usize> = None;
    if loras.is_empty() {
        muted_label(ui, &theme, "未添加 LoRA（点「添加 LoRA」）");
    }
    for (index, lora) in loras.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            if checkbox(ui, &theme, &mut lora.active, "").changed() {
                local_changed = true;
            }
            if text_input(ui, &theme, &mut lora.name, "LoRA 名称", 220.0).changed() {
                local_changed = true;
            }
            let mut strength = lora.strength as f32;
            if slider_f32(ui, &theme, &mut strength, -2.0..=2.0, "强度", 150.0).changed() {
                lora.strength = (strength as f64 * 100.0).round() / 100.0;
                local_changed = true;
            }
            let mut clip = lora.clip_strength as f32;
            if slider_f32(ui, &theme, &mut clip, -2.0..=2.0, "CLIP", 150.0).changed() {
                lora.clip_strength = (clip as f64 * 100.0).round() / 100.0;
                local_changed = true;
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "移除",
                Some("X"),
                true,
            )
            .clicked()
            {
                remove = Some(index);
            }
        });
    }
    if let Some(index) = remove {
        loras.remove(index);
        local_changed = true;
    }
    if local_changed {
        state.multi_tab.params.base.loras = loras;
        *changed = true;
    }
}

fn multi_settings(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut global = state.multi_tab.params.global_prompt.clone();
            field(ui, theme, "全局 prompt", |ui| {
                if text_area(
                    ui,
                    theme,
                    &mut global,
                    "输入全局提示词（作用于所有角色）",
                    2,
                    (ui.available_width() - 8.0).max(160.0),
                )
                .changed()
                {
                    *changed = true;
                }
            });
            if *changed {
                state.multi_tab.params.global_prompt = global;
            }
            let lint_ctx = crate::screens::prompt::lint_context(
                &state.multi_tab.params.base.loras,
                &state.wildcards,
            );
            let mut global = state.multi_tab.params.global_prompt.clone();
            if let Some(next) = crate::screens::prompt::prompt_tag_blocks(
                ui,
                cx,
                state,
                crate::screens::prompt::TagBlockTarget::MultiGlobal,
                crate::screens::prompt::EditorSide::Positive,
                &global,
            ) {
                state.multi_tab.params.global_prompt = next.clone();
                global = next;
                *changed = true;
            }
            let mut expanded = state
                .prompt
                .lint_expanded(crate::screens::prompt::TagBlockTarget::MultiGlobal);
            if let Some(next) = crate::screens::prompt::prompt_lint_badge(
                ui,
                cx,
                &global,
                &lint_ctx,
                &mut expanded,
                None,
            ) {
                state.multi_tab.params.global_prompt = next;
                *changed = true;
            }
            state.prompt.set_lint_expanded(
                crate::screens::prompt::TagBlockTarget::MultiGlobal,
                expanded,
            );
            ui.add_space(6.0);
            let gap = 14.0;
            let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(140.0);
            let mut syntax = state.multi_tab.params.syntax_mode.clone();
            let mut fusion = state.multi_tab.params.fusion_mode.clone();
            let mut canvas_w = state.multi_tab.params.canvas_width;
            let mut canvas_h = state.multi_tab.params.canvas_height;
            let mut use_fill = state.multi_tab.params.use_fill;
            let mut local = false;
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, theme, "语法模式", |ui| {
                        let opts = [
                            ("attention_couple".to_owned(), "attention_couple"),
                            ("regional_prompts".to_owned(), "regional_prompts"),
                        ];
                        if select(ui, theme, "multi-syntax", &mut syntax, &opts, w) {
                            local = true;
                        }
                    });
                }
                1 => {
                    field(ui, theme, "融合算法", |ui| {
                        let opts = [
                            ("mask_overlap".to_owned(), "Mask 叠加"),
                            ("latent_fusion".to_owned(), "Latent 融合"),
                        ];
                        if select(ui, theme, "multi-fusion", &mut fusion, &opts, w) {
                            local = true;
                        }
                    });
                }
                _ => {}
            });
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, theme, "多人画布宽", |ui| {
                        if number_input(ui, theme, &mut canvas_w, 256..=8192, w).changed() {
                            local = true;
                        }
                    });
                }
                1 => {
                    field(ui, theme, "多人画布高", |ui| {
                        if number_input(ui, theme, &mut canvas_h, 256..=8192, w).changed() {
                            local = true;
                        }
                    });
                }
                _ => {
                    field(ui, theme, "填充", |ui| {
                        if checkbox(ui, theme, &mut use_fill, "use_fill").changed() {
                            local = true;
                        }
                    });
                }
            });
            if local {
                let params = &mut state.multi_tab.params;
                params.syntax_mode = syntax;
                params.fusion_mode = fusion;
                params.canvas_width = canvas_w;
                params.canvas_height = canvas_h;
                params.use_fill = use_fill;
                *changed = true;
            }
        });
}

fn workspace(ui: &mut Ui, cx: &mut UiCtx, theme: &Theme, state: &mut AppState, changed: &mut bool) {
    let avail = ui.available_width();
    let gap = 14.0;
    let canvas_panel_w = ((avail - gap) * 0.56).max(260.0);
    let panel_w = (avail - gap - canvas_panel_w).max(240.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.allocate_ui_with_layout(
            Vec2::new(canvas_panel_w, 0.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(canvas_panel_w);
                canvas_panel(ui, theme, state, changed);
            },
        );
        ui.allocate_ui_with_layout(
            Vec2::new(panel_w, 0.0),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(panel_w);
                character_panel(ui, cx, theme, state, changed);
            },
        );
    });
}

fn canvas_panel(ui: &mut Ui, theme: &Theme, state: &mut AppState, changed: &mut bool) {
    let canvas_w = state.multi_tab.params.canvas_width.max(1) as f32;
    let canvas_h = state.multi_tab.params.canvas_height.max(1) as f32;
    let overlaps = core::find_overlap_regions(&state.multi_tab.params.characters);

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("角色画布")
                .font(fonts::bold(13.0))
                .color(theme.text()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !overlaps.is_empty() {
                ui.label(
                    egui::RichText::new(format!("重叠区域: {}", overlaps.len()))
                        .font(fonts::bold(11.0))
                        .color(theme.danger()),
                );
            }
            muted_label(
                ui,
                theme,
                &format!(
                    "{}x{}",
                    state.multi_tab.params.canvas_width, state.multi_tab.params.canvas_height
                ),
            );
        });
    });
    ui.add_space(6.0);

    let avail_w = ui.available_width();
    let scale = (avail_w / canvas_w).min(420.0 / canvas_h);
    let size = Vec2::new((canvas_w * scale).max(140.0), (canvas_h * scale).max(140.0));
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

    let visible: Vec<MultiCharacter> = state
        .multi_tab
        .params
        .characters
        .iter()
        .filter(|c| c.enabled)
        .cloned()
        .collect();
    for character in &visible {
        let region = mask_rect(rect, &character.mask);
        let color = parse_hex_color(&character.color).unwrap_or(theme.accent());
        let selected = character.id == state.multi_tab.selected_id;
        painter.rect_filled(region, 4.0, with_alpha(color, 0.28));
        let stroke = if selected {
            Stroke::new(2.0, theme.accent())
        } else {
            Stroke::new(1.0, color)
        };
        painter.rect_stroke(region, 4.0, stroke, StrokeKind::Inside);
        let label = xyz_ui::widgets::ellipsize(
            ui,
            &character.name,
            fonts::bold(12.0),
            (region.width() - 12.0).max(20.0),
        );
        painter.text(
            Pos2::new(region.left() + 6.0, region.top() + 4.0),
            Align2::LEFT_TOP,
            label,
            fonts::bold(12.0),
            Color32::from_rgb(245, 245, 244),
        );
        for handle in [
            MaskHandle::Nw,
            MaskHandle::Ne,
            MaskHandle::Sw,
            MaskHandle::Se,
        ] {
            let pos = handle_pos(region, handle);
            let handle_rect = Rect::from_center_size(pos, Vec2::splat(8.0));
            painter.rect_filled(handle_rect, 2.0, Color32::WHITE);
            painter.rect_stroke(
                handle_rect,
                2.0,
                Stroke::new(1.0, color),
                StrokeKind::Inside,
            );
        }
    }
    for overlap in &overlaps {
        let region = mask_rect(
            rect,
            &MultiCharacterMask {
                x: overlap.rect.x,
                y: overlap.rect.y,
                width: overlap.rect.width,
                height: overlap.rect.height,
                ..Default::default()
            },
        );
        painter.rect_filled(region, 0.0, with_alpha(theme.danger(), 0.18));
        dashed_rect(&painter, region, Stroke::new(1.0, theme.danger()));
    }
    if visible.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "启用角色后会显示 mask 区域",
            fonts::regular(13.0),
            theme.muted(),
        );
    }
    painter.text(
        Pos2::new(rect.right() - 8.0, rect.bottom() - 8.0),
        Align2::RIGHT_BOTTOM,
        format!(
            "{}x{}\n缩放: 100%",
            state.multi_tab.params.canvas_width, state.multi_tab.params.canvas_height
        ),
        fonts::regular(10.0),
        theme.muted(),
    );

    let response = ui
        .interact(
            rect,
            ui.scope_id().with("multi-canvas"),
            Sense::click_and_drag(),
        )
        .on_hover_cursor(egui::CursorIcon::Crosshair);
    let pointer = response.interact_pointer_pos();
    let down = ui.input(|i| i.pointer.primary_down());
    if response.is_pointer_button_down_on() && state.multi_tab.drag.is_none() {
        if let Some(pos) = pointer {
            if let Some((id, mode)) = hit_test(rect, &state.multi_tab.params.characters, pos) {
                state.multi_tab.selected_id = id.clone();
                if let Some(character) = state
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
                        start_mask: character.mask.clone(),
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
                if let Some(character) = state
                    .multi_tab
                    .params
                    .characters
                    .iter_mut()
                    .find(|c| c.id == drag.id)
                {
                    if character.mask != next {
                        character.mask = next;
                        *changed = true;
                    }
                }
            }
        } else {
            state.multi_tab.drag = None;
        }
    }
}

fn character_tab(
    ui: &mut Ui,
    theme: &Theme,
    index: usize,
    color: Color32,
    active: bool,
) -> egui::Response {
    let label = format!("角色 {}", index + 1);
    let font = fonts::regular(12.0);
    let text_w = xyz_ui::widgets::text_width(ui, &label, font.clone());
    let (rect, response) = ui.allocate_exact_size(Vec2::new(text_w + 36.0, 28.0), Sense::click());
    let painter = ui.painter().clone();
    let fill = if active {
        theme.accent_soft()
    } else {
        theme.surface_alt()
    };
    let stroke = if active {
        Stroke::new(1.0, theme.accent())
    } else {
        Stroke::new(1.0, theme.border())
    };
    rounded_rect(&painter, rect, 8, fill, Some(stroke));
    painter.circle_filled(Pos2::new(rect.left() + 13.0, rect.center().y), 4.0, color);
    painter.text(
        Pos2::new(rect.left() + 23.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        if active { theme.text() } else { theme.muted() },
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn character_panel(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("角色控制")
                .font(fonts::bold(13.0))
                .color(theme.text()),
        );
    });
    ui.add_space(6.0);

    let characters = state.multi_tab.params.characters.clone();
    let mut select_id: Option<String> = None;
    ui.horizontal_wrapped(|ui| {
        for (index, character) in characters.iter().enumerate() {
            let color = parse_hex_color(&character.color).unwrap_or(theme.accent());
            if character_tab(
                ui,
                theme,
                index,
                color,
                character.id == state.multi_tab.selected_id,
            )
            .clicked()
            {
                select_id = Some(character.id.clone());
            }
        }
    });
    if let Some(id) = select_id {
        state.multi_tab.selected_id = id;
    }
    ui.add_space(6.0);

    if characters.is_empty() {
        muted_label(ui, theme, "暂无角色，点击“新增角色”开始");
        return;
    }
    let active_index = characters
        .iter()
        .position(|c| c.id == state.multi_tab.selected_id)
        .unwrap_or(0);
    let active = characters[active_index].clone();
    let mut next = active.clone();
    let mut local = false;
    let mut balance = false;
    let mut duplicate = false;
    let mut remove = false;

    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if checkbox(ui, theme, &mut next.enabled, "启用").changed() {
                    local = true;
                }
                let name_w = (ui.available_width() - 60.0).max(80.0);
                if text_input(ui, theme, &mut next.name, "角色名称", name_w).changed() {
                    local = true;
                }
                let mut color = parse_hex_color(&next.color).unwrap_or(Color32::WHITE);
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
            ui.add_space(4.0);
            let prompt_w = (ui.available_width() - 8.0).max(120.0);
            field(ui, theme, "角色 prompt", |ui| {
                if text_area(ui, theme, &mut next.prompt, "输入角色提示词", 3, prompt_w).changed()
                {
                    local = true;
                }
            });
            ui.add_space(4.0);
            let gap = 10.0;
            let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(80.0);
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, theme, "权重", |ui| {
                        if f64_input(ui, &mut next.weight, 0.0..=2.0, 0.1, 2, w) {
                            local = true;
                        }
                    });
                }
                1 => {
                    field(ui, theme, "feather", |ui| {
                        if f64_input(ui, &mut next.feather, 0.0..=100.0, 1.0, 0, w) {
                            local = true;
                        }
                    });
                }
                _ => {
                    field(ui, theme, "融合模式", |ui| {
                        let opts = [
                            ("normal".to_owned(), "正常"),
                            ("additive".to_owned(), "叠加"),
                            ("multiply".to_owned(), "乘法"),
                        ];
                        if select(
                            ui,
                            theme,
                            "multi-blend",
                            &mut next.mask.blend_mode,
                            &opts,
                            w,
                        ) {
                            local = true;
                        }
                    });
                }
            });
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, theme, "x", |ui| {
                        if f64_input(ui, &mut next.mask.x, 0.0..=1.0, 0.01, 4, w) {
                            local = true;
                        }
                    });
                }
                1 => {
                    field(ui, theme, "y", |ui| {
                        if f64_input(ui, &mut next.mask.y, 0.0..=1.0, 0.01, 4, w) {
                            local = true;
                        }
                    });
                }
                _ => {
                    field(ui, theme, "w", |ui| {
                        if f64_input(ui, &mut next.mask.width, 0.0..=1.0, 0.01, 4, w) {
                            local = true;
                        }
                    });
                }
            });
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| {
                if col == 0 {
                    field(ui, theme, "h", |ui| {
                        if f64_input(ui, &mut next.mask.height, 0.0..=1.0, 0.01, 4, w) {
                            local = true;
                        }
                    });
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "平衡权重",
                    Some("Boxes"),
                    true,
                )
                .clicked()
                {
                    balance = true;
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "复制角色",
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
            });
        });

    if balance {
        state.multi_tab.params.characters =
            core::auto_balance_weights(&state.multi_tab.params.characters);
        *changed = true;
    } else if duplicate {
        state.multi_tab.params.characters =
            core::duplicate_character(&state.multi_tab.params.characters, active_index);
        *changed = true;
    } else if remove {
        state.multi_tab.params.characters =
            core::remove_character(&state.multi_tab.params.characters, active_index);
        *changed = true;
    } else if local {
        if let Some(character) = state.multi_tab.params.characters.get_mut(active_index) {
            *character = next;
        }
        *changed = true;
    }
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
    let confirmed = outcome.closed && result.flatten() == Some(true) && !draft.trim().is_empty();
    if outcome.closed {
        state.multi_tab.preset_modal = None;
    }
    if confirmed {
        let name = draft.trim().to_owned();
        let snapshot = serde_json::to_value(&state.multi_tab.params).unwrap_or(Value::Null);
        let now_ms = crate::screens::notes::now_ms();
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
        state.persist_presets();
        state.multi_tab.flash(format!("已保存预设「{name}」"), now);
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
}
