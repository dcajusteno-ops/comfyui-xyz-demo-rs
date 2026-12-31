//! S3.13 Moss 生图页签（复刻 `moss-image.json`：UNET / CLIP(`moss_image`) / VAE + LoRA + 提示词分块 + TIPO + SkipLayer）。
//!
//! 参数存 `comfyui_moss_params`（camelCase JSON）；预设复用 `comfyui_presets`（target=moss）。

use egui::{Align, Align2, Context, Id, Layout, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::Value;
use xyz_core::moss::{MossGenerationParams, MOSS_DEFAULT_PREFIX};
use xyz_core::prompt_blocks::PromptBlocks;
use xyz_core::tipo::TipoParams;
use xyz_core::workflow::resolve_seed;
use xyz_ui::fonts;
use xyz_ui::widgets::{
    button, button_sized, button_sized_w, checkbox_field, divider, field, modal, modal_actions,
    muted_label, number_input, rounded_rect, text_input, ButtonKind, ButtonSize, UiCtx,
};

use crate::generation::JobMeta;
use crate::screens::anima::{f64_slider, grid_row, select_list, select_or_input};
use crate::screens::default::{Preset, PresetModal};
use crate::screens::moss_editorial::{self, MossEditorialState};
use crate::screens::preset_bar::{preset_bar, PresetBarAction, PresetTarget};
use crate::screens::prompt::{
    lint_context, prompt_field, prompt_lint_badge, prompt_tag_blocks, EditorSide, PromptFieldKey,
    TagBlockTarget,
};
use crate::screens::prompt_blocks::prompt_blocks_editor;
use crate::screens::resolution_selector;
use crate::screens::tipo_panel::{tipo_section, TipoAction};
use crate::state::AppState;
use crate::tabs::TabId;

pub const MOSS_PARAMS_KEY: &str = "comfyui_moss_params";

pub struct MossTabState {
    pub params: MossGenerationParams,
    pub selected_preset: String,
    pub preset_modal: Option<PresetModal>,
    pub preset_draft: String,
    pub status: String,
    pub status_until: f64,
    pub tipo_panel_open: bool,
    pub skip_panel_open: bool,
    pub editorial: MossEditorialState,
}

impl Default for MossTabState {
    fn default() -> Self {
        Self {
            params: MossGenerationParams::default(),
            selected_preset: String::new(),
            preset_modal: None,
            preset_draft: String::new(),
            status: String::new(),
            status_until: 0.0,
            tipo_panel_open: true,
            skip_panel_open: true,
            editorial: MossEditorialState::default(),
        }
    }
}

impl MossTabState {
    pub fn flash(&mut self, text: impl Into<String>, now: f64) {
        self.status = text.into();
        self.status_until = now + 3.2;
    }
}

pub fn moss_job_meta(params: &MossGenerationParams) -> JobMeta {
    JobMeta {
        label: "Moss 生图".to_owned(),
        width: params.base.width,
        height: params.base.height,
        steps: params.base.steps,
        seed: resolve_seed(params.base.seed, params.base.randomize_seed),
    }
}

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let now = ui.input(|i| i.time);
    if state.moss_tab.status_until > 0.0 && now > state.moss_tab.status_until {
        state.moss_tab.status.clear();
        state.moss_tab.status_until = 0.0;
    }
    header(ui, cx, state, now);
    ui.add_space(4.0);
    divider(ui, &theme);
    ui.add_space(8.0);
}

