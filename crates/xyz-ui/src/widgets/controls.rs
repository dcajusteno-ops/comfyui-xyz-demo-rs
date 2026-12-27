//! 基础控件：复选 / 开关 / 分段 / 胶囊 / 徽标 / 进度条 / 加载圈 / 分隔线。

use egui::{Color32, CursorIcon, Rect, Response, Sense, Stroke, Ui, Vec2};

use crate::color::with_alpha_factor;
use crate::fonts;
use crate::tokens::Theme;
use crate::widgets::{rounded_rect, text_width, UiCtx};

/// 复选（14×14 圆角方框 + 标签）。
pub fn checkbox(ui: &mut Ui, theme: &Theme, checked: &mut bool, label: &str) -> Response {
    let font = fonts::regular(13.0);
    let label_w = if label.is_empty() {
        0.0
    } else {
        text_width(ui, label, font.clone()) + 8.0
    };
    let (rect, mut response) =
        ui.allocate_exact_size(Vec2::new(16.0 + label_w, 22.0), Sense::click());
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    let painter = ui.painter().clone();
    let box_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 8.0, rect.center().y),
        Vec2::splat(15.0),
    );
    let fill = if *checked {
        theme.accent()
    } else {
        theme.input_bg()
    };
    let stroke = if *checked {
        Stroke::new(1.0, theme.accent())
    } else if response.hovered() {
        Stroke::new(1.0, theme.border_strong())
    } else {
        Stroke::new(1.0, theme.border())
    };
    rounded_rect(&painter, box_rect, 4, fill, Some(stroke));
    if *checked {
        let c = box_rect.center();
        let check = vec![
            egui::pos2(c.x - 3.5, c.y + 0.2),
            egui::pos2(c.x - 1.0, c.y + 2.8),
            egui::pos2(c.x + 3.8, c.y - 2.6),
        ];
        painter.add(egui::Shape::line(check, Stroke::new(1.8, theme.white())));
    }
    if !label.is_empty() {
        painter.text(
            egui::pos2(rect.left() + 24.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            font,
            theme.text(),
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// 开关（36×20 胶囊）。
pub fn toggle(ui: &mut Ui, theme: &Theme, on: &mut bool) -> Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(36.0, 20.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let painter = ui.painter().clone();
    let fill = if *on {
        theme.accent()
    } else {
        theme.border_strong()
    };
    rounded_rect(&painter, rect, 10, fill, None);
    let knob_x = if *on {
        rect.right() - 10.0
    } else {
        rect.left() + 10.0
    };
    painter.circle_filled(egui::pos2(knob_x, rect.center().y), 7.5, theme.white());
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// 分段控件（对齐 `.segmented`）；返回是否切换。
pub fn segmented<T: PartialEq + Clone>(
    ui: &mut Ui,
    theme: &Theme,
    selected: &mut T,
    options: &[(T, &str)],
) -> bool {
    let font = fonts::regular(13.0);
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, label)| text_width(ui, label, font.clone()) + 24.0)
        .collect();
    let total: f32 = widths.iter().sum::<f32>() + 6.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(total, 38.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        8,
        theme.surface(),
        Some(Stroke::new(1.0, theme.border())),
    );
    let mut changed = false;
    let mut x = rect.left() + 3.0;
    for ((value, label), width) in options.iter().zip(widths.iter()) {
        let item_rect =
            Rect::from_min_size(egui::pos2(x, rect.top() + 3.0), Vec2::new(*width, 32.0));
        let response = ui.interact(
            item_rect,
            ui.scope_id().with((label, x.to_bits())),
            Sense::click(),
        );
        let active = value == selected;
        if active {
            rounded_rect(&painter, item_rect, 6, theme.accent_soft(), None);
        } else if response.hovered() {
            rounded_rect(&painter, item_rect, 6, theme.surface_hover(), None);
        }
        painter.text(
            item_rect.center(),
            egui::Align2::CENTER_CENTER,
            *label,
            font.clone(),
            if active { theme.accent() } else { theme.text() },
        );
        if response.clicked() && !active {
            *selected = value.clone();
            changed = true;
        }
        x += width;
    }
    changed
}

/// 胶囊标签（可点击）；`active` 时用强调色。
pub fn pill(ui: &mut Ui, theme: &Theme, label: &str, active: bool) -> Response {
    let font = fonts::regular(12.0);
    let width = text_width(ui, label, font.clone()) + 20.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
    let painter = ui.painter().clone();
    let fill = if active {
        theme.accent_soft()
    } else if response.hovered() {
        theme.surface_hover()
    } else {
        theme.surface()
    };
    let stroke = if active {
        Stroke::new(1.0, theme.accent())
    } else {
        Stroke::new(1.0, theme.border())
    };
    rounded_rect(&painter, rect, 13, fill, Some(stroke));
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        if active { theme.accent() } else { theme.text() },
    );
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// 小徽标（不可交互）。
pub fn badge(ui: &mut Ui, _theme: &Theme, label: &str, fg: Color32, bg: Color32) -> Rect {
    let font = fonts::regular(11.0);
    let width = text_width(ui, label, font.clone()) + 14.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(&painter, rect, 10, bg, None);
    painter.text(rect.center(), egui::Align2::CENTER_CENTER, label, font, fg);
    rect
}

/// 进度条（0..=1）。
pub fn progress_bar(ui: &mut Ui, theme: &Theme, fraction: f32, width: f32, height: f32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        (height / 2.0) as u8,
        theme.surface_hover(),
        None,
    );
    let fraction = fraction.clamp(0.0, 1.0);
    if fraction > 0.0 {
        let fill = Rect::from_min_size(
            rect.min,
            Vec2::new((rect.width() * fraction).max(height), height),
        );
        rounded_rect(&painter, fill, (height / 2.0) as u8, theme.accent(), None);
    }
    rect
}

/// 加载圈（时间驱动旋转弧）。
pub fn spinner(ui: &mut Ui, theme: &Theme, size: f32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let painter = ui.painter().clone();
    let time = ui.input(|i| i.time);
    let start = (time * 4.0) as f32 % std::f32::consts::TAU;
    let radius = size / 2.0 - 1.5;
    let center = rect.center();
    let mut points = Vec::new();
    for step in 0..=24 {
        let angle = start + step as f32 / 24.0 * std::f32::consts::PI * 1.4;
        points.push(center + Vec2::new(angle.cos(), angle.sin()) * radius);
    }
    painter.add(egui::Shape::line(points, Stroke::new(2.0, theme.accent())));
    ui.ctx().request_repaint();
    rect
}

/// 分隔线。
pub fn divider(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0, theme.border()),
    );
}

/// 区块标题。
pub fn section_title(ui: &mut Ui, theme: &Theme, title: &str) {
    ui.label(
        egui::RichText::new(title)
            .font(fonts::bold(13.0))
            .color(theme.text()),
    );
}

/// 弱化提示文字。
pub fn muted_label(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(fonts::regular(12.0))
            .color(theme.muted()),
    );
}

/// 半透明禁用色（供调用方复用）。
pub fn disabled_color(color: Color32) -> Color32 {
    with_alpha_factor(color, 0.5)
}

/// 让 `UiCtx` 在纯绘制函数里也能用（占位，避免未使用告警）。
pub fn _icon_hint(_cx: &mut UiCtx) {}
