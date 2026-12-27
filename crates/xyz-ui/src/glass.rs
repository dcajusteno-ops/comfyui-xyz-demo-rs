//! 壁纸与毛玻璃四层（近似 CSS `html.has-wallpaper`）：
//! 1. 壁纸层（cover/contain/auto + 压暗）；2. 磨砂底（`wallpaper-base`）；3. 玻璃面板（`surface-glass`）；4. 实底文字区（`surface-solid`）。
//!
//! 壁纸只模糊一次（降采样 + 两次盒式模糊），由 GPU 双线性放大，避免实时 `backdrop-filter`。

use egui::{
    Color32, ColorImage, Context, CornerRadius, Frame, Margin, Painter, Rect, Stroke,
    TextureHandle, TextureOptions,
};

use crate::theme::WallpaperFit;
use crate::tokens::Theme;

/// 壁纸纹理（已按内存上限降采样；`blur=true` 时已预模糊）。
pub struct WallpaperTexture {
    pub texture: TextureHandle,
    pub size: [usize; 2],
}

impl WallpaperTexture {
    /// 上传壁纸：最长边限制 2560；`blur=true` 时降采样 4× 并做两次盒式模糊。
    pub fn from_image(ctx: &Context, key: &str, image: ColorImage, blur: bool) -> Self {
        let mut prepared = if blur {
            let small = downsample(&image, 4);
            let radius = 2usize;
            box_blur(&box_blur(&small, radius), radius)
        } else {
            downsample_to_max(&image, 2560)
        };
        let [pw, ph] = prepared.resolution();
        if pw == 0 || ph == 0 {
            prepared = ColorImage::new([1, 1], vec![Color32::TRANSPARENT]);
        }
        let size = prepared.resolution();
        let texture = ctx.load_texture(key, prepared, TextureOptions::LINEAR);
        Self { texture, size }
    }
}

fn downsample(image: &ColorImage, factor: usize) -> ColorImage {
    let [w, h] = image.resolution();
    let factor = factor.max(1);
    let nw = (w / factor).max(1);
    let nh = (h / factor).max(1);
    let src = image.pixels();
    let mut out = vec![Color32::TRANSPARENT; nw * nh];
    for y in 0..nh {
        for x in 0..nw {
            let mut acc = [0u32; 4];
            let mut count = 0u32;
            for dy in 0..factor {
                let sy = (y * factor + dy).min(h - 1);
                for dx in 0..factor {
                    let sx = (x * factor + dx).min(w - 1);
                    let p = src[sy * w + sx];
                    acc[0] += p.r() as u32;
                    acc[1] += p.g() as u32;
                    acc[2] += p.b() as u32;
                    acc[3] += p.a() as u32;
                    count += 1;
                }
            }
            let n = count.max(1);
            out[y * nw + x] = Color32::from_rgba_premultiplied(
                (acc[0] / n) as u8,
                (acc[1] / n) as u8,
                (acc[2] / n) as u8,
                (acc[3] / n) as u8,
            );
        }
    }
    ColorImage::new([nw, nh], out)
}

fn downsample_to_max(image: &ColorImage, max_edge: usize) -> ColorImage {
    let [w, h] = image.resolution();
    let longest = w.max(h);
    if longest <= max_edge {
        return image.clone();
    }
    let factor = longest.div_ceil(max_edge);
    downsample(image, factor)
}

fn box_blur(image: &ColorImage, radius: usize) -> ColorImage {
    let [w, h] = image.resolution();
    if radius == 0 || w == 0 || h == 0 {
        return image.clone();
    }
    let src = image.pixels();
    let mut tmp = vec![Color32::TRANSPARENT; w * h];
    let window = (radius * 2 + 1) as u32;
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0u32; 4];
            for dx in 0..=radius * 2 {
                let sx = (x + dx).saturating_sub(radius).min(w - 1);
                let p = src[y * w + sx];
                acc[0] += p.r() as u32;
                acc[1] += p.g() as u32;
                acc[2] += p.b() as u32;
                acc[3] += p.a() as u32;
            }
            tmp[y * w + x] = Color32::from_rgba_premultiplied(
                (acc[0] / window) as u8,
                (acc[1] / window) as u8,
                (acc[2] / window) as u8,
                (acc[3] / window) as u8,
            );
        }
    }
    let mut out = vec![Color32::TRANSPARENT; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0u32; 4];
            for dy in 0..=radius * 2 {
                let sy = (y + dy).saturating_sub(radius).min(h - 1);
                let p = tmp[sy * w + x];
                acc[0] += p.r() as u32;
                acc[1] += p.g() as u32;
                acc[2] += p.b() as u32;
                acc[3] += p.a() as u32;
            }
            out[y * w + x] = Color32::from_rgba_premultiplied(
                (acc[0] / window) as u8,
                (acc[1] / window) as u8,
                (acc[2] / window) as u8,
                (acc[3] / window) as u8,
            );
        }
    }
    ColorImage::new([w, h], out)
}

