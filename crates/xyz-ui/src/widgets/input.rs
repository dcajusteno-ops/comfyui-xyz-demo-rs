//! 输入控件：单行 / 多行 / 数字 / 搜索（对齐 `FormFields.tsx` / `TextField` / `NumberField` / `TextAreaField`）。

use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Margin, Rect, Response, Sense, Stroke, TextEdit,
    Ui, Vec2,
};

use crate::fonts;
use crate::tokens::Theme;
use crate::widgets::{checkbox, rounded_rect};

fn input_frame(theme: &Theme) -> Frame {
    Frame::new()
        .fill(theme.input_bg())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(10, 8))
}

pub fn text_input(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut String,
    hint: &str,
    width: f32,
) -> Response {
    ui.add(
        TextEdit::singleline(value)
            .hint_text(egui::RichText::new(hint).color(theme.muted()))
            .desired_width(width)
            .font(fonts::regular(13.0))
            .text_color(theme.text())
            .frame(input_frame(theme)),
    )
}

pub fn text_area(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut String,
    hint: &str,
    rows: usize,
    width: f32,
) -> Response {
    ui.add(
        TextEdit::multiline(value)
            .hint_text(egui::RichText::new(hint).color(theme.muted()))
            .desired_width(width)
            .desired_rows(rows)
            .font(fonts::regular(13.0))
            .text_color(theme.text())
            .frame(input_frame(theme)),
    )
}

/// 数字输入（可拖拽也可点击输入）。
pub fn number_input(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut i64,
    range: std::ops::RangeInclusive<i64>,
    width: f32,
) -> Response {
    let _ = theme;
    ui.add_sized(
        [width, 34.0],
        egui::DragValue::new(value)
            .range(range)
            .speed(1.0)
            .update_while_editing(false),
    )
    .on_hover_text("可拖拽调整，或点击直接输入")
}

/// 浮点输入（可拖拽也可点击输入）。
pub fn float_input(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    speed: f64,
    decimals: usize,
    width: f32,
) -> Response {
    let _ = theme;
    ui.add_sized(
        [width, 34.0],
        egui::DragValue::new(value)
            .range(range)
            .speed(speed)
            .max_decimals(decimals)
            .update_while_editing(false),
    )
    .on_hover_text("可拖拽调整，或点击直接输入")
}

/// 浮点滑块（0–2 权重、0–1 强度等）：自绘轨道 + 强调色填充 + 圆形滑块 + 数值框。
pub fn slider_f32(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    label: &str,
    width: f32,
) -> Response {
    let height = 24.0;
    let value_w = 52.0;
    let gap = 8.0;
    let track_w = (width - value_w - gap).max(40.0);
    let min = *range.start();
    let max = *range.end();
    let span = (max - min).max(f32::EPSILON);
    let decimals = if span <= 2.0 { 2 } else { 1 };
    let speed = if span <= 2.0 { 0.01 } else { 0.1 };
    let (row_rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let track_hit = egui::Rect::from_min_size(row_rect.min, egui::vec2(track_w, height));
    let mut response = ui.interact(
        track_hit,
        ui.scope_id().with((
            "slider-track",
            label,
            row_rect.min.x.to_bits(),
            row_rect.min.y.to_bits(),
        )),
        egui::Sense::click_and_drag(),
    );
    if (response.dragged() || response.clicked()) && response.interact_pointer_pos().is_some() {
        if let Some(pos) = response.interact_pointer_pos() {
            let t = ((pos.x - track_hit.left()) / track_w).clamp(0.0, 1.0);
            *value = min + t * span;
            response.mark_changed();
        }
    }
    let painter = ui.painter().clone();
    let track = egui::Rect::from_min_size(
        egui::pos2(track_hit.left(), track_hit.center().y - 3.0),
        egui::vec2(track_w, 6.0),
    );
    crate::widgets::rounded_rect(&painter, track, 3, theme.surface_hover(), None);
    let t = ((*value - min) / span).clamp(0.0, 1.0);
    let fill = egui::Rect::from_min_size(track.min, egui::vec2((track_w * t).max(6.0), 6.0));
    crate::widgets::rounded_rect(&painter, fill, 3, theme.accent(), None);
    let knob = egui::pos2(track_hit.left() + track_w * t, track_hit.center().y);
    painter.circle_filled(knob, 7.5, theme.accent());
    let box_rect = egui::Rect::from_min_size(
        egui::pos2(row_rect.right() - value_w, row_rect.center().y - 12.0),
        egui::vec2(value_w, 24.0),
    );
    crate::widgets::rounded_rect(
        &painter,
        box_rect,
        6,
        theme.input_bg(),
        Some(Stroke::new(1.0, theme.border())),
    );
    let mut dv_changed = false;
    let mut dv_focused = false;
    let prev = *value;
    ui.scope(|ui| {
        let visuals = ui.visuals_mut();
        visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, theme.text());
        visuals.widgets.hovered.weak_bg_fill = Color32::TRANSPARENT;
        visuals.widgets.hovered.bg_fill = Color32::TRANSPARENT;
        visuals.widgets.hovered.bg_stroke = Stroke::NONE;
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, theme.text());
        visuals.widgets.active.weak_bg_fill = Color32::TRANSPARENT;
        visuals.widgets.active.bg_fill = Color32::TRANSPARENT;
        visuals.widgets.active.bg_stroke = Stroke::NONE;
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, theme.text());
        visuals.extreme_bg_color = Color32::TRANSPARENT;
        visuals.override_text_color = Some(theme.text());
        ui.spacing_mut().interact_size = egui::vec2(value_w - 2.0, 22.0);
        ui.spacing_mut().button_padding = egui::vec2(2.0, 0.0);
        let dv_resp = ui.put(
            box_rect.shrink(1.0),
            egui::DragValue::new(value)
                .range(range)
                .speed(speed)
                .fixed_decimals(decimals),
        );
        dv_focused = dv_resp.has_focus();
        if dv_resp.changed() || (*value - prev).abs() > f32::EPSILON {
            dv_changed = true;
        }
    });
    if dv_focused {
        crate::widgets::rounded_rect(
            &painter,
            box_rect,
            6,
            Color32::TRANSPARENT,
            Some(Stroke::new(1.5, theme.accent())),
        );
    }
    if dv_changed {
        response.mark_changed();
    }
    if label.is_empty() {
        response
    } else {
        response.on_hover_text(label)
    }
}

