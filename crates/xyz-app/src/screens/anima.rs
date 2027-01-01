//! S2.7 Anima 生图页签（对齐 `AnimaGenerationPanel.tsx` + `buildAnimaPrompt`）。
//!
//! 参数存 `comfyui_anima_params`（与前端 `AnimaGenerationParams` 同 JSON）；预设复用 `comfyui_presets`（target=anima）。

use egui::{Align, Context, Id, Layout, Sense, Stroke, Ui, Vec2};
use serde_json::Value;
use xyz_core::anima::{
    self as core, anima_preset_labels, anima_stage_preset, match_anima_preset,
    AnimaGenerationParams, ANIMA_STAGE_META,
};
use xyz_core::workflow::{resolve_seed, DetailerParams};
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, button_sized_w, checkbox_field, divider, field, modal, modal_actions,
    muted_label, number_input, select, slider_f32, text_input, text_width, toggle_grid, ButtonKind,
    ButtonSize, UiCtx,
};

use crate::generation::JobMeta;
use crate::screens::default::{Preset, PresetModal};
use crate::screens::resolution_selector;
use crate::state::AppState;

pub const ANIMA_PARAMS_KEY: &str = "comfyui_anima_params";

pub struct AnimaTabState {
    pub params: AnimaGenerationParams,
    pub selected_preset: String,
    pub preset_modal: Option<PresetModal>,
    pub preset_draft: String,
    pub status: String,
    pub status_until: f64,
    pub tipo_panel_open: bool,
}

impl Default for AnimaTabState {
    fn default() -> Self {
        Self {
            params: AnimaGenerationParams::default(),
            selected_preset: String::new(),
            preset_modal: None,
            preset_draft: String::new(),
            status: String::new(),
            status_until: 0.0,
            tipo_panel_open: false,
        }
    }
}

impl AnimaTabState {
    pub fn flash(&mut self, text: impl Into<String>, now: f64) {
        self.status = text.into();
        self.status_until = now + 3.2;
    }
}

pub fn anima_job_meta(params: &AnimaGenerationParams) -> JobMeta {
    let preview = core::anima_preview(params);
    JobMeta {
        label: "Anima 生图".to_owned(),
        width: preview.width as i64,
        height: preview.height as i64,
        steps: params.base.steps,
        seed: resolve_seed(params.base.seed, params.base.randomize_seed),
    }
}

