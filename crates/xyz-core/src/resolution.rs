//! ResolutionSelector 参数与尺寸计算（对齐 ComfyUI 内置 `comfy_extras/nodes_resolution.py`）。
//!
//! 宽高不再由用户直接填写，而是由「宽高比 + 百万像素 + 倍数」派生；旧数据里的
//! `width`/`height` 仍会保留并同步为派生结果，`from_legacy_size` 负责把旧像素尺寸
//! 迁移到最接近的 ResolutionSelector 组合。

use serde::{Deserialize, Serialize};

pub const RATIO_SQUARE: &str = "1:1 (Square)";
pub const RATIO_PHOTO_V: &str = "2:3 (Portrait Photo)";
pub const RATIO_PHOTO_H: &str = "3:2 (Photo)";
pub const RATIO_STANDARD_V: &str = "3:4 (Portrait Standard)";
pub const RATIO_STANDARD_H: &str = "4:3 (Standard)";
pub const RATIO_WIDESCREEN_V: &str = "9:16 (Portrait Widescreen)";
pub const RATIO_WIDESCREEN_H: &str = "16:9 (Widescreen)";
pub const RATIO_ULTRAWIDE_H: &str = "21:9 (Ultrawide)";

/// ComfyUI `ResolutionSelector.aspect_ratio` 的全部 8 个选项及其宽高比。
pub const ASPECT_RATIOS: [(&str, i64, i64); 8] = [
    (RATIO_SQUARE, 1, 1),
    (RATIO_PHOTO_V, 2, 3),
    (RATIO_PHOTO_H, 3, 2),
    (RATIO_STANDARD_V, 3, 4),
    (RATIO_STANDARD_H, 4, 3),
    (RATIO_WIDESCREEN_V, 9, 16),
    (RATIO_WIDESCREEN_H, 16, 9),
    (RATIO_ULTRAWIDE_H, 21, 9),
];

pub const DEFAULT_MEGAPIXELS: f64 = 1.0;
/// 项目默认倍数 16（对齐附件工作流与常见尺寸；节点自身默认 8，这里仍接受 8–128 步进 4）。
pub const DEFAULT_MULTIPLE: i64 = 16;
pub const MIN_MEGAPIXELS: f64 = 0.1;
pub const MAX_MEGAPIXELS: f64 = 16.0;
pub const MIN_MULTIPLE: i64 = 8;
pub const MAX_MULTIPLE: i64 = 128;

fn default_aspect_ratio() -> String {
    RATIO_SQUARE.to_owned()
}

fn default_megapixels() -> f64 {
    DEFAULT_MEGAPIXELS
}

fn default_multiple() -> i64 {
    DEFAULT_MULTIPLE
}

/// ResolutionSelector 的三个输入参数（camelCase JSON，可随参数结构持久化）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolutionParams {
    #[serde(default = "default_aspect_ratio")]
    pub aspect_ratio: String,
    #[serde(default = "default_megapixels")]
    pub megapixels: f64,
    #[serde(default = "default_multiple")]
    pub multiple: i64,
}

impl Default for ResolutionParams {
    fn default() -> Self {
        Self {
            aspect_ratio: default_aspect_ratio(),
            megapixels: default_megapixels(),
            multiple: default_multiple(),
        }
    }
}

/// 返回宽高比对应的比例像素（宽, 高）；未知字符串返回 `None`。
pub fn ratio_pixels(aspect_ratio: &str) -> Option<(i64, i64)> {
    ASPECT_RATIOS
        .iter()
        .find(|(label, _, _)| *label == aspect_ratio)
        .map(|(_, w, h)| (*w, *h))
}

/// 归一化倍数到 8–128 且为 4 的倍数。
pub fn normalize_multiple(multiple: i64) -> i64 {
    let snapped = (multiple as f64 / 4.0).round_ties_even() as i64 * 4;
    snapped.clamp(MIN_MULTIPLE, MAX_MULTIPLE)
}

