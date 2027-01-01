//! ResolutionSelector 共享控件（宽高比 / 百万像素 / 倍数 + 输出尺寸提示）。
//!
//! 所有生成页签用这三个字段替代旧的宽/高输入；`width`/`height` 始终由
//! `ResolutionParams::size()` 派生并同步回参数结构，保证持久化与旧接口兼容。

use egui::Ui;
use xyz_core::resolution::{
    canonical_aspect_ratio, compute_size, ratio_label_zh, size_table, ASPECT_RATIOS,
    MAX_MEGAPIXELS, MAX_MULTIPLE, MIN_MEGAPIXELS, MIN_MULTIPLE,
};
use xyz_core::workflow::BaseGenerationParams;
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{field, float_input, muted_label, select};

fn ensure(base: &mut BaseGenerationParams) {
    if base.resolution.is_none() {
        base.ensure_resolution();
    }
}

/// 宽高比下拉（选项后附带当前百万像素/倍数下的输出尺寸）。
pub fn aspect_ratio_field(
    ui: &mut Ui,
    theme: &Theme,
    base: &mut BaseGenerationParams,
    id_salt: &str,
    width: f32,
) -> bool {
    ensure(base);
    let mut changed = false;
    let Some(resolution) = base.resolution.as_ref().map(|r| r.normalized()) else {
        return changed;
    };
    field(ui, theme, "宽高比", |ui| {
        let mut selected = resolution.aspect_ratio.clone();
        let labels: Vec<String> = ASPECT_RATIOS
            .iter()
            .map(|(label, _, _)| {
                if width < 120.0 {
                    ratio_label_zh(label)
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .to_owned()
                } else if width < 150.0 {
                    ratio_label_zh(label).to_owned()
                } else {
                    let (w, h) = compute_size(label, resolution.megapixels, resolution.multiple)
                        .unwrap_or((0, 0));
                    format!("{} · {w}×{h}", ratio_label_zh(label))
                }
            })
            .collect();
        let opts: Vec<(String, &str)> = ASPECT_RATIOS
            .iter()
            .zip(labels.iter())
            .map(|((label, _, _), text)| ((*label).to_owned(), text.as_str()))
            .collect();
        if select(ui, theme, id_salt, &mut selected, &opts, width) {
            if let Some(next) = base.resolution.as_mut() {
                next.aspect_ratio = selected;
                next.normalize();
            }
            base.sync_resolution_size();
            changed = true;
        }
    });
    changed
}

/// 百万像素输入（0.10–16.00，步进 0.01）。
pub fn megapixels_field(
    ui: &mut Ui,
    theme: &Theme,
    base: &mut BaseGenerationParams,
    width: f32,
) -> bool {
    ensure(base);
    let mut changed = false;
    let Some(resolution) = base.resolution.as_ref().map(|r| r.normalized()) else {
        return changed;
    };
    let mut megapixels = resolution.megapixels;
    field(ui, theme, "百万像素", |ui| {
        let response = float_input(
            ui,
            theme,
            &mut megapixels,
            MIN_MEGAPIXELS..=MAX_MEGAPIXELS,
            0.01,
            2,
            width,
        )
        .on_hover_text("目标总像素 0.10–16.00 MP（步进 0.01）；1.00 MP ≈ 1024×1024（1:1）");
        if response.changed() {
            if let Some(next) = base.resolution.as_mut() {
                next.megapixels = megapixels;
                next.normalize();
            }
            base.sync_resolution_size();
            changed = true;
        }
    });
    changed
}

/// 倍数下拉（8–128，步进 4）。
pub fn multiple_field(
    ui: &mut Ui,
    theme: &Theme,
    base: &mut BaseGenerationParams,
    id_salt: &str,
    width: f32,
) -> bool {
    ensure(base);
    let mut changed = false;
    let Some(resolution) = base.resolution.as_ref().map(|r| r.normalized()) else {
        return changed;
    };
    field(ui, theme, "倍数", |ui| {
        let values: Vec<i64> = (MIN_MULTIPLE..=MAX_MULTIPLE).step_by(4).collect();
        let labels: Vec<String> = values
            .iter()
            .map(|m| {
                if *m == 16 && width >= 140.0 {
                    "16（默认）".to_owned()
                } else {
                    m.to_string()
                }
            })
            .collect();
        let opts: Vec<(String, &str)> = values
            .iter()
            .zip(labels.iter())
            .map(|(m, text)| (m.to_string(), text.as_str()))
            .collect();
        let mut selected = resolution.multiple.to_string();
        if select(ui, theme, id_salt, &mut selected, &opts, width) {
            if let Ok(multiple) = selected.parse::<i64>() {
                if let Some(next) = base.resolution.as_mut() {
                    next.multiple = multiple;
                    next.normalize();
                }
                base.sync_resolution_size();
                changed = true;
            }
        }
    });
    changed
}

