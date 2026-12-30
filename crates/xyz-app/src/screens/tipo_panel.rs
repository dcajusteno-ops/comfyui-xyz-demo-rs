//! TIPO 提示词优化参数面板（共享组件：Moss 生图 + 默认生图 / 高清修复 / Anima 生图）。
//!
//! 每个参数都有中文标签 + 中文说明（字段下方灰字 + 悬停 tooltip），元数据来自 `xyz_core::tipo`。

use egui::{Align, Layout, Stroke, Ui, Vec2};
use xyz_core::tipo::{
    tipo_field_hint, tipo_length_label, TipoParams, TIPO_LENGTH_OPTIONS, TIPO_OUTPUT_OPTIONS,
};
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button_sized, checkbox, number_input, select, text_area, text_input, ButtonKind, ButtonSize,
    UiCtx,
};

use crate::generation::Options;
use crate::screens::anima::{f64_slider, select_or_input};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoAction {
    None,
    Changed,
    CopyToOthers,
    Reset,
}

fn hint_color(theme: &Theme) -> egui::Color32 {
    theme.muted()
}

/// 字段：中文标签（悬停 tooltip = 完整说明）+ 控件 + 字段下方中文说明。
fn labeled_field(
    ui: &mut Ui,
    theme: &Theme,
    key: &'static str,
    label_override: Option<&str>,
    add: impl FnOnce(&mut Ui),
) {
    let (label, hint) = tipo_field_hint(key);
    ui.vertical(|ui| {
        ui.label(
            egui::RichText::new(label_override.unwrap_or(label))
                .font(fonts::regular(12.0))
                .color(theme.muted()),
        )
        .on_hover_text(hint);
        ui.add_space(2.0);
        add(ui);
        ui.add_space(2.0);
        ui.label(
            egui::RichText::new(hint)
                .font(fonts::regular(11.0))
                .color(hint_color(theme)),
        );
    });
}

fn two_col(ui: &mut Ui, gap: f32, col_w: f32, mut add: impl FnMut(&mut Ui, usize, f32)) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for col in 0..2 {
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(col_w);
                    add(ui, col, col_w);
                },
            );
        }
    });
}

fn device_label(value: &str) -> &'static str {
    match value {
        "cpu" => "cpu（不占显存）",
        "cuda" => "cuda（更快，占显存）",
        _ => "设备",
    }
}

fn output_options() -> Vec<(String, &'static str)> {
    TIPO_OUTPUT_OPTIONS
        .iter()
        .map(|option| (option.value.to_owned(), option.label))
        .collect()
}

fn length_options(available: &[String]) -> Vec<(String, &'static str)> {
    let mut list: Vec<String> = available.to_vec();
    if list.is_empty() {
        list = TIPO_LENGTH_OPTIONS
            .iter()
            .map(|option| option.value.to_owned())
            .collect();
    }
    list.into_iter()
        .map(|value| {
            let label = TIPO_LENGTH_OPTIONS
                .iter()
                .find(|option| option.value == value)
                .map(|option| option.label)
                .unwrap_or("自定义");
            (value, label)
        })
        .collect()
}

/// 摘要行文案：`模型 · 温度 · 标签长度 · 输出口`。
pub fn tipo_summary(params: &TipoParams) -> String {
    let model = params
        .tipo_model
        .split('|')
        .next()
        .unwrap_or(&params.tipo_model)
        .trim();
    format!(
        "{} · 温度 {:.2} · 标签 {} · 输出 {}",
        model,
        params.temperature,
        tipo_length_label(&params.tag_length),
        params.output
    )
}

