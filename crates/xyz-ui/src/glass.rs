//! 壁纸与毛玻璃四层（近似 CSS `html.has-wallpaper`）：
//! 1. 壁纸层（cover/contain/auto + 压暗）；2. 磨砂底（`wallpaper-base`）；3. 玻璃面板（`surface-glass`）；4. 实底文字区（`surface-solid`）。
//!
//! 壁纸只模糊一次（降采样 + 两次盒式模糊），由 GPU 双线性放大，避免实时 `backdrop-filter`。

use egui::{
    Color32, ColorImage, Context, CornerRadius, Frame, Margin, Painter, Rect, Stroke,
    TextureHandle, TextureOptions,
};

use crate::theme::WallpaperFit;
use crate::tokens::{Theme, ThemeBase};

/// 壁纸亮度分位（sRGB 灰阶 0..255）：`dark` 为最暗 10% 分位，`bright` 为最亮 10% 分位。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallpaperTone {
    pub dark: f32,
    pub bright: f32,
}

/// 壁纸可读性对比度目标（正文 / 次要文字）。
pub const WALLPAPER_MIN_CONTRAST: f32 = 4.5;

/// 统计壁纸亮度分位：用于按壁纸明暗自动叠加柔化层，保证浅 / 深色模式的文字对比度。
pub fn wallpaper_tone(image: &ColorImage) -> WallpaperTone {
    let [w, h] = image.resolution();
    if w == 0 || h == 0 {
        return WallpaperTone {
            dark: 0.0,
            bright: 255.0,
        };
    }
    let total_pixels = w * h;
    let step = (total_pixels / 16_384).max(1);
    let mut hist = [0u32; 256];
    let mut total = 0u32;
    for (index, pixel) in image.pixels().iter().enumerate() {
        if index % step != 0 {
            continue;
        }
        let [r, g, b, _] = pixel.to_srgba_unmultiplied();
        let luma = (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32)
            .round()
            .clamp(0.0, 255.0) as usize;
        hist[luma] += 1;
        total += 1;
    }
    if total == 0 {
        return WallpaperTone {
            dark: 0.0,
            bright: 255.0,
        };
    }
    let percentile = |fraction: f32| -> f32 {
        let target = ((total as f32) * fraction).ceil().max(1.0) as u32;
        let mut acc = 0u32;
        for (value, count) in hist.iter().enumerate() {
            acc += *count;
            if acc >= target {
                return value as f32;
            }
        }
        255.0
    };
    WallpaperTone {
        dark: percentile(0.10),
        bright: percentile(0.90),
    }
}

