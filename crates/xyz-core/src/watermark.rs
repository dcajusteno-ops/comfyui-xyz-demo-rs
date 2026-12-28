//! 文字水印（自动水印 + 手动水印弹窗共用参数与几何，对齐 TS `lib/watermark.ts`）。
//!
//! 纯逻辑：参数归一化、锚点几何、位置标签；实际文字栅格化与合成在 `xyz-app::watermark`。

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const WATERMARK_POSITIONS: [&str; 9] = [
    "top-left",
    "top-center",
    "top-right",
    "middle-left",
    "middle-center",
    "middle-right",
    "bottom-left",
    "bottom-center",
    "bottom-right",
];

/// 九宫格之外的「平铺整图」位置（UI 上是九宫格下方的独立按钮）。
pub const TILE_POSITION: &str = "tile";

fn default_font_size() -> f64 {
    32.0
}

fn default_color() -> String {
    "#FFFFFF".to_owned()
}

fn default_opacity() -> f64 {
    60.0
}

fn default_position() -> String {
    "bottom-right".to_owned()
}

fn default_margin() -> f64 {
    24.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatermarkParams {
    #[serde(default)]
    pub text: String,
    #[serde(default = "default_font_size")]
    pub font_size: f64,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    #[serde(default = "default_position")]
    pub position: String,
    #[serde(default = "default_margin")]
    pub margin: f64,
    #[serde(default)]
    pub rotation: f64,
}

impl Default for WatermarkParams {
    fn default() -> Self {
        Self {
            text: String::new(),
            font_size: default_font_size(),
            color: default_color(),
            opacity: default_opacity(),
            position: default_position(),
            margin: default_margin(),
            rotation: 0.0,
        }
    }
}

fn is_valid_position(value: &str) -> bool {
    WATERMARK_POSITIONS.contains(&value) || value == TILE_POSITION
}

fn is_hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

fn to_number(value: Option<&Value>, fallback: f64) -> f64 {
    value
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .unwrap_or(fallback)
}

/// 归一化（对齐 TS `normalizeWatermarkParams`）：越界数值 / 非法枚举 / 非法颜色统一兜底。
pub fn normalize_watermark_params(value: &Value) -> WatermarkParams {
    let defaults = WatermarkParams::default();
    let obj = value.as_object();
    let get = |key: &str| obj.and_then(|o| o.get(key));
    let text = get("text")
        .and_then(Value::as_str)
        .unwrap_or(&defaults.text)
        .to_owned();
    let font_size = to_number(get("fontSize"), defaults.font_size)
        .round()
        .clamp(6.0, 500.0);
    let color = get("color")
        .and_then(Value::as_str)
        .filter(|c| is_hex_color(c))
        .map(str::to_owned)
        .unwrap_or_else(|| defaults.color.clone());
    let opacity = to_number(get("opacity"), defaults.opacity)
        .round()
        .clamp(1.0, 100.0);
    let position = get("position")
        .and_then(Value::as_str)
        .filter(|p| is_valid_position(p))
        .map(str::to_owned)
        .unwrap_or_else(|| defaults.position.clone());
    let margin = to_number(get("margin"), defaults.margin)
        .round()
        .clamp(0.0, 500.0);
    let rotation = to_number(get("rotation"), defaults.rotation).clamp(-90.0, 90.0);
    WatermarkParams {
        text,
        font_size,
        color,
        opacity,
        position,
        margin,
        rotation,
    }
}

/// 归一化 auto 布尔开关：boolean 之外的存储值一律回退 false。
pub fn normalize_watermark_auto(value: &Value) -> bool {
    value.as_bool().unwrap_or(false)
}

/// 纯几何：给定画布尺寸与文字包围盒，返回文字「中心锚点」（旋转前）。
/// margin 贴未旋转的图边；旋转由调用方绕该锚点进行。
pub fn compute_watermark_anchor(
    canvas_w: f32,
    canvas_h: f32,
    text_w: f32,
    text_h: f32,
    position: &str,
    margin: f32,
) -> (f32, f32) {
    let half_w = text_w / 2.0;
    let half_h = text_h / 2.0;
    let margin = margin.max(0.0);
    let x = if position.ends_with("left") {
        margin + half_w
    } else if position.ends_with("right") {
        canvas_w - margin - half_w
    } else {
        canvas_w / 2.0
    };
    let y = if position.starts_with("top") {
        margin + half_h
    } else if position.starts_with("bottom") {
        canvas_h - margin - half_h
    } else {
        canvas_h / 2.0
    };
    (x, y)
}

/// 位置中文标签（对齐 TS `POSITION_LABELS`）。
pub fn position_label(position: &str) -> &'static str {
    match position {
        "top-left" => "左上",
        "top-center" => "上中",
        "top-right" => "右上",
        "middle-left" => "左中",
        "middle-center" => "居中",
        "middle-right" => "右中",
        "bottom-left" => "左下",
        "bottom-center" => "下中",
        "bottom-right" => "右下",
        "tile" => "平铺",
        _ => "右下",
    }
}

