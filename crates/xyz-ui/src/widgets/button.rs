//! 按钮：`.btn`（Primary）/ `.ghost-btn`（Secondary）/ 幽灵 / 危险 / 图标按钮（对齐 `BaseControls.tsx`）。

use egui::{Color32, CursorIcon, Rect, Response, Sense, Stroke, Ui, Vec2};

use crate::color::with_alpha_factor;
use crate::fonts;
use crate::widgets::{gradient_rounded_rect, rounded_rect, text_width, UiCtx};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonSize {
    Sm,
    Md,
}

pub const BTN_HEIGHT: f32 = 34.0;
pub const BTN_HEIGHT_SM: f32 = 30.0;

fn button_colors(
    cx: &UiCtx,
    kind: ButtonKind,
    hovered: bool,
    enabled: bool,
) -> (Color32, Option<Stroke>, Color32) {
    let theme = cx.theme;
    let (fill, stroke, fg) = match kind {
        ButtonKind::Primary => (
            if hovered {
                theme.accent_hover()
            } else {
                theme.accent()
            },
            None,
            theme.white(),
        ),
        ButtonKind::Secondary => (
            if hovered {
                theme.surface_hover()
            } else {
                theme.surface()
            },
            Some(Stroke::new(
                1.0,
                if hovered {
                    theme.border_strong()
                } else {
                    theme.border()
                },
            )),
            theme.text(),
        ),
        ButtonKind::Ghost => (
            if hovered {
                theme.surface_hover()
            } else {
                Color32::TRANSPARENT
            },
            None,
            if hovered { theme.text() } else { theme.muted() },
        ),
        ButtonKind::Danger => (
            if hovered {
                with_alpha_factor(theme.danger(), 0.85)
            } else {
                theme.danger()
            },
            None,
            theme.white(),
        ),
    };
    if enabled {
        (fill, stroke, fg)
    } else {
        (
            with_alpha_factor(fill, 0.5),
            stroke,
            with_alpha_factor(fg, 0.6),
        )
    }
}

/// 绘制一个按钮（按内容定宽），返回响应。
pub fn button(
    ui: &mut Ui,
    cx: &mut UiCtx,
    kind: ButtonKind,
    label: &str,
    icon: Option<&str>,
    enabled: bool,
) -> Response {
    button_sized(ui, cx, kind, ButtonSize::Md, label, icon, enabled)
}

pub fn button_sized(
    ui: &mut Ui,
    cx: &mut UiCtx,
    kind: ButtonKind,
    size: ButtonSize,
    label: &str,
    icon: Option<&str>,
    enabled: bool,
) -> Response {
    button_sized_w(ui, cx, kind, size, label, icon, enabled, 0.0)
}

