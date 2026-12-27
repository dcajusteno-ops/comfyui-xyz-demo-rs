//! 控件库（S2.1）：按钮 / 输入 / 下拉 / 复选 / 开关 / 滑块 / 分段 / 胶囊 / 进度 / 弹窗 / toast / 虚拟网格。
//!
//! 所有颜色来自 `Theme` 令牌，尺寸沿用 `styles.css` 实测值（按钮 34px、输入 38px、圆角 8–12px）。

pub mod button;
pub mod controls;
pub mod input;
pub mod modal;
pub mod select;
pub mod toast;
pub mod virtual_grid;

pub use button::*;
pub use controls::*;
pub use input::*;
pub use modal::*;
pub use select::*;
pub use toast::*;
pub use virtual_grid::*;

use egui::{
    Color32, CornerRadius, FontId, Frame, Margin, Painter, Pos2, Rect, Shadow, Stroke, StrokeKind,
};

use crate::icons::IconCache;
use crate::tokens::Theme;

/// 控件绘制上下文：主题令牌 + 图标缓存。
pub struct UiCtx<'a> {
    pub theme: &'a Theme,
    pub icons: &'a mut IconCache,
}

impl<'a> UiCtx<'a> {
    pub fn new(theme: &'a Theme, icons: &'a mut IconCache) -> Self {
        Self { theme, icons }
    }

    pub fn icon(&mut self, ui: &egui::Ui, name: &str, rect: Rect, color: Color32) {
        let ctx = ui.ctx().clone();
        self.icons.draw(&ctx, ui.painter(), name, rect, color);
    }
}

pub fn rounded_rect(
    painter: &Painter,
    rect: Rect,
    radius: u8,
    fill: Color32,
    stroke: Option<Stroke>,
) {
    painter.rect_filled(rect, CornerRadius::same(radius), fill);
    if let Some(stroke) = stroke {
        painter.rect_stroke(rect, CornerRadius::same(radius), stroke, StrokeKind::Inside);
    }
}

pub fn text(
    painter: &Painter,
    pos: Pos2,
    align: egui::Align2,
    value: &str,
    font: FontId,
    color: Color32,
) -> Rect {
    painter.text(pos, align, value, font, color)
}

/// 卡片容器：surface 底 + 1px border + 12px 圆角 + 轻阴影（近似 `--shadow`）。
pub fn card_frame(theme: &Theme) -> Frame {
    let shadow = Shadow {
        offset: [0, 2],
        blur: 8,
        spread: 0,
        color: Color32::from_black_alpha(if theme.is_dark() { 48 } else { 18 }),
    };
    Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
        .shadow(shadow)
}

/// 输入框外观（只读展示用）。
pub fn input_box(painter: &Painter, rect: Rect, theme: &Theme, value: &str, font: FontId) {
    rounded_rect(
        painter,
        rect,
        8,
        theme.input_bg(),
        Some(Stroke::new(1.0, theme.border())),
    );
    painter.text(
        rect.left_center() + egui::vec2(12.0, 0.0),
        egui::Align2::LEFT_CENTER,
        value,
        font,
        theme.text(),
    );
}

/// 单行文本宽度（用于按钮/胶囊按内容定宽）。
pub fn text_width(ui: &egui::Ui, value: &str, font: FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(value.to_owned(), font, Color32::WHITE)
        .size()
        .x
}

/// 单行省略：超出 `max_width` 时截断并追加 `…`。
pub fn ellipsize(ui: &egui::Ui, value: &str, font: FontId, max_width: f32) -> String {
    if text_width(ui, value, font.clone()) <= max_width {
        return value.to_owned();
    }
    let mut out = String::new();
    for ch in value.chars() {
        let candidate = format!("{out}{ch}…");
        if text_width(ui, &candidate, font.clone()) > max_width {
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        "…".to_owned()
    } else {
        format!("{out}…")
    }
}
