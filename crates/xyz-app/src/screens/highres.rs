//! S2.6 高清修复页签（对齐 `HighresGenerationPanel.tsx` + `DetailerControls.tsx` + `PresetBar.tsx`）。
//!
//! 参数存 `comfyui_highres_params`（与前端 `HighresParams` 同 JSON）；预设复用 `comfyui_presets`（target=highres）。

use egui::{Align, Context, Id, Layout, Sense, Ui, Vec2};
use serde_json::Value;
use xyz_core::workflow::{resolve_seed, DetailerParams, HighresParams};
use xyz_ui::fonts;
use xyz_ui::widgets::{
    button, button_sized_w, checkbox, checkbox_field, field, modal, modal_actions, muted_label,
    number_input, select, slider_f32, text_input, toggle_grid, ButtonKind, ButtonSize, UiCtx,
};

use crate::generation::JobMeta;
use crate::screens::default::PATH_PRESETS;
use crate::screens::default::{Preset, PresetModal};
use crate::screens::resolution_selector;
use crate::state::AppState;

pub const HIGHRES_PARAMS_KEY: &str = "comfyui_highres_params";

pub struct HighresTabState {
    pub params: HighresParams,
    pub selected_preset: String,
    pub preset_modal: Option<PresetModal>,
    pub preset_draft: String,
    pub status: String,
    pub status_until: f64,
    pub tipo_panel_open: bool,
}

impl Default for HighresTabState {
    fn default() -> Self {
        Self {
            params: HighresParams::default(),
            selected_preset: String::new(),
            preset_modal: None,
            preset_draft: String::new(),
            status: String::new(),
            status_until: 0.0,
            tipo_panel_open: false,
        }
    }
}

impl HighresTabState {
    pub fn flash(&mut self, text: impl Into<String>, now: f64) {
        self.status = text.into();
        self.status_until = now + 3.2;
    }
}

pub fn highres_job_meta(params: &HighresParams) -> JobMeta {
    let base = &params.base;
    let (width, height) = if params.enable_upscale {
        (
            (base.width as f64 * params.scale_by).round() as i64,
            (base.height as f64 * params.scale_by).round() as i64,
        )
    } else {
        (base.width, base.height)
    };
    let seed = if params.sync_highres_seed {
        resolve_seed(base.seed, base.randomize_seed)
    } else {
        resolve_seed(params.highres_seed, params.randomize_highres_seed)
    };
    JobMeta {
        label: "高清修复".to_owned(),
        width,
        height,
        steps: params.highres_steps,
        seed,
    }
}

