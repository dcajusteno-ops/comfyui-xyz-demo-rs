//! S2.17 Anima 工作台（对齐 `WorkbenchPanel.tsx` + `lib/wardrobe/workbench.ts`）。
//!
//! 独立的公共工作台页：词库的「拼接台」和造型台的抽取结果都往这里送（不互相同步、
//! 不互相覆盖）。本页复用拼接台 UI（`ComposerTarget::Workbench`），持久化键
//! `comfyui_workbench`；右上角两个按钮可随时把两个来源再拉一遍：
//! - 「← 词库拼接台」：整份分区追加并入（去重）；
//! - 「← 造型台上一轮」：读 `comfyui_wardrobe_state.lastResult.slots`，内容五区
//!   replace、extra 追加、画师保留。

use egui::{Align, Context, Id, Layout, Sense, Ui, Vec2};
use xyz_core::anima_library::{
    merge_composer_slots, split_section_tokens, to_apply_text, AnimaComposerValues, ComposerSlot,
};
use xyz_core::wardrobe_workbench::{apply_wardrobe_split_to_values, WorkbenchSplit};
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, modal, modal_actions, muted_label, text_width, ButtonKind, ButtonSize,
    ToastKind, UiCtx,
};

use crate::screens::anima_library::{composer_preview_for, composer_sections_for, ComposerTarget};
use crate::state::AppState;
use crate::tabs::TabId;

pub const WARDROBE_STATE_KEY: &str = "comfyui_wardrobe_state";

#[derive(Debug, Clone, PartialEq)]
pub enum WorkbenchConfirm {
    OverwritePrompt { message: String, text: String },
    ClearAll,
}

impl AppState {
    /// 「← 词库拼接台」：把 Anima 词库拼接台的分区内容追加进来（去重）。
    pub fn workbench_pull_from_library(&mut self, now: f64) {
        let values = self.anima_library.composer.values.clone();
        let has_any = ComposerSlot::ORDER
            .iter()
            .any(|slot| !values.get(*slot).trim().is_empty());
        if !has_any {
            self.push_toast(
                ToastKind::Info,
                "词库拼接台是空的",
                "先去 Anima 词库挑词 / 抽卡，或直接在这里手填",
                now,
            );
            return;
        }
        let incoming: Vec<(ComposerSlot, Vec<String>)> = ComposerSlot::ORDER
            .iter()
            .map(|slot| (*slot, split_section_tokens(values.get(*slot))))
            .collect();
        self.workbench.values = merge_composer_slots(&self.workbench.values, &incoming, false);
        self.persist_workbench();
        self.push_toast(
            ToastKind::Success,
            "已并入词库拼接台",
            "重复词已去重，画师仍排在质量词之后",
            now,
        );
    }

    /// 「← 造型台上一轮」：读 `comfyui_wardrobe_state.lastResult.slots` 并进工作台。
    pub fn workbench_pull_from_wardrobe(&mut self, now: f64) {
        let split = self
            .wardrobe_state
            .as_ref()
            .and_then(|value| value.get("lastResult"))
            .and_then(|value| value.get("slots"))
            .and_then(WorkbenchSplit::from_json)
            .filter(|split| !split.is_empty());
        let Some(split) = split else {
            self.push_toast(
                ToastKind::Info,
                "造型台还没有结果",
                "去 Anima 造型台抽一次，再回来并入",
                now,
            );
            return;
        };
        self.workbench.values = apply_wardrobe_split_to_values(&self.workbench.values, &split);
        self.persist_workbench();
        self.push_toast(
            ToastKind::Success,
            "已并入造型台上一轮",
            "内容分区已更新，画师与额外词保留",
            now,
        );
    }

    /// 工作台的「追加 / 覆盖」：空内容给 info toast，否则走与词库相同的写入路径。
    pub fn workbench_apply(&mut self, text: &str, replace: bool, now: f64) {
        let clean = text.trim();
        if clean.is_empty() {
            self.push_toast(
                ToastKind::Info,
                "没有可写入的内容",
                "先拼出或抽出一段提示词",
                now,
            );
            return;
        }
        self.anima_library_apply(clean, replace, now);
    }