/// 按 ComfyUI 公式计算输出宽高：`round(w*scale/multiple)*multiple`，Python `round`
/// 为银行家舍入，这里用 `round_ties_even` 对齐。
pub fn compute_size(aspect_ratio: &str, megapixels: f64, multiple: i64) -> Option<(i64, i64)> {
    let (rw, rh) = ratio_pixels(aspect_ratio)?;
    let megapixels = if megapixels.is_finite() {
        megapixels.clamp(MIN_MEGAPIXELS, MAX_MEGAPIXELS)
    } else {
        DEFAULT_MEGAPIXELS
    };
    let multiple = normalize_multiple(multiple) as f64;
    let total = megapixels * 1024.0 * 1024.0;
    let scale = (total / (rw * rh) as f64).sqrt();
    let width = (rw as f64 * scale / multiple).round_ties_even() * multiple;
    let height = (rh as f64 * scale / multiple).round_ties_even() * multiple;
    Some((width as i64, height as i64))
}

/// 把任意宽高比字符串尽量匹配到 8 档标准选项（例如旧数据只写 `"3:4"`）。
pub fn canonical_aspect_ratio(raw: &str) -> String {
    let trimmed = raw.trim();
    if ratio_pixels(trimmed).is_some() {
        return trimmed.to_owned();
    }
    let prefix = trimmed.split_whitespace().next().unwrap_or("");
    ASPECT_RATIOS
        .iter()
        .find(|(label, _, _)| {
            label.split_whitespace().next() == Some(prefix) || label.eq_ignore_ascii_case(trimmed)
        })
        .map(|(label, _, _)| (*label).to_owned())
        .unwrap_or_else(|| RATIO_SQUARE.to_owned())
}

impl ResolutionParams {
    pub fn new(aspect_ratio: impl Into<String>, megapixels: f64, multiple: i64) -> Self {
        let mut params = Self {
            aspect_ratio: aspect_ratio.into(),
            megapixels,
            multiple,
        };
        params.normalize();
        params
    }

    pub fn normalize(&mut self) {
        self.aspect_ratio = canonical_aspect_ratio(&self.aspect_ratio);
        if !self.megapixels.is_finite() {
            self.megapixels = DEFAULT_MEGAPIXELS;
        }
        let rounded =
            (self.megapixels.clamp(MIN_MEGAPIXELS, MAX_MEGAPIXELS) * 100.0).round() / 100.0;
        self.megapixels = rounded.clamp(MIN_MEGAPIXELS, MAX_MEGAPIXELS);
        self.multiple = normalize_multiple(self.multiple);
    }

    pub fn normalized(&self) -> Self {
        let mut params = self.clone();
        params.normalize();
        params
    }

    /// 派生输出尺寸（宽, 高）。
    pub fn size(&self) -> (i64, i64) {
        let params = self.normalized();
        compute_size(&params.aspect_ratio, params.megapixels, params.multiple)
            .unwrap_or((1024, 1024))
    }

    /// 宽高互换（1:1 / 21:9 无对应竖版，保持不变）。
    pub fn flipped(&self) -> Self {
        let mut next = self.normalized();
        next.aspect_ratio = match next.aspect_ratio.as_str() {
            RATIO_PHOTO_V => RATIO_PHOTO_H,
            RATIO_PHOTO_H => RATIO_PHOTO_V,
            RATIO_STANDARD_V => RATIO_STANDARD_H,
            RATIO_STANDARD_H => RATIO_STANDARD_V,
            RATIO_WIDESCREEN_V => RATIO_WIDESCREEN_H,
            RATIO_WIDESCREEN_H => RATIO_WIDESCREEN_V,
            other => other,
        }
        .to_owned();
        next
    }