fn grid_row(ui: &mut Ui, gap: f32, col_w: f32, mut add: impl FnMut(&mut Ui, usize, f32)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for col in 0..3 {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(col_w, 62.0), Sense::hover());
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
    theme: &xyz_ui::tokens::Theme,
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

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let now = ui.input(|i| i.time);
    if state.highres_tab.status_until > 0.0 && now > state.highres_tab.status_until {
        state.highres_tab.status.clear();
        state.highres_tab.status_until = 0.0;
    }
    header(ui, cx, state, now);
    ui.add_space(4.0);
    xyz_ui::widgets::divider(ui, &theme);
    ui.add_space(8.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();

    let mut changed = false;
    let mut toggles: [(&str, bool); 6] = [
        ("高清放大", state.highres_tab.params.enable_upscale),
        ("全图修复", state.highres_tab.params.enable_segs_detailer),
        ("脸部修复", state.highres_tab.params.enable_face_detailer),
        ("眼部修复", state.highres_tab.params.enable_eyes_detailer),
        ("NSFW修复", state.highres_tab.params.enable_nsfw_detailer),
        ("手部修复", state.highres_tab.params.enable_hand_detailer),
    ];
    if toggle_grid(ui, &theme, &mut toggles) {
        let p = &mut state.highres_tab.params;
        p.enable_upscale = toggles[0].1;
        p.enable_segs_detailer = toggles[1].1;
        p.enable_face_detailer = toggles[2].1;
        p.enable_eyes_detailer = toggles[3].1;
        p.enable_nsfw_detailer = toggles[4].1;
        p.enable_hand_detailer = toggles[5].1;
        changed = true;
    }
    ui.add_space(8.0);

    img2img_row(ui, cx, state, &ctx, &mut changed);
    ui.add_space(8.0);

    let options = state.default_tab.options.clone();
    let gap = 14.0;
    let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(160.0);

    // 行 1：大模型 / 宽高比 / 百万像素
    let mut checkpoint = state.highres_tab.params.base.checkpoint.clone();
    let checkpoints = options.checkpoints.clone();
    let resolution_available = options.resolution_selector_available;
    grid_row(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "大模型", |ui| {
                let opts: Vec<(String, &str)> = checkpoints
                    .iter()
                    .map(|c| (c.clone(), c.as_str()))
                    .collect();
                if select(ui, &theme, "highres-ckpt", &mut checkpoint, &opts, w) {
                    changed = true;
                }
            });
        }
        1 => {
            if resolution_selector::aspect_ratio_field(
                ui,
                &theme,
                &mut state.highres_tab.params.base,
                "highres-ratio",
                w,
            ) {
                changed = true;
            }
        }
        _ => {
            if resolution_selector::megapixels_field(
                ui,
                &theme,
                &mut state.highres_tab.params.base,
                w,
            ) {
                changed = true;
            }
        }
    });
    if checkpoint != state.highres_tab.params.base.checkpoint {
        state.highres_tab.params.base.checkpoint = checkpoint;
        changed = true;
    }

    // 行 2：倍数 / 翻转宽高 / 批量
    let mut batch = state.highres_tab.params.base.batch_size;
    let mut flip = false;
    grid_row(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            if resolution_selector::multiple_field(
                ui,
                &theme,
                &mut state.highres_tab.params.base,
                "highres-multiple",
                w,
            ) {
                changed = true;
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
    if flip && resolution_selector::flip_resolution(&mut state.highres_tab.params.base) {
        changed = true;
    }
    if batch != state.highres_tab.params.base.batch_size {
        state.highres_tab.params.base.batch_size = batch;
        changed = true;
    }
    resolution_selector::resolution_hint(
        ui,
        &theme,
        &state.highres_tab.params.base,
        resolution_available,
    );

    // 行 3：Seed / 随机 seed / Steps
    let mut seed = state.highres_tab.params.base.seed as i64;
    let mut randomize = state.highres_tab.params.base.randomize_seed;
    let mut steps = state.highres_tab.params.base.steps;
    grid_row(ui, gap, col_w, |ui, col, w| match col {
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
        let base = &mut state.highres_tab.params.base;
        base.seed = seed as f64;
        base.randomize_seed = randomize;
        base.steps = steps;
    }

    // 行 4：CFG / 降噪 / 采样器
    let mut cfg = state.highres_tab.params.base.cfg;
    let mut denoise = state.highres_tab.params.base.denoise;
    let mut sampler = state.highres_tab.params.base.sampler_name.clone();
    let samplers = options.samplers.clone();
    grid_row(ui, gap, col_w, |ui, col, w| match col {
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
                if select(ui, &theme, "highres-sampler", &mut sampler, &opts, w) {
                    changed = true;
                }
            });
        }
    });
    if changed {
        let base = &mut state.highres_tab.params.base;
        base.cfg = cfg;
        base.denoise = denoise;
        base.sampler_name = sampler;
    }

    // 行 5：调度器 / 输出路径预设 / 输出前缀
    let mut scheduler = state.highres_tab.params.base.scheduler.clone();
    let mut prefix = state.highres_tab.params.base.filename_prefix.clone();
    let mut path_label = PATH_PRESETS
        .iter()
        .find(|(_, v)| *v == prefix)
        .map(|(l, _)| (*l).to_owned())
        .unwrap_or_else(|| "custom".to_owned());
    let schedulers = options.schedulers.clone();
    grid_row(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "调度器", |ui| {
                let opts: Vec<(String, &str)> =
                    schedulers.iter().map(|s| (s.clone(), s.as_str())).collect();
                if select(ui, &theme, "highres-scheduler", &mut scheduler, &opts, w) {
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
                if select(ui, &theme, "highres-path", &mut path_label, &opts, w) {
                    if let Some((_, value)) = PATH_PRESETS.iter().find(|(l, _)| *l == path_label) {
                        prefix = (*value).to_owned();
                        changed = true;
                    }
                }
            });
        }
        _ => {
            field(ui, &theme, "输出前缀", |ui| {
                if text_input(
                    ui,
                    &theme,
                    &mut prefix,
                    "高清修复/%date:yyyy-MM-dd%/ComfyUI",
                    w,
                )
                .changed()
                {
                    changed = true;
                }
            });
        }
    });
    if changed {
        let base = &mut state.highres_tab.params.base;
        base.scheduler = scheduler;
        base.filename_prefix = prefix;
    }

    ui.add_space(6.0);
    // 提示词分块 / TIPO 开关行
    let toggle_theme = cx.theme.clone();
    let mut blocks_toggled = false;
    let mut tipo_toggled = false;
    ui.horizontal_wrapped(|ui| {
        let before = state.highres_tab.params.base.blocks_enabled();
        if crate::screens::prompt_blocks::blocks_toggle(
            ui,
            &toggle_theme,
            &mut state.highres_tab.params.base,
            "分块输入",
        ) {
            blocks_toggled = before != state.highres_tab.params.base.blocks_enabled();
        }
        ui.add_space(10.0);
        let before_tipo = state.highres_tab.params.base.tipo_enabled();
        if crate::screens::tipo_panel::tipo_toggle_row(
            ui,
            &toggle_theme,
            &mut state.highres_tab.params.base.tipo,
            "TIPO 提示词优化",
        ) {
            tipo_toggled = true;
            if !before_tipo && state.highres_tab.params.base.tipo_enabled() {
                state.highres_tab.tipo_panel_open = true;
                state.highres_tab.params.base.ensure_prompt_blocks();
            }
        }
        if let Some(tipo) = state
            .highres_tab
            .params
            .base
            .tipo
            .as_ref()
            .filter(|t| t.enabled)
        {
            ui.add_space(6.0);
            muted_label(
                ui,
                &toggle_theme,
                &crate::screens::tipo_panel::tipo_summary(tipo),
            );
        }
    });
    if blocks_toggled || tipo_toggled {
        changed = true;
    }

    let prompt_w = ((ui.available_width() - 14.0) / 2.0).max(160.0);
    let lint_ctx = crate::screens::prompt::lint_context(
        &state.highres_tab.params.base.loras,
        &state.wildcards,
    );
    let neg_collapsed = state
        .prompt
        .prompt_collapsed(crate::screens::prompt::PromptFieldKey::HighresNegative);
    if state.highres_tab.params.base.blocks_enabled() {
        let loras = state.highres_tab.params.base.loras.clone();
        let wildcards = state.wildcards.clone();
        let mut blocks = state
            .highres_tab
            .params
            .base
            .prompt_blocks
            .clone()
            .unwrap_or_default();
        let mut positive = state.highres_tab.params.base.positive_prompt.clone();
        let mut negative = state.highres_tab.params.base.negative_prompt.clone();
        let mut prompt_changed = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            ui.allocate_ui_with_layout(
                Vec2::new(prompt_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(prompt_w);
                    if crate::screens::prompt_blocks::prompt_blocks_editor(
                        ui,
                        cx,
                        state,
                        &mut blocks,
                        &mut positive,
                        crate::screens::prompt::PromptFieldKey::HighresBlock,
                        crate::screens::prompt::TagBlockTarget::HighresPromptBlock,
                        &loras,
                        &wildcards,
                        prompt_w,
                        true,
                    ) {
                        prompt_changed = true;
                    }
                },
            );
            if crate::screens::prompt::prompt_field(
                ui,
                cx,
                state,
                crate::screens::prompt::PromptFieldKey::HighresNegative,
                &mut negative,
                "输入反向提示词",
                4,
                prompt_w,
            ) {
                prompt_changed = true;
            }
        });
        if prompt_changed {
            state.highres_tab.params.base.prompt_blocks = Some(blocks);
            state.highres_tab.params.base.positive_prompt = positive;
            state.highres_tab.params.base.negative_prompt = negative;
            changed = true;
        }
        if !neg_collapsed {
            let mut prompt_changed = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                ui.allocate_exact_size(Vec2::new(prompt_w, 1.0), Sense::hover());
                let mut negative = state.highres_tab.params.base.negative_prompt.clone();
                if let Some(next) = crate::screens::prompt::prompt_tag_blocks(
                    ui,
                    cx,
                    state,
                    crate::screens::prompt::TagBlockTarget::HighresNegative,
                    crate::screens::prompt::EditorSide::Negative,
                    &negative,
                ) {
                    negative = next;
                    state.highres_tab.params.base.negative_prompt = negative.clone();
                    prompt_changed = true;
                }
                let mut expanded = state
                    .prompt
                    .lint_expanded(crate::screens::prompt::TagBlockTarget::HighresNegative);
                if let Some(next) = crate::screens::prompt::prompt_lint_badge(
                    ui,
                    cx,
                    &negative,
                    &lint_ctx,
                    &mut expanded,
                    None,
                ) {
                    state.highres_tab.params.base.negative_prompt = next;
                    prompt_changed = true;
                }
                state.prompt.set_lint_expanded(
                    crate::screens::prompt::TagBlockTarget::HighresNegative,
                    expanded,
                );
            });
            if prompt_changed {
                changed = true;
            }
        }
    } else {
        let mut positive = state.highres_tab.params.base.positive_prompt.clone();
        let mut negative = state.highres_tab.params.base.negative_prompt.clone();
        let mut prompt_changed = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            if crate::screens::prompt::prompt_field(
                ui,
                cx,
                state,
                crate::screens::prompt::PromptFieldKey::HighresPositive,
                &mut positive,
                "输入正向提示词",
                4,
                prompt_w,
            ) {
                prompt_changed = true;
            }
            if crate::screens::prompt::prompt_field(
                ui,
                cx,
                state,
                crate::screens::prompt::PromptFieldKey::HighresNegative,
                &mut negative,
                "输入反向提示词",
                4,
                prompt_w,
            ) {
                prompt_changed = true;
            }
        });
        if prompt_changed {
            state.highres_tab.params.base.positive_prompt = positive;
            state.highres_tab.params.base.negative_prompt = negative;
            changed = true;
        }

        let positive = state.highres_tab.params.base.positive_prompt.clone();
        let negative = state.highres_tab.params.base.negative_prompt.clone();
        let pos_collapsed = state
            .prompt
            .prompt_collapsed(crate::screens::prompt::PromptFieldKey::HighresPositive);
        let (new_positive, new_negative) = crate::screens::prompt::prompt_tag_blocks_pair_masked(
            ui,
            cx,
            state,
            crate::screens::prompt::TagBlockTarget::HighresPositive,
            crate::screens::prompt::TagBlockTarget::HighresNegative,
            &positive,
            &negative,
            &lint_ctx,
            !pos_collapsed,
            !neg_collapsed,
        );
        if let Some(next) = new_positive {
            state.highres_tab.params.base.positive_prompt = next;
            changed = true;
        }
        if let Some(next) = new_negative {
            state.highres_tab.params.base.negative_prompt = next;
            changed = true;
        }
    }

    // TIPO 提示词优化
    ui.add_space(8.0);
    let mut tipo = state.highres_tab.params.base.tipo.clone();
    let mut open = state.highres_tab.tipo_panel_open;
    let action = crate::screens::tipo_panel::tipo_section(ui, cx, &options, &mut tipo, &mut open);
    state.highres_tab.tipo_panel_open = open;
    match action {
        crate::screens::tipo_panel::TipoAction::None => {}
        crate::screens::tipo_panel::TipoAction::Changed => {
            state.highres_tab.params.base.tipo = tipo;
            changed = true;
        }
        crate::screens::tipo_panel::TipoAction::Reset => {
            state.highres_tab.params.base.tipo = Some(xyz_core::tipo::TipoParams::default());
            changed = true;
        }
        crate::screens::tipo_panel::TipoAction::CopyToOthers => {
            state.highres_tab.params.base.tipo = tipo;
            state.copy_tipo_to_other_tabs(ui.ctx(), crate::tabs::TabId::Highres);
            changed = true;
        }
    }

    ui.add_space(8.0);
    lora_list(ui, cx, state, &mut changed);

    ui.add_space(8.0);
    highres_controls(ui, cx, state, &options, &mut changed);

    ui.add_space(8.0);
    detailer_grid(ui, cx, state, &options, &mut changed);

    if changed {
        state.persist_highres_params();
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
        let flex_w = ((ui.available_width() - 8.0) / 2.0).max(120.0);
        if button_sized_w(
            ui,
            cx,
            ButtonKind::Primary,
            ButtonSize::Md,
            if running {
                "生成中…"
            } else {
                "开始修复"
            },
            Some("ImageUp"),
            !running,
            flex_w,
        )
        .clicked()
        {
            state.start_highres_generation(&ctx);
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
            state.simple_lora.target = Some("highres".to_owned());
        }
        if !state.highres_tab.status.is_empty() {
            muted_label(ui, &theme, &state.highres_tab.status);
        }
    });

    preset_modal(&ctx, cx, state, now);
}