/// 解析 `#RRGGBB` 为 RGB；非法值回退白色。
pub fn parse_hex_color(value: &str) -> [u8; 3] {
    if is_hex_color(value) {
        let r = u8::from_str_radix(&value[1..3], 16).unwrap_or(255);
        let g = u8::from_str_radix(&value[3..5], 16).unwrap_or(255);
        let b = u8::from_str_radix(&value[5..7], 16).unwrap_or(255);
        [r, g, b]
    } else {
        [255, 255, 255]
    }
}

/// 格式化 RGB 为 `#RRGGBB`。
pub fn format_hex_color(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalize_clamps_and_falls_back() {
        let p = normalize_watermark_params(&json!({
            "text": "千玖",
            "fontSize": 999,
            "color": "red",
            "opacity": 0,
            "position": "nope",
            "margin": -5,
            "rotation": 400
        }));
        assert_eq!(p.text, "千玖");
        assert_eq!(p.font_size, 500.0);
        assert_eq!(p.color, "#FFFFFF");
        assert_eq!(p.opacity, 1.0);
        assert_eq!(p.position, "bottom-right");
        assert_eq!(p.margin, 0.0);
        assert_eq!(p.rotation, 90.0);
    }

    #[test]
    fn normalize_keeps_valid_values() {
        let p = normalize_watermark_params(&json!({
            "text": "wm",
            "fontSize": 48,
            "color": "#ff8800",
            "opacity": 80,
            "position": "tile",
            "margin": 12,
            "rotation": -30
        }));
        assert_eq!(p.font_size, 48.0);
        assert_eq!(p.color, "#ff8800");
        assert_eq!(p.opacity, 80.0);
        assert_eq!(p.position, "tile");
        assert_eq!(p.margin, 12.0);
        assert_eq!(p.rotation, -30.0);
    }

    #[test]
    fn anchor_follows_position_and_margin() {
        let (x, y) = compute_watermark_anchor(1024.0, 1536.0, 200.0, 40.0, "bottom-right", 24.0);
        assert_eq!(x, 1024.0 - 24.0 - 100.0);
        assert_eq!(y, 1536.0 - 24.0 - 20.0);
        let (x, y) = compute_watermark_anchor(1024.0, 1536.0, 200.0, 40.0, "top-left", 10.0);
        assert_eq!(x, 110.0);
        assert_eq!(y, 30.0);
        let (x, y) = compute_watermark_anchor(1024.0, 1536.0, 200.0, 40.0, "middle-center", 24.0);
        assert_eq!((x, y), (512.0, 768.0));
    }

    #[test]
    fn hex_color_roundtrip() {
        assert_eq!(parse_hex_color("#ff8800"), [255, 136, 0]);
        assert_eq!(parse_hex_color("bad"), [255, 255, 255]);
        assert_eq!(format_hex_color([255, 136, 0]), "#FF8800");
    }

    #[test]
    fn labels_match_ts() {
        assert_eq!(position_label("top-left"), "左上");
        assert_eq!(position_label("bottom-right"), "右下");
        assert_eq!(position_label("tile"), "平铺");
    }
}
