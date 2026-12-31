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
pub mod lightbox;
pub mod lora;
pub mod lora_chips;
pub mod moss;
pub mod moss_editorial;
pub mod moss_text_presets;
pub mod multi;
pub mod noobai;
pub mod notes;
pub mod preset_bar;
pub mod prompt;
pub mod prompt_blocks;
pub mod resolution_selector;
pub mod tagging;
pub mod text;
pub mod tipo_panel;
pub mod wardrobe;
pub mod watermark_modal;
pub mod wheel;
pub mod workbench;
pub mod xyz;

/// 面板固定头部（对齐 TS `.panel-header`：不随正文滚动）。
pub fn show_header(ui: &mut Ui, state: &mut AppState, icons: &mut IconCache, tab: TabId) {
    let theme = state.theme.clone();
    let mut cx = UiCtx::new(&theme, icons);
    match tab {
        TabId::Anima => anima::show_header(ui, &mut cx, state),
        TabId::AnimaLibrary => anima_library::show_header(ui, &mut cx, state),
        TabId::Dataset => dataset::show_header(ui, &mut cx, state),
        TabId::Default => default::show_header(ui, &mut cx, state),
        TabId::Highres => highres::show_header(ui, &mut cx, state),
        TabId::Loras => lora::show_header(ui, &mut cx, state),
        TabId::Moss => moss::show_header(ui, &mut cx, state),
        TabId::Multi => multi::show_header(ui, &mut cx, state),
        TabId::Notes => notes::show_header(ui, &mut cx, state),
        TabId::Noobai => noobai::show_header(ui, &mut cx, state),
        TabId::Slots => wheel::show_header(ui, &mut cx, state),
        TabId::Wd14 => tagging::show_header(ui, &mut cx, state),
        TabId::Text => text::show_header(ui, &mut cx, state),
        TabId::Wardrobe => wardrobe::show_header(ui, &mut cx, state),
        TabId::Workbench => workbench::show_header(ui, &mut cx, state),
        TabId::Xyz => xyz::show_header(ui, &mut cx, state),
    }
}

/// 面板正文（可滚动区域）。
pub fn show_body(ui: &mut Ui, state: &mut AppState, icons: &mut IconCache, tab: TabId) {
    let theme = state.theme.clone();
    let mut cx = UiCtx::new(&theme, icons);
    match tab {
        TabId::Anima => anima::show_body(ui, &mut cx, state),
        TabId::AnimaLibrary => anima_library::show_body(ui, &mut cx, state),
        TabId::Dataset => dataset::show_body(ui, &mut cx, state),
        TabId::Default => default::show_body(ui, &mut cx, state),
        TabId::Highres => highres::show_body(ui, &mut cx, state),
        TabId::Loras => lora::show_body(ui, &mut cx, state),
        TabId::Moss => moss::show_body(ui, &mut cx, state),
        TabId::Multi => multi::show_body(ui, &mut cx, state),
        TabId::Notes => notes::show_body(ui, &mut cx, state),
        TabId::Noobai => noobai::show_body(ui, &mut cx, state),
        TabId::Slots => wheel::show_body(ui, &mut cx, state),
        TabId::Wd14 => tagging::show_body(ui, &mut cx, state),
        TabId::Text => text::show_body(ui, &mut cx, state),
        TabId::Wardrobe => wardrobe::show_body(ui, &mut cx, state),
        TabId::Workbench => workbench::show_body(ui, &mut cx, state),
        TabId::Xyz => xyz::show_body(ui, &mut cx, state),
    }
}

/// 面板固定底栏（对齐 TS `.panel-footer`：不随正文滚动）。
pub fn show_footer(ui: &mut Ui, state: &mut AppState, icons: &mut IconCache, tab: TabId) {
    let theme = state.theme.clone();
    let mut cx = UiCtx::new(&theme, icons);
    match tab {
        TabId::Anima => anima::show_footer(ui, &mut cx, state),
        TabId::Default => default::show_footer(ui, &mut cx, state),
        TabId::Highres => highres::show_footer(ui, &mut cx, state),
        TabId::Moss => moss::show_footer(ui, &mut cx, state),
        TabId::Multi => multi::show_footer(ui, &mut cx, state),
        TabId::Text => text::show_footer(ui, &mut cx, state),
        TabId::Wd14 => tagging::show_footer(ui, &mut cx, state),
        _ => {}
    }
}

/// 是否有固定底栏（生成类 5 个页签）。
pub fn has_footer(tab: TabId) -> bool {
    matches!(
        tab,
        TabId::Default
            | TabId::Multi
            | TabId::Highres
            | TabId::Anima
            | TabId::Moss
            | TabId::Text
            | TabId::Wd14
    )
}

/// 固定底栏高度（含顶部分隔线与内边距）。
pub fn footer_height(tab: TabId) -> f32 {
    match tab {
        TabId::Default | TabId::Moss => 58.0,
        TabId::Multi | TabId::Highres | TabId::Anima | TabId::Text | TabId::Wd14 => 44.0,
        _ => 0.0,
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