fn header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let theme = cx.theme.clone();
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        cx.icon(ui, "ImageUp", rect, theme.accent());
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("高清修复")
                .font(fonts::bold(17.0))
                .color(theme.text()),
        );
        ui.add_space(10.0);
        let action = crate::screens::preset_bar::preset_bar(
            ui,
            cx,
            state,
            crate::screens::preset_bar::PresetTarget::Highres,
            now,
        );
        if let crate::screens::preset_bar::PresetBarAction::Apply(preset) = action {
            if let Ok(mut parsed) = serde_json::from_value::<HighresParams>(preset.snapshot.clone())
            {
                parsed.base.ensure_resolution();
                state.highres_tab.params = parsed;
                state.persist_highres_params();
                state
                    .highres_tab
                    .flash(format!("已应用预设「{}」", preset.name), now);
            } else {
                state.highres_tab.flash("预设快照与高清修复参数不兼容", now);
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
        .highres_tab
        .params
        .base
        .img2img
        .clone()
        .unwrap_or_default();
    let mut denoise = state.highres_tab.params.base.denoise;
    let batch_size = state.highres_tab.params.base.batch_size;
    let methods = state.default_tab.options.image_scale_methods.clone();
    let outcome = crate::screens::default::img2img_panel(
        ui,
        cx,
        &theme,
        &mut img2img,
        &mut denoise,
        batch_size,
        &methods,
        "highres-i2i",
    );
    if outcome.pick {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("图片", &["png", "jpg", "jpeg", "webp", "bmp"])
            .pick_file()
        {
            crate::screens::default::spawn_upload_reference(ctx, state, path, "highres");
        }
    }
    if outcome.changed {
        state.highres_tab.params.base.img2img = Some(img2img);
        state.highres_tab.params.base.denoise = denoise;
        *changed = true;
    }
}

fn lora_list(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, changed: &mut bool) {
    let mut loras = state.highres_tab.params.base.loras.clone();
    let outcome = crate::screens::lora_chips::lora_chips(ui, cx, state, &mut loras);
    if outcome.changed {
        state.highres_tab.params.base.loras = loras;
        *changed = true;
    }
    if let Some(detail) = outcome.detail {
        crate::screens::lora_chips::open_selection_detail(state, ui.ctx(), &detail);
    }
}

fn highres_controls(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    options: &crate::generation::Options,
    changed: &mut bool,
) {
    let theme = cx.theme.clone();
    let gap = 14.0;
    let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(160.0);
    let mut p = state.highres_tab.params.clone();
    let mut local_changed = false;

    grid_row(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "同步基础 Seed", |ui| {
                if checkbox(ui, &theme, &mut p.sync_highres_seed, "同步").changed() {
                    local_changed = true;
                }
            });
        }
        1 => {
            let mut seed = p.highres_seed as i64;
            field(
                ui,
                &theme,
                if p.randomize_highres_seed {
                    "高修 seed（随机）"
                } else {
                    "高修 seed"
                },
                |ui| {
                    let enabled = !p.sync_highres_seed && !p.randomize_highres_seed;
                    ui.add_enabled_ui(enabled, |ui| {
                        if number_input(
                            ui,
                            &theme,
                            &mut seed,
                            0..=(xyz_core::workflow::MAX_SEED as i64),
                            w,
                        )
                        .changed()
                        {
                            local_changed = true;
                        }
                    });
                },
            );
            p.highres_seed = seed as f64;
        }
        _ => {
            if !p.sync_highres_seed {
                field(ui, &theme, "随机高修 seed", |ui| {
                    if checkbox(ui, &theme, &mut p.randomize_highres_seed, "随机").changed() {
                        local_changed = true;
                    }
                });
            }
        }
    });

    let mut upscale_method = p.upscale_method.clone();
    let mut scale_by = p.scale_by;
    let mut highres_steps = p.highres_steps;
    let mut highres_cfg = p.highres_cfg;
    let mut highres_denoise = p.highres_denoise;
    let methods = options.upscale_methods.clone();
    grid_row(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "放大方法", |ui| {
                let opts: Vec<(String, &str)> =
                    methods.iter().map(|m| (m.clone(), m.as_str())).collect();
                if select(ui, &theme, "highres-upscale", &mut upscale_method, &opts, w) {
                    local_changed = true;
                }
            });
        }
        1 => {
            field(ui, &theme, "放大倍率", |ui| {
                if f64_slider(ui, &theme, &mut scale_by, 1.0..=8.0, w) {
                    local_changed = true;
                }
            });
        }
        _ => {
            field(ui, &theme, "高修步数", |ui| {
                if number_input(ui, &theme, &mut highres_steps, 1..=200, w).changed() {
                    local_changed = true;
                }
            });
        }
    });
    grid_row(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "高修 CFG", |ui| {
                if f64_slider(ui, &theme, &mut highres_cfg, 0.0..=30.0, w) {
                    local_changed = true;
                }
            });
        }
        1 => {
            field(ui, &theme, "高修重绘", |ui| {
                if f64_slider(ui, &theme, &mut highres_denoise, 0.0..=1.0, w) {
                    local_changed = true;
                }
            });
        }
        _ => {}
    });
    if local_changed {
        p.upscale_method = upscale_method;
        p.scale_by = scale_by;
        p.highres_steps = highres_steps;
        p.highres_cfg = highres_cfg;
        p.highres_denoise = highres_denoise;
        state.highres_tab.params = p;
        *changed = true;
    }
    let _ = cx;
}