    pub fn workbench_apply_confirm(&mut self, text: &str, replace: bool, now: f64) {
        if replace {
            let current_len = self.anima_tab.params.base.positive_prompt.chars().count();
            let next_len = to_apply_text(text).chars().count();
            self.workbench_confirm = Some(WorkbenchConfirm::OverwritePrompt {
                message: format!(
                    "当前提示词 {current_len} 字符将被替换为拼接结果（{next_len} 字符），此操作不可撤销。"
                ),
                text: text.to_owned(),
            });
        } else {
            self.workbench_apply(text, false, now);
        }
    }

    pub fn workbench_clear(&mut self) {
        self.workbench.values = AnimaComposerValues::default();
        self.persist_workbench();
    }

    /// 分区卡片上的「词库」按钮：跳到 Anima 词库页（与 `openAnimaLibrary` 一致）。
    pub fn workbench_open_gallery(&mut self, ctx: &Context) {
        self.switch_tab(ctx, TabId::AnimaLibrary);
    }

    pub fn workbench_ready(&self) -> bool {
        !self.anima_library.artist_loading
    }

    /// 工作台页签的每帧钩子：画师快取打开时按需加载画师库（离开词库页签后
    /// 画师数据会被释放，这里负责重新拉起）。
    pub fn tick_workbench(&mut self, ctx: &Context, _now: f64) {
        if self.active_tab != TabId::Workbench {
            return;
        }
        if self.anima_library.artist_open || self.anima_library.artist_started {
            self.anima_library_artist_ensure(ctx);
            self.anima_library_refresh_artist_results();
        }
    }
}

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    header(ui, cx, state, &theme, &ctx, now);
    ui.add_space(8.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    composer_view(ui, cx, state, &theme, &ctx, now);
    confirm_modal(&ctx, cx, state, now);
}

fn header(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
) {
    let sub = "公共工作台 · 词库与造型台的词在这里合流 · 输出顺序 = Anima 官方（质量 → 画师 → 角色 → 服装 → 背景 → 姿势 → 额外）";
    let title_font = fonts::bold(17.0);
    let sub_font = fonts::regular(12.0);
    let btn_font = fonts::regular(13.0);
    let title_w = 20.0 + 6.0 + text_width(ui, "Anima 工作台", title_font.clone());
    let sub_w = text_width(ui, sub, sub_font.clone());
    let w1 = text_width(ui, "← 词库拼接台", btn_font.clone()) + 28.0 + 16.0 + 6.0;
    let w2 = text_width(ui, "← 造型台上一轮", btn_font) + 28.0 + 16.0 + 6.0;
    let sources_w = w1 + w2 + 8.0;
    let avail = ui.available_width();
    let gap = 10.0;
    let title = |ui: &mut Ui, cx: &mut UiCtx| {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
            cx.icon(ui, "Blocks", rect, theme.accent());
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("Anima 工作台")
                    .font(title_font.clone())
                    .color(theme.text()),
            );
        });
    };
    let sources = |ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "← 词库拼接台",
            Some("Blocks"),
            true,
        )
        .on_hover_text("把 Anima 词库拼接台的分区内容追加进来")
        .clicked()
        {
            state.workbench_pull_from_library(now);
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "← 造型台上一轮",
            Some("Shirt"),
            true,
        )
        .on_hover_text("把造型台上一轮抽取结果并进来（内容分区替换、画师保留）")
        .clicked()
        {
            state.workbench_pull_from_wardrobe(now);
        }
    };
    if title_w + gap + sub_w + gap + sources_w <= avail {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            title(ui, cx);
            ui.label(
                egui::RichText::new(sub)
                    .font(sub_font.clone())
                    .color(theme.muted()),
            );
            let rest = ui.available_width();
            ui.allocate_ui_with_layout(
                Vec2::new(rest, 30.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    sources(ui, cx, state);
                },
            );
        });
    } else {
        title(ui, cx);
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(sub)
                .font(sub_font.clone())
                .color(theme.muted()),
        );
        ui.add_space(6.0);
        let avail = ui.available_width();
        ui.allocate_ui_with_layout(
            Vec2::new(avail, 30.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                sources(ui, cx, state);
            },
        );
    }
    let _ = ctx;
}