pub(crate) fn grid_row(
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

fn row2(ui: &mut Ui, gap: f32, col_w: f32, mut add: impl FnMut(&mut Ui, usize, f32)) {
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
}

pub(crate) fn f64_slider(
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

/// 选项匹配：精确匹配优先；否则按文件名（`\` / `/` 之后，忽略大小写）回退匹配。
/// 旧数据里模型名可能只存了 basename，而 ComfyUI 的选项列表带子目录前缀（如 `anima\xxx.safetensors`）。
pub(crate) fn match_option(value: &str, list: &[String]) -> Option<String> {
    if value.is_empty() {
        return None;
    }
    if list.iter().any(|v| v == value) {
        return Some(value.to_owned());
    }
    let base = |v: &str| {
        v.rsplit(['\\', '/'])
            .next()
            .unwrap_or(v)
            .to_ascii_lowercase()
    };
    let target = base(value);
    list.iter().find(|v| base(v) == target).cloned()
}

/// 归一化模型栈里的 UNet / CLIP / VAE 到 ComfyUI 选项列表里的实际值。
pub(crate) fn normalize_model_stack(
    stack: &mut xyz_core::anima::AnimaModelStack,
    options: &crate::generation::Options,
) {
    if let Some(v) = match_option(&stack.unet_name, &options.unets) {
        stack.unet_name = v;
    }
    if let Some(v) = match_option(&stack.clip_name, &options.clips) {
        stack.clip_name = v;
    }
    if let Some(v) = match_option(&stack.vae_name, &options.vaes) {
        stack.vae_name = v;
    }
}

/// 归一化单个模型名（checkpoint 等）。
pub(crate) fn normalize_name(value: &mut String, list: &[String]) {
    if let Some(v) = match_option(value, list) {
        *value = v;
    }
}

pub(crate) fn select_or_input(
    ui: &mut Ui,
    theme: &Theme,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
    list: &[String],
    width: f32,
) -> bool {
    let mut changed = false;
    if let Some(matched) = match_option(value, list) {
        if matched != *value {
            *value = matched;
            changed = true;
        }
    }
    if list.is_empty() {
        return text_input(ui, theme, value, "模型文件名", width).changed() || changed;
    }
    let mut labels = list.to_vec();
    if !value.is_empty() && !list.contains(value) {
        labels.insert(0, value.clone());
    }
    let opts: Vec<(String, &str)> = labels.iter().map(|v| (v.clone(), v.as_str())).collect();
    let mut current = value.clone();
    if select(ui, theme, id, &mut current, &opts, width) {
        *value = current;
        true
    } else {
        changed
    }
}

pub(crate) fn select_list(
    ui: &mut Ui,
    theme: &Theme,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
    list: &[String],
    width: f32,
) -> bool {
    let mut changed = false;
    if let Some(matched) = match_option(value, list) {
        if matched != *value {
            *value = matched;
            changed = true;
        }
    }
    let mut labels = list.to_vec();
    if !value.is_empty() && !list.contains(value) {
        labels.insert(0, value.clone());
    }
    let opts: Vec<(String, &str)> = labels.iter().map(|v| (v.clone(), v.as_str())).collect();
    let mut current = value.clone();
    if select(ui, theme, id, &mut current, &opts, width) {
        *value = current;
        true
    } else {
        changed
    }
}

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let now = ui.input(|i| i.time);
    if state.anima_tab.status_until > 0.0 && now > state.anima_tab.status_until {
        state.anima_tab.status.clear();
        state.anima_tab.status_until = 0.0;
    }
    header(ui, cx, state, now);
    ui.add_space(4.0);
    divider(ui, &theme);
    ui.add_space(8.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();

    let options = state.default_tab.options.clone();
    let mut changed = false;

    if !options.anima_missing_nodes.is_empty() {
        egui::Frame::new()
            .fill(theme.warning_soft())
            .stroke(Stroke::new(1.0, theme.warning()))
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("缺少必需节点")
                        .font(fonts::bold(13.0))
                        .color(theme.warning()),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "本机 ComfyUI 未安装以下节点，相关阶段会失败（可在 ComfyUI Manager 中安装后重启）：",
                    )
                    .font(fonts::regular(13.0))
                    .color(theme.text()),
                );
                muted_label(ui, &theme, &options.anima_missing_nodes.join("、"));
            });
        ui.add_space(8.0);
    }

    // 档位预设 + 恢复完整复刻
    let current_preset = match_anima_preset(&state.anima_tab.params.stages).to_owned();
    let labels = anima_preset_labels();
    let preset_opts: Vec<(String, &str)> = labels
        .iter()
        .map(|(id, label, _)| ((*id).to_owned(), *label))
        .collect();
    let mut selected_preset = current_preset.clone();
    let mut apply_preset: Option<String> = None;
    let mut reset_full = false;
    ui.horizontal(|ui| {
        field(ui, &theme, "档位预设", |ui| {
            if select(
                ui,
                &theme,
                "anima-stage-preset",
                &mut selected_preset,
                &preset_opts,
                180.0,
            ) && selected_preset != "custom"
            {
                apply_preset = Some(selected_preset.clone());
            }
        });
        ui.add_space(8.0);
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "恢复完整复刻",
            Some("RotateCcw"),
            true,
        )
        .clicked()
        {
            reset_full = true;
        }
    });
    if let Some(id) = apply_preset {
        state.anima_tab.params.stages = anima_stage_preset(&id);
        changed = true;
    }
    if reset_full {
        state.anima_tab.params.stages = anima_stage_preset("full");
        changed = true;
    }
    ui.add_space(8.0);

    // 输出预览（估算）
    let preview = core::anima_preview(&state.anima_tab.params);
    let unet_name = state.anima_tab.params.model_stack.unet_name.clone();
    let vae_name = state.anima_tab.params.model_stack.vae_name.clone();
    let show_turbo_hint = !unet_name.is_empty() && !unet_name.to_lowercase().contains("turbo");
    let show_vae_hint = (unet_name.to_lowercase().contains("anima")
        || unet_name.to_lowercase().contains("janima"))
        && vae_name.to_lowercase().contains("sdxl");
    let show_upscale_hint = (state.anima_tab.params.stages.hires_fix_pre
        || state.anima_tab.params.stages.hires_fix_post)
        && state.anima_tab.params.hires.model_name.is_empty();
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new("输出预览（估算）")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("预计尺寸 ")
                        .font(fonts::regular(13.0))
                        .color(theme.muted()),
                );
                ui.label(
                    egui::RichText::new(format!("{} × {}", preview.width, preview.height))
                        .font(fonts::bold(13.0))
                        .color(if preview.warn {
                            theme.warning()
                        } else {
                            theme.text()
                        }),
                );
                muted_label(ui, &theme, &format!("放大链：{}", preview.chain_label));
                muted_label(ui, &theme, &format!("预估耗时：约 {}× 基础采样", preview.cost));
                if preview.warn {
                    ui.label(
                        egui::RichText::new("分辨率偏高，注意显存")
                            .font(fonts::regular(13.0))
                            .color(theme.warning()),
                    );
                }
            });
            if show_turbo_hint {
                ui.label(
                    egui::RichText::new(format!(
                        "当前 UNet 可能不是 Turbo 蒸馏版，默认 {} 步 / CFG {} 容易出废图；建议改 20+ 步 / CFG 4–7，或换用文件名含 Turbo 的模型",
                        state.anima_tab.params.base.steps, state.anima_tab.params.base.cfg
                    ))
                    .font(fonts::regular(12.0))
                    .color(theme.warning()),
                );
            }
            if show_vae_hint {
                ui.label(
                    egui::RichText::new(
                        "Anima 系模型是 16 通道 latent，当前 VAE（sdxl_vae）会解码失败；建议选择 qwen_image_vae",
                    )
                    .font(fonts::regular(12.0))
                    .color(theme.warning()),
                );
            }
            if show_upscale_hint {
                ui.label(
                    egui::RichText::new(
                        "放大阶段已开启，但未选择放大模型（本机可能未安装 upscale 模型），生成会被校验拒绝；请在上方选择或关闭放大阶段",
                    )
                    .font(fonts::regular(12.0))
                    .color(theme.warning()),
                );
            }
        });
    ui.add_space(8.0);

    // 阶段开关（对齐 TS `.segmented`：等宽网格 + 强调色实底）
    let mut stage_items: Vec<(&str, bool)> = ANIMA_STAGE_META
        .iter()
        .map(|(key, label)| (*label, state.anima_tab.params.stages.get(key)))
        .collect();
    if toggle_grid(ui, &theme, &mut stage_items) {
        for (index, (key, _)) in ANIMA_STAGE_META.iter().enumerate() {
            state.anima_tab.params.stages.set(key, stage_items[index].1);
        }
        changed = true;
    }
    ui.add_space(8.0);

    // 模型栈 + 基础表单
    let gap = 14.0;
    let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(160.0);
    let mut model_stack = state.anima_tab.params.model_stack.clone();
    let mut local = false;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "UNet 模型", |ui| {
                if select_or_input(
                    ui,
                    &theme,
                    "anima-unet",
                    &mut model_stack.unet_name,
                    &options.unets,
                    w,
                ) {
                    local = true;
                }
            });
        }
        1 => {
            field(ui, &theme, "CLIP 模型", |ui| {
                if select_or_input(
                    ui,
                    &theme,
                    "anima-clip",
                    &mut model_stack.clip_name,
                    &options.clips,
                    w,
                ) {
                    local = true;
                }
            });
        }
        _ => {
            field(ui, &theme, "CLIP 类型", |ui| {
                if select_or_input(
                    ui,
                    &theme,
                    "anima-clip-type",
                    &mut model_stack.clip_type,
                    &options.clip_types,
                    w,
                ) {
                    local = true;
                }
            });
        }
    });
    let resolution_available = options.resolution_selector_available;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "VAE", |ui| {
                if select_or_input(
                    ui,
                    &theme,
                    "anima-vae",
                    &mut model_stack.vae_name,
                    &options.vaes,
                    w,
                ) {
                    local = true;
                }
            });
        }
        1 => {
            if resolution_selector::aspect_ratio_field(
                ui,
                &theme,
                &mut state.anima_tab.params.base,
                "anima-ratio",
                w,
            ) {
                changed = true;
            }
        }
        _ => {
            if resolution_selector::megapixels_field(
                ui,
                &theme,
                &mut state.anima_tab.params.base,
                w,
            ) {
                changed = true;
            }
        }
    });
    if local {
        state.anima_tab.params.model_stack = model_stack;
        changed = true;
    }
    let mut flip = false;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            if resolution_selector::multiple_field(
                ui,
                &theme,
                &mut state.anima_tab.params.base,
                "anima-multiple",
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
        _ => {}
    });
    if flip && resolution_selector::flip_resolution(&mut state.anima_tab.params.base) {
        changed = true;
    }
    resolution_selector::resolution_hint(
        ui,
        &theme,
        &state.anima_tab.params.base,
        resolution_available,
    );

    let mut batch = state.anima_tab.params.base.batch_size;
    let mut seed = state.anima_tab.params.base.seed as i64;
    let mut randomize = state.anima_tab.params.base.randomize_seed;
    let mut local = false;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "批量", |ui| {
                if number_input(ui, &theme, &mut batch, 1..=64, w).changed() {
                    local = true;
                }
            });
        }
        1 => {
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
                        local = true;
                    }
                },
            );
        }
        _ => {
            if checkbox_field(ui, &theme, &mut randomize, "随机 seed", w) {
                local = true;
            }
        }
    });
    if local {
        let base = &mut state.anima_tab.params.base;
        base.batch_size = batch;
        base.seed = seed as f64;
        base.randomize_seed = randomize;
        changed = true;
    }

    let mut steps = state.anima_tab.params.base.steps;
    let mut cfg = state.anima_tab.params.base.cfg;
    let mut denoise = state.anima_tab.params.base.denoise;
    let mut local = false;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "Steps", |ui| {
                if number_input(ui, &theme, &mut steps, 1..=200, w).changed() {
                    local = true;
                }
            });
        }
        1 => {
            field(ui, &theme, "CFG", |ui| {
                if f64_slider(ui, &theme, &mut cfg, 0.0..=30.0, w) {
                    local = true;
                }
            });
        }
        _ => {
            field(ui, &theme, "降噪", |ui| {
                if f64_slider(ui, &theme, &mut denoise, 0.0..=1.0, w) {
                    local = true;
                }
            });
        }
    });
    if local {
        let base = &mut state.anima_tab.params.base;
        base.steps = steps;
        base.cfg = cfg;
        base.denoise = denoise;
        changed = true;
    }

    let mut sampler = state.anima_tab.params.base.sampler_name.clone();
    let mut scheduler = state.anima_tab.params.base.scheduler.clone();
    let mut prefix = state.anima_tab.params.base.filename_prefix.clone();
    let mut local = false;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "采样器", |ui| {
                if select_list(
                    ui,
                    &theme,
                    "anima-sampler",
                    &mut sampler,
                    &options.samplers,
                    w,
                ) {
                    local = true;
                }
            });
        }
        1 => {
            field(ui, &theme, "调度器", |ui| {
                if select_list(
                    ui,
                    &theme,
                    "anima-scheduler",
                    &mut scheduler,
                    &options.schedulers,
                    w,
                ) {
                    local = true;
                }
            });
        }
        _ => {
            field(ui, &theme, "输出前缀", |ui| {
                if text_input(
                    ui,
                    &theme,
                    &mut prefix,
                    "Anima/%date:yyyy-MM-dd%/ComfyUI",
                    w,
                )
                .changed()
                {
                    local = true;
                }
            });
        }
    });
    if local {
        let base = &mut state.anima_tab.params.base;
        base.sampler_name = sampler;
        base.scheduler = scheduler;
        base.filename_prefix = prefix;
        changed = true;
    }

    ui.add_space(6.0);
    // 提示词分块 / TIPO 开关行
    let toggle_theme = cx.theme.clone();
    let mut blocks_toggled = false;
    let mut tipo_toggled = false;
    ui.horizontal_wrapped(|ui| {
        let before = state.anima_tab.params.base.blocks_enabled();
        if crate::screens::prompt_blocks::blocks_toggle(
            ui,
            &toggle_theme,
            &mut state.anima_tab.params.base,
            "分块输入",
        ) {
            blocks_toggled = before != state.anima_tab.params.base.blocks_enabled();
        }
        ui.add_space(10.0);
        let before_tipo = state.anima_tab.params.base.tipo_enabled();
        if crate::screens::tipo_panel::tipo_toggle_row(
            ui,
            &toggle_theme,
            &mut state.anima_tab.params.base.tipo,
            "TIPO 提示词优化",
        ) {
            tipo_toggled = true;
            if !before_tipo && state.anima_tab.params.base.tipo_enabled() {
                state.anima_tab.tipo_panel_open = true;
                state.anima_tab.params.base.ensure_prompt_blocks();
            }
        }
        if let Some(tipo) = state
            .anima_tab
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
    let lint_ctx =
        crate::screens::prompt::lint_context(&state.anima_tab.params.base.loras, &state.wildcards);
    let neg_collapsed = state
        .prompt
        .prompt_collapsed(crate::screens::prompt::PromptFieldKey::AnimaNegative);
    if state.anima_tab.params.base.blocks_enabled() {
        let loras = state.anima_tab.params.base.loras.clone();
        let wildcards = state.wildcards.clone();
        let mut blocks = state
            .anima_tab
            .params
            .base
            .prompt_blocks
            .clone()
            .unwrap_or_default();
        let mut positive = state.anima_tab.params.base.positive_prompt.clone();
        let mut negative = state.anima_tab.params.base.negative_prompt.clone();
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
                        crate::screens::prompt::PromptFieldKey::AnimaBlock,
                        crate::screens::prompt::TagBlockTarget::AnimaPromptBlock,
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
                crate::screens::prompt::PromptFieldKey::AnimaNegative,
                &mut negative,
                "输入反向提示词",
                4,
                prompt_w,
            ) {
                prompt_changed = true;
            }
        });
        if prompt_changed {
            state.anima_tab.params.base.prompt_blocks = Some(blocks);
            state.anima_tab.params.base.positive_prompt = positive;
            state.anima_tab.params.base.negative_prompt = negative;
            changed = true;
        }
        if !neg_collapsed {
            let mut prompt_changed = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                ui.allocate_exact_size(Vec2::new(prompt_w, 1.0), Sense::hover());
                let mut negative = state.anima_tab.params.base.negative_prompt.clone();
                if let Some(next) = crate::screens::prompt::prompt_tag_blocks(
                    ui,
                    cx,
                    state,
                    crate::screens::prompt::TagBlockTarget::AnimaNegative,
                    crate::screens::prompt::EditorSide::Negative,
                    &negative,
                ) {
                    negative = next;
                    state.anima_tab.params.base.negative_prompt = negative.clone();
                    prompt_changed = true;
                }
                let mut expanded = state
                    .prompt
                    .lint_expanded(crate::screens::prompt::TagBlockTarget::AnimaNegative);
                if let Some(next) = crate::screens::prompt::prompt_lint_badge(
                    ui,
                    cx,
                    &negative,
                    &lint_ctx,
                    &mut expanded,
                    None,
                ) {
                    state.anima_tab.params.base.negative_prompt = next;
                    prompt_changed = true;
                }
                state.prompt.set_lint_expanded(
                    crate::screens::prompt::TagBlockTarget::AnimaNegative,
                    expanded,
                );
            });
            if prompt_changed {
                changed = true;
            }
        }
    } else {
        let mut positive = state.anima_tab.params.base.positive_prompt.clone();
        let mut negative = state.anima_tab.params.base.negative_prompt.clone();
        let mut local = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            if crate::screens::prompt::prompt_field(
                ui,
                cx,
                state,
                crate::screens::prompt::PromptFieldKey::AnimaPositive,
                &mut positive,
                "输入正向提示词",
                4,
                prompt_w,
            ) {
                local = true;
            }
            if crate::screens::prompt::prompt_field(
                ui,
                cx,
                state,
                crate::screens::prompt::PromptFieldKey::AnimaNegative,
                &mut negative,
                "输入反向提示词",
                4,
                prompt_w,
            ) {
                local = true;
            }
        });
        if local {
            state.anima_tab.params.base.positive_prompt = positive;
            state.anima_tab.params.base.negative_prompt = negative;
            changed = true;
        }

        let positive = state.anima_tab.params.base.positive_prompt.clone();
        let negative = state.anima_tab.params.base.negative_prompt.clone();
        let pos_collapsed = state
            .prompt
            .prompt_collapsed(crate::screens::prompt::PromptFieldKey::AnimaPositive);
        let (new_positive, new_negative) = crate::screens::prompt::prompt_tag_blocks_pair_masked(
            ui,
            cx,
            state,
            crate::screens::prompt::TagBlockTarget::AnimaPositive,
            crate::screens::prompt::TagBlockTarget::AnimaNegative,
            &positive,
            &negative,
            &lint_ctx,
            !pos_collapsed,
            !neg_collapsed,
        );
        if let Some(next) = new_positive {
            state.anima_tab.params.base.positive_prompt = next;
            changed = true;
        }
        if let Some(next) = new_negative {
            state.anima_tab.params.base.negative_prompt = next;
            changed = true;
        }
    }

    // TIPO 提示词优化
    ui.add_space(8.0);
    let mut tipo = state.anima_tab.params.base.tipo.clone();
    let mut open = state.anima_tab.tipo_panel_open;
    let action = crate::screens::tipo_panel::tipo_section(ui, cx, &options, &mut tipo, &mut open);
    state.anima_tab.tipo_panel_open = open;
    match action {
        crate::screens::tipo_panel::TipoAction::None => {}
        crate::screens::tipo_panel::TipoAction::Changed => {
            state.anima_tab.params.base.tipo = tipo;
            changed = true;
        }
        crate::screens::tipo_panel::TipoAction::Reset => {
            state.anima_tab.params.base.tipo = Some(xyz_core::tipo::TipoParams::default());
            changed = true;
        }
        crate::screens::tipo_panel::TipoAction::CopyToOthers => {
            state.anima_tab.params.base.tipo = tipo;
            state.copy_tipo_to_other_tabs(ui.ctx(), crate::tabs::TabId::Anima);
            changed = true;
        }
    }

    ui.add_space(8.0);
    lora_list(ui, cx, state, &mut changed);

    if state.anima_tab.params.stages.img2img {
        ui.add_space(8.0);
        img2img_panel(ui, cx, state, &ctx, &options, &mut changed);
    }

    ui.add_space(8.0);
    hires_refine_grid(ui, &theme, state, &options, &mut changed);

    ui.add_space(8.0);
    detailer_panels(ui, cx, &theme, state, &options, &mut changed);

    if changed {
        state.persist_anima_params();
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
        let font = fonts::regular(13.0);
        let lib_w = text_width(ui, "词库", font.clone()) + 28.0 + 16.0 + 6.0;
        let wd_w = text_width(ui, "造型台", font.clone()) + 28.0 + 16.0 + 6.0;
        let lora_w = text_width(ui, "添加 LoRA", font) + 28.0 + 16.0 + 6.0;
        let side_w = lib_w + wd_w + lora_w + 24.0;
        let flex_w = (ui.available_width() - side_w).max(120.0);
        if button_sized_w(
            ui,
            cx,
            ButtonKind::Primary,
            ButtonSize::Md,
            if running {
                "生成中…"
            } else {
                "开始生成"
            },
            Some("Sparkles"),
            !running,
            flex_w,
        )
        .clicked()
        {
            state.start_anima_generation(&ctx);
        }
        if button_sized_w(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Md,
            "词库",
            Some("LibraryBig"),
            true,
            lib_w,
        )
        .clicked()
        {
            state.switch_tab(&ctx, crate::tabs::TabId::AnimaLibrary);
        }
        if button_sized_w(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Md,
            "造型台",
            Some("Shirt"),
            true,
            wd_w,
        )
        .clicked()
        {
            state.switch_tab(&ctx, crate::tabs::TabId::Wardrobe);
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
            state.simple_lora.target = Some("anima".to_owned());
        }
        if !state.anima_tab.status.is_empty() {
            muted_label(ui, &theme, &state.anima_tab.status);
        }
    });

    preset_modal(&ctx, cx, state, now);
}

