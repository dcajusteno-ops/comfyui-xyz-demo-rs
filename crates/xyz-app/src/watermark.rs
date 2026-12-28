//! 文字水印渲染（对齐 TS `lib/watermark.ts`）：resvg 栅格化文字 → 合成到画布 / 图层 / 预览。
//!
//! 图层约定与手写层一致：彩图 = 黑底 + 彩色水印文字；mask = 黑底 + 白字（red 通道即 alpha）。
//! 工作流链尾 `ImageCompositeMasked` 用 mask 把彩图叠到出图上，等价于 `out = base*(1-a) + color*a`。

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use egui::ColorImage;
use xyz_core::watermark::{
    compute_watermark_anchor, parse_hex_color, WatermarkParams, TILE_POSITION,
};

use crate::api::LocalApi;

const FONT_STACK: &str = "Segoe UI, Microsoft YaHei, PingFang SC, sans-serif";
const MASK_CACHE_LIMIT: usize = 64;

pub struct TextMask {
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
}

fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn render_svg(svg: &str, width: u32, height: u32) -> Result<resvg::tiny_skia::Pixmap, String> {
    let font_resolver = resvg::usvg::FontdbResolver::system();
    let resolvers = resvg::usvg::Resolvers {
        font: &font_resolver,
        ..resvg::usvg::Resolvers::default()
    };
    let tree = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default(), &resolvers)
        .map_err(|err| err.to_string())?;
    let mut pixmap =
        resvg::tiny_skia::Pixmap::new(width, height).ok_or_else(|| "无法创建画布".to_owned())?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    Ok(pixmap)
}

type MaskCache = Mutex<HashMap<(String, u32), Arc<TextMask>>>;

/// 把文字栅格化成紧凑的 alpha 掩码（按 (文字, 字号) 缓存）。
pub fn text_mask(text: &str, font_size: f32) -> Result<Arc<TextMask>, String> {
    static CACHE: OnceLock<MaskCache> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let size_key = (font_size * 10.0).round().max(1.0) as u32;
    let key = (text.to_owned(), size_key);
    if let Some(mask) = cache.lock().ok().and_then(|guard| guard.get(&key).cloned()) {
        return Ok(mask);
    }
    let est_w: f32 = text
        .chars()
        .map(|ch| {
            if ch.is_ascii() {
                font_size * 0.62
            } else {
                font_size * 1.05
            }
        })
        .sum::<f32>()
        .max(font_size);
    let pad = font_size * 1.5;
    let w = (est_w + pad * 2.0).ceil().max(8.0) as u32;
    let h = (font_size * 2.4 + pad).ceil().max(8.0) as u32;
    let baseline = (h as f32 * 0.72).round();
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><rect width="100%" height="100%" fill="#000000"/><text x="{x}" y="{baseline}" font-family="{FONT_STACK}" font-size="{font_size}" font-weight="600" fill="#ffffff">{text}</text></svg>"##,
        x = pad.round(),
        text = xml_escape(text),
    );
    let pixmap = render_svg(&svg, w, h)?;
    let data = pixmap.data();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            if data[i] > 8 || data[i + 1] > 8 || data[i + 2] > 8 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return Err("水印文字为空".to_owned());
    }
    let mw = x1 - x0;
    let mh = y1 - y0;
    let mut alpha = vec![0u8; (mw * mh) as usize];
    for y in 0..mh {
        for x in 0..mw {
            let i = (((y + y0) * w + (x + x0)) * 4) as usize;
            alpha[(y * mw + x) as usize] = data[i].max(data[i + 1]).max(data[i + 2]);
        }
    }
    let mask = Arc::new(TextMask {
        width: mw,
        height: mh,
        alpha,
    });
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= MASK_CACHE_LIMIT {
            guard.clear();
        }
        guard.insert(key, mask.clone());
    }
    Ok(mask)
}

fn blend_pixel(canvas: &mut [u8], index: usize, color: [u8; 3], alpha: f32) {
    let base = index * 4;
    for c in 0..3 {
        let dst = canvas[base + c] as f32;
        canvas[base + c] = (color[c] as f32 * alpha + dst * (1.0 - alpha)).round() as u8;
    }
}

