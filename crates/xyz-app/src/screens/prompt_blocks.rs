//! 正向提示词分块编辑器（共享组件：Moss 生图 + 默认生图 / 高清修复 / Anima 生图）。
//!
//! 5 个块（提示词 / 要求词 / 质量词 / LoRA 触发词 / 画师串）按工作流顺序拼接为 `positive_prompt`；
//! 「提示词」块带标签块胶囊 + lint 徽标；每块支持折叠 / 展开 + 翻译为英文（复用 `prompt_field`）。

use std::collections::BTreeMap;

use egui::{Align, Layout, Stroke, Ui};
use xyz_core::prompt_blocks::{PromptBlockKind, PromptBlocks};
use xyz_core::workflow::{BaseGenerationParams, LoraSelection};
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{button_sized, checkbox, ButtonKind, ButtonSize, ToastKind, UiCtx};

use crate::screens::prompt::{
    lint_context, prompt_field, prompt_lint_badge, prompt_tag_blocks, EditorSide, PromptFieldKey,
    TagBlockTarget,
};
use crate::state::AppState;

/// 开关：在默认生图 / 高清修复 / Anima 生图的提示词区切换分块输入。
/// 打开时用当前正向提示词初始化「提示词」块并同步 `positive_prompt`。
pub fn blocks_toggle(
    ui: &mut Ui,
    theme: &Theme,
    base: &mut BaseGenerationParams,
    label: &str,
) -> bool {
    let mut enabled = base.blocks_enabled();
    if !checkbox(ui, theme, &mut enabled, label).changed() {
        return false;
    }
    if enabled {
        let positive = base.positive_prompt.clone();
        let blocks = base
            .prompt_blocks
            .get_or_insert_with(|| PromptBlocks::from_prompt(&positive));
        blocks.enabled = true;
        if blocks.compose().is_empty() && !positive.trim().is_empty() {
            blocks.sync_from_prompt(&positive);
        }
        base.positive_prompt = blocks.compose();
    } else if let Some(blocks) = base.prompt_blocks.as_mut() {
        blocks.enabled = false;
    }
    true
}

/// 渲染 5 个分块 + 合成预览 + 外部更新提示条。返回是否有改动（调用方写回参数并落盘）。
#[allow(clippy::too_many_arguments)]
pub fn prompt_blocks_editor(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    blocks: &mut PromptBlocks,
    positive_prompt: &mut String,
    key_for: impl Fn(PromptBlockKind) -> PromptFieldKey,
    target: TagBlockTarget,
    loras: &[LoraSelection],
    wildcards: &BTreeMap<String, Vec<String>>,
    width: f32,
    show_preview: bool,
) -> bool {
    let theme = cx.theme.clone();
    let mut changed = false;
    let lint_ctx = lint_context(loras, wildcards);

    for kind in PromptBlockKind::UI_ORDER {
        let key = key_for(kind);
        let mut value = blocks.get(kind).to_owned();
        let rows = if kind == PromptBlockKind::Prompt {
            4
        } else {
            2
        };
        if prompt_field(ui, cx, state, key, &mut value, kind.hint(), rows, width) {
            *blocks.get_mut(kind) = value;
            *positive_prompt = blocks.compose();
            changed = true;
        }
        if kind == PromptBlockKind::Prompt && !state.prompt.prompt_collapsed(key) {
            let mut text = blocks.prompt.clone();
            let mut edited = false;
            if let Some(next) =
                prompt_tag_blocks(ui, cx, state, target, EditorSide::Positive, &text)
            {
                text = next;
                edited = true;
            }
            let mut expanded = state.prompt.lint_expanded(target);
            if let Some(next) = prompt_lint_badge(ui, cx, &text, &lint_ctx, &mut expanded, None) {
                text = next;
                edited = true;
            }
            state.prompt.set_lint_expanded(target, expanded);
            if edited {
                blocks.prompt = text;
                *positive_prompt = blocks.compose();
                changed = true;
            }
        }
        ui.add_space(6.0);
    }

    // 外部功能改写了 positive_prompt：提示用户选择同步方式
    if blocks.is_stale(positive_prompt) {
        let mut sync = false;
        let mut overwrite = false;
        egui::Frame::new()
            .fill(theme.warning_soft())
            .stroke(Stroke::new(1.0, theme.warning()))
            .corner_radius(6)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new(
                        "正向提示词已被其他功能更新（转盘 / 词库 / 造型台 / 编辑器等），分块内容与当前提示词不一致",
                    )
                    .font(fonts::regular(12.0))
                    .color(theme.warning()),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "同步到分块",
                        Some("RefreshCw"),
                        true,
                    )
                    .on_hover_text("保留分块结构，把差异并入合适的分块")
                    .clicked()
                    {
                        sync = true;
                    }
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "用分块覆盖",
                        Some("Replace"),
                        true,
                    )
                    .on_hover_text("用当前分块拼接结果覆盖正向提示词")
                    .clicked()
                    {
                        overwrite = true;
                    }
                });
            });
        if sync {
            blocks.sync_from_prompt(positive_prompt);
            *positive_prompt = blocks.compose();
            changed = true;
        } else if overwrite {
            *positive_prompt = blocks.compose();
            changed = true;
        }
        ui.add_space(6.0);
    }

    if show_preview {
        let composed = blocks.compose();
        let mut copy = false;
        egui::Frame::new()
            .fill(theme.surface())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("合成预览")
                            .font(fonts::bold(12.0))
                            .color(theme.text()),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(format!("{} 字符", composed.chars().count()))
                            .font(fonts::regular(11.0))
                            .color(theme.muted()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
                            copy = true;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(
                        "拼接顺序：画师串 → LoRA 触发词 → 提示词 → 要求词 → 质量词（逗号分隔，空块跳过）",
                    )
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
                );
                ui.add_space(4.0);
                if composed.trim().is_empty() {
                    ui.label(
                        egui::RichText::new("（空）")
                            .font(fonts::regular(12.0))
                            .color(theme.muted()),
                    );
                } else {
                    ui.label(
                        egui::RichText::new(&composed)
                            .font(fonts::regular(12.0))
                            .color(theme.text()),
                    );
                }
            });
        if copy {
            ui.ctx().copy_text(composed);
            let now = ui.input(|i| i.time);
            state.push_toast(
                ToastKind::Success,
                "已复制",
                "合成后的正向提示词已复制到剪贴板",
                now,
            );
        }
    }

    changed
}
