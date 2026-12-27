//! Lucide 图标：`icons_data.rs`（由 `assets/icons.json` 生成）→ resvg 栅格化 → 单张图集纹理。
//!
//! 所有图标共用一张 1024×1024 图集（48px 单元，21×21 槽位），按需用 `set_partial` 写入。
//! 这样避免「每个图标一张纹理」在部分 OpenGL 驱动上每张纹理约 0.8 MB 的私有内存开销。

use std::collections::HashMap;

use egui::{Color32, ColorImage, Context, Painter, Rect, TextureHandle, TextureId, TextureOptions};
use resvg::tiny_skia::{Pixmap, Transform};

use crate::icons_data;

const ATLAS_SIZE: usize = 1024;
const CELL: usize = 48;
const COLS: usize = ATLAS_SIZE / CELL;
const ROWS: usize = ATLAS_SIZE / CELL;

/// 按需栅格化 Lucide 图标并写入共享图集。
pub struct IconCache {
    atlas: Option<TextureHandle>,
    slots: HashMap<String, Rect>,
    next_slot: usize,
    bytes: usize,
}

impl Default for IconCache {
    fn default() -> Self {
        Self::new()
    }
}

impl IconCache {
    pub fn new() -> Self {
        Self {
            atlas: None,
            slots: HashMap::new(),
            next_slot: 0,
            bytes: 0,
        }
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    fn ensure_atlas(&mut self, ctx: &Context) -> &mut TextureHandle {
        if self.atlas.is_none() {
            let image = ColorImage::new(
                [ATLAS_SIZE, ATLAS_SIZE],
                vec![Color32::TRANSPARENT; ATLAS_SIZE * ATLAS_SIZE],
            );
            let handle = ctx.load_texture("xyz-icons", image, TextureOptions::LINEAR);
            self.atlas = Some(handle);
            self.bytes = ATLAS_SIZE * ATLAS_SIZE * 4;
        }
        self.atlas.as_mut().expect("atlas just created")
    }

    fn slot(&mut self, ctx: &Context, name: &str) -> Option<(TextureId, Rect)> {
        if let Some(uv) = self.slots.get(name) {
            let id = self.atlas.as_ref()?.id();
            return Some((id, *uv));
        }
        let svg = icons_data::lookup(name)?;
        if self.next_slot >= COLS * ROWS {
            return None;
        }
        let image = rasterize(svg, CELL as u16, Color32::WHITE)?;
        let col = self.next_slot % COLS;
        let row = self.next_slot / COLS;
        let x = col * CELL;
        let y = row * CELL;
        let atlas = self.ensure_atlas(ctx);
        atlas.set_partial([x, y], image, TextureOptions::LINEAR);
        let id = atlas.id();
        let uv = Rect::from_min_max(
            egui::pos2(x as f32 / ATLAS_SIZE as f32, y as f32 / ATLAS_SIZE as f32),
            egui::pos2(
                (x + CELL) as f32 / ATLAS_SIZE as f32,
                (y + CELL) as f32 / ATLAS_SIZE as f32,
            ),
        );
        self.slots.insert(name.to_owned(), uv);
        self.next_slot += 1;
        Some((id, uv))
    }

    /// 在 `rect` 内居中绘制图标（正方形）。
    pub fn draw(
        &mut self,
        ctx: &Context,
        painter: &Painter,
        name: &str,
        rect: Rect,
        color: Color32,
    ) {
        let side = rect.width().min(rect.height());
        let centered = Rect::from_center_size(rect.center(), egui::vec2(side, side));
        if let Some((id, uv)) = self.slot(ctx, name) {
            painter.image(id, centered, uv, color);
        } else {
            painter.rect_stroke(
                centered.shrink(2.0),
                egui::CornerRadius::same(2),
                egui::Stroke::new(1.0, color),
                egui::StrokeKind::Inside,
            );
        }
    }
}

fn rasterize(svg: &str, px: u16, color: Color32) -> Option<ColorImage> {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let hex = format!("#{r:02x}{g:02x}{b:02x}");
    let mut painted = svg.replace("currentColor", &hex);
    if a < 255 {
        let opacity = a as f32 / 255.0;
        painted = painted.replacen("<svg ", &format!("<svg opacity=\"{opacity:.3}\" "), 1);
    }

    let tree = resvg::usvg::Tree::from_str(
        &painted,
        &resvg::usvg::Options::default(),
        &resvg::usvg::Resolvers::default(),
    )
    .ok()?;
    let size = tree.size();
    let scale = px as f32 / size.width().max(1.0);
    let mut pixmap = Pixmap::new(px as u32, px as u32)?;
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some(ColorImage::from_rgba_premultiplied(
        [px as usize, px as usize],
        pixmap.data(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_icon_table_contains_shell_icons() {
        for name in [
            "Sparkles",
            "Palette",
            "ChevronLeft",
            "ChevronDown",
            "Bookmark",
            "Languages",
            "Wrench",
            "ListOrdered",
            "ListFilter",
            "Settings",
            "PauseCircle",
            "Gpu",
            "ImageIcon",
        ] {
            assert!(icons_data::lookup(name).is_some(), "missing icon {name}");
        }
        assert!(icons_data::lookup("DefinitelyNotAnIcon").is_none());
    }

    #[test]
    fn rasterizes_an_icon() {
        let svg = icons_data::lookup("Sparkles").unwrap();
        let image = rasterize(svg, 48, Color32::WHITE).unwrap();
        assert_eq!(image.resolution(), [48, 48]);
        assert!(image.pixels().iter().any(|pixel| pixel.a() > 0));
    }
}