/// 绘制一个按钮；`width > 0` 时固定宽度（内容居中），否则按内容定宽。
#[allow(clippy::too_many_arguments)]
pub fn button_sized_w(
    ui: &mut Ui,
    cx: &mut UiCtx,
    kind: ButtonKind,
    size: ButtonSize,
    label: &str,
    icon: Option<&str>,
    enabled: bool,
    width: f32,
) -> Response {
    let height = match size {
        ButtonSize::Sm => BTN_HEIGHT_SM,
        ButtonSize::Md => BTN_HEIGHT,
    };
    let font = fonts::regular(match size {
        ButtonSize::Sm => 12.0,
        ButtonSize::Md => 13.0,
    });
    let text_w = if label.is_empty() {
        0.0
    } else {
        text_width(ui, label, font.clone())
    };
    let icon_w = if icon.is_some() { 16.0 } else { 0.0 };
    let gap = if icon.is_some() && !label.is_empty() {
        6.0
    } else {
        0.0
    };
    let pad = match size {
        ButtonSize::Sm => 10.0,
        ButtonSize::Md => 14.0,
    };
    let width = if width > 0.0 {
        width
    } else {
        (pad * 2.0 + icon_w + gap + text_w).max(height)
    };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    let hovered = enabled && response.hovered();
    let (fill, stroke, fg) = button_colors(cx, kind, hovered, enabled);
    let painter = ui.painter().clone();
    rounded_rect(&painter, rect, 9, fill, stroke);
    if response.has_focus() {
        painter.rect_stroke(
            rect.expand(1.0),
            egui::CornerRadius::same(10),
            Stroke::new(2.0, cx.theme.accent()),
            egui::StrokeKind::Outside,
        );
    }
    let mut x = rect.left() + (rect.width() - (icon_w + gap + text_w)) / 2.0;
    if let Some(icon) = icon {
        let icon_rect = Rect::from_center_size(
            egui::pos2(x + icon_w / 2.0, rect.center().y),
            Vec2::splat(16.0),
        );
        cx.icon(ui, icon, icon_rect, fg);
        x += icon_w + gap;
    }
    if !label.is_empty() {
        painter.text(
            egui::pos2(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    }
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// 渐变主按钮（对齐 TS 文字特效页的 `--grad-purple` / `--grad-green` / 角色色渐变）。
#[allow(clippy::too_many_arguments)]
pub fn gradient_button_w(
    ui: &mut Ui,
    cx: &mut UiCtx,
    label: &str,
    icon: Option<&str>,
    enabled: bool,
    width: f32,
    c0: Color32,
    c1: Color32,
) -> Response {
    let height = BTN_HEIGHT;
    let font = fonts::bold(14.0);
    let text_w = text_width(ui, label, font.clone());
    let icon_w = if icon.is_some() { 18.0 } else { 0.0 };
    let gap = if icon.is_some() && !label.is_empty() {
        8.0
    } else {
        0.0
    };
    let width = if width > 0.0 {
        width
    } else {
        (28.0 + icon_w + gap + text_w).max(height)
    };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
    let painter = ui.painter().clone();
    if enabled {
        gradient_rounded_rect(&painter, rect, 10, c0, c1);
    } else {
        let mid = Color32::from_rgba_unmultiplied(
            ((c0.r() as u16 + c1.r() as u16) / 2) as u8,
            ((c0.g() as u16 + c1.g() as u16) / 2) as u8,
            ((c0.b() as u16 + c1.b() as u16) / 2) as u8,
            255,
        );
        rounded_rect(&painter, rect, 10, with_alpha_factor(mid, 0.5), None);
    }
    let mut x = rect.left() + (rect.width() - (icon_w + gap + text_w)) / 2.0;
    if let Some(icon) = icon {
        let icon_rect = Rect::from_center_size(
            egui::pos2(x + icon_w / 2.0, rect.center().y),
            Vec2::splat(18.0),
        );
        cx.icon(ui, icon, icon_rect, cx.theme.white());
        x += icon_w + gap;
    }
    if !label.is_empty() {
        painter.text(
            egui::pos2(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            font,
            cx.theme.white(),
        );
    }
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// 图标按钮（36×36，可带文字标签，用于顶栏/工具条）。
pub fn icon_button(
    ui: &mut Ui,
    cx: &mut UiCtx,
    icon: &str,
    label: Option<&str>,
    tooltip: &str,
    active: bool,
    enabled: bool,
) -> Response {
    let font = fonts::regular(13.0);
    let text_w = label
        .map(|l| text_width(ui, l, font.clone()))
        .unwrap_or(0.0);
    let width = if label.is_some() {
        34.0 + 6.0 + text_w + 8.0
    } else {
        36.0
    };
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 34.0), sense);
    let hovered = enabled && response.hovered();
    let theme = cx.theme;
    let painter = ui.painter().clone();
    let fill = if active {
        theme.accent_soft()
    } else if hovered {
        theme.surface_hover()
    } else {
        Color32::TRANSPARENT
    };
    let stroke = if active {
        Some(Stroke::new(1.0, theme.accent()))
    } else {
        None
    };
    rounded_rect(&painter, rect, 8, fill, stroke);
    let fg = if !enabled {
        with_alpha_factor(theme.muted(), 0.5)
    } else if active {
        theme.accent()
    } else if hovered {
        theme.text()
    } else {
        theme.muted()
    };
    let icon_x = if label.is_some() {
        rect.left() + 20.0
    } else {
        rect.center().x
    };
    let icon_rect = Rect::from_center_size(egui::pos2(icon_x, rect.center().y), Vec2::splat(18.0));
    cx.icon(ui, icon, icon_rect, fg);
    if let Some(label) = label {
        painter.text(
            egui::pos2(rect.left() + 34.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    }
    let response = if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    };
    if tooltip.is_empty() {
        response
    } else {
        response.on_hover_text(tooltip)
    }
}

/// 顶栏动作组（圆角容器 + 若干图标按钮），对齐 `.action-group` + `.icon-button`。
pub fn action_group(
    ui: &mut Ui,
    cx: &mut UiCtx,
    items: &[(&str, Option<&str>, &str, bool, bool)],
) -> Vec<Response> {
    let theme = cx.theme;
    let font = fonts::regular(13.0);
    let widths: Vec<f32> = items
        .iter()
        .map(|(_, label, _, _, _)| match label {
            Some(text) => 20.0 + 7.0 + text_width(ui, text, font.clone()) + 20.0,
            None => 34.0,
        })
        .collect();
    let total: f32 =
        widths.iter().sum::<f32>() + 6.0 * (items.len().saturating_sub(1)) as f32 + 6.0;
    let (group_rect, _) = ui.allocate_exact_size(Vec2::new(total, 40.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        group_rect,
        10,
        theme.surface_hover(),
        Some(Stroke::new(1.0, theme.border())),
    );
    let mut responses = Vec::with_capacity(items.len());
    let mut x = group_rect.left() + 3.0;
    for ((icon, label, tooltip, active, enabled), width) in items.iter().zip(widths.iter()) {
        let rect = Rect::from_min_size(
            egui::pos2(x, group_rect.top() + 3.0),
            Vec2::new(*width, 34.0),
        );
        let sense = if *enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui.interact(rect, ui.scope_id().with((icon, x.to_bits())), sense);
        let hovered = *enabled && response.hovered();
        let (fill, stroke, fg) = if *active {
            (
                theme.accent_soft(),
                Stroke::new(1.0, theme.accent()),
                theme.accent(),
            )
        } else if hovered {
            (
                theme.surface_hover(),
                Stroke::new(1.0, theme.accent()),
                theme.text(),
            )
        } else {
            (
                theme.surface_alt(),
                Stroke::new(1.0, theme.border()),
                theme.text(),
            )
        };
        let (fill, stroke, fg) = if *enabled {
            (fill, stroke, fg)
        } else {
            (
                with_alpha_factor(fill, 0.5),
                Stroke::new(1.0, with_alpha_factor(stroke.color, 0.5)),
                with_alpha_factor(fg, 0.5),
            )
        };
        rounded_rect(&painter, rect, 8, fill, Some(stroke));
        // 仅图标按钮：图标居中（此前一律 left+20，无标签的 34px 按钮会偏右 3px）。
        let icon_x = if label.is_some() {
            rect.left() + 10.0 + 10.0
        } else {
            rect.center().x
        };
        let icon_rect =
            Rect::from_center_size(egui::pos2(icon_x, rect.center().y), Vec2::splat(18.0));
        cx.icon(ui, icon, icon_rect, fg);
        if let Some(text) = label {
            painter.text(
                egui::pos2(rect.left() + 10.0 + 20.0 + 7.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                text,
                font.clone(),
                fg,
            );
        }
        let response = if *enabled {
            response.on_hover_cursor(CursorIcon::PointingHand)
        } else {
            response
        };
        responses.push(if tooltip.is_empty() {
            response
        } else {
            response.on_hover_text(*tooltip)
        });
        x += width + 6.0;
    }
    responses
}

/// 危险图标按钮（`.icon-button.danger`：危险色实底 + 白字；禁用时整体 0.5 透明）。
pub fn danger_icon_button(
    ui: &mut Ui,
    cx: &mut UiCtx,
    icon: &str,
    label: &str,
    enabled: bool,
) -> Response {
    let theme = cx.theme;
    let font = fonts::regular(13.0);
    let width = 10.0 + 18.0 + 7.0 + text_width(ui, label, font.clone()) + 10.0;
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 34.0), sense);
    let hovered = enabled && response.hovered();
    let painter = ui.painter().clone();
    let factor = if enabled { 1.0 } else { 0.5 };
    let base = if hovered {
        with_alpha_factor(theme.danger(), 0.85)
    } else {
        theme.danger()
    };
    let fill = with_alpha_factor(base, factor);
    let fg = with_alpha_factor(theme.white(), factor);
    rounded_rect(&painter, rect, 8, fill, None);
    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 10.0 + 9.0, rect.center().y),
        Vec2::splat(18.0),
    );
    cx.icon(ui, icon, icon_rect, fg);
    painter.text(
        egui::pos2(rect.left() + 10.0 + 18.0 + 7.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}