fn header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let theme = cx.theme.clone();
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        cx.icon(ui, "Sparkles", rect, theme.accent());
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("Anima 生图")
                .font(fonts::bold(17.0))
                .color(theme.text()),
        );
        ui.add_space(10.0);
        let action = crate::screens::preset_bar::preset_bar(
            ui,
            cx,
            state,
            crate::screens::preset_bar::PresetTarget::Anima,
            now,
        );
        if let crate::screens::preset_bar::PresetBarAction::Apply(preset) = action {
            if let Ok(mut parsed) =
                serde_json::from_value::<AnimaGenerationParams>(preset.snapshot.clone())
            {
                parsed.base.ensure_resolution();
                state.anima_tab.params = parsed;
                state.persist_anima_params();
                state
                    .anima_tab
                    .flash(format!("已应用预设「{}」", preset.name), now);
            } else {
                state.anima_tab.flash("预设快照与 Anima 参数不兼容", now);
            }
        }
    });
}

fn lora_list(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, changed: &mut bool) {
    let mut loras = state.anima_tab.params.base.loras.clone();
    let outcome = crate::screens::lora_chips::lora_chips(ui, cx, state, &mut loras);
    if outcome.changed {
        state.anima_tab.params.base.loras = loras;
        *changed = true;
    }
    if let Some(detail) = outcome.detail {
        crate::screens::lora_chips::open_selection_detail(state, ui.ctx(), &detail);
    }
}

