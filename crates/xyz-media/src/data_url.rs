//! 笔记附件图压缩（S2.13）：最长边 400px、JPEG 质量 72 的 data URL（对齐 `NotesManagerPanel.tsx`）。

use base64::Engine as _;

pub const DATA_URL_PREFIX: &str = "data:image/jpeg;base64,";

/// 把任意受支持图片压缩为 JPEG data URL；最长边超过 `max_side` 时等比缩小。
pub fn compress_data_url(bytes: &[u8], max_side: u32, quality: u8) -> Result<String, String> {
    let image = image::load_from_memory(bytes).map_err(|err| err.to_string())?;
    let (width, height) = (image.width(), image.height());
    let longest = width.max(height).max(1);
    let resized = if longest > max_side {
        let scale = max_side as f32 / longest as f32;
        let new_w = ((width as f32 * scale).round() as u32).max(1);
        let new_h = ((height as f32 * scale).round() as u32).max(1);
        image.resize_exact(new_w, new_h, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let rgb = resized.to_rgb8();
    let mut out = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
    encoder.encode_image(&rgb).map_err(|err| err.to_string())?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(&out);
    Ok(format!("{DATA_URL_PREFIX}{encoded}"))
}

/// 解码 `data:image/...;base64,...` 的负载部分。
pub fn decode_data_url(url: &str) -> Result<Vec<u8>, String> {
    let Some(idx) = url.find("base64,") else {
        return Err("不是 base64 data URL".to_owned());
    };
    base64::engine::general_purpose::STANDARD
        .decode(url[idx + 7..].trim())
        .map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        let img = image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 128])
        });
        let mut out = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    #[test]
    fn compresses_to_bounded_jpeg_data_url() {
        let url = compress_data_url(&png_bytes(800, 600), 400, 72).unwrap();
        assert!(url.starts_with(DATA_URL_PREFIX));
        let bytes = decode_data_url(&url).unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (400, 300));
    }

    #[test]
    fn keeps_small_images_unscaled() {
        let url = compress_data_url(&png_bytes(120, 80), 400, 72).unwrap();
        let bytes = decode_data_url(&url).unwrap();
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (120, 80));
    }

    #[test]
    fn rejects_non_data_url_and_garbage() {
        assert!(decode_data_url("http://example.com/a.png").is_err());
        assert!(decode_data_url("data:image/jpeg;base64,@@@").is_err());
        assert!(compress_data_url(b"not an image", 400, 72).is_err());
    }
}
