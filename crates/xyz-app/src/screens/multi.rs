//! S2.5 多人工作流页签（对齐 `MultiGenerationPanel.tsx` + `MultiWorkspace.tsx` + `lib/multiCanvas.ts`）。
//!
//! 参数存 `comfyui_multi_params`（与前端 `MultiGenerationParams` 同 JSON）；预设复用 `comfyui_presets`（target=multi）。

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
use xyz_core::workflow::resolve_seed;
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, button_sized_w, checkbox, checkbox_field, divider, field, modal,
    modal_actions, muted_label, number_input, rounded_rect, select, slider_f32, text_input,
    text_width, ButtonKind, ButtonSize, UiCtx,
};

use crate::generation::JobMeta;
use crate::screens::default::PATH_PRESETS;
use crate::screens::default::{Preset, PresetModal};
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
            layout_presets: Vec::new(),
            layout_preset_sig: None,
            layout_category: "全部".to_owned(),
        }
    }
}

impl MultiTabState {
    pub fn flash(&mut self, text: impl Into<String>, now: f64) {
        self.status = text.into();
        self.status_until = now + 3.2;
    }

    /// 从 `data/multi_layout_presets.json` 热加载构图模板（文件不存在或无效时回退内置默认）。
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
    // 命中检测按图层顺序逆序：道具 > 角色 > 背景（避免全画幅背景框挡住前景角色拖拽）。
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