fn img2img_panel(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    ctx: &Context,
    options: &crate::generation::Options,
    changed: &mut bool,
) {
    let theme = cx.theme.clone();
    let mut img2img = state.anima_tab.params.img2img.clone();
    let mut denoise = state.anima_tab.params.base.denoise;
    let mut local = false;
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new("图生图")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            ui.add_space(6.0);
            let gap = 14.0;
            let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(140.0);
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, &theme, "参考图", |ui| {
                        ui.horizontal(|ui| {
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "选择图片",
                                Some("Upload"),
                                true,
                            )
                            .clicked()
                            {
                                if let Some(path) = rfd::FileDialog::new()
                                    .add_filter("图片", &["png", "jpg", "jpeg", "webp", "bmp"])
                                    .pick_file()
                                {
                                    crate::screens::default::spawn_upload_reference(
                                        ctx, state, path, "anima",
                                    );
                                }
                            }
                            let name = if img2img.image_name.is_empty() {
                                "未选图时将自动按文生图出图".to_owned()
                            } else {
                                format!("已选：{}", img2img.image_name)
                            };
                            muted_label(ui, &theme, &name);
                        });
                    });
                }
                1 => {
                    field(ui, &theme, "缩放策略", |ui| {
                        let opts = [
                            ("stretch".to_owned(), "stretch"),
                            ("resize".to_owned(), "resize"),
                            ("pad".to_owned(), "pad"),
                            ("pad_edge".to_owned(), "pad_edge"),
                            ("pad_edge_pixel".to_owned(), "pad_edge_pixel"),
                            ("crop".to_owned(), "crop"),
                            ("pillarbox_blur".to_owned(), "pillarbox_blur"),
                            ("total_pixels".to_owned(), "total_pixels"),
                        ];
                        let mut keep = img2img
                            .keep_proportion
                            .clone()
                            .unwrap_or_else(|| "pad_edge".to_owned());
                        if select(ui, &theme, "anima-keep", &mut keep, &opts, w) {
                            img2img.keep_proportion = Some(keep);
                            local = true;
                        }
                    });
                }
                _ => {
                    field(ui, &theme, "裁剪位置", |ui| {
                        let opts = [
                            ("center".to_owned(), "center"),
                            ("top".to_owned(), "top"),
                            ("bottom".to_owned(), "bottom"),
                            ("left".to_owned(), "left"),
                            ("right".to_owned(), "right"),
                        ];
                        let mut crop = img2img
                            .crop_position
                            .clone()
                            .unwrap_or_else(|| "center".to_owned());
                        if select(ui, &theme, "anima-crop", &mut crop, &opts, w) {
                            img2img.crop_position = Some(crop);
                            local = true;
                        }
                    });
                }
            });
            let mut upscale_method = img2img.upscale_method.clone();
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, &theme, "缩放方式", |ui| {
                        if select_list(
                            ui,
                            &theme,
                            "anima-i2i-scale",
                            &mut upscale_method,
                            &options.image_scale_methods,
                            w,
                        ) {
                            img2img.upscale_method = upscale_method.clone();
                            local = true;
                        }
                    });
                }
                1 => {
                    field(ui, &theme, "重绘强度", |ui| {
                        if f64_slider(ui, &theme, &mut denoise, 0.0..=1.0, w) {
                            local = true;
                        }
                    });
                }
                _ => {}
            });
        });
    if local {
        state.anima_tab.params.img2img = img2img;
        state.anima_tab.params.base.denoise = denoise;
        *changed = true;
    }
}