fn detailer_grid(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    options: &crate::generation::Options,
    changed: &mut bool,
) {
    let theme = cx.theme.clone();
    let p = state.highres_tab.params.clone();
    let mut local_changed = false;
    let mut updated = p.clone();
    let samplers = options.samplers.clone();
    let schedulers = options.schedulers.clone();
    let detectors = options.detectors.clone();
    let mut panels: Vec<(&str, Option<&str>, DetailerParams)> = Vec::new();
    if p.enable_segs_detailer {
        panels.push(("全图修复参数", None, p.segs_detailer.clone()));
    }
    if p.enable_hand_detailer {
        panels.push(("手部修复参数", Some("hand"), p.hand_detailer.clone()));
    }
    if p.enable_face_detailer {
        panels.push(("脸部修复参数", Some("face"), p.face_detailer.clone()));
    }
    if p.enable_eyes_detailer {
        panels.push(("眼部修复参数", Some("eyes"), p.eyes_detailer.clone()));
    }
    if p.enable_nsfw_detailer {
        panels.push(("NSFW修复参数", Some("nsfw"), p.nsfw_detailer.clone()));
    }
    if panels.is_empty() {
        return;
    }
    ui.add_space(4.0);
    for (index, (title, detector_key, mut detailer)) in panels.into_iter().enumerate() {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        let _ = rect;
        ui.label(
            egui::RichText::new(title)
                .font(fonts::bold(13.0))
                .color(theme.text()),
        );
        ui.add_space(4.0);
        let gap = 12.0;
        let col_w = ((ui.available_width() - gap) / 2.0).max(140.0);
        if let Some(key) = detector_key {
            let mut detector = match key {
                "hand" => updated.hand_detector.clone(),
                "face" => updated.face_detector.clone(),
                "eyes" => updated.eyes_detector.clone(),
                _ => updated.nsfw_detector.clone(),
            };
            field(ui, &theme, "检测器", |ui| {
                let opts: Vec<(String, &str)> =
                    detectors.iter().map(|d| (d.clone(), d.as_str())).collect();
                if select(
                    ui,
                    &theme,
                    ("highres-det", key),
                    &mut detector,
                    &opts,
                    320.0,
                ) {
                    match key {
                        "hand" => updated.hand_detector = detector.clone(),
                        "face" => updated.face_detector = detector.clone(),
                        "eyes" => updated.eyes_detector = detector.clone(),
                        _ => updated.nsfw_detector = detector.clone(),
                    }
                    local_changed = true;
                }
            });
        }
        let mut guide = detailer.guide_size as i64;
        let mut max_size = detailer.max_size as i64;
        let mut steps = detailer.steps as i64;
        let mut cfg = detailer.cfg;
        let mut denoise = detailer.denoise;
        let mut threshold = detailer.bbox_threshold;
        let mut dilation = detailer.bbox_dilation as i64;
        let mut feather = detailer.feather as i64;
        let mut crop = detailer.bbox_crop_factor;
        let mut sampler = detailer.sampler_name.clone();
        let mut scheduler = detailer.scheduler.clone();
        let mut prompt = detailer.prompt.clone().unwrap_or_default();
        let row = |ui: &mut Ui, add: &mut dyn FnMut(&mut Ui, usize, f32)| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for col in 0..2 {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(col_w, 62.0), Sense::hover());
                    let mut child = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(rect)
                            .layout(Layout::top_down(Align::LEFT)),
                    );
                    add(&mut child, col, col_w);
                }
            });
        };
        row(ui, &mut |ui, col, w| match col {
            0 => {
                field(ui, &theme, "guide", |ui| {
                    if number_input(ui, &theme, &mut guide, 64..=8192, w).changed() {
                        local_changed = true;
                    }
                });
            }
            _ => {
                field(ui, &theme, "max", |ui| {
                    if number_input(ui, &theme, &mut max_size, 64..=8192, w).changed() {
                        local_changed = true;
                    }
                });
            }
        });
        row(ui, &mut |ui, col, w| match col {
            0 => {
                field(ui, &theme, "steps", |ui| {
                    if number_input(ui, &theme, &mut steps, 1..=200, w).changed() {
                        local_changed = true;
                    }
                });
            }
            _ => {
                field(ui, &theme, "cfg", |ui| {
                    if f64_slider(ui, &theme, &mut cfg, 0.0..=30.0, w) {
                        local_changed = true;
                    }
                });
            }
        });
        row(ui, &mut |ui, col, w| match col {
            0 => {
                field(ui, &theme, "denoise", |ui| {
                    if f64_slider(ui, &theme, &mut denoise, 0.0..=1.0, w) {
                        local_changed = true;
                    }
                });
            }
            _ => {
                field(ui, &theme, "阈值", |ui| {
                    if f64_slider(ui, &theme, &mut threshold, 0.0..=1.0, w) {
                        local_changed = true;
                    }
                });
            }
        });
        row(ui, &mut |ui, col, w| match col {
            0 => {
                field(ui, &theme, "扩张", |ui| {
                    if number_input(ui, &theme, &mut dilation, 0..=512, w).changed() {
                        local_changed = true;
                    }
                });
            }
            _ => {
                field(ui, &theme, "羽化", |ui| {
                    if number_input(ui, &theme, &mut feather, 0..=512, w).changed() {
                        local_changed = true;
                    }
                });
            }
        });
        row(ui, &mut |ui, col, w| {
            if col == 0 {
                field(ui, &theme, "裁剪系数", |ui| {
                    if f64_slider(ui, &theme, &mut crop, 1.0..=10.0, w) {
                        local_changed = true;
                    }
                });
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(col_w, 62.0), Sense::hover());
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            field(&mut child, &theme, "采样器", |ui| {
                let opts: Vec<(String, &str)> =
                    samplers.iter().map(|s| (s.clone(), s.as_str())).collect();
                if select(
                    ui,
                    &theme,
                    ("highres-d-sampler", title),
                    &mut sampler,
                    &opts,
                    col_w,
                ) {
                    local_changed = true;
                }
            });
            let (rect, _) = ui.allocate_exact_size(Vec2::new(col_w, 62.0), Sense::hover());
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            field(&mut child, &theme, "调度器", |ui| {
                let opts: Vec<(String, &str)> =
                    schedulers.iter().map(|s| (s.clone(), s.as_str())).collect();
                if select(
                    ui,
                    &theme,
                    ("highres-d-scheduler", title),
                    &mut scheduler,
                    &opts,
                    col_w,
                ) {
                    local_changed = true;
                }
            });
        });
        let prompt_w = ui.available_width();
        if crate::screens::prompt::prompt_field(
            ui,
            cx,
            state,
            crate::screens::prompt::PromptFieldKey::HighresDetailer(index),
            &mut prompt,
            "留空则继承全局正向提示词，输入空格则完全清空",
            2,
            prompt_w,
        ) {
            local_changed = true;
        }
        detailer.guide_size = guide as f64;
        detailer.max_size = max_size as f64;
        detailer.steps = steps as f64;
        detailer.cfg = cfg;
        detailer.denoise = denoise;
        detailer.bbox_threshold = threshold;
        detailer.bbox_dilation = dilation as f64;
        detailer.feather = feather as f64;
        detailer.bbox_crop_factor = crop;
        detailer.sampler_name = sampler;
        detailer.scheduler = scheduler;
        detailer.prompt = if prompt.is_empty() {
            None
        } else {
            Some(prompt)
        };
        match detector_key {
            Some("hand") => updated.hand_detailer = detailer,
            Some("face") => updated.face_detailer = detailer,
            Some("eyes") => updated.eyes_detailer = detailer,
            Some("nsfw") => updated.nsfw_detailer = detailer,
            _ => updated.segs_detailer = detailer,
        }
        ui.add_space(8.0);
    }
    if local_changed {
        state.highres_tab.params = updated;
        *changed = true;
    }
}