fn composer_view(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
) {
    let width = ui.available_width();
    let stacked = width < 1180.0;
    if stacked {
        composer_sections_for(
            ui,
            cx,
            state,
            theme,
            ctx,
            now,
            width,
            ComposerTarget::Workbench,
        );
        ui.add_space(12.0);
        composer_preview_for(
            ui,
            cx,
            state,
            theme,
            ctx,
            now,
            width,
            ComposerTarget::Workbench,
        );
    } else {
        let left_w = width - 340.0 - 16.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.vertical(|ui| {
                ui.set_width(left_w);
                composer_sections_for(
                    ui,
                    cx,
                    state,
                    theme,
                    ctx,
                    now,
                    left_w,
                    ComposerTarget::Workbench,
                );
            });
            ui.vertical(|ui| {
                ui.set_width(340.0);
                composer_preview_for(
                    ui,
                    cx,
                    state,
                    theme,
                    ctx,
                    now,
                    340.0,
                    ComposerTarget::Workbench,
                );
            });
        });
    }
}

fn confirm_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let Some(confirm) = state.workbench_confirm.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let (title, message, confirm_label) = match &confirm {
        WorkbenchConfirm::OverwritePrompt { message, .. } => {
            ("覆盖 Anima 提示词", message.clone(), "覆盖")
        }
        WorkbenchConfirm::ClearAll => (
            "清空分区",
            "确定清空七个分区的全部内容吗？".to_owned(),
            "清空",
        ),
    };
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("workbench-confirm-modal"),
        title,
        440.0,
        |ui, cx| {
            muted_label(ui, &theme, &message);
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Primary, confirm_label, None, true).clicked() {
                    Some(true)
                } else if button(ui, cx, ButtonKind::Secondary, "取消", None, true).clicked() {
                    Some(false)
                } else {
                    None
                }
            })
        },
    );
    match result.flatten() {
        Some(true) => {
            state.workbench_confirm = None;
            match confirm {
                WorkbenchConfirm::OverwritePrompt { text, .. } => {
                    state.workbench_apply(&text, true, now);
                }
                WorkbenchConfirm::ClearAll => state.workbench_clear(),
            }
        }
        Some(false) => state.workbench_confirm = None,
        None => {
            if outcome.closed || !outcome.open {
                state.workbench_confirm = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::LocalApi;
    use serde_json::json;

    fn test_state() -> AppState {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let api = LocalApi::new("http://127.0.0.1:1");
        AppState::new(api, runtime.handle().clone(), false)
    }

    #[test]
    fn pull_from_library_appends_and_dedupes() {
        let mut state = test_state();
        state.workbench.values.quality = "masterpiece".to_owned();
        state.workbench.values.character = "1girl".to_owned();
        state.anima_library.composer.values.quality = "masterpiece, best quality".to_owned();
        state.anima_library.composer.values.character = "1girl, solo".to_owned();
        state.anima_library.composer.values.artist = "dairi".to_owned();
        state.workbench_pull_from_library(1.0);
        assert_eq!(state.workbench.values.quality, "masterpiece, best quality");
        assert_eq!(state.workbench.values.character, "1girl, solo");
        // 原始值按逗号切分追加；@ 归一化发生在预览/写入阶段
        assert_eq!(state.workbench.values.artist, "dairi");
        assert_eq!(
            xyz_core::anima_library::build_composer_preview(&state.workbench.values, false),
            "masterpiece, best quality, @dairi, 1girl, solo"
        );
        assert_eq!(
            state.notification_log.first().unwrap().title,
            "已并入词库拼接台"
        );
    }

    #[test]
    fn pull_from_library_empty_toasts_info() {
        let mut state = test_state();
        state.workbench_pull_from_library(1.0);
        assert_eq!(
            state.notification_log.first().unwrap().title,
            "词库拼接台是空的"
        );
        assert!(state.workbench.values.is_empty());
    }

    #[test]
    fn pull_from_wardrobe_without_result_toasts_info() {
        let mut state = test_state();
        state.workbench_pull_from_wardrobe(1.0);
        assert_eq!(
            state.notification_log.first().unwrap().title,
            "造型台还没有结果"
        );
        state.wardrobe_state = Some(json!({"version": 1, "lastResult": {"text": "1girl"}}));
        state.workbench_pull_from_wardrobe(2.0);
        assert_eq!(
            state.notification_log.first().unwrap().title,
            "造型台还没有结果"
        );
        state.wardrobe_state = Some(json!({"version": 1, "lastResult": {"slots": {}}}));
        state.workbench_pull_from_wardrobe(3.0);
        assert_eq!(
            state.notification_log.first().unwrap().title,
            "造型台还没有结果"
        );
    }

    #[test]
    fn pull_from_wardrobe_replaces_content_and_keeps_artist() {
        let mut state = test_state();
        state.workbench.values.quality = "old quality".to_owned();
        state.workbench.values.artist = "@keep".to_owned();
        state.workbench.values.character = "old char".to_owned();
        state.workbench.values.extra = "hand note".to_owned();
        state.wardrobe_state = Some(json!({
            "version": 1,
            "lastResult": {
                "slots": {
                    "quality": ["masterpiece"],
                    "character": ["1girl", "solo"],
                    "clothing": ["dress"],
                    "background": ["beach"],
                    "pose": ["standing"],
                    "extra": ["sunset"]
                }
            }
        }));
        state.workbench_pull_from_wardrobe(1.0);
        assert_eq!(state.workbench.values.quality, "masterpiece");
        assert_eq!(state.workbench.values.artist, "@keep");
        assert_eq!(state.workbench.values.character, "1girl, solo");
        assert_eq!(state.workbench.values.clothing, "dress");
        assert_eq!(state.workbench.values.background, "beach");
        assert_eq!(state.workbench.values.pose, "standing");
        assert_eq!(state.workbench.values.extra, "hand note, sunset");
        assert_eq!(
            state.notification_log.first().unwrap().title,
            "已并入造型台上一轮"
        );
    }

    #[test]
    fn apply_writes_anima_prompt_append_and_replace() {
        let mut state = test_state();
        state.anima_tab.params.base.positive_prompt = "existing".to_owned();
        state.workbench_apply("masterpiece, 1girl", false, 1.0);
        assert_eq!(
            state.anima_tab.params.base.positive_prompt,
            "existing, masterpiece, 1girl"
        );
        assert_eq!(
            state.notification_log.first().unwrap().title,
            "已追加到 Anima 提示词"
        );
        state.workbench_apply("  ", false, 2.0);
        assert_eq!(
            state.notification_log.first().unwrap().title,
            "没有可写入的内容"
        );
        state.workbench_apply_confirm("masterpiece, 1girl", true, 3.0);
        assert!(matches!(
            state.workbench_confirm,
            Some(WorkbenchConfirm::OverwritePrompt { .. })
        ));
        // 确认前不改动提示词
        assert_eq!(
            state.anima_tab.params.base.positive_prompt,
            "existing, masterpiece, 1girl"
        );
        state.workbench_apply("masterpiece, 1girl", true, 4.0);
        assert_eq!(
            state.anima_tab.params.base.positive_prompt,
            "masterpiece, 1girl"
        );
        assert_eq!(
            state.notification_log.first().unwrap().title,
            "已覆盖 Anima 提示词"
        );
    }

    #[test]
    fn clear_resets_all_slots() {
        let mut state = test_state();
        state.workbench.values.quality = "masterpiece".to_owned();
        state.workbench.values.artist = "@dairi".to_owned();
        state.workbench.values.extra = "depth of field".to_owned();
        state.workbench_clear();
        assert!(state.workbench.values.is_empty());
        assert!(!state.workbench.dedupe);
    }
}