fn srgb_to_linear(channel: f32) -> f32 {
    let c = (channel / 255.0).clamp(0.0, 1.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn luminance(rgb: (f32, f32, f32)) -> f32 {
    0.2126 * srgb_to_linear(rgb.0) + 0.7152 * srgb_to_linear(rgb.1) + 0.0722 * srgb_to_linear(rgb.2)
}

fn contrast_ratio(a: (f32, f32, f32), b: (f32, f32, f32)) -> f32 {
    let la = luminance(a);
    let lb = luminance(b);
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn composite_srgb(fg: (f32, f32, f32), alpha: f32, bg: (f32, f32, f32)) -> (f32, f32, f32) {
    (
        fg.0 * alpha + bg.0 * (1.0 - alpha),
        fg.1 * alpha + bg.1 * (1.0 - alpha),
        fg.2 * alpha + bg.2 * (1.0 - alpha),
    )
}

/// 在给定前景色下，各半透明表面要满足对比度所需的壁纸灰阶下限（浅色）或上限（深色）。
fn required_backdrop_gray(theme: &Theme) -> Option<f32> {
    let light = theme.base == ThemeBase::Light;
    let foregrounds = [theme.text(), theme.muted()];
    let surfaces = [
        theme.surface(),
        theme.surface_alt(),
        theme.surface_hover(),
        theme.surface_glass(),
        theme.surface_alt_glass(),
        theme.sidebar_bg(),
        theme.topbar_bg(),
    ];
    let mut required: Option<f32> = None;
    for fg in foregrounds {
        let [fr, fg_g, fb, _] = fg.to_srgba_unmultiplied();
        let fg_rgb = (fr as f32, fg_g as f32, fb as f32);
        for surface in surfaces {
            let [r, g, b, a] = surface.to_srgba_unmultiplied();
            let alpha = a as f32 / 255.0;
            if alpha >= 0.999 {
                continue;
            }
            let raw = (r as f32, g as f32, b as f32);
            let ratio_at = |gray: f32| {
                let bg = (gray, gray, gray);
                contrast_ratio(composite_srgb(raw, alpha, bg), fg_rgb)
            };
            if light {
                if ratio_at(255.0) < WALLPAPER_MIN_CONTRAST {
                    continue;
                }
                let (mut lo, mut hi) = (0.0_f32, 255.0_f32);
                for _ in 0..24 {
                    let mid = (lo + hi) * 0.5;
                    if ratio_at(mid) >= WALLPAPER_MIN_CONTRAST {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                required = Some(required.map_or(hi, |value: f32| value.max(hi)));
            } else {
                if ratio_at(0.0) < WALLPAPER_MIN_CONTRAST {
                    continue;
                }
                let (mut lo, mut hi) = (0.0_f32, 255.0_f32);
                for _ in 0..24 {
                    let mid = (lo + hi) * 0.5;
                    if ratio_at(mid) >= WALLPAPER_MIN_CONTRAST {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                required = Some(required.map_or(lo, |value: f32| value.min(lo)));
            }
        }
    }
    required
}

/// 根据当前主题表面透明度与壁纸亮度分位，计算可读性柔化层（颜色 + 透明度）。
/// 浅色模式用白色提亮偏暗壁纸，深色模式用黑色压暗偏亮壁纸；壁纸本身已满足对比度时返回 `None`。
pub fn wallpaper_scrim(
    theme: &Theme,
    dim: f32,
    tone: Option<WallpaperTone>,
) -> Option<(Color32, f32)> {
    let tone = tone?;
    let dim = dim.clamp(0.0, 1.0);
    let required = required_backdrop_gray(theme)?;
    if theme.base == ThemeBase::Light {
        let worst = (tone.dark * (1.0 - dim)).clamp(0.0, 255.0);
        if worst >= required - 0.5 {
            return None;
        }
        let alpha = ((required - worst) / (255.0 - worst).max(1.0)).clamp(0.0, 0.95);
        (alpha > 0.005).then_some((Color32::WHITE, alpha))
    } else {
        let worst = (tone.bright * (1.0 - dim)).clamp(0.0, 255.0);
        if worst <= required + 0.5 {
            return None;
        }
        let alpha = ((worst - required) / worst.max(1.0)).clamp(0.0, 0.95);
        (alpha > 0.005).then_some((Color32::BLACK, alpha))
    }
}

/// 把壁纸柔化层叠加到已压暗的壁纸底色上（供 DWM 标题栏取色复用同一合成结果）。
pub fn apply_wallpaper_scrim(
    theme: &Theme,
    dim: f32,
    tone: Option<WallpaperTone>,
    backdrop: crate::theme::Rgba,
) -> crate::theme::Rgba {
    let Some((color, alpha)) = wallpaper_scrim(theme, dim, tone) else {
        return backdrop;
    };
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    crate::theme::composite_over(
        crate::theme::Rgba {
            r: r as f32,
            g: g as f32,
            b: b as f32,
            a: alpha,
        },
        backdrop,
    )
}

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
    theme: &Theme,
    tone: Option<WallpaperTone>,
) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    painter.rect_filled(rect, CornerRadius::ZERO, theme.wallpaper_page());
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
    if let Some((color, alpha)) = wallpaper_scrim(theme, dim, tone) {
        let [r, g, b, _] = color.to_srgba_unmultiplied();
        painter.rect_filled(
            rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(r, g, b, (alpha * 255.0).round() as u8),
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
    fn wallpaper_tone_reports_dark_and_bright_percentiles() {
        let mut pixels = Vec::new();
        for _ in 0..50 {
            pixels.push(Color32::from_rgb(10, 10, 10));
            pixels.push(Color32::from_rgb(240, 240, 240));
        }
        let image = ColorImage::new([10, 10], pixels);
        let tone = wallpaper_tone(&image);
        assert!(tone.dark <= 15.0, "dark={}", tone.dark);
        assert!(tone.bright >= 235.0, "bright={}", tone.bright);
    }

    fn wallpaper_theme(base: ThemeBase, alpha: f32) -> Theme {
        let mut def = if base == ThemeBase::Light {
            crate::theme::builtin_light()
        } else {
            crate::theme::builtin_dark()
        };
        def.wallpaper = crate::theme::WallpaperConfig {
            kind: crate::theme::WallpaperKind::File,
            reference: Some(format!("{}.png", "f".repeat(64))),
            surface_alpha: alpha,
            ..crate::theme::WallpaperConfig::default()
        };
        Theme::from_definition(&def)
    }

    fn worst_glass_contrast(theme: &Theme, tone: WallpaperTone, dim: f32) -> f32 {
        let light = theme.base == ThemeBase::Light;
        let base_gray = if light {
            tone.dark * (1.0 - dim)
        } else {
            tone.bright * (1.0 - dim)
        };
        let mut backdrop = (base_gray, base_gray, base_gray);
        if let Some((color, alpha)) = wallpaper_scrim(theme, dim, Some(tone)) {
            let [r, g, b, _] = color.to_srgba_unmultiplied();
            backdrop = composite_srgb((r as f32, g as f32, b as f32), alpha, backdrop);
        }
        let [r, g, b, a] = theme.surface_glass().to_srgba_unmultiplied();
        let surface = composite_srgb((r as f32, g as f32, b as f32), a as f32 / 255.0, backdrop);
        let [mr, mg, mb, _] = theme.muted().to_srgba_unmultiplied();
        contrast_ratio(surface, (mr as f32, mg as f32, mb as f32))
    }

    #[test]
    fn light_wallpaper_floor_keeps_text_readable_over_dark_wallpaper() {
        let theme = wallpaper_theme(ThemeBase::Light, 0.46);
        let tone = WallpaperTone {
            dark: 20.0,
            bright: 120.0,
        };
        assert!(wallpaper_scrim(&theme, 0.05, Some(tone)).is_none());
        assert!(worst_glass_contrast(&theme, tone, 0.05) >= 4.5);
        let black = WallpaperTone {
            dark: 0.0,
            bright: 0.0,
        };
        assert!(worst_glass_contrast(&theme, black, 1.0) >= 4.5);
    }

    #[test]
    fn scrim_skips_when_wallpaper_already_matches_base() {
        let light = wallpaper_theme(ThemeBase::Light, 0.72);
        assert!(wallpaper_scrim(
            &light,
            0.35,
            Some(WallpaperTone {
                dark: 200.0,
                bright: 250.0
            })
        )
        .is_none());
        let dark = wallpaper_theme(ThemeBase::Dark, 0.72);
        assert!(wallpaper_scrim(
            &dark,
            0.35,
            Some(WallpaperTone {
                dark: 10.0,
                bright: 70.0
            })
        )
        .is_none());
    }

    #[test]
    fn scrim_darkens_bright_wallpaper_for_dark_base() {
        let theme = wallpaper_theme(ThemeBase::Dark, 0.46);
        let tone = WallpaperTone {
            dark: 180.0,
            bright: 255.0,
        };
        let scrim = wallpaper_scrim(&theme, 0.0, Some(tone)).expect("bright wallpaper needs scrim");
        assert_eq!(scrim.0, Color32::BLACK);
        assert!(worst_glass_contrast(&theme, tone, 0.0) >= 4.5);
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