fn preset_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let Some(modal_kind) = state.highres_tab.preset_modal.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let title = match &modal_kind {
        PresetModal::Save => "保存高清修复预设",
        PresetModal::Rename(_) => "预设改名",
    };
    let mut draft = state.highres_tab.preset_draft.clone();
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("highres-preset-modal"),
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
    state.highres_tab.preset_draft = draft.clone();
    let action = result.flatten();
    let confirmed = action == Some(true) && !draft.trim().is_empty();
    if outcome.closed || action.is_some() {
        state.highres_tab.preset_modal = None;
    }
    if confirmed {
        let name = draft.trim().to_owned();
        let now_ms = crate::screens::notes::now_ms();
        match modal_kind {
            PresetModal::Save => {
                let snapshot =
                    serde_json::to_value(&state.highres_tab.params).unwrap_or(Value::Null);
                let preset = Preset {
                    id: format!("preset-{now_ms}"),
                    name: name.clone(),
                    target: "highres".to_owned(),
                    snapshot,
                    created_at: now_ms,
                    updated_at: now_ms,
                };
                state.highres_tab.selected_preset = preset.id.clone();
                state.default_tab.presets.push(preset);
                state
                    .highres_tab
                    .flash(format!("已保存预设「{name}」"), now);
            }
            PresetModal::Rename(id) => {
                if let Some(preset) = state.default_tab.presets.iter_mut().find(|p| p.id == id) {
                    preset.name = name.clone();
                    preset.updated_at = now_ms;
                }
                state.highres_tab.flash(format!("已改名「{name}」"), now);
            }
        }
        state.persist_presets();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_meta_uses_scaled_size_and_synced_seed() {
        let mut params = HighresParams {
            base: xyz_core::workflow::BaseGenerationParams {
                width: 832,
                height: 1216,
                seed: 42.0,
                randomize_seed: false,
                ..xyz_core::workflow::BaseGenerationParams::default()
            },
            scale_by: 1.5,
            ..HighresParams::default()
        };
        let meta = highres_job_meta(&params);
        assert_eq!(meta.label, "高清修复");
        assert_eq!((meta.width, meta.height), (1248, 1824));
        assert_eq!(meta.steps, 20);
        assert_eq!(meta.seed, 42);
        params.enable_upscale = false;
        params.sync_highres_seed = false;
        params.randomize_highres_seed = false;
        params.highres_seed = 77.0;
        let meta = highres_job_meta(&params);
        assert_eq!((meta.width, meta.height), (832, 1216));
        assert_eq!(meta.seed, 77);
    }

    #[test]
    fn preset_snapshot_roundtrips_highres_params() {
        let params = HighresParams {
            enable_face_detailer: true,
            face_detailer: DetailerParams {
                denoise: 0.33,
                ..DetailerParams::new(0.25)
            },
            scale_by: 2.0,
            ..HighresParams::default()
        };
        let snapshot = serde_json::to_value(&params).unwrap();
        let restored: HighresParams = serde_json::from_value(snapshot).unwrap();
        assert_eq!(restored, params);
        assert!(restored.enable_face_detailer);
        assert_eq!(restored.face_detailer.denoise, 0.33);
    }
}