    // 行 1：大模型 / 宽高比 / 百万像素
    let mut checkpoint = state.multi_tab.params.base.checkpoint.clone();
    let checkpoints = options.checkpoints.clone();
    let resolution_available = options.resolution_selector_available;
    let mut resolution_changed = false;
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
            if resolution_selector::aspect_ratio_field(
                ui,
                &theme,
                &mut state.multi_tab.params.base,
                "multi-ratio",
                w,
            ) {
                resolution_changed = true;
            }
        }
        _ => {
            if resolution_selector::megapixels_field(
                ui,
                &theme,
                &mut state.multi_tab.params.base,
                w,
            ) {
                resolution_changed = true;
            }
        }
    });
    if checkpoint != state.multi_tab.params.base.checkpoint {
        state.multi_tab.params.base.checkpoint = checkpoint;
        changed = true;
    }

    // 行 2：倍数 / 翻转宽高 / 批量
    let mut batch = state.multi_tab.params.base.batch_size;
    let mut flip = false;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            if resolution_selector::multiple_field(
                ui,
                &theme,
                &mut state.multi_tab.params.base,
                "multi-multiple",
                w,
            ) {
                resolution_changed = true;
            }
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
    if flip && resolution_selector::flip_resolution(&mut state.multi_tab.params.base) {
        resolution_changed = true;
    }
    if resolution_changed {
        state.multi_tab.params.ensure_resolution();
        changed = true;
    }
    if batch != state.multi_tab.params.base.batch_size {
        state.multi_tab.params.base.batch_size = batch;
        changed = true;
    }
    resolution_selector::resolution_hint(
        ui,
        &theme,
        &state.multi_tab.params.base,
        resolution_available,
    );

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
                    if number_input(
                        ui,
                        &theme,
                        &mut seed,
                        0..=(xyz_core::workflow::MAX_SEED as i64),
                        w,
                    )
                    .changed()
                    {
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
    let neg_w = (ui.available_width() - 8.0).max(160.0);
    if crate::screens::prompt::prompt_field(
        ui,
        cx,
        state,
        crate::screens::prompt::PromptFieldKey::MultiNegative,
        &mut negative,
        "输入反向提示词",
        3,
        neg_w,
    ) {
        changed = true;
    }
    if changed {
        state.multi_tab.params.base.negative_prompt = negative;
    }
    if !state
        .prompt
        .prompt_collapsed(crate::screens::prompt::PromptFieldKey::MultiNegative)
    {
        let lint_ctx = crate::screens::prompt::lint_context(
            &state.multi_tab.params.base.loras,
            &state.wildcards,
        );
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
        if let Some(next) = crate::screens::prompt::prompt_lint_badge(
            ui,
            cx,
            &negative,
            &lint_ctx,
            &mut expanded,
            None,
        ) {
            state.multi_tab.params.base.negative_prompt = next;
            changed = true;
        }
        state.prompt.set_lint_expanded(
            crate::screens::prompt::TagBlockTarget::MultiNegative,
            expanded,
        );
    }

    ui.add_space(8.0);
    lora_list(ui, cx, state, &mut changed);

    ui.add_space(8.0);
    multi_settings(ui, cx, &theme, state, &mut changed);

    ui.add_space(8.0);
    layout_presets_card(ui, cx, &theme, state, &mut changed);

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
            state.simple_lora.target = Some("multi".to_owned());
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
            if let Ok(mut parsed) =
                serde_json::from_value::<MultiGenerationParams>(preset.snapshot.clone())
            {
                parsed.ensure_resolution();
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

fn lora_list(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, changed: &mut bool) {
    let mut loras = state.multi_tab.params.base.loras.clone();
    let outcome = crate::screens::lora_chips::lora_chips(ui, cx, state, &mut loras);
    if outcome.changed {
        state.multi_tab.params.base.loras = loras;
        *changed = true;
    }
    if let Some(detail) = outcome.detail {
        crate::screens::lora_chips::open_selection_detail(state, ui.ctx(), &detail);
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
            let global_w = (ui.available_width() - 8.0).max(160.0);
            if crate::screens::prompt::prompt_field(
                ui,
                cx,
                state,
                crate::screens::prompt::PromptFieldKey::MultiGlobal,
                &mut global,
                "输入全局提示词（作用于所有角色）",
                2,
                global_w,
            ) {
                *changed = true;
            }
            if *changed {
                state.multi_tab.params.global_prompt = global;
            }
            if !state
                .prompt
                .prompt_collapsed(crate::screens::prompt::PromptFieldKey::MultiGlobal)
            {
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
            }
            ui.add_space(6.0);
            // 一键引擎模式切换（快速融合 / 强分离防串色 / 直连融图）
            let cur_mode = core::normalize_fusion_mode(&state.multi_tab.params.fusion_mode);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                ui.label(
                    egui::RichText::new("融合引擎")
                        .font(fonts::bold(11.5))
                        .color(theme.muted()),
                );
                for (mode_id, label, tip) in [
                    (
                        core::FUSION_MODE_FAST_MASK,
                        "快速融合 (~22s)",
                        "内置两阶段分区 Mask：兼顾位置控制、画风对比度与出图速度（推荐日常）",
                    ),
                    (
                        core::FUSION_MODE_COUPLE,
                        "强分离防串色 (~45s)",
                        "PCLazyTextEncode 跨注意力 COUPLE：服饰分离最稳，但挂 LoRA 时耗时翻倍",
                    ),
                    (
                        core::FUSION_MODE_DIRECT,
                        "直连融图 (~18s)",
                        "跳过分区 Mask 直接合并提示词：光影/LoRA 质感最纯，但不锁左右位置",
                    ),
                ] {
                    let kind = if cur_mode == mode_id {
                        ButtonKind::Primary
                    } else {
                        ButtonKind::Secondary
                    };
                    if button_sized(ui, cx, kind, ButtonSize::Sm, label, None, true)
                        .on_hover_text(tip)
                        .clicked()
                    {
                        state.multi_tab.params.fusion_mode = mode_id.to_owned();
                        *changed = true;
                    }
                }
            });
            if cur_mode == core::FUSION_MODE_FAST_MASK {
                ui.add_space(6.0);
                let avail_w = ui.available_width();
                let slider_gap = 12.0;
                let col_w = ((avail_w - slider_gap) * 0.5).max(130.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = slider_gap;
                    ui.allocate_ui_with_layout(
                        Vec2::new(col_w, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "分离强度（分区占比） {:.0}%",
                                        state.multi_tab.params.region_stage_end * 100.0
                                    ))
                                    .font(fonts::regular(11.5))
                                    .color(theme.text()),
                                );
                            });
                            if f64_slider(
                                ui,
                                theme,
                                &mut state.multi_tab.params.region_stage_end,
                                0.15..=0.80,
                                (col_w - 8.0).max(80.0),
                            ) {
                                *changed = true;
                            }
                        },
                    );
                    ui.allocate_ui_with_layout(
                        Vec2::new(col_w, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "全局底图权重 {:.2}",
                                        state.multi_tab.params.region_global_strength
                                    ))
                                    .font(fonts::regular(11.5))
                                    .color(theme.text()),
                                );
                            });
                            if f64_slider(
                                ui,
                                theme,
                                &mut state.multi_tab.params.region_global_strength,
                                0.0..=1.0,
                                (col_w - 8.0).max(80.0),
                            ) {
                                *changed = true;
                            }
                        },
                    );
                });
                muted_label(
                    ui,
                    theme,
                    "提示：全局底权压低到 0.40–0.60 可避免三重叠加冲淡画风与对比度；分离强度拉高更防串色。",
                );
            }
            // 检测启用 LoRA 缺失的触发词，提供一键补齐按钮
            let lower_global = state.multi_tab.params.global_prompt.to_ascii_lowercase();
            let mut missing_triggers: Vec<String> = Vec::new();
            for lora in state.multi_tab.params.base.loras.iter().filter(|l| l.active) {
                for raw_tw in &lora.trigger_words {
                    let tw = raw_tw.trim();
                    if !tw.is_empty()
                        && !lower_global.contains(&tw.to_ascii_lowercase())
                        && !missing_triggers
                            .iter()
                            .any(|x| x.eq_ignore_ascii_case(tw))
                    {
                        missing_triggers.push(tw.to_owned());
                    }
                }
            }
            if !missing_triggers.is_empty() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                    let preview_tw = missing_triggers.join(", ");
                    ui.label(
                        egui::RichText::new(format!("检测到 LoRA 触发词未加入全局：{preview_tw}"))
                            .font(fonts::regular(11.5))
                            .color(theme.warning()),
                    );
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "一键插入触发词",
                        Some("Plus"),
                        true,
                    )
                    .clicked()
                    {
                        let cur = state.multi_tab.params.global_prompt.trim();
                        state.multi_tab.params.global_prompt = if cur.is_empty() {
                            preview_tw
                        } else {
                            format!("{preview_tw}, {cur}")
                        };
                        *changed = true;
                    }
                });
            }
            ui.add_space(6.0);
            let compiled = xyz_core::workflow::compile_multi_prompt_preview(
                &state.multi_tab.params,
                0,
                &state.wildcards,
            );
            let preview = xyz_ui::widgets::ellipsize(
                ui,
                &compiled,
                fonts::regular(11.5),
                (ui.available_width() - 8.0).max(120.0),
            );
            ui.label(
                egui::RichText::new(preview)
                    .font(fonts::regular(11.5))
                    .color(theme.muted()),
            )
            .on_hover_text(compiled);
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

    let mut selected_preset: Option<MultiLayoutPreset> = None;
    let mut reload = false;
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("构图模板")
                        .font(fonts::bold(13.0))
                        .color(theme.text()),
                );
                muted_label(ui, theme, "（英文标签 · 自动同步推荐比例）");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Ghost,
                        ButtonSize::Sm,
                        "刷新模板",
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
                    let active = &state.multi_tab.layout_category == cat;
                    let label = format!("{cat} ({count})");
                    if button_sized(
                        ui,
                        cx,
                        if active {
                            ButtonKind::Primary
                        } else {
                            ButtonKind::Secondary
                        },
                        ButtonSize::Sm,
                        &label,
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
                        "画幅推荐：{}\n全局：{}\n图层：{} 个角色 / {} 个道具{}",
                        if preset.suggested_aspect.is_empty() {
                            "保持当前"
                        } else {
                            preset.suggested_aspect.as_str()
                        },
                        preset.global_prompt,
                        preset.chars.len(),
                        preset.objects.len(),
                        if preset.bg_caption.trim().is_empty() {
                            ""
                        } else {
                            " / 含背景"
                        },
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
        state.multi_tab.selected_id = state
            .multi_tab
            .params
            .characters
            .iter()
            .find(|c| core::normalize_layer_kind(&c.kind) == core::LAYER_KIND_CHARACTER)
            .or_else(|| state.multi_tab.params.characters.first())
            .map(|c| c.id.clone())
            .unwrap_or_default();
        let msg = if synced {
            format!(
                "已套用「{}」（已同步比例 {}×{}）",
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
                canvas_panel(ui, cx, theme, state, changed);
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

fn canvas_panel(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    changed: &mut bool,
) {
    let canvas_w = state.multi_tab.params.canvas_width.max(1) as f32;
    let canvas_h = state.multi_tab.params.canvas_height.max(1) as f32;
    let overlaps = core::find_overlap_regions(&state.multi_tab.params.characters);

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("分层画框画布")
                .font(fonts::bold(13.0))
                .color(theme.text()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !overlaps.is_empty() {
                ui.label(
                    egui::RichText::new(format!("角色重叠: {}", overlaps.len()))
                        .font(fonts::bold(11.0))
                        .color(theme.warning()),
                );
            }
            muted_label(
                ui,
                theme,
                &format!(
                    "{}×{}",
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

    let mut visible: Vec<MultiCharacter> = state
        .multi_tab
        .params
        .characters
        .iter()
        .filter(|c| c.enabled)
        .cloned()
        .collect();
    visible.sort_by_key(|c| core::layer_kind_order(&c.kind));
    for character in &visible {
        let kind = core::normalize_layer_kind(&character.kind);
        let region = mask_rect(rect, &character.mask);
        let color = parse_hex_color(&character.color).unwrap_or(theme.accent());
        let selected = character.id == state.multi_tab.selected_id;
        let fill_alpha = match kind {
            core::LAYER_KIND_BACKGROUND => {
                if selected {
                    0.16
                } else {
                    0.07
                }
            }
            core::LAYER_KIND_OBJECT => {
                if selected {
                    0.30
                } else {
                    0.20
                }
            }
            _ => {
                if selected {
                    0.34
                } else {
                    0.24
                }
            }
        };
        painter.rect_filled(region, 4.0, with_alpha(color, fill_alpha));
        let stroke = if selected {
            Stroke::new(2.0, theme.accent())
        } else {
            Stroke::new(1.2, color)
        };
        if kind == core::LAYER_KIND_CHARACTER {
            painter.rect_stroke(region, 4.0, stroke, StrokeKind::Inside);
        } else {
            dashed_rect(&painter, region, stroke);
        }
        let caption = format!(
            "[{}] {} · ×{:.1} · 羽{:.0}",
            core::layer_kind_label(kind),
            character.name,
            character.weight,
            character.feather
        );
        let label = xyz_ui::widgets::ellipsize(
            ui,
            &caption,
            fonts::bold(11.5),
            (region.width() - 12.0).max(20.0),
        );
        let label_y = if kind == core::LAYER_KIND_BACKGROUND {
            region.top() + 6.0
        } else {
            region.top() + 4.0
        };
        painter.text(
            Pos2::new(region.left() + 6.0, label_y),
            Align2::LEFT_TOP,
            label,
            fonts::bold(11.5),
            Color32::from_rgb(245, 245, 244),
        );
        if kind != core::LAYER_KIND_BACKGROUND || selected {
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
        painter.rect_filled(region, 0.0, with_alpha(theme.warning(), 0.14));
        dashed_rect(&painter, region, Stroke::new(1.0, theme.warning()));
    }
    if visible.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "套用构图模板或添加图层框即可开始",
            fonts::regular(13.0),
            theme.muted(),
        );
    }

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

    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for (kind, label) in [
            (core::LAYER_KIND_CHARACTER, "角色框"),
            (core::LAYER_KIND_OBJECT, "道具框"),
            (core::LAYER_KIND_BACKGROUND, "背景框"),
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
        // 当前选中图层快捷排布
        if !state.multi_tab.selected_id.is_empty() {
            for (preset_label, rect_vals) in [
                ("左半", (0.04, 0.08, 0.48, 0.84)),
                ("右半", (0.48, 0.08, 0.48, 0.84)),
                ("居中", (0.18, 0.08, 0.64, 0.84)),
            ] {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    preset_label,
                    None,
                    true,
                )
                .on_hover_text("将当前选中画框一键对齐到该位置")
                .clicked()
                {
                    let sel = state.multi_tab.selected_id.clone();
                    if let Some(c) = state
                        .multi_tab
                        .params
                        .characters
                        .iter_mut()
                        .find(|c| c.id == sel)
                    {
                        c.mask.x = rect_vals.0;
                        c.mask.y = rect_vals.1;
                        c.mask.width = rect_vals.2;
                        c.mask.height = rect_vals.3;
                        *changed = true;
                    }
                }
            }
        }
    });
}

fn character_tab(
    ui: &mut Ui,
    theme: &Theme,
    character: &MultiCharacter,
    color: Color32,
    active: bool,
) -> egui::Response {
    let label = format!(
        "{} · {}",
        core::layer_kind_label(&character.kind),
        if character.name.trim().is_empty() {
            "未命名"
        } else {
            character.name.trim()
        }
    );
    let font = fonts::regular(12.0);
    let text_w = xyz_ui::widgets::text_width(ui, &label, font.clone()).min(130.0);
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
    let dot_color = if character.enabled {
        color
    } else {
        theme.muted()
    };
    painter.circle_filled(
        Pos2::new(rect.left() + 13.0, rect.center().y),
        4.0,
        dot_color,
    );
    let shown = xyz_ui::widgets::ellipsize(ui, &label, font.clone(), text_w + 4.0);
    painter.text(
        Pos2::new(rect.left() + 23.0, rect.center().y),
        Align2::LEFT_CENTER,
        shown,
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
            egui::RichText::new("图层框控制")
                .font(fonts::bold(13.0))
                .color(theme.text()),
        );
    });
    ui.add_space(6.0);

    let characters = state.multi_tab.params.characters.clone();
    let mut select_id: Option<String> = None;
    ui.horizontal_wrapped(|ui| {
        for character in &characters {
            let color = parse_hex_color(&character.color).unwrap_or(theme.accent());
            if character_tab(
                ui,
                theme,
                character,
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
        muted_label(ui, theme, "暂无图层框，套用构图模板或点击画布下方按钮新增");
        return;
    }
    let active_index = characters
        .iter()
        .position(|c| c.id == state.multi_tab.selected_id)
        .unwrap_or(0);
    let active = characters[active_index].clone();
    let mut next = active.clone();
    let mut local = false;
    let mut full_canvas = false;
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
                if text_input(ui, theme, &mut next.name, "图层名称", name_w).changed() {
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
            if crate::screens::prompt::prompt_field(
                ui,
                cx,
                state,
                crate::screens::prompt::PromptFieldKey::MultiCharacter(active_index),
                &mut next.prompt,
                "输入该图层英文标签（Danbooru Tags）",
                3,
                prompt_w,
            ) {
                local = true;
            }
            ui.add_space(4.0);
            let gap = 10.0;
            let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(80.0);
            let mut kind = core::normalize_layer_kind(&next.kind).to_owned();
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, theme, "图层类型", |ui| {
                        let opts = [
                            (core::LAYER_KIND_CHARACTER.to_owned(), "角色"),
                            (core::LAYER_KIND_BACKGROUND.to_owned(), "背景"),
                            (core::LAYER_KIND_OBJECT.to_owned(), "道具"),
                        ];
                        if select(ui, theme, "multi-layer-kind", &mut kind, &opts, w) {
                            next.kind = kind.clone();
                            local = true;
                        }
                    });
                }
                1 => {
                    field(ui, theme, &format!("权重 {:.2}", next.weight), |ui| {
                        if f64_slider(ui, theme, &mut next.weight, 0.0..=2.0, (w - 4.0).max(40.0)) {
                            local = true;
                        }
                    });
                }
                _ => {
                    field(ui, theme, &format!("羽化 {:.0}px", next.feather), |ui| {
                        if f64_slider(
                            ui,
                            theme,
                            &mut next.feather,
                            0.0..=80.0,
                            (w - 4.0).max(40.0),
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
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "铺满画布",
                    Some("Maximize2"),
                    true,
                )
                .clicked()
                {
                    full_canvas = true;
                }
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
            });
        });

    if full_canvas {
        if let Some(character) = state.multi_tab.params.characters.get_mut(active_index) {
            core::set_full_canvas(&mut character.mask);
        }
        *changed = true;
    } else if balance {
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
    fn hit_test_prefers_character_over_background() {
        let canvas = canvas();
        let mut layers = Vec::new();
        layers = core::add_layer(&layers, core::LAYER_KIND_CHARACTER);
        layers[0].mask.x = 0.2;
        layers[0].mask.y = 0.2;
        layers[0].mask.width = 0.4;
        layers[0].mask.height = 0.4;
        // 背景框后添加（位于 vec 末尾），但命中检测必须优先选中角色框。
        layers = core::add_layer(&layers, core::LAYER_KIND_BACKGROUND);
        let char_center = mask_rect(canvas, &layers[0].mask).center();
        let hit = hit_test(canvas, &layers, char_center).unwrap();
        assert_eq!(hit.0, layers[0].id);
        let corner = Pos2::new(canvas.left() + 10.0, canvas.top() + 10.0);
        let bg_hit = hit_test(canvas, &layers, corner).unwrap();
        assert_eq!(bg_hit.0, layers[1].id);
    }
}