fn hires_refine_grid(
    ui: &mut Ui,
    theme: &Theme,
    state: &mut AppState,
    options: &crate::generation::Options,
    changed: &mut bool,
) {
    let gap = 14.0;
    let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(140.0);
    let mut hires = state.anima_tab.params.hires.clone();
    let mut refine = state.anima_tab.params.refine.clone();
    let mut local = false;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, theme, "放大模型", |ui| {
                if select_or_input(
                    ui,
                    theme,
                    "anima-upscale-model",
                    &mut hires.model_name,
                    &options.upscale_models,
                    w,
                ) {
                    local = true;
                }
            });
        }
        1 => {
            field(ui, theme, "放大①百分比", |ui| {
                let mut percent = hires.pre_percent as i64;
                if number_input(ui, theme, &mut percent, 1..=400, w).changed() {
                    hires.pre_percent = percent as f64;
                    local = true;
                }
            });
        }
        _ => {
            field(ui, theme, "放大②百分比", |ui| {
                let mut percent = hires.post_percent as i64;
                if number_input(ui, theme, &mut percent, 1..=400, w).changed() {
                    hires.post_percent = percent as f64;
                    local = true;
                }
            });
        }
    });
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, theme, "精修步数", |ui| {
                if number_input(ui, theme, &mut refine.steps, 1..=200, w).changed() {
                    local = true;
                }
            });
        }
        1 => {
            field(ui, theme, "精修 CFG", |ui| {
                if f64_slider(ui, theme, &mut refine.cfg, 0.0..=30.0, w) {
                    local = true;
                }
            });
        }
        _ => {
            field(ui, theme, "精修重绘", |ui| {
                if f64_slider(ui, theme, &mut refine.denoise, 0.0..=1.0, w) {
                    local = true;
                }
            });
        }
    });
    if local {
        state.anima_tab.params.hires = hires;
        state.anima_tab.params.refine = refine;
        *changed = true;
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn detailer_panel(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    index: usize,
    id: &str,
    title: &str,
    detailer: &mut DetailerParams,
    detector: Option<&mut String>,
    detectors: &[String],
    samplers: &[String],
    schedulers: &[String],
) -> bool {
    let mut changed = false;
    ui.label(
        egui::RichText::new(title)
            .font(fonts::bold(13.0))
            .color(theme.text()),
    );
    ui.add_space(4.0);
    let gap = 12.0;
    let col_w = ((ui.available_width() - gap) / 2.0).max(140.0);
    if let Some(detector) = detector {
        field(ui, theme, "检测器", |ui| {
            if select_list(ui, theme, (id, "det"), detector, detectors, 320.0) {
                changed = true;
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
    row2(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, theme, "guide", |ui| {
                if number_input(ui, theme, &mut guide, 64..=8192, w).changed() {
                    changed = true;
                }
            });
        }
        _ => {
            field(ui, theme, "max", |ui| {
                if number_input(ui, theme, &mut max_size, 64..=8192, w).changed() {
                    changed = true;
                }
            });
        }
    });
    row2(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, theme, "steps", |ui| {
                if number_input(ui, theme, &mut steps, 1..=200, w).changed() {
                    changed = true;
                }
            });
        }
        _ => {
            field(ui, theme, "cfg", |ui| {
                if f64_slider(ui, theme, &mut cfg, 0.0..=30.0, w) {
                    changed = true;
                }
            });
        }
    });
    row2(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, theme, "denoise", |ui| {
                if f64_slider(ui, theme, &mut denoise, 0.0..=1.0, w) {
                    changed = true;
                }
            });
        }
        _ => {
            field(ui, theme, "阈值", |ui| {
                if f64_slider(ui, theme, &mut threshold, 0.0..=1.0, w) {
                    changed = true;
                }
            });
        }
    });
    row2(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, theme, "扩张", |ui| {
                if number_input(ui, theme, &mut dilation, 0..=512, w).changed() {
                    changed = true;
                }
            });
        }
        _ => {
            field(ui, theme, "羽化", |ui| {
                if number_input(ui, theme, &mut feather, 0..=512, w).changed() {
                    changed = true;
                }
            });
        }
    });
    row2(ui, gap, col_w, |ui, col, w| {
        if col == 0 {
            field(ui, theme, "裁剪系数", |ui| {
                if f64_slider(ui, theme, &mut crop, 1.0..=10.0, w) {
                    changed = true;
                }
            });
        }
    });
    row2(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, theme, "采样器", |ui| {
                if select_list(ui, theme, (id, "sampler"), &mut sampler, samplers, w) {
                    changed = true;
                }
            });
        }
        _ => {
            field(ui, theme, "调度器", |ui| {
                if select_list(ui, theme, (id, "scheduler"), &mut scheduler, schedulers, w) {
                    changed = true;
                }
            });
        }
    });
    let prompt_w = ui.available_width();
    if crate::screens::prompt::prompt_field(
        ui,
        cx,
        state,
        crate::screens::prompt::PromptFieldKey::AnimaDetailer(index),
        &mut prompt,
        "留空则继承全局正向提示词，输入空格则完全清空",
        2,
        prompt_w,
    ) {
        changed = true;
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
    ui.add_space(8.0);
    changed
}

