//! XYZ 智能复盘（S2.10，对齐 `lib/imageMetrics.ts` + `lib/xyzReview.ts`）。
//!
//! 纯逻辑：RGBA 像素 → 四项指标 → 批内归一化评分 → 按轴聚合最优取值。

use serde::{Deserialize, Serialize};

use crate::xyz::{field_label, parse_axis_values, XyzAxis, XyzLoraRef};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageMetrics {
    pub sharpness: f64,
    pub exposure: f64,
    pub contrast: f64,
    pub colorfulness: f64,
    pub dark_ratio: f64,
    pub bright_ratio: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScoreWeights {
    pub sharpness: f64,
    pub exposure: f64,
    pub contrast: f64,
    pub colorfulness: f64,
}

pub const DEFAULT_SCORE_WEIGHTS: ScoreWeights = ScoreWeights {
    sharpness: 0.5,
    exposure: 0.2,
    contrast: 0.2,
    colorfulness: 0.1,
};

fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.min(max).max(min)
}

/// 从 RGBA 像素数组计算四项图像质量指标（传入前建议先降采样）。
pub fn compute_metrics(data: &[u8], width: usize, height: usize) -> ImageMetrics {
    let length = data.len() / 4;
    if length == 0 || width == 0 || height == 0 {
        return ImageMetrics {
            sharpness: 0.0,
            exposure: 0.0,
            contrast: 0.0,
            colorfulness: 0.0,
            dark_ratio: 0.0,
            bright_ratio: 0.0,
        };
    }
    let mut lum = vec![0.0f64; length];
    let mut sum = 0.0;
    let mut sum_sq = 0.0;
    let mut dark = 0usize;
    let mut bright = 0usize;
    let mut rg_sum = 0.0;
    let mut rg_sq = 0.0;
    let mut yb_sum = 0.0;
    let mut yb_sq = 0.0;

    for i in 0..length {
        let r = data[i * 4] as f64;
        let g = data[i * 4 + 1] as f64;
        let b = data[i * 4 + 2] as f64;
        let y = 0.299 * r + 0.587 * g + 0.114 * b;
        lum[i] = y;
        sum += y;
        sum_sq += y * y;
        if y < 5.0 {
            dark += 1;
        }
        if y > 250.0 {
            bright += 1;
        }
        let rg = r - g;
        let yb = 0.5 * (r + g) - b;
        rg_sum += rg;
        rg_sq += rg * rg;
        yb_sum += yb;
        yb_sq += yb * yb;
    }

    let count = length as f64;
    let mean = sum / count;
    let std = (sum_sq / count - mean * mean).max(0.0).sqrt();
    let contrast = clamp(std / 128.0, 0.0, 1.0);

    let mu_rg = rg_sum / count;
    let mu_yb = yb_sum / count;
    let sigma_rg = (rg_sq / count - mu_rg * mu_rg).max(0.0).sqrt();
    let sigma_yb = (yb_sq / count - mu_yb * mu_yb).max(0.0).sqrt();
    let colorfulness = clamp(
        ((sigma_rg * sigma_rg + sigma_yb * sigma_yb).sqrt()
            + 0.3 * (mu_rg * mu_rg + mu_yb * mu_yb).sqrt())
            / 150.0,
        0.0,
        1.0,
    );

    let mut lap_sum_sq = 0.0;
    let mut lap_count = 0usize;
    if width > 2 && height > 2 {
        for y in 1..height - 1 {
            for x in 1..width - 1 {
                let i = y * width + x;
                let lap = 4.0 * lum[i] - lum[i - width] - lum[i + width] - lum[i - 1] - lum[i + 1];
                lap_sum_sq += lap * lap;
                lap_count += 1;
            }
        }
    }
    let sharpness = if lap_count > 0 {
        lap_sum_sq / lap_count as f64
    } else {
        0.0
    };
    let dark_ratio = dark as f64 / count;
    let bright_ratio = bright as f64 / count;
    let exposure = clamp(1.0 - dark_ratio * 2.0 - bright_ratio * 2.0, 0.0, 1.0);

    ImageMetrics {
        sharpness,
        exposure,
        contrast,
        colorfulness,
        dark_ratio,
        bright_ratio,
    }
}