fn header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let theme = cx.theme.clone();
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        cx.icon(ui, "Zap", rect, theme.accent());
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("Moss 生图")
                .font(fonts::bold(17.0))
                .color(theme.text()),
        );
        ui.add_space(10.0);
        let action = preset_bar(ui, cx, state, PresetTarget::Moss, now);
        if let PresetBarAction::Apply(preset) = action {
            if let Ok(mut parsed) =
                serde_json::from_value::<MossGenerationParams>(preset.snapshot.clone())
            {
                parsed.normalize();
                state.moss_tab.params = parsed;
                state.persist_moss_params();
                state
                    .moss_tab
                    .flash(format!("已应用预设「{}」", preset.name), now);
            } else {
                state.moss_tab.flash("预设快照与 Moss 参数不兼容", now);
            }
        }
    });
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let options = state.default_tab.options.clone();
    let mut changed = false;

    // 缺节点警告
    let mut missing = options.moss_missing_nodes.clone();
    let tipo_enabled = state.moss_tab.params.base.tipo_enabled();
    if tipo_enabled && !options.tipo_available && !missing.iter().any(|n| n == "TIPO") {
        missing.push("TIPO".to_owned());
    }
    if state.moss_tab.params.skip_layer.is_active()
        && !options.skip_layer_available
        && !missing.iter().any(|n| n == "SkipLayerGuidanceDiTSimple")
    {
        missing.push("SkipLayerGuidanceDiTSimple".to_owned());
    }
    if state.moss_tab.params.editorial.enabled
        && state.moss_tab.params.editorial.uses_pose_control()
        && !options.moss_editorial_available
        && !missing.iter().any(|n| n == "MOSSEditorialBuilder")
    {
        missing.push("MOSSEditorialBuilder".to_owned());
    }
    if state.moss_tab.params.editorial.enabled
        && state.moss_tab.params.editorial.uses_pose_control()
        && !options.moss_image_control_available
        && !missing.iter().any(|n| n == "MOSSImageControl")
    {
        missing.push("MOSSImageControl".to_owned());
    }
    if !missing.is_empty() {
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
                        "本机 ComfyUI 未安装以下节点，相关功能会失败（可在 ComfyUI Manager 中安装后重启）：",
                    )
                    .font(fonts::regular(13.0))
                    .color(theme.text()),
                );
                muted_label(ui, &theme, &missing.join("、"));
            });
        ui.add_space(8.0);
    }

    // MOSS 素材快速拼装 + 独立姿势深度控制（方案 A）
    moss_editorial::builder_card(ui, cx, state, &mut changed);
    ui.add_space(8.0);
    moss_editorial::pose_control_card(ui, cx, state, &mut changed);
    ui.add_space(8.0);

    // 模型卡
    let mut stack = state.moss_tab.params.model_stack.clone();
    let gap = 14.0;
    let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(160.0);
    let mut local = false;
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new("模型")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            ui.add_space(6.0);
            let inner_w = ui.available_width();
            let col_w = ((inner_w - gap * 2.0) / 3.0).max(150.0);
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, &theme, "UNET 模型", |ui| {
                        if select_or_input(
                            ui,
                            &theme,
                            "moss-unet",
                            &mut stack.unet_name,
                            &options.unets,
                            w,
                        ) {
                            local = true;
                        }
                    });
                }
                1 => {
                    field(ui, &theme, "权重精度", |ui| {
                        if select_list(
                            ui,
                            &theme,
                            "moss-weight-dtype",
                            &mut stack.weight_dtype,
                            &options.weight_dtypes,
                            w,
                        ) {
                            local = true;
                        }
                    });
                }
                _ => {
                    field(ui, &theme, "CLIP 类型", |ui| {
                        if select_list(
                            ui,
                            &theme,
                            "moss-clip-type",
                            &mut stack.clip_type,
                            &options.clip_types,
                            w,
                        ) {
                            local = true;
                        }
                    });
                }
            });
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, &theme, "CLIP 模型", |ui| {
                        if select_or_input(
                            ui,
                            &theme,
                            "moss-clip",
                            &mut stack.clip_name,
                            &options.clips,
                            w,
                        ) {
                            local = true;
                        }
                    });
                }
                1 => {
                    field(ui, &theme, "CLIP 设备", |ui| {
                        if select_list(
                            ui,
                            &theme,
                            "moss-clip-device",
                            &mut stack.clip_device,
                            &options.clip_devices,
                            w,
                        ) {
                            local = true;
                        }
                    });
                }
                _ => {
                    field(ui, &theme, "VAE 模型", |ui| {
                        if select_or_input(
                            ui,
                            &theme,
                            "moss-vae",
                            &mut stack.vae_name,
                            &options.vaes,
                            w,
                        ) {
                            local = true;
                        }
                    });
                }
            });
        });
    if local {
        state.moss_tab.params.model_stack = stack;
        changed = true;
    }
    ui.add_space(8.0);

    // 基础表单
    let resolution_available = options.resolution_selector_available;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            if resolution_selector::aspect_ratio_field(
                ui,
                &theme,
                &mut state.moss_tab.params.base,
                "moss-ratio",
                w,
            ) {
                changed = true;
            }
        }
        1 => {
            if resolution_selector::megapixels_field(ui, &theme, &mut state.moss_tab.params.base, w)
            {
                changed = true;
            }
        }
        _ => {
            if resolution_selector::multiple_field(
                ui,
                &theme,
                &mut state.moss_tab.params.base,
                "moss-multiple",
                w,
            ) {
                changed = true;
            }
        }
    });
    resolution_selector::resolution_hint(
        ui,
        &theme,
        &state.moss_tab.params.base,
        resolution_available,
    );

    let mut batch = state.moss_tab.params.base.batch_size;
    let mut seed = state.moss_tab.params.base.seed as i64;
    let mut randomize = state.moss_tab.params.base.randomize_seed;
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
                    if number_input(ui, &theme, &mut seed, 0..=9_007_199_254_740_991, w).changed() {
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
        let base = &mut state.moss_tab.params.base;
        base.batch_size = batch;
        base.seed = seed as f64;
        base.randomize_seed = randomize;
        changed = true;
    }

    let mut steps = state.moss_tab.params.base.steps;
    let mut cfg = state.moss_tab.params.base.cfg;
    let mut denoise = state.moss_tab.params.base.denoise;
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
        let base = &mut state.moss_tab.params.base;
        base.steps = steps;
        base.cfg = cfg;
        base.denoise = denoise;
        changed = true;
    }

    let mut sampler = state.moss_tab.params.base.sampler_name.clone();
    let mut scheduler = state.moss_tab.params.base.scheduler.clone();
    let mut prefix = state.moss_tab.params.base.filename_prefix.clone();
    let mut local = false;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "采样器", |ui| {
                if select_list(
                    ui,
                    &theme,
                    "moss-sampler",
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
                    "moss-scheduler",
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
                if text_input(ui, &theme, &mut prefix, MOSS_DEFAULT_PREFIX, w).changed() {
                    local = true;
                }
            });
        }
    });
    if local {
        let base = &mut state.moss_tab.params.base;
        base.sampler_name = sampler;
        base.scheduler = scheduler;
        base.filename_prefix = prefix;
        changed = true;
    }

    ui.add_space(6.0);
    // 反向提示词（可折叠 + 翻译为英文）
    let width_avail = ui.available_width();
    let mut negative = state.moss_tab.params.base.negative_prompt.clone();
    if prompt_field(
        ui,
        cx,
        state,
        PromptFieldKey::MossNegative,
        &mut negative,
        "输入反向提示词",
        3,
        width_avail,
    ) {
        state.moss_tab.params.base.negative_prompt = negative;
        changed = true;
    }
    if !state.prompt.prompt_collapsed(PromptFieldKey::MossNegative) {
        let loras = state.moss_tab.params.base.loras.clone();
        let wildcards = state.wildcards.clone();
        let lint_ctx = lint_context(&loras, &wildcards);
        let mut text = state.moss_tab.params.base.negative_prompt.clone();
        let mut edited = false;
        if let Some(next) = prompt_tag_blocks(
            ui,
            cx,
            state,
            TagBlockTarget::MossNegative,
            EditorSide::Negative,
            &text,
        ) {
            text = next;
            edited = true;
        }
        let mut expanded = state.prompt.lint_expanded(TagBlockTarget::MossNegative);
        if let Some(next) = prompt_lint_badge(ui, cx, &text, &lint_ctx, &mut expanded, None) {
            text = next;
            edited = true;
        }
        state
            .prompt
            .set_lint_expanded(TagBlockTarget::MossNegative, expanded);
        if edited {
            state.moss_tab.params.base.negative_prompt = text;
            changed = true;
        }
    }
    ui.add_space(8.0);

    // LoRA 列表
    lora_list(ui, cx, state, &mut changed);
    ui.add_space(8.0);

    // 正向提示词分块卡
    let mut blocks = state
        .moss_tab
        .params
        .base
        .prompt_blocks
        .clone()
        .unwrap_or_else(|| PromptBlocks::from_prompt(&state.moss_tab.params.base.positive_prompt));
    blocks.enabled = true;
    let mut positive = state.moss_tab.params.base.positive_prompt.clone();
    let loras = state.moss_tab.params.base.loras.clone();
    let wildcards = state.wildcards.clone();
    let mut blocks_changed = false;
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new("正向提示词（分块）")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new(
                    "对应工作流里的 5 个字符串块：提示词 / 要求词 / 质量词 / LoRA 触发词 / 画师串",
                )
                .font(fonts::regular(11.0))
                .color(theme.muted()),
            );
            ui.add_space(6.0);
            let inner_w = ui.available_width();
            blocks_changed = prompt_blocks_editor(
                ui,
                cx,
                state,
                &mut blocks,
                &mut positive,
                PromptFieldKey::MossBlock,
                TagBlockTarget::MossPrompt,
                &loras,
                &wildcards,
                inner_w,
                true,
            );
        });
    if blocks_changed {
        state.moss_tab.params.base.prompt_blocks = Some(blocks);
        state.moss_tab.params.base.positive_prompt = positive;
        changed = true;
    }
    ui.add_space(8.0);

    // TIPO 提示词优化
    let mut tipo = state.moss_tab.params.base.tipo.clone();
    let mut open = state.moss_tab.tipo_panel_open;
    let action = tipo_section(ui, cx, &options, &mut tipo, &mut open);
    state.moss_tab.tipo_panel_open = open;
    match action {
        TipoAction::None => {}
        TipoAction::Changed => {
            state.moss_tab.params.base.tipo = tipo;
            changed = true;
        }
        TipoAction::Reset => {
            state.moss_tab.params.base.tipo = Some(TipoParams::default());
            changed = true;
        }
        TipoAction::CopyToOthers => {
            state.moss_tab.params.base.tipo = tipo;
            state.copy_tipo_to_other_tabs(&ctx, TabId::Moss);
            changed = true;
        }
    }
    ui.add_space(8.0);

    // SkipLayerGuidance
    skip_layer_card(ui, cx, state, &options, &mut changed);

    if changed {
        state.persist_moss_params();
    }
    if !state.moss_tab.status.is_empty() {
        ui.add_space(6.0);
        muted_label(ui, &theme, &state.moss_tab.status);
    }

    let now = ui.input(|i| i.time);
    preset_modal(&ctx, cx, state, now);
    moss_editorial::show_modal(&ctx, cx, state, now);
}