/// 紧凑滑块（对齐 TS `.wd-weight`：宽 84px 的原生 range，无内嵌数值框）。
/// 轨道左右各留 7px 给滑块圆点，拖动/点击都按轨道范围换算。
pub fn slider_compact(
    ui: &mut Ui,
    theme: &Theme,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    width: f32,
) -> Response {
    let height = 18.0;
    let (rect, mut response) =
        ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click_and_drag());
    let min = *range.start();
    let max = *range.end();
    let span = (max - min).max(f32::EPSILON);
    let pad = 7.0;
    let track_w = (width - pad * 2.0).max(10.0);
    if (response.dragged() || response.clicked()) && response.interact_pointer_pos().is_some() {
        if let Some(pos) = response.interact_pointer_pos() {
            let t = ((pos.x - rect.left() - pad) / track_w).clamp(0.0, 1.0);
            *value = min + t * span;
            response.mark_changed();
        }
    }
    let painter = ui.painter().clone();
    let track = Rect::from_min_size(
        egui::pos2(rect.left() + pad, rect.center().y - 3.0),
        egui::vec2(track_w, 6.0),
    );
    rounded_rect(&painter, track, 3, theme.surface_hover(), None);
    let t = ((*value - min) / span).clamp(0.0, 1.0);
    let fill = Rect::from_min_size(track.min, egui::vec2((track_w * t).max(6.0), 6.0));
    rounded_rect(&painter, fill, 3, theme.accent(), None);
    let knob = egui::pos2(rect.left() + pad + track_w * t, rect.center().y);
    painter.circle_filled(knob, 7.0, theme.accent());
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 带边框的复选字段（对齐 `.checkbox-field`：与输入框同高、底对齐、无上方标签）。
pub fn checkbox_field(
    ui: &mut Ui,
    theme: &Theme,
    checked: &mut bool,
    label: &str,
    width: f32,
) -> bool {
    ui.add_space(16.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        8,
        theme.input_bg(),
        Some(Stroke::new(1.0, theme.border())),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_size(
                egui::pos2(rect.left() + 11.0, rect.top()),
                Vec2::new((width - 22.0).max(20.0), 34.0),
            ))
            .layout(Layout::left_to_right(Align::Center)),
    );
    checkbox(&mut child, theme, checked, label).changed()
}

/// 带标签的表单字段：标签在上、控件在下（对齐 `.field`）。
pub fn field<R>(ui: &mut Ui, theme: &Theme, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.vertical(|ui| {
        ui.label(
            egui::RichText::new(label)
                .font(fonts::regular(12.0))
                .color(theme.muted()),
        );
        ui.add_space(2.0);
        add(ui)
    })
    .inner
}