/// 输出尺寸提示行：显示派生宽高，悬停展开当前百万像素下的 8 档尺寸表。
pub fn resolution_hint(ui: &mut Ui, theme: &Theme, base: &BaseGenerationParams, available: bool) {
    if !available {
        ui.label(
            egui::RichText::new(
                "本机 ComfyUI 缺少 ResolutionSelector 节点，提交时会按当前尺寸回退旧宽高路径（建议更新 ComfyUI 后重启）",
            )
            .font(fonts::regular(12.0))
            .color(theme.warning()),
        );
        return;
    }
    let Some(resolution) = base.resolution.as_ref().map(|r| r.normalized()) else {
        let (w, h) = base.resolved_size();
        muted_label(ui, theme, &format!("输出尺寸：{w} × {h}"));
        return;
    };
    let (w, h) = resolution.size();
    let text = format!(
        "输出尺寸：{w} × {h}（{:.2} MP · 倍数 {}）",
        resolution.megapixels, resolution.multiple
    );
    let table = size_table(resolution.megapixels, resolution.multiple)
        .into_iter()
        .map(|(label, tw, th)| format!("{label} → {tw}×{th}"))
        .collect::<Vec<_>>()
        .join("\n");
    ui.label(
        egui::RichText::new(text)
            .font(fonts::regular(12.0))
            .color(theme.muted()),
    )
    .on_hover_text(format!(
        "由 ComfyUI ResolutionSelector 节点计算（8 档比例，倍数 8–128 步进 4）\n当前百万像素下的各比例尺寸：\n{table}"
    ));
}

/// 直接设置宽高比（保留当前百万像素与倍数；画幅快捷按钮用）。
pub fn set_aspect_ratio(base: &mut BaseGenerationParams, aspect_ratio: &str) -> bool {
    ensure(base);
    let normalized = canonical_aspect_ratio(aspect_ratio);
    let Some(resolution) = base.resolution.as_mut() else {
        return false;
    };
    if resolution.aspect_ratio == normalized {
        return false;
    }
    resolution.aspect_ratio = normalized;
    resolution.normalize();
    base.sync_resolution_size();
    true
}

/// 宽高互换（同步派生尺寸；1:1 / 21:9 无对应竖版时保持原样并返回 false）。
pub fn flip_resolution(base: &mut BaseGenerationParams) -> bool {
    ensure(base);
    let Some(resolution) = base.resolution.as_ref() else {
        return false;
    };
    let flipped = resolution.flipped();
    if flipped == *resolution {
        return false;
    }
    base.resolution = Some(flipped);
    base.sync_resolution_size();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use xyz_core::resolution::{ResolutionParams, RATIO_PHOTO_V};

    #[test]
    fn flip_syncs_base_size() {
        let mut base = BaseGenerationParams {
            width: 1024,
            height: 1360,
            ..BaseGenerationParams::default()
        };
        assert!(base.ensure_resolution());
        assert_eq!(
            base.resolution.as_ref().unwrap().aspect_ratio,
            "3:4 (Portrait Standard)"
        );
        assert_eq!((base.width, base.height), (1024, 1360));

        assert!(flip_resolution(&mut base));
        assert_eq!(
            base.resolution.as_ref().unwrap().aspect_ratio,
            "4:3 (Standard)"
        );
        assert_eq!((base.width, base.height), (1360, 1024));

        base.resolution = Some(ResolutionParams::new(RATIO_PHOTO_V, 1.0, 16));
        base.sync_resolution_size();
        assert_eq!((base.width, base.height), (832, 1248));

        base.resolution = Some(ResolutionParams::new("3:2 (Photo)", 1.0, 8));
        base.sync_resolution_size();
        assert_eq!((base.width, base.height), (1256, 840));
    }

    #[test]
    fn fields_do_not_report_changed_on_lazy_resolution_init() {
        let ctx = egui::Context::default();
        let theme = Theme::from_definition(&xyz_ui::theme::create_default_library().themes[0]);
        let mut base = BaseGenerationParams::default();
        assert!(base.resolution.is_none());
        let mut changed = [false; 3];
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            changed[0] = aspect_ratio_field(ui, &theme, &mut base, "t-ratio", 200.0);
            changed[1] = megapixels_field(ui, &theme, &mut base, 200.0);
            changed[2] = multiple_field(ui, &theme, &mut base, "t-multiple", 200.0);
        });
        output.textures_delta.clear();
        assert!(base.resolution.is_some());
        assert_eq!(changed, [false, false, false]);
    }
}
