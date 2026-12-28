//! Toast 栈（对齐 `ToastViewport`）：右上角 24px，宽 420px，自动消失，可关闭。

use egui::{
    Align2, Area, Color32, Context, CornerRadius, Frame, Id, Margin, Order, RichText, Stroke, Vec2,
};

use crate::fonts;
use crate::icons::IconCache;
use crate::tokens::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
    Warning,
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub title: String,
    pub message: String,
    pub created: f64,
    pub ttl: f64,
}

#[derive(Default)]
pub struct ToastStack {
    toasts: Vec<Toast>,
    next_id: u64,
}

impl ToastStack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(
        &mut self,
        kind: ToastKind,
        title: impl Into<String>,
        message: impl Into<String>,
        now: f64,
    ) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        let ttl = if kind == ToastKind::Error { 6.0 } else { 4.0 };
        self.toasts.push(Toast {
            id,
            kind,
            title: title.into(),
            message: message.into(),
            created: now,
            ttl,
        });
        if self.toasts.len() > 6 {
            let overflow = self.toasts.len() - 6;
            self.toasts.drain(0..overflow);
        }
        id
    }

    pub fn remove(&mut self, id: u64) {
        self.toasts.retain(|toast| toast.id != id);
    }

    pub fn clear(&mut self) {
        self.toasts.clear();
    }

    pub fn len(&self) -> usize {
        self.toasts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.toasts.is_empty()
    }

    pub fn toasts(&self) -> &[Toast] {
        &self.toasts
    }

    /// 移除过期 toast；返回是否还有剩余（用于决定是否继续重绘）。
    pub fn tick(&mut self, now: f64) -> bool {
        self.toasts.retain(|toast| now - toast.created < toast.ttl);
        !self.toasts.is_empty()
    }

    /// 在右上角绘制所有 toast（先移除过期项，再绘制剩余项）。
    pub fn render(&mut self, ctx: &Context, theme: &Theme, icons: &mut IconCache, now: f64) {
        self.tick(now);
        if self.toasts.is_empty() {
            return;
        }
        let mut to_close: Vec<u64> = Vec::new();
        Area::new(Id::unique("xyz-toast-viewport"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_TOP, Vec2::new(-24.0, 24.0))
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                    for toast in &self.toasts {
                        let (fg, icon) = match toast.kind {
                            ToastKind::Info => (theme.info(), "Info"),
                            ToastKind::Success => (theme.success(), "CheckCircle2"),
                            ToastKind::Error => (theme.danger(), "XCircle"),
                            ToastKind::Warning => (theme.warning(), "AlertTriangle"),
                        };
                        let frame = Frame::new()
                            .fill(theme.toast_bg())
                            .stroke(Stroke::new(1.0, theme.toast_border()))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(14, 10))
                            .shadow(egui::Shadow {
                                offset: [0, 6],
                                blur: 18,
                                spread: 0,
                                color: Color32::from_black_alpha(if theme.is_dark() {
                                    90
                                } else {
                                    36
                                }),
                            });
                        frame.show(ui, |ui| {
                            ui.set_width(392.0);
                            ui.horizontal(|ui| {
                                let (icon_rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(18.0), egui::Sense::hover());
                                let painter = ui.painter().clone();
                                icons.draw(ctx, &painter, icon, icon_rect, fg);
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(&toast.title)
                                            .font(fonts::bold(13.0))
                                            .color(theme.toast_text()),
                                    );
                                    if !toast.message.is_empty() {
                                        ui.label(
                                            RichText::new(&toast.message)
                                                .font(fonts::regular(12.0))
                                                .color(theme.toast_muted()),
                                        );
                                    }
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Min),
                                    |ui| {
                                        let (close_rect, close_resp) = ui.allocate_exact_size(
                                            Vec2::splat(20.0),
                                            egui::Sense::click(),
                                        );
                                        let color = if close_resp.hovered() {
                                            theme.toast_text()
                                        } else {
                                            theme.toast_muted()
                                        };
                                        let painter = ui.painter().clone();
                                        icons.draw(
                                            ctx,
                                            &painter,
                                            "X",
                                            close_rect.shrink(4.0),
                                            color,
                                        );
                                        if close_resp.clicked() {
                                            to_close.push(toast.id);
                                        }
                                    },
                                );
                            });
                        });
                        ui.add_space(10.0);
                    }
                });
            });
        for id in to_close {
            self.remove(id);
        }
        if !self.toasts.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_tick_and_expire() {
        let mut stack = ToastStack::new();
        assert!(stack.is_empty());
        let id = stack.push(ToastKind::Info, "标题", "内容", 10.0);
        assert_eq!(stack.len(), 1);
        assert!(stack.tick(11.0));
        assert!(!stack.tick(15.0));
        assert!(stack.is_empty());
        let _ = id;
    }

    #[test]
    fn error_toasts_live_longer() {
        let mut stack = ToastStack::new();
        stack.push(ToastKind::Error, "错误", "x", 0.0);
        assert!(stack.tick(5.0));
        assert!(!stack.tick(6.5));
    }

    #[test]
    fn caps_at_six_toasts() {
        let mut stack = ToastStack::new();
        for i in 0..8 {
            stack.push(ToastKind::Info, format!("t{i}"), "", 0.0);
        }
        assert_eq!(stack.len(), 6);
        assert_eq!(stack.toasts()[0].title, "t2");
    }
}
