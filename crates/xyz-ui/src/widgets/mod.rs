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

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t)
        .round()
        .clamp(0.0, 255.0) as u8
}

/// 圆角矩形线性渐变填充（135°：左上 `c0` → 右下 `c1`，对齐 CSS `linear-gradient(135deg, …)`）。
pub fn gradient_rounded_rect(painter: &Painter, rect: Rect, radius: u8, c0: Color32, c1: Color32) {
    let r = (radius as f32)
        .min(rect.width() / 2.0)
        .min(rect.height() / 2.0);
    let color_at = |p: Pos2| -> Color32 {
        let dx = (p.x - rect.left()) / rect.width().max(1.0);
        let dy = (p.y - rect.top()) / rect.height().max(1.0);
        let t = ((dx + dy) * 0.5).clamp(0.0, 1.0);
        Color32::from_rgba_unmultiplied(
            lerp_u8(c0.r(), c1.r(), t),
            lerp_u8(c0.g(), c1.g(), t),
            lerp_u8(c0.b(), c1.b(), t),
            lerp_u8(c0.a(), c1.a(), t),
        )
    };
    let mut pts: Vec<Pos2> = Vec::with_capacity(28);
    let corners = [
        (rect.left() + r, rect.top() + r, 180.0_f32),
        (rect.right() - r, rect.top() + r, 270.0),
        (rect.right() - r, rect.bottom() - r, 0.0),
        (rect.left() + r, rect.bottom() - r, 90.0),
    ];
    for (cx, cy, start) in corners {
        for i in 0..=6 {
            let a = (start + 90.0 * i as f32 / 6.0).to_radians();
            pts.push(Pos2::new(cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    let mut mesh = egui::Mesh::default();
    let center = rect.center();
    mesh.colored_vertex(center, color_at(center));
    let start_idx = mesh.vertices.len() as u32;
    for p in &pts {
        mesh.colored_vertex(*p, color_at(*p));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, start_idx + i, start_idx + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// 圆角图片：按 `radius`（每角独立）裁剪纹理，`uv` 为纹理坐标矩形，`tint` 为顶点着色（含透明度）。
pub fn rounded_image(
    painter: &Painter,
    tex_id: egui::TextureId,
    rect: Rect,
    radius: CornerRadius,
    uv: Rect,
    tint: Color32,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let max_r = (rect.width() / 2.0).min(rect.height() / 2.0);
    let r_nw = (radius.nw as f32).min(max_r);
    let r_ne = (radius.ne as f32).min(max_r);
    let r_se = (radius.se as f32).min(max_r);
    let r_sw = (radius.sw as f32).min(max_r);
    let corners = [
        (rect.left() + r_nw, rect.top() + r_nw, 180.0_f32, r_nw),
        (rect.right() - r_ne, rect.top() + r_ne, 270.0, r_ne),
        (rect.right() - r_se, rect.bottom() - r_se, 0.0, r_se),
        (rect.left() + r_sw, rect.bottom() - r_sw, 90.0, r_sw),
    ];
    let mut pts: Vec<Pos2> = Vec::with_capacity(28);
    for (cx, cy, start, r) in corners {
        if r <= 0.5 {
            pts.push(Pos2::new(cx, cy));
            continue;
        }
        for i in 0..=6 {
            let a = (start + 90.0 * i as f32 / 6.0).to_radians();
            pts.push(Pos2::new(cx + r * a.cos(), cy + r * a.sin()));
        }
    }
    let uv_at = |p: Pos2| -> Pos2 {
        let tx = (p.x - rect.left()) / rect.width();
        let ty = (p.y - rect.top()) / rect.height();
        Pos2::new(uv.left() + uv.width() * tx, uv.top() + uv.height() * ty)
    };
    let mut mesh = egui::Mesh::with_texture(tex_id);
    let center = rect.center();
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: uv_at(center),
        color: tint,
    });
    let start_idx = mesh.vertices.len() as u32;
    for p in &pts {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: *p,
            uv: uv_at(*p),
            color: tint,
        });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, start_idx + i, start_idx + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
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

/// 单行省略：先将换行/制表/连续空白折叠为单空格，超出 `max_width` 时截断并追加 `…`。
pub fn ellipsize(ui: &egui::Ui, value: &str, font: FontId, max_width: f32) -> String {
    let single = if value.contains('\n') || value.contains('\r') || value.contains('\t') {
        value.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        value.to_owned()
    };
    if text_width(ui, &single, font.clone()) <= max_width {
        return single;
    }
    let mut out = String::new();
    for ch in single.chars() {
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