fn sample_mask(mask: &TextMask, mx: f32, my: f32) -> f32 {
    let mw = mask.width as f32;
    let mh = mask.height as f32;
    if mx < -0.5 || my < -0.5 || mx > mw - 0.5 || my > mh - 0.5 {
        return 0.0;
    }
    let x0 = mx.floor() as i32;
    let y0 = my.floor() as i32;
    let fx = mx - x0 as f32;
    let fy = my - y0 as f32;
    let get = |x: i32, y: i32| -> f32 {
        if x < 0 || y < 0 || x >= mask.width as i32 || y >= mask.height as i32 {
            0.0
        } else {
            mask.alpha[(y as u32 * mask.width + x as u32) as usize] as f32 / 255.0
        }
    };
    let top = get(x0, y0) * (1.0 - fx) + get(x0 + 1, y0) * fx;
    let bottom = get(x0, y0 + 1) * (1.0 - fx) + get(x0 + 1, y0 + 1) * fx;
    top * (1.0 - fy) + bottom * fy
}

fn composite_mask(
    canvas: &mut [u8],
    canvas_w: u32,
    canvas_h: u32,
    mask: &TextMask,
    params: &WatermarkParams,
    color: [u8; 3],
) {
    let opacity = (params.opacity.clamp(1.0, 100.0) / 100.0) as f32;
    let angle = params.rotation.to_radians() as f32;
    let (sin, cos) = angle.sin_cos();
    let cw = canvas_w as f32;
    let ch = canvas_h as f32;
    let mw = mask.width as f32;
    let mh = mask.height as f32;
    if params.position == TILE_POSITION {
        let diagonal = (cw * cw + ch * ch).sqrt();
        let step_x = (mw * 2.2).max(160.0);
        let step_y = (mh * 5.0).max(120.0);
        let half = diagonal / 2.0;
        let (cx, cy) = (cw / 2.0, ch / 2.0);
        for py in 0..canvas_h {
            for px in 0..canvas_w {
                let dx = px as f32 + 0.5 - cx;
                let dy = py as f32 + 0.5 - cy;
                let rx = dx * cos + dy * sin;
                let ry = -dx * sin + dy * cos;
                let j = ((ry + half) / step_y).floor();
                let stagger = if (j as i64).rem_euclid(2) == 0 {
                    0.0
                } else {
                    step_x / 2.0
                };
                let i = ((rx + half - stagger) / step_x).floor();
                let tx = -half + i * step_x + stagger;
                let ty = -half + j * step_y;
                let a = sample_mask(mask, rx - tx + mw / 2.0, ry - ty + mh / 2.0) * opacity;
                if a > 0.001 {
                    blend_pixel(canvas, (py * canvas_w + px) as usize, color, a);
                }
            }
        }
        return;
    }
    let (ax, ay) = compute_watermark_anchor(cw, ch, mw, mh, &params.position, params.margin as f32);
    let hw = mw / 2.0;
    let hh = mh / 2.0;
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (x, y) in [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)] {
        let rx = x * cos - y * sin + ax;
        let ry = x * sin + y * cos + ay;
        min_x = min_x.min(rx);
        max_x = max_x.max(rx);
        min_y = min_y.min(ry);
        max_y = max_y.max(ry);
    }
    let x0 = (min_x.floor() as i64).clamp(0, canvas_w as i64) as u32;
    let x1 = (max_x.ceil() as i64).clamp(0, canvas_w as i64) as u32;
    let y0 = (min_y.floor() as i64).clamp(0, canvas_h as i64) as u32;
    let y1 = (max_y.ceil() as i64).clamp(0, canvas_h as i64) as u32;
    for py in y0..y1 {
        for px in x0..x1 {
            let dx = px as f32 + 0.5 - ax;
            let dy = py as f32 + 0.5 - ay;
            let mx = dx * cos + dy * sin + hw;
            let my = -dx * sin + dy * cos + hh;
            let a = sample_mask(mask, mx, my) * opacity;
            if a > 0.001 {
                blend_pixel(canvas, (py * canvas_w + px) as usize, color, a);
            }
        }
    }
}

/// 导出两张 RGBA（不透明）：彩图（黑底 + 彩色水印）与 mask（黑底 + 白字）。
pub fn render_watermark_layers(
    width: u32,
    height: u32,
    params: &WatermarkParams,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    if width == 0 || height == 0 {
        return Err("画布尺寸无效".to_owned());
    }
    if params.text.trim().is_empty() {
        return Err("水印文字为空".to_owned());
    }
    let mask = text_mask(&params.text, params.font_size as f32)?;
    let color = parse_hex_color(&params.color);
    let len = (width as usize) * (height as usize) * 4;
    let mut color_buf = vec![0u8; len];
    let mut mask_buf = vec![0u8; len];
    for i in 0..(width as usize * height as usize) {
        color_buf[i * 4 + 3] = 255;
        mask_buf[i * 4 + 3] = 255;
    }
    composite_mask(&mut color_buf, width, height, &mask, params, color);
    composite_mask(&mut mask_buf, width, height, &mask, params, [255, 255, 255]);
    Ok((color_buf, mask_buf))
}