fn skip_layer_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    options: &crate::generation::Options,
    changed: &mut bool,
) {
    let theme = cx.theme.clone();
    let mut skip = state.moss_tab.params.skip_layer.clone();
    let mut local = false;
    let mut open = state.moss_tab.skip_panel_open;
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("SkipLayerGuidance 跳过层引导")
                        .font(fonts::bold(13.0))
                        .color(theme.text()),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(if skip.is_active() { "已启用" } else { "未启用" })
                        .font(fonts::regular(11.0))
                        .color(if skip.is_active() {
                            theme.accent()
                        } else {
                            theme.muted()
                        }),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if checkbox_field(ui, &theme, &mut skip.enabled, "启用", 96.0) {
                        local = true;
                    }
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        if open { "收起参数" } else { "参数设置" },
                        None,
                        true,
                    )
                    .clicked()
                    {
                        open = !open;
                    }
                });
            });
            ui.label(
                egui::RichText::new(
                    "仅在负面（uncond）分支跳过指定层，用于增强细节（SkipLayerGuidanceDiTSimple，实验性节点）",
                )
                .font(fonts::regular(11.0))
                .color(theme.muted()),
            );
            if !options.skip_layer_available {
                ui.label(
                    egui::RichText::new(
                        "本机 ComfyUI 未安装 SkipLayerGuidanceDiTSimple 节点：启用后提交会失败，请升级 ComfyUI 或关闭此项",
                    )
                    .font(fonts::regular(12.0))
                    .color(theme.warning()),
                );
            }
            if !open {
                return;
            }
            ui.add_space(6.0);
            let gap = 14.0;
            let inner_w = ui.available_width();
            let col_w = ((inner_w - gap) / 2.0).max(150.0);
            let mut local_row = false;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(col_w);
                        field(ui, &theme, "双流层号（double_layers）", |ui| {
                            if text_input(
                                ui,
                                &theme,
                                &mut skip.double_layers,
                                "留空 = 不跳过双流层",
                                col_w,
                            )
                            .changed()
                            {
                                local_row = true;
                            }
                        });
                        ui.label(
                            egui::RichText::new(
                                "double_block 跳过的层号，逗号分隔（如 7, 8, 9）；留空 = 不跳过双流层",
                            )
                            .font(fonts::regular(11.0))
                            .color(theme.muted()),
                        );
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(col_w);
                        field(ui, &theme, "单流层号（single_layers）", |ui| {
                            if text_input(ui, &theme, &mut skip.single_layers, "22", col_w)
                                .changed()
                            {
                                local_row = true;
                            }
                        });
                        ui.label(
                            egui::RichText::new(
                                "single_block 跳过的层号，逗号分隔（工作流默认 22）；与双流层号都留空 = 关闭",
                            )
                            .font(fonts::regular(11.0))
                            .color(theme.muted()),
                        );
                    },
                );
            });
            if local_row {
                local = true;
            }
            ui.add_space(6.0);
            let mut local_sliders = false;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(col_w);
                        field(ui, &theme, "起始百分比（start_percent）", |ui| {
                            if f64_slider(ui, &theme, &mut skip.start_percent, 0.0..=1.0, col_w) {
                                local_sliders = true;
                            }
                        });
                        ui.label(
                            egui::RichText::new("从采样进度的哪个位置开始生效（0–1）")
                                .font(fonts::regular(11.0))
                                .color(theme.muted()),
                        );
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(col_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(col_w);
                        field(ui, &theme, "结束百分比（end_percent）", |ui| {
                            if f64_slider(ui, &theme, &mut skip.end_percent, 0.0..=1.0, col_w) {
                                local_sliders = true;
                            }
                        });
                        ui.label(
                            egui::RichText::new("到采样进度的哪个位置停止生效（0–1）")
                                .font(fonts::regular(11.0))
                                .color(theme.muted()),
                        );
                    },
                );
            });
            if local_sliders {
                local = true;
            }
        });
    state.moss_tab.skip_panel_open = open;
    if local {
        skip.clamp();
        state.moss_tab.params.skip_layer = skip;
        *changed = true;
    }
}