fn detailer_panels(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    state: &mut AppState,
    options: &crate::generation::Options,
    changed: &mut bool,
) {
    let stages = state.anima_tab.params.stages.clone();
    let samplers = options.samplers.clone();
    let schedulers = options.schedulers.clone();
    let detectors = options.detectors.clone();
    let mut local = false;
    if stages.segs_detailer {
        let mut detailer = state.anima_tab.params.segs_detailer.clone();
        if detailer_panel(
            ui,
            cx,
            theme,
            state,
            0,
            "anima-segs",
            "全图修复参数",
            &mut detailer,
            None,
            &detectors,
            &samplers,
            &schedulers,
        ) {
            state.anima_tab.params.segs_detailer = detailer;
            local = true;
        }
    }
    if stages.hand_detailer {
        let mut detailer = state.anima_tab.params.hand_detailer.clone();
        let mut detector = state.anima_tab.params.hand_detector.clone();
        if detailer_panel(
            ui,
            cx,
            theme,
            state,
            1,
            "anima-hand",
            "手部修复参数",
            &mut detailer,
            Some(&mut detector),
            &detectors,
            &samplers,
            &schedulers,
        ) {
            state.anima_tab.params.hand_detailer = detailer;
            state.anima_tab.params.hand_detector = detector;
            local = true;
        }
    }
    if stages.face_detailer {
        let mut detailer = state.anima_tab.params.face_detailer.clone();
        let mut detector = state.anima_tab.params.face_detector.clone();
        if detailer_panel(
            ui,
            cx,
            theme,
            state,
            2,
            "anima-face",
            "脸部修复参数",
            &mut detailer,
            Some(&mut detector),
            &detectors,
            &samplers,
            &schedulers,
        ) {
            state.anima_tab.params.face_detailer = detailer;
            state.anima_tab.params.face_detector = detector;
            local = true;
        }
    }
    if stages.eyes_detailer {
        let mut detailer = state.anima_tab.params.eyes_detailer.clone();
        let mut detector = state.anima_tab.params.eyes_detector.clone();
        if detailer_panel(
            ui,
            cx,
            theme,
            state,
            3,
            "anima-eyes",
            "眼部修复参数",
            &mut detailer,
            Some(&mut detector),
            &detectors,
            &samplers,
            &schedulers,
        ) {
            state.anima_tab.params.eyes_detailer = detailer;
            state.anima_tab.params.eyes_detector = detector;
            local = true;
        }
    }
    if stages.nsfw_detailer {
        let mut detailer = state.anima_tab.params.nsfw_detailer.clone();
        let mut detector = state.anima_tab.params.nsfw_detector.clone();
        if detailer_panel(
            ui,
            cx,
            theme,
            state,
            4,
            "anima-nsfw",
            "NSFW修复参数",
            &mut detailer,
            Some(&mut detector),
            &detectors,
            &samplers,
            &schedulers,
        ) {
            state.anima_tab.params.nsfw_detailer = detailer;
            state.anima_tab.params.nsfw_detector = detector;
            local = true;
        }
    }
    if local {
        *changed = true;
    }
}

