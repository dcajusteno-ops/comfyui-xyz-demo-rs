//! 弹窗（对齐 `Modal.tsx` / `ModalFrame`）：全屏遮罩 + 居中卡片 + 标题栏 + 关闭按钮；Esc/点遮罩关闭。

use egui::{Color32, Context, CornerRadius, Frame, Id, Margin, RichText, Stroke, Ui};

use crate::fonts;
use crate::widgets::{icon_button, UiCtx};

pub struct ModalOutcome {
    pub open: bool,
    pub closed: bool,
}

/// 显示一个模态弹窗。`add_contents` 只在打开时调用；返回 `(结果, 内容返回值)`。
pub fn modal<R>(
    ctx: &Context,
    cx: &mut UiCtx,
    id: Id,
    title: &str,
    width: f32,
    add_contents: impl FnOnce(&mut Ui, &mut UiCtx) -> R,
) -> (ModalOutcome, Option<R>) {
    let theme = cx.theme.clone();
    let frame = Frame::new()
        .fill(theme.surface_solid())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::ZERO)
        .shadow(egui::Shadow {
            offset: [0, 12],
            blur: 32,
            spread: 0,
            color: Color32::from_black_alpha(if theme.is_dark() { 120 } else { 60 }),
        });
    let backdrop = Color32::from_rgba_unmultiplied(10, 18, 32, 122);
    let modal = egui::Modal::new(id)
        .backdrop_color(backdrop)
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(width);
            let mut close_clicked = false;
            Frame::new()
                .inner_margin(Margin::symmetric(18, 12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(title)
                                .font(fonts::bold(16.0))
                                .color(theme.text()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_button(ui, cx, "X", None, "关闭", false, true).clicked() {
                                close_clicked = true;
                            }
                        });
                    });
                });
            let line = ui.available_rect_before_wrap();
            ui.painter().line_segment(
                [
                    egui::pos2(line.left(), line.top()),
                    egui::pos2(line.right(), line.top()),
                ],
                Stroke::new(1.0, theme.border()),
            );
            let inner = Frame::new()
                .inner_margin(Margin::same(18))
                .show(ui, |ui| add_contents(ui, cx))
                .inner;
            (inner, close_clicked)
        });
    let closed = modal.should_close() || modal.inner.1;
    (
        ModalOutcome {
            open: !closed,
            closed,
        },
        Some(modal.inner.0),
    )
}

/// 弹窗底部动作栏（右对齐）。
pub fn modal_actions<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(8.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add)
        .inner
}