fn lora_list(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, changed: &mut bool) {
    let mut loras = state.moss_tab.params.base.loras.clone();
    let outcome = crate::screens::lora_chips::lora_chips(ui, cx, state, &mut loras);
    if outcome.changed {
        state.moss_tab.params.base.loras = loras;
        *changed = true;
    }
    if let Some(detail) = outcome.detail {
        crate::screens::lora_chips::open_selection_detail(state, ui.ctx(), &detail);
    }
}

pub fn show_footer(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    ui.add_space(10.0);
    let running = state.progress.running;
    let mut start = false;
    let mut add_lora = false;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 48.0), Sense::hover());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let main_w = (width - 130.0).max(220.0);
    let sense = if running {
        Sense::hover()
    } else {
        Sense::click()
    };
    let (btn_rect, resp) = child.allocate_exact_size(Vec2::new(main_w, 44.0), sense);
    let painter = child.painter().clone();
    let fill = if running {
        xyz_ui::color::with_alpha_factor(theme.accent(), 0.5)
    } else if resp.hovered() {
        theme.accent_hover()
    } else {
        theme.accent()
    };
    rounded_rect(&painter, btn_rect, 10, fill, None);
    cx.icon(
        &child,
        "Zap",
        Rect::from_center_size(btn_rect.center() - Vec2::new(46.0, 0.0), Vec2::splat(18.0)),
        theme.white(),
    );
    painter.text(
        btn_rect.center() + Vec2::new(8.0, 0.0),
        Align2::CENTER_CENTER,
        if running {
            "生成中…"
        } else {
            "开始生成"
        },
        fonts::bold(15.0),
        theme.white(),
    );
    if resp.clicked() && !running {
        start = true;
    }
    child.add_space(10.0);
    if button_sized_w(
        &mut child,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Md,
        "添加 LoRA",
        Some("Plus"),
        true,
        (width - main_w - 10.0).max(100.0),
    )
    .clicked()
    {
        add_lora = true;
    }
    if start {
        state.start_moss_generation(ui.ctx());
    }
    if add_lora {
        state.simple_lora.target = Some("moss".to_owned());
    }
}