fn preset_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let Some(modal_kind) = state.anima_tab.preset_modal.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let title = match &modal_kind {
        PresetModal::Save => "保存 Anima 预设",
        PresetModal::Rename(_) => "预设改名",
    };
    let mut draft = state.anima_tab.preset_draft.clone();
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("anima-preset-modal"),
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
    state.anima_tab.preset_draft = draft.clone();
    let action = result.flatten();
    let confirmed = action == Some(true) && !draft.trim().is_empty();
    if outcome.closed || action.is_some() {
        state.anima_tab.preset_modal = None;
    }
    if confirmed {
        let name = draft.trim().to_owned();
        let now_ms = crate::screens::notes::now_ms();
        match modal_kind {
            PresetModal::Save => {
                let snapshot = serde_json::to_value(&state.anima_tab.params).unwrap_or(Value::Null);
                let preset = Preset {
                    id: format!("preset-{now_ms}"),
                    name: name.clone(),
                    target: "anima".to_owned(),
                    snapshot,
                    created_at: now_ms,
                    updated_at: now_ms,
                };
                state.anima_tab.selected_preset = preset.id.clone();
                state.default_tab.presets.push(preset);
                state.anima_tab.flash(format!("已保存预设「{name}」"), now);
            }
            PresetModal::Rename(id) => {
                if let Some(preset) = state.default_tab.presets.iter_mut().find(|p| p.id == id) {
                    preset.name = name.clone();
                    preset.updated_at = now_ms;
                }
                state.anima_tab.flash(format!("已改名「{name}」"), now);
            }
        }
        state.persist_presets();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_meta_uses_preview_size_and_base_seed() {
        let mut params = AnimaGenerationParams::default();
        params.base.seed = 77.0;
        params.base.randomize_seed = false;
        let meta = anima_job_meta(&params);
        assert_eq!(meta.label, "Anima 生图");
        assert_eq!(meta.width, 4096);
        assert_eq!(meta.height, 6144);
        assert_eq!(meta.steps, 8);
        assert_eq!(meta.seed, 77);

        params.stages = anima_stage_preset("turbo");
        let meta = anima_job_meta(&params);
        assert_eq!(meta.width, 2048);
        assert_eq!(meta.height, 3072);
    }

    #[test]
    fn match_option_falls_back_to_basename() {
        let list = vec![
            "anima\\silvermoonmixAnima_v2329BTurbo.safetensors".to_owned(),
            "qwen_3_06b_base.safetensors".to_owned(),
        ];
        assert_eq!(
            match_option("silvermoonmixAnima_v2329BTurbo.safetensors", &list).as_deref(),
            Some("anima\\silvermoonmixAnima_v2329BTurbo.safetensors")
        );
        assert_eq!(
            match_option("qwen_3_06b_base.safetensors", &list).as_deref(),
            Some("qwen_3_06b_base.safetensors")
        );
        assert_eq!(match_option("missing.safetensors", &list), None);
        assert_eq!(match_option("", &list), None);
    }

    #[test]
    fn preset_labels_cover_all_ids() {
        let labels = anima_preset_labels();
        assert_eq!(labels.len(), 5);
        assert_eq!(labels[0].0, "full");
        assert_eq!(labels[4].0, "custom");
        assert_eq!(labels[4].1, "自定义");
    }
}