    /// 映射到 MOSS 插件的 `画幅` 选项（插件不支持 21:9，回退 16:9）。
    pub fn moss_aspect(&self) -> &'static str {
        moss_aspect_for(&self.aspect_ratio)
    }

    /// 把旧版像素宽高迁移到最接近的 ResolutionSelector 组合（倍数固定 16）。
    ///
    /// 在 8 档比例 × `megapixels`（旧像素数 ±3.00，步进 0.01，范围 0.10–16.00）中
    /// 选择 `|W-w| + |H-h|` 最小者；并列时依次比较最大单边误差、与旧像素数的接近度。
    pub fn from_legacy_size(width: i64, height: i64) -> Self {
        let target_w = width.clamp(64, 16384);
        let target_h = height.clamp(64, 16384);
        let target_mp = (target_w as f64 * target_h as f64) / (1024.0 * 1024.0);
        let low = (((target_mp - 3.0) * 100.0).floor() as i64).max(10);
        let high = (((target_mp + 3.0) * 100.0).ceil() as i64).min(1600);
        type CandidateKey = (i64, i64, i64, usize, i64);
        let mut best: Option<(CandidateKey, ResolutionParams)> = None;
        for (ratio_idx, (ratio, _, _)) in ASPECT_RATIOS.iter().enumerate() {
            for mp_centi in low..=high {
                let mp = mp_centi as f64 / 100.0;
                let Some((w, h)) = compute_size(ratio, mp, DEFAULT_MULTIPLE) else {
                    continue;
                };
                let dw = (w - target_w).abs();
                let dh = (h - target_h).abs();
                let mp_centi_diff = ((mp - target_mp).abs() * 100.0).round() as i64;
                let key = (dw + dh, dw.max(dh), mp_centi_diff, ratio_idx, -mp_centi);
                if best.as_ref().is_none_or(|(best_key, _)| key < *best_key) {
                    best = Some((
                        key,
                        ResolutionParams {
                            aspect_ratio: (*ratio).to_owned(),
                            megapixels: mp,
                            multiple: DEFAULT_MULTIPLE,
                        },
                    ));
                }
            }
        }
        best.map(|(_, params)| params).unwrap_or_else(|| {
            ResolutionParams::new(RATIO_SQUARE, DEFAULT_MEGAPIXELS, DEFAULT_MULTIPLE)
        })
    }

    /// 降低百万像素直到最长边不超过 `max_side`（用于有硬上限的旧接口/服务）。
    pub fn clamped_to_max_side(&self, max_side: i64) -> Self {
        let mut next = self.normalized();
        let max_side = max_side.max(64);
        loop {
            let (w, h) = next.size();
            if w.max(h) <= max_side || next.megapixels <= MIN_MEGAPIXELS {
                break;
            }
            next.megapixels = ((next.megapixels * 100.0).round() as i64 - 1).max(10) as f64 / 100.0;
        }
        next
    }

    /// 提高百万像素直到最短边不低于 `min_side`（同时不超过 `max_side`）。
    pub fn clamped_to_side_range(&self, min_side: i64, max_side: i64) -> Self {
        let mut next = self.normalized();
        loop {
            let (w, h) = next.size();
            if w.min(h) >= min_side || next.megapixels >= MAX_MEGAPIXELS {
                break;
            }
            next.megapixels =
                ((next.megapixels * 100.0).round() as i64 + 1).min(1600) as f64 / 100.0;
        }
        next.clamped_to_max_side(max_side)
    }
}

/// 宽高比的中文短标签（用于下拉选项显示，避免窄窗口截断；值仍是完整 ComfyUI 字符串）。
pub fn ratio_label_zh(aspect_ratio: &str) -> &'static str {
    match canonical_aspect_ratio(aspect_ratio).as_str() {
        RATIO_SQUARE => "1:1 方形",
        RATIO_PHOTO_V => "2:3 竖图",
        RATIO_PHOTO_H => "3:2 横图",
        RATIO_STANDARD_V => "3:4 竖版",
        RATIO_STANDARD_H => "4:3 横版",
        RATIO_WIDESCREEN_V => "9:16 竖屏",
        RATIO_WIDESCREEN_H => "16:9 横屏",
        RATIO_ULTRAWIDE_H => "21:9 超宽",
        _ => "1:1 方形",
    }
}

