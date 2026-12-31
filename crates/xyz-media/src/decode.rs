//! 图片解码：`image` crate → egui `ColorImage`（RGBA 非预乘）。

use std::path::Path;

use egui::ColorImage;

pub fn image_to_color_image(image: image::DynamicImage) -> ColorImage {
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    ColorImage::from_rgba_unmultiplied([width as usize, height as usize], rgba.as_raw())
}

pub fn decode_image(bytes: &[u8]) -> Result<ColorImage, String> {
    let image = image::load_from_memory(bytes).map_err(|err| err.to_string())?;
    Ok(image_to_color_image(image))
}

pub fn decode_file(path: &Path) -> Result<ColorImage, String> {
    let bytes = std::fs::read(path).map_err(|err| err.to_string())?;
    decode_image(&bytes)
}

/// 纹理缓存单张最长边上限：超过则按面积均值等比缩小。
/// 示例图常见 4K+（4577×5460 解码后约 100 MB），不设上限会单张吃满缓存预算并触发 LRU 抖动。
pub const TEXTURE_MAX_EDGE: usize = 2048;

/// 缩略图纹理最长边上限（卡片网格使用，大幅降低纹理缓存占用）。
pub const THUMB_MAX_EDGE: usize = 512;

pub fn cap_texture_size(image: ColorImage) -> ColorImage {
    cap_texture_max_edge(image, TEXTURE_MAX_EDGE)
}

pub fn cap_texture_max_edge(image: ColorImage, max_edge: usize) -> ColorImage {
    let [w, h] = image.resolution();
    let longest = w.max(h);
    if max_edge == 0 || longest <= max_edge || w == 0 || h == 0 {
        return image;
    }
    let nw = ((w * max_edge) / longest).max(1);
    let nh = ((h * max_edge) / longest).max(1);
    let src = image.pixels();
    let mut out = vec![egui::Color32::TRANSPARENT; nw * nh];
    for y in 0..nh {
        let sy0 = y * h / nh;
        let sy1 = (((y + 1) * h) / nh).max(sy0 + 1).min(h);
        for x in 0..nw {
            let sx0 = x * w / nw;
            let sx1 = (((x + 1) * w) / nw).max(sx0 + 1).min(w);
            let mut acc = [0u32; 4];
            let mut count = 0u32;
            for sy in sy0..sy1 {
                for sx in sx0..sx1 {
                    let p = src[sy * w + sx];
                    acc[0] += p.r() as u32;
                    acc[1] += p.g() as u32;
                    acc[2] += p.b() as u32;
                    acc[3] += p.a() as u32;
                    count += 1;
                }
            }
            let n = count.max(1);
            out[y * nw + x] = egui::Color32::from_rgba_unmultiplied(
                (acc[0] / n) as u8,
                (acc[1] / n) as u8,
                (acc[2] / n) as u8,
                (acc[3] / n) as u8,
            );
        }
    }
    ColorImage::new([nw, nh], out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_png_roundtrip() {
        let mut rgba = Vec::new();
        let img = image::RgbaImage::from_fn(4, 3, |x, y| {
            image::Rgba([(x * 60) as u8, (y * 80) as u8, 128, 255])
        });
        image::DynamicImage::ImageRgba8(img)
            .write_to(
                &mut std::io::Cursor::new(&mut rgba),
                image::ImageFormat::Png,
            )
            .unwrap();
        let decoded = decode_image(&rgba).unwrap();
        assert_eq!(decoded.resolution(), [4, 3]);
        assert_eq!(decoded.pixels()[0].r(), 0);
        assert_eq!(decoded.pixels()[1].r(), 60);
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode_image(b"not an image").is_err());
    }

    #[test]
    fn cap_texture_size_scales_longest_edge_and_keeps_small_images() {
        let small = ColorImage::new([4, 3], vec![egui::Color32::WHITE; 12]);
        assert_eq!(cap_texture_size(small).resolution(), [4, 3]);

        let wide = ColorImage::new(
            [TEXTURE_MAX_EDGE * 2, TEXTURE_MAX_EDGE],
            vec![egui::Color32::from_rgb(100, 150, 200); TEXTURE_MAX_EDGE * TEXTURE_MAX_EDGE * 2],
        );
        let capped = cap_texture_size(wide);
        assert_eq!(
            capped.resolution(),
            [TEXTURE_MAX_EDGE, TEXTURE_MAX_EDGE / 2]
        );
        let p = capped.pixels()[0];
        assert_eq!((p.r(), p.g(), p.b()), (100, 150, 200));
    }
}
