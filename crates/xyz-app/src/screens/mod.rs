//! 页签内容分发：每个页签一个面板模块（S2.4–S2.22 逐切片替换占位）。

use egui::{Align2, Rect, Stroke, Ui, Vec2};
use xyz_ui::fonts;
use xyz_ui::icons::IconCache;
use xyz_ui::widgets::{rounded_rect, UiCtx};

use crate::state::AppState;
use crate::tabs::TabId;

pub mod anima;
pub mod anima_library;
pub mod dataset;
pub mod default;
pub mod highres;
pub mod lora;
pub mod multi;
pub mod noobai;
pub mod notes;
pub mod prompt;
pub mod sheet;
pub mod tagging;
pub mod text;
pub mod wardrobe;
pub mod wheel;
pub mod workbench;
pub mod xyz;

pub fn show_tab(ui: &mut Ui, state: &mut AppState, icons: &mut IconCache, tab: TabId) {
    let theme = state.theme.clone();
    let mut cx = UiCtx::new(&theme, icons);
    match tab {
        TabId::Anima => anima::show(ui, &mut cx, state),
        TabId::AnimaLibrary => anima_library::show(ui, &mut cx, state),
        TabId::Dataset => dataset::show(ui, &mut cx, state),
        TabId::Default => default::show(ui, &mut cx, state),
        TabId::Highres => highres::show(ui, &mut cx, state),
        TabId::Loras => lora::show(ui, &mut cx, state),
        TabId::Multi => multi::show(ui, &mut cx, state),
        TabId::Notes => notes::show(ui, &mut cx, state),
        TabId::Noobai => noobai::show(ui, &mut cx, state),
        TabId::Sheet => sheet::show(ui, &mut cx, state),
        TabId::Slots => wheel::show(ui, &mut cx, state),
        TabId::Wd14 => tagging::show(ui, &mut cx, state),
        TabId::Text => text::show(ui, &mut cx, state),
        TabId::Wardrobe => wardrobe::show(ui, &mut cx, state),
        TabId::Workbench => workbench::show(ui, &mut cx, state),
        TabId::Xyz => xyz::show(ui, &mut cx, state),
    }
}

/// 占位面板（未迁移页签）：标题 + 图标 + 说明。
#[allow(dead_code)]
pub fn placeholder_panel(ui: &mut Ui, cx: &mut UiCtx, tab: TabId, note: &str) {
    let theme = cx.theme;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 220.0), egui::Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        12,
        theme.surface(),
        Some(Stroke::new(1.0, theme.border())),
    );
    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.center().x, rect.top() + 64.0),
        Vec2::splat(32.0),
    );
    cx.icon(ui, tab.icon(), icon_rect, theme.accent());
    painter.text(
        egui::pos2(rect.center().x, rect.top() + 106.0),
        Align2::CENTER_CENTER,
        tab.label(),
        fonts::bold(18.0),
        theme.text(),
    );
    painter.text(
        egui::pos2(rect.center().x, rect.top() + 136.0),
        Align2::CENTER_CENTER,
        note,
        fonts::regular(13.0),
        theme.muted(),
    );
}