/// 对一批样本做分指标 min-max 归一化并加权合成 0-100 综合分。
pub fn normalize_batch(
    samples: &[Option<ImageMetrics>],
    weights: ScoreWeights,
) -> Vec<Option<f64>> {
    let metric = |sample: &ImageMetrics, key: usize| -> f64 {
        match key {
            0 => sample.sharpness,
            1 => sample.exposure,
            2 => sample.contrast,
            _ => sample.colorfulness,
        }
    };
    let weight = |key: usize| -> f64 {
        match key {
            0 => weights.sharpness,
            1 => weights.exposure,
            2 => weights.contrast,
            _ => weights.colorfulness,
        }
    };
    let mut ranges = [(0.0f64, 1.0f64); 4];
    for (key, range) in ranges.iter_mut().enumerate() {
        let values: Vec<f64> = samples
            .iter()
            .flatten()
            .map(|sample| metric(sample, key))
            .collect();
        if values.is_empty() {
            *range = (0.0, 1.0);
            continue;
        }
        let min = values.iter().cloned().fold(f64::INFINITY, f64::min);
        let max = values.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        *range = if min == max { (0.0, 1.0) } else { (min, max) };
    }
    samples
        .iter()
        .map(|sample| {
            let sample = sample.as_ref()?;
            let mut score = 0.0;
            for (key, (min, max)) in ranges.iter().enumerate() {
                let (min, max) = (*min, *max);
                let span = max - min;
                let normalized = if span == 0.0 {
                    1.0
                } else {
                    (metric(sample, key) - min) / span
                };
                score += normalized * weight(key);
            }
            Some((clamp(score * 100.0, 0.0, 100.0) * 10.0).round() / 10.0)
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XyzAverage {
    pub value: String,
    pub average: f64,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct XyzAxisInsight {
    pub field_label: String,
    pub best_value: String,
    pub best_average: f64,
    pub averages: Vec<XyzAverage>,
}

/// 按轴的取值聚合平均分，输出「哪个取值效果最好」的结论。
pub fn aggregate_insights(
    samples: &[(String, f64)],
    axes: &[XyzAxis],
    loras: &[XyzLoraRef],
    library: &[String],
) -> Vec<XyzAxisInsight> {
    let mut insights = Vec::new();
    for axis in axes {
        if !axis.enabled {
            continue;
        }
        let parsed: Vec<String> = parse_axis_values(
            &axis.values,
            &axis.field,
            if library.is_empty() {
                None
            } else {
                Some(library)
            },
        )
        .into_iter()
        .map(|value| value.as_string())
        .collect();
        if parsed.len() <= 1 {
            continue;
        }
        let axis_label = field_label(&axis.field, loras);
        let prefix = format!("{axis_label}=");
        let mut accumulator: Vec<(String, f64, usize)> = Vec::new();
        for (label, score) in samples {
            let Some(segment) = label.split(" / ").find(|part| part.starts_with(&prefix)) else {
                continue;
            };
            let value = segment[prefix.len()..].trim();
            if value.is_empty() {
                continue;
            }
            match accumulator
                .iter_mut()
                .find(|(existing, _, _)| existing == value)
            {
                Some(entry) => {
                    entry.1 += score;
                    entry.2 += 1;
                }
                None => accumulator.push((value.to_owned(), *score, 1)),
            }
        }
        if accumulator.is_empty() {
            continue;
        }
        let mut averages: Vec<XyzAverage> = accumulator
            .into_iter()
            .map(|(value, sum, count)| XyzAverage {
                value,
                average: sum / count as f64,
                count,
            })
            .collect();
        averages.sort_by(|a, b| {
            b.average
                .partial_cmp(&a.average)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let best = &averages[0];
        insights.push(XyzAxisInsight {
            field_label: axis_label,
            best_value: best.value.clone(),
            best_average: best.average,
            averages,
        });
    }
    insights
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: usize, height: usize, rgba: [u8; 4]) -> Vec<u8> {
        let mut data = Vec::with_capacity(width * height * 4);
        for _ in 0..width * height {
            data.extend_from_slice(&rgba);
        }
        data
    }

    #[test]
    fn metrics_for_solid_and_checkerboard() {
        let black = compute_metrics(&solid(8, 8, [0, 0, 0, 255]), 8, 8);
        assert_eq!(black.sharpness, 0.0);
        assert_eq!(black.dark_ratio, 1.0);
        assert_eq!(black.exposure, 0.0);
        assert_eq!(black.contrast, 0.0);
        assert_eq!(black.colorfulness, 0.0);

        let white = compute_metrics(&solid(8, 8, [255, 255, 255, 255]), 8, 8);
        assert_eq!(white.bright_ratio, 1.0);
        assert_eq!(white.exposure, 0.0);

        let mut checker = Vec::with_capacity(8 * 8 * 4);
        for y in 0..8 {
            for x in 0..8 {
                let v = if (x + y) % 2 == 0 { 64 } else { 192 };
                checker.extend_from_slice(&[v, v, v, 255]);
            }
        }
        let metrics = compute_metrics(&checker, 8, 8);
        assert!(metrics.sharpness > 0.0);
        assert!(metrics.contrast > 0.0);
        assert_eq!(metrics.exposure, 1.0);
    }

    #[test]
    fn normalize_batch_weights_and_rounds() {
        let low = ImageMetrics {
            sharpness: 0.0,
            exposure: 0.0,
            contrast: 0.0,
            colorfulness: 0.0,
            dark_ratio: 0.0,
            bright_ratio: 0.0,
        };
        let high = ImageMetrics {
            sharpness: 10.0,
            exposure: 1.0,
            contrast: 1.0,
            colorfulness: 1.0,
            dark_ratio: 0.0,
            bright_ratio: 0.0,
        };
        let scores = normalize_batch(&[Some(low), Some(high), None], DEFAULT_SCORE_WEIGHTS);
        assert_eq!(scores[0], Some(0.0));
        assert_eq!(scores[1], Some(100.0));
        assert_eq!(scores[2], None);

        let same = normalize_batch(&[Some(low), Some(low)], DEFAULT_SCORE_WEIGHTS);
        assert_eq!(same, vec![Some(0.0), Some(0.0)]);
    }

    #[test]
    fn aggregate_insights_picks_best_value_per_axis() {
        let axes = vec![
            XyzAxis::new(true, "cfg", "5,7"),
            XyzAxis::new(false, "steps", "10,20"),
            XyzAxis::new(true, "seed", "1"),
        ];
        let samples = vec![
            ("CFG=5 / Seed=1".to_owned(), 40.0),
            ("CFG=7 / Seed=1".to_owned(), 80.0),
            ("CFG=5 / Seed=2".to_owned(), 60.0),
        ];
        let insights = aggregate_insights(&samples, &axes, &[], &[]);
        assert_eq!(insights.len(), 1);
        assert_eq!(insights[0].field_label, "CFG");
        assert_eq!(insights[0].best_value, "7");
        assert_eq!(insights[0].best_average, 80.0);
        assert_eq!(insights[0].averages.len(), 2);
        assert_eq!(insights[0].averages[0].value, "7");
        assert_eq!(insights[0].averages[1].value, "5");
        assert_eq!(insights[0].averages[1].average, 50.0);
        assert_eq!(insights[0].averages[1].count, 2);
    }
}