/// 渲染 TIPO 提示词优化卡片。`tipo == None` 表示从未启用；开关打开后初始化为默认参数。
#[allow(clippy::too_many_arguments)]
pub fn tipo_section(
    ui: &mut Ui,
    cx: &mut UiCtx,
    options: &Options,
    tipo: &mut Option<TipoParams>,
    open: &mut bool,
) -> TipoAction {
    let theme = cx.theme.clone();
    let mut action = TipoAction::None;
    let outer_w = ui
        .available_width()
        .min((ui.clip_rect().width() - 2.0).max(120.0));
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width((outer_w - 30.0).max(120.0));
            let enabled = tipo.as_ref().is_some_and(|params| params.enabled);

            // 头部：标题 + 启用开关 + 参数设置展开/收起
            let mut toggle = enabled;
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("TIPO 提示词优化")
                        .font(fonts::bold(13.0))
                        .color(theme.text()),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(if enabled { "已启用" } else { "未启用" })
                        .font(fonts::regular(11.0))
                        .color(if enabled { theme.accent() } else { theme.muted() }),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if checkbox(ui, &theme, &mut toggle, "启用").changed() {
                        action = TipoAction::Changed;
                    }
                    if enabled {
                        let label = if *open { "收起参数" } else { "参数设置" };
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Secondary,
                            ButtonSize::Sm,
                            label,
                            None,
                            true,
                        )
                        .clicked()
                        {
                            *open = !*open;
                        }
                    }
                });
            });

            if toggle != enabled {
                if toggle {
                    let params = tipo.get_or_insert_with(TipoParams::default);
                    params.enabled = true;
                    params.clamp();
                    *open = true;
                } else if let Some(params) = tipo.as_mut() {
                    params.enabled = false;
                }
                action = TipoAction::Changed;
            }

            if !options.tipo_available {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "本机 ComfyUI 未安装 TIPO 节点（z-tipo-extension）：启用后提交会失败，请先安装并重启 ComfyUI",
                    )
                    .font(fonts::regular(12.0))
                    .color(theme.warning()),
                );
            }

            let Some(params) = tipo.as_mut().filter(|params| params.enabled) else {
                return;
            };

            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(tipo_summary(params))
                    .font(fonts::regular(12.0))
                    .color(theme.muted()),
            );
            if !*open {
                return;
            }

            ui.add_space(8.0);
            let gap = 14.0;
            let col_w = ((ui.available_width() - gap) / 2.0).max(150.0);

            // TIPO 模型（全宽）
            let mut model_changed = false;
            labeled_field(ui, &theme, "tipoModel", None, |ui| {
                if select_or_input(
                    ui,
                    &theme,
                    "tipo-model",
                    &mut params.tipo_model,
                    &options.tipo_models,
                    ui.available_width(),
                ) {
                    model_changed = true;
                }
            });
            if model_changed {
                action = TipoAction::Changed;
            }
            ui.add_space(6.0);

            // 自然语言提示（全宽，紧跟模型，和正向提示词 tags 分开写）
            let mut nl_changed = false;
            labeled_field(ui, &theme, "nlPrompt", None, |ui| {
                if text_area(
                    ui,
                    &theme,
                    &mut params.nl_prompt,
                    "与正向提示词分开写的自然语言描述（可留空）",
                    2,
                    ui.available_width(),
                )
                .changed()
                {
                    nl_changed = true;
                }
            });
            if nl_changed {
                action = TipoAction::Changed;
            }
            ui.add_space(6.0);

            // 输出口 + 设备
            let mut local = false;
            let mut output = params.output.clone();
            let mut device = params.device.clone();
            let outputs = output_options();
            let devices: Vec<String> = if options.tipo_devices.is_empty() {
                vec!["cpu".to_owned(), "cuda".to_owned()]
            } else {
                options.tipo_devices.clone()
            };
            let mut device_opts: Vec<(String, &str)> = devices
                .iter()
                .map(|value| (value.clone(), device_label(value)))
                .collect();
            if !device.is_empty() && !devices.contains(&device) {
                device_opts.insert(0, (device.clone(), "自定义"));
            }
            two_col(ui, gap, col_w, |ui, col, w| match col {
                0 => {
                    labeled_field(ui, &theme, "output", None, |ui| {
                        if select(ui, &theme, "tipo-output", &mut output, &outputs, w) {
                            local = true;
                        }
                    });
                }
                _ => {
                    labeled_field(ui, &theme, "device", None, |ui| {
                        if select(ui, &theme, "tipo-device", &mut device, &device_opts, w) {
                            local = true;
                        }
                    });
                }
            });
            if local {
                params.output = output;
                params.device = device;
                action = TipoAction::Changed;
            }
            ui.add_space(6.0);

            // 标签长度 + 自然语言长度
            let mut local = false;
            let mut tag_length = params.tag_length.clone();
            let mut nl_length = params.nl_length.clone();
            let length_opts = length_options(&options.tipo_lengths);
            two_col(ui, gap, col_w, |ui, col, w| match col {
                0 => {
                    labeled_field(ui, &theme, "tagLength", None, |ui| {
                        if select(ui, &theme, "tipo-tag-length", &mut tag_length, &length_opts, w) {
                            local = true;
                        }
                    });
                }
                _ => {
                    labeled_field(ui, &theme, "nlLength", None, |ui| {
                        if select(ui, &theme, "tipo-nl-length", &mut nl_length, &length_opts, w) {
                            local = true;
                        }
                    });
                }
            });
            if local {
                params.tag_length = tag_length;
                params.nl_length = nl_length;
                action = TipoAction::Changed;
            }
            ui.add_space(6.0);

            // 温度 + Top-P
            let mut local = false;
            let mut temperature = params.temperature;
            let mut top_p = params.top_p;
            two_col(ui, gap, col_w, |ui, col, w| match col {
                0 => {
                    labeled_field(ui, &theme, "temperature", None, |ui| {
                        if f64_slider(ui, &theme, &mut temperature, 0.0..=2.0, w) {
                            local = true;
                        }
                    });
                }
                _ => {
                    labeled_field(ui, &theme, "topP", None, |ui| {
                        if f64_slider(ui, &theme, &mut top_p, 0.0..=1.0, w) {
                            local = true;
                        }
                    });
                }
            });
            if local {
                params.temperature = temperature;
                params.top_p = top_p;
                action = TipoAction::Changed;
            }
            ui.add_space(6.0);

            // Min-P + Top-K
            let mut local = false;
            let mut min_p = params.min_p;
            let mut top_k = params.top_k;
            two_col(ui, gap, col_w, |ui, col, w| match col {
                0 => {
                    labeled_field(ui, &theme, "minP", None, |ui| {
                        if f64_slider(ui, &theme, &mut min_p, 0.0..=1.0, w) {
                            local = true;
                        }
                    });
                }
                _ => {
                    labeled_field(ui, &theme, "topK", None, |ui| {
                        if number_input(ui, &theme, &mut top_k, 0..=1000, w).changed() {
                            local = true;
                        }
                    });
                }
            });
            if local {
                params.min_p = min_p;
                params.top_k = top_k;
                action = TipoAction::Changed;
            }
            ui.add_space(6.0);

            // 宽 / 高（跟随出图尺寸 / 自定义）
            let mut local = false;
            let mut custom_size = params.size_mode == "custom";
            let mut width_value = params.width;
            let mut height_value = params.height;
            ui.horizontal(|ui| {
                let mut follow = !custom_size;
                if checkbox(ui, &theme, &mut follow, "跟随出图尺寸").changed() {
                    custom_size = !follow;
                    local = true;
                }
                ui.add_space(8.0);
                if custom_size {
                    let mut w_val = width_value;
                    if number_input(ui, &theme, &mut w_val, 64..=16384, 96.0).changed() {
                        width_value = w_val;
                        local = true;
                    }
                    ui.add_space(4.0);
                    let mut h_val = height_value;
                    if number_input(ui, &theme, &mut h_val, 64..=16384, 96.0).changed() {
                        height_value = h_val;
                        local = true;
                    }
                } else {
                    ui.label(
                        egui::RichText::new("TIPO 宽高自动跟随当前页签的出图宽高")
                            .font(fonts::regular(12.0))
                            .color(theme.muted()),
                    );
                }
            });
            let (_, size_hint) = tipo_field_hint("size");
            ui.label(
                egui::RichText::new(size_hint)
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
            if local {
                params.size_mode = if custom_size { "custom" } else { "follow" }.to_owned();
                params.width = width_value;
                params.height = height_value;
                action = TipoAction::Changed;
            }
            ui.add_space(6.0);

            // 种子 + 随机
            let mut local = false;
            let mut seed = params.seed as i64;
            let mut randomize = params.randomize_seed;
            two_col(ui, gap, col_w, |ui, col, w| match col {
                0 => {
                    labeled_field(ui, &theme, "seed", None, |ui| {
                        if number_input(ui, &theme, &mut seed, 0..=9_007_199_254_740_991, w).changed()
                        {
                            local = true;
                        }
                    });
                }
                _ => {
                    ui.add_space(16.0);
                    if checkbox(ui, &theme, &mut randomize, "随机 seed").changed() {
                        local = true;
                    }
                }
            });
            if local {
                params.seed = seed as f64;
                params.randomize_seed = randomize;
                action = TipoAction::Changed;
            }
            ui.add_space(6.0);

            // 禁用标签（全宽）
            let mut local = false;
            labeled_field(ui, &theme, "banTags", None, |ui| {
                if text_input(
                    ui,
                    &theme,
                    &mut params.ban_tags,
                    "逗号分隔，如：nsfw, text, watermark",
                    ui.available_width(),
                )
                .changed()
                {
                    local = true;
                }
            });
            if local {
                action = TipoAction::Changed;
            }
            ui.add_space(6.0);

            // 输出格式（全宽，多行）
            let mut local = false;
            let mut reset_format = false;
            labeled_field(ui, &theme, "format", None, |ui| {
                if text_area(
                    ui,
                    &theme,
                    &mut params.format,
                    "输出格式模板",
                    5,
                    ui.available_width(),
                )
                .changed()
                {
                    local = true;
                }
                ui.add_space(4.0);
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "恢复默认格式",
                    Some("RotateCcw"),
                    true,
                )
                .clicked()
                {
                    reset_format = true;
                }
            });
            if reset_format {
                params.format = xyz_core::tipo::DEFAULT_TIPO_FORMAT.to_owned();
                local = true;
            }
            if local {
                action = TipoAction::Changed;
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "恢复默认参数",
                    Some("RotateCcw"),
                    true,
                )
                .clicked()
                {
                    action = TipoAction::Reset;
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "复制设置到其他工作流",
                    Some("Copy"),
                    true,
                )
                .clicked()
                {
                    action = TipoAction::CopyToOthers;
                }
            });
        });
    action
}

/// 参数设置折叠按钮行（用于非 Moss 页签的紧凑入口：开关 + 摘要 + 展开面板）。
pub fn tipo_toggle_row(
    ui: &mut Ui,
    theme: &Theme,
    tipo: &mut Option<TipoParams>,
    label: &str,
) -> bool {
    let enabled = tipo.as_ref().is_some_and(|params| params.enabled);
    let mut toggle = enabled;
    let changed = checkbox(ui, theme, &mut toggle, label).changed();
    if changed {
        if toggle {
            let params = tipo.get_or_insert_with(TipoParams::default);
            params.enabled = true;
        } else if let Some(params) = tipo.as_mut() {
            params.enabled = false;
        }
    }
    changed
}