/// ResolutionSelector 宽高比 → MOSS 插件画幅。
pub fn moss_aspect_for(aspect_ratio: &str) -> &'static str {
    match canonical_aspect_ratio(aspect_ratio).as_str() {
        RATIO_SQUARE => "1:1",
        RATIO_PHOTO_V => "2:3",
        RATIO_PHOTO_H => "3:2",
        RATIO_STANDARD_V => "3:4",
        RATIO_STANDARD_H => "4:3",
        RATIO_WIDESCREEN_V => "9:16",
        RATIO_WIDESCREEN_H => "16:9",
        RATIO_ULTRAWIDE_H => "16:9",
        _ => "3:4",
    }
}

/// MOSS 插件画幅 → ResolutionSelector 宽高比（插件 `4:5` 回退到最接近的 3:4）。
pub fn ratio_for_moss_aspect(aspect: &str) -> &'static str {
    match aspect.trim() {
        "1:1" => RATIO_SQUARE,
        "2:3" => RATIO_PHOTO_V,
        "3:2" => RATIO_PHOTO_H,
        "3:4" => RATIO_STANDARD_V,
        "4:3" => RATIO_STANDARD_H,
        "9:16" => RATIO_WIDESCREEN_V,
        "16:9" => RATIO_WIDESCREEN_H,
        "21:9" => RATIO_ULTRAWIDE_H,
        "4:5" => RATIO_STANDARD_V,
        _ => RATIO_STANDARD_V,
    }
}

