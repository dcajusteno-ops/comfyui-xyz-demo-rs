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
}