fn preset_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let Some(modal_kind) = state.moss_tab.preset_modal.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let title = match &modal_kind {
        PresetModal::Save => "保存 Moss 预设",
        PresetModal::Rename(_) => "预设改名",
    };
    let mut draft = state.moss_tab.preset_draft.clone();
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("moss-preset-modal"),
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
    state.moss_tab.preset_draft = draft.clone();
    let action = result.flatten();
    let confirmed = action == Some(true) && !draft.trim().is_empty();
    if outcome.closed || action.is_some() {
        state.moss_tab.preset_modal = None;
    }
    if confirmed {
        let name = draft.trim().to_owned();
        let now_ms = crate::screens::notes::now_ms();
        match modal_kind {
            PresetModal::Save => {
                let snapshot = serde_json::to_value(&state.moss_tab.params).unwrap_or(Value::Null);
                let preset = Preset {
                    id: format!("preset-{now_ms}"),
                    name: name.clone(),
                    target: "moss".to_owned(),
                    snapshot,
                    created_at: now_ms,
                    updated_at: now_ms,
                };
                state.moss_tab.selected_preset = preset.id.clone();
                state.default_tab.presets.push(preset);
                state.moss_tab.flash(format!("已保存预设「{name}」"), now);
            }
            PresetModal::Rename(id) => {
                if let Some(preset) = state.default_tab.presets.iter_mut().find(|p| p.id == id) {
                    preset.name = name.clone();
                    preset.updated_at = now_ms;
                }
                state.moss_tab.flash(format!("已改名「{name}」"), now);
            }
        }
        state.persist_presets();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_meta_uses_moss_params() {
        let mut params = MossGenerationParams::default();
        params.base.seed = 77.0;
        params.base.randomize_seed = false;
        let meta = moss_job_meta(&params);
        assert_eq!(meta.label, "Moss 生图");
        assert_eq!(meta.width, 1024);
        assert_eq!(meta.height, 1360);
        assert_eq!(meta.steps, 6);
        assert_eq!(meta.seed, 77);
    }

    #[test]
    fn resolution_selector_covers_moss_workflow_sizes() {
        use xyz_core::resolution::{size_table, ResolutionParams, RATIO_STANDARD_V};
        let params = ResolutionParams::from_legacy_size(1024, 1360);
        assert_eq!(params.aspect_ratio, RATIO_STANDARD_V);
        assert_eq!(params.megapixels, 1.33);
        assert_eq!(params.multiple, 16);
        assert_eq!(params.size(), (1024, 1360));
        assert_eq!(params.flipped().size(), (1360, 1024));
        let table = size_table(1.0, 16);
        assert!(table.iter().any(|(_, w, h)| *w == 1248 && *h == 832));
        assert!(table.iter().any(|(_, w, h)| *w == 1024 && *h == 1024));
    }
}