pub fn encode_png(width: u32, height: u32, rgba: Vec<u8>) -> Result<Vec<u8>, String> {
    let img = image::RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| "水印层导出失败".to_owned())?;
    let mut out = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .map_err(|err| err.to_string())?;
    Ok(out)
}

/// 把水印直接合成到 RGBA 缓冲区（预览 / 前端叠加回退 / 下载）。
pub fn apply_watermark_to_rgba(
    base: &mut [u8],
    width: u32,
    height: u32,
    params: &WatermarkParams,
) -> Result<(), String> {
    if params.text.trim().is_empty() {
        return Ok(());
    }
    let mask = text_mask(&params.text, params.font_size as f32)?;
    composite_mask(
        base,
        width,
        height,
        &mask,
        params,
        parse_hex_color(&params.color),
    );
    Ok(())
}

pub fn apply_watermark_to_color_image(
    base: &ColorImage,
    params: &WatermarkParams,
) -> Result<ColorImage, String> {
    let [w, h] = base.resolution();
    let mut rgba = Vec::with_capacity(w * h * 4);
    for pixel in base.pixels() {
        let [r, g, b, a] = pixel.to_srgba_unmultiplied();
        rgba.extend_from_slice(&[r, g, b, a]);
    }
    apply_watermark_to_rgba(&mut rgba, w as u32, h as u32, params)?;
    Ok(ColorImage::from_rgba_unmultiplied([w, h], &rgba))
}

/// 渲染并上传两张水印层到 ComfyUI input/（`xyz_watermark.png` / `xyz_watermark_mask.png`）。
pub fn bake_layers(
    api: &LocalApi,
    width: u32,
    height: u32,
    params: &WatermarkParams,
) -> Result<(String, String), String> {
    let (color_rgba, mask_rgba) = render_watermark_layers(width, height, params)?;
    let color_png = encode_png(width, height, color_rgba)?;
    let mask_png = encode_png(width, height, mask_rgba)?;
    let image_name = crate::screens::text::upload_png(api, color_png, "xyz_watermark.png")?;
    let mask_name = crate::screens::text::upload_png(api, mask_png, "xyz_watermark_mask.png")?;
    Ok((image_name, mask_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(text: &str, position: &str) -> WatermarkParams {
        WatermarkParams {
            text: text.to_owned(),
            font_size: 48.0,
            color: "#FF0000".to_owned(),
            opacity: 100.0,
            position: position.to_owned(),
            margin: 10.0,
            rotation: 0.0,
        }
    }

    #[test]
    fn text_mask_is_non_empty() {
        let mask = text_mask("水印", 48.0).expect("mask");
        assert!(mask.width > 10 && mask.height > 10);
        assert!(mask.alpha.iter().any(|&a| a > 128));
    }

    #[test]
    fn layers_place_text_at_anchor() {
        let p = params("WM", "top-left");
        let (color, mask) = render_watermark_layers(200, 120, &p).expect("layers");
        assert_eq!(color.len(), 200 * 120 * 4);
        // 左上角区域应有红色像素（彩图）与白色像素（mask）
        let mut red = 0;
        let mut white = 0;
        for y in 0..60 {
            for x in 0..100 {
                let i = (y * 200 + x) * 4;
                if color[i] > 200 && color[i + 1] < 60 && color[i + 2] < 60 {
                    red += 1;
                }
                if mask[i] > 200 && mask[i + 1] > 200 && mask[i + 2] > 200 {
                    white += 1;
                }
            }
        }
        assert!(red > 20, "red={red}");
        assert!(white > 20, "white={white}");
        // 右下角应保持黑底
        let i = (110 * 200 + 190) * 4;
        assert_eq!(&color[i..i + 3], &[0, 0, 0]);
    }

    #[test]
    fn apply_watermark_changes_only_text_pixels() {
        let mut base = vec![0u8; 100 * 80 * 4];
        for px in base.as_chunks_mut::<4>().0 {
            px[0] = 10;
            px[1] = 20;
            px[2] = 30;
            px[3] = 255;
        }
        let before = base.clone();
        apply_watermark_to_rgba(&mut base, 100, 80, &params("WM", "bottom-right")).expect("apply");
        assert_ne!(base, before);
        // 左上角远离水印，保持原色
        assert_eq!(&base[0..3], &[10, 20, 30]);
    }

    #[test]
    fn empty_text_is_noop() {
        let mut base = vec![7u8; 16 * 16 * 4];
        let before = base.clone();
        apply_watermark_to_rgba(&mut base, 16, 16, &params("   ", "bottom-right")).expect("noop");
        assert_eq!(base, before);
    }
}