/// 全部 8 档比例在当前百万像素/倍数下的尺寸表（用于提示与单测）。
pub fn size_table(megapixels: f64, multiple: i64) -> Vec<(&'static str, i64, i64)> {
    ASPECT_RATIOS
        .iter()
        .map(|(label, _, _)| {
            let (w, h) = compute_size(label, megapixels, multiple).unwrap_or((0, 0));
            (*label, w, h)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_tables_match_comfyui_rounding() {
        let table = |mp: f64, m: i64| -> Vec<(i64, i64)> {
            size_table(mp, m)
                .into_iter()
                .map(|(_, w, h)| (w, h))
                .collect()
        };
        assert_eq!(
            table(1.0, 16),
            vec![
                (1024, 1024),
                (832, 1248),
                (1248, 832),
                (880, 1184),
                (1184, 880),
                (768, 1360),
                (1360, 768),
                (1568, 672),
            ]
        );
        assert_eq!(
            table(1.5, 16),
            vec![
                (1248, 1248),
                (1024, 1536),
                (1536, 1024),
                (1088, 1456),
                (1456, 1088),
                (944, 1680),
                (1680, 944),
                (1920, 816),
            ]
        );
        assert_eq!(
            table(2.0, 16),
            vec![
                (1456, 1456),
                (1184, 1776),
                (1776, 1184),
                (1248, 1680),
                (1680, 1248),
                (1088, 1936),
                (1936, 1088),
                (2208, 944),
            ]
        );
        assert_eq!(
            table(1.0, 8),
            vec![
                (1024, 1024),
                (840, 1256),
                (1256, 840),
                (888, 1184),
                (1184, 888),
                (768, 1368),
                (1368, 768),
                (1568, 672),
            ]
        );
    }

    #[test]
    fn legacy_sizes_migrate_to_nearest_selector() {
        let cases = [
            ((832, 1216), (RATIO_PHOTO_V, 0.95, 16), (816, 1216)),
            ((512, 768), (RATIO_PHOTO_V, 0.38, 16), (512, 768)),
            ((768, 1024), (RATIO_STANDARD_V, 0.75, 16), (768, 1024)),
            ((960, 1280), (RATIO_STANDARD_V, 1.17, 16), (960, 1280)),
            ((1024, 1024), (RATIO_SQUARE, 1.0, 16), (1024, 1024)),
            ((1024, 1344), (RATIO_STANDARD_V, 1.32, 16), (1024, 1360)),
            ((1024, 1280), (RATIO_STANDARD_V, 1.24, 16), (992, 1312)),
            ((1024, 1216), (RATIO_STANDARD_V, 1.12, 16), (944, 1248)),
            ((1024, 1360), (RATIO_STANDARD_V, 1.33, 16), (1024, 1360)),
            ((1024, 1536), (RATIO_PHOTO_V, 1.5, 16), (1024, 1536)),
            ((720, 1280), (RATIO_WIDESCREEN_V, 0.88, 16), (720, 1280)),
            ((864, 1152), (RATIO_STANDARD_V, 0.95, 16), (864, 1152)),
        ];
        for ((w, h), (ratio, mp, multiple), expected) in cases {
            let params = ResolutionParams::from_legacy_size(w, h);
            assert_eq!(params.aspect_ratio, ratio, "ratio for {w}x{h}");
            assert_eq!(params.megapixels, mp, "mp for {w}x{h}");
            assert_eq!(params.multiple, multiple, "multiple for {w}x{h}");
            assert_eq!(params.size(), expected, "size for {w}x{h}");
        }
    }

    #[test]
    fn normalize_repairs_invalid_values() {
        let mut params = ResolutionParams {
            aspect_ratio: "3:4".to_owned(),
            megapixels: 99.0,
            multiple: 7,
        };
        params.normalize();
        assert_eq!(params.aspect_ratio, RATIO_STANDARD_V);
        assert_eq!(params.megapixels, 16.0);
        assert_eq!(params.multiple, 8);

        let mut bad = ResolutionParams {
            aspect_ratio: "unknown".to_owned(),
            megapixels: f64::NAN,
            multiple: 999,
        };
        bad.normalize();
        assert_eq!(bad.aspect_ratio, RATIO_SQUARE);
        assert_eq!(bad.megapixels, 1.0);
        assert_eq!(bad.multiple, 128);
    }

    #[test]
    fn flip_and_moss_mapping() {
        let photo = ResolutionParams::new(RATIO_PHOTO_V, 1.0, 16);
        assert_eq!(photo.flipped().aspect_ratio, RATIO_PHOTO_H);
        assert_eq!(photo.flipped().size(), (1248, 832));
        let wide = ResolutionParams::new(RATIO_ULTRAWIDE_H, 1.0, 16);
        assert_eq!(wide.flipped().aspect_ratio, RATIO_ULTRAWIDE_H);
        assert_eq!(wide.moss_aspect(), "16:9");
        assert_eq!(photo.moss_aspect(), "2:3");
        assert_eq!(ratio_for_moss_aspect("4:5"), RATIO_STANDARD_V);
        assert_eq!(ratio_for_moss_aspect("16:9"), RATIO_WIDESCREEN_H);
        assert_eq!(ratio_label_zh(RATIO_STANDARD_V), "3:4 竖版");
        assert_eq!(ratio_label_zh("21:9"), "21:9 超宽");
    }

    #[test]
    fn side_clamps_adjust_megapixels() {
        let big = ResolutionParams::new(RATIO_ULTRAWIDE_H, 2.0, 16);
        let clamped = big.clamped_to_max_side(2048);
        let (w, h) = clamped.size();
        assert!(w.max(h) <= 2048, "{w}x{h}");
        let small = ResolutionParams::new(RATIO_WIDESCREEN_V, 0.1, 16);
        let clamped = small.clamped_to_side_range(256, 2048);
        let (w, h) = clamped.size();
        assert!(w.min(h) >= 256, "{w}x{h}");
        assert!(w.max(h) <= 2048, "{w}x{h}");
    }
}