/// 在 `rect` 内按 fit 模式绘制壁纸并叠加压暗层。
pub fn paint_wallpaper(
    painter: &Painter,
    rect: Rect,
    texture: &WallpaperTexture,
    fit: WallpaperFit,
    dim: f32,
    page: Color32,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    painter.rect_filled(rect, CornerRadius::ZERO, page);
    let [iw, ih] = texture.size;
    if iw == 0 || ih == 0 {
        return;
    }
    let (iw, ih) = (iw as f32, ih as f32);
    let (mut dest, uv) = match fit {
        WallpaperFit::Cover => {
            let scale = (rect.width() / iw).max(rect.height() / ih);
            let dw = iw * scale;
            let dh = ih * scale;
            let dest = Rect::from_center_size(rect.center(), egui::vec2(dw, dh));
            let visible_w = (rect.width() / dw).clamp(0.0, 1.0);
            let visible_h = (rect.height() / dh).clamp(0.0, 1.0);
            let u0 = (1.0 - visible_w) / 2.0;
            let v0 = (1.0 - visible_h) / 2.0;
            let uv = Rect::from_min_max(
                egui::pos2(u0, v0),
                egui::pos2(u0 + visible_w, v0 + visible_h),
            );
            (dest, uv)
        }
        WallpaperFit::Contain => {
            let scale = (rect.width() / iw).min(rect.height() / ih);
            let dest = Rect::from_center_size(rect.center(), egui::vec2(iw * scale, ih * scale));
            (
                dest,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            )
        }
        WallpaperFit::Auto => {
            let dest = Rect::from_center_size(rect.center(), egui::vec2(iw, ih));
            (
                dest,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            )
        }
    };
    if fit == WallpaperFit::Auto {
        dest = dest.intersect(rect);
    }
    let clipped = painter.with_clip_rect(rect);
    clipped.image(texture.texture.id(), dest, uv, Color32::WHITE);
    let dim = dim.clamp(0.0, 1.0);
    if dim > 0.0 {
        painter.rect_filled(
            rect,
            CornerRadius::ZERO,
            Color32::from_black_alpha((dim * 255.0).round() as u8),
        );
    }
}

/// 毛玻璃层级。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassLevel {
    /// 页面级磨砂底（`.workspace`）：`wallpaper-base` + 14px 圆角。
    Base,
    /// 玻璃面板：`surface-glass` / `surface-alt-glass`。
    Panel,
    /// 实底文字区：`surface-solid` / `surface-alt-solid`。
    Solid,
}

pub fn fill_glass_rounded(painter: &Painter, rect: Rect, radius: u8, color: Color32) {
    painter.rect_filled(rect, CornerRadius::same(radius), color);
}

/// 生成对应层级的 `Frame`（壁纸模式与非壁纸模式都可用）。
pub fn glass_frame(theme: &Theme, level: GlassLevel) -> Frame {
    match level {
        GlassLevel::Base => Frame::new()
            .fill(theme.wallpaper_base())
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::same(12)),
        GlassLevel::Panel => Frame::new()
            .fill(theme.surface_glass())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(CornerRadius::same(12)),
        GlassLevel::Solid => Frame::new()
            .fill(theme.surface_solid())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(CornerRadius::same(12)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_image(w: usize, h: usize) -> ColorImage {
        let mut pixels = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                pixels.push(Color32::from_rgb((x * 10) as u8, (y * 10) as u8, 128));
            }
        }
        ColorImage::new([w, h], pixels)
    }

    #[test]
    fn downsample_halves_resolution() {
        let img = sample_image(64, 32);
        let small = downsample(&img, 4);
        assert_eq!(small.resolution(), [16, 8]);
    }

    #[test]
    fn downsample_to_max_caps_long_edge() {
        let img = sample_image(300, 100);
        let capped = downsample_to_max(&img, 100);
        assert!(capped.resolution()[0] <= 100);
        assert_eq!(capped.resolution(), [100, 33]);
    }

    #[test]
    fn box_blur_keeps_dimensions_and_smooths() {
        let img = sample_image(16, 16);
        let blurred = box_blur(&img, 2);
        assert_eq!(blurred.resolution(), [16, 16]);
        let a = img.pixels()[0];
        let b = blurred.pixels()[0];
        assert_ne!(a, b);
    }
}
