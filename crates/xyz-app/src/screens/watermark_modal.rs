//! 文字水印弹窗（灯箱入口，手动对单张图操作，对齐 TS `WatermarkModal.tsx`）。

use egui::{Align, Color32, Context, Layout, Rect, Sense, Stroke, Ui, Vec2};
use xyz_core::watermark::{
    format_hex_color, parse_hex_color, position_label, WatermarkParams, TILE_POSITION,
    WATERMARK_POSITIONS,
};
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button_sized, button_sized_w, checkbox, modal, rounded_rect, slider_compact, text_input,
    ButtonKind, ButtonSize, UiCtx,
};

use crate::state::AppState;

const PREVIEW_MAX: f32 = 560.0;
const SIDE_W: f32 = 300.0;

pub fn show(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    if state.watermark_modal.is_none() {
        return;
    }
    let screen = ctx.content_rect();
    let width = (screen.width() * 0.9).clamp(560.0, 1100.0);
    let body_h = (screen.height() * 0.92 - 130.0).clamp(320.0, 720.0);
    let mut params = state.watermark_params.clone();
    let mut auto = state.watermark_auto;
    let mut changed = false;
    let mut close = false;
    let mut download = false;

    let (outcome, _) = modal(
        ctx,
        cx,
        egui::Id::unique("watermark-modal"),
        "文字水印",
        width,
        |ui, cx| {
            let inner_w = ui.available_width();
            let left_w = (inner_w - SIDE_W - 16.0).max(200.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let (preview_rect, _) =
                    ui.allocate_exact_size(Vec2::new(left_w, body_h), Sense::hover());
                let painter = ui.painter().clone();
                rounded_rect(
                    &painter,
                    preview_rect,
                    8,
                    theme.surface_alt(),
                    Some(Stroke::new(1.0, theme.border())),
                );
                if let Some(modal) = state.watermark_modal.as_ref() {
                    if let Some(tex) = &modal.preview {
                        let size = tex.resolution_vec2();
                        let scale = (PREVIEW_MAX / size.x)
                            .min(PREVIEW_MAX / size.y)
                            .min(1.0)
                            .min((preview_rect.width() - 16.0) / size.x.max(1.0))
                            .min((preview_rect.height() - 16.0) / size.y.max(1.0));
                        let dest = Rect::from_center_size(preview_rect.center(), size * scale);
                        painter.image(
                            tex.id(),
                            dest,
                            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else if modal.loading {
                        painter.text(
                            preview_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "加载中…",
                            fonts::regular(13.0),
                            theme.muted(),
                        );
                    } else if let Some(err) = &modal.error {
                        painter.text(
                            preview_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            err,
                            fonts::regular(13.0),
                            theme.danger(),
                        );
                    }
                }

                let right_rect = Rect::from_min_size(
                    egui::pos2(ui.cursor().min.x, ui.cursor().min.y),
                    Vec2::new(SIDE_W, body_h),
                );
                let mut body = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(right_rect)
                        .layout(Layout::top_down(Align::LEFT)),
                );
                egui::ScrollArea::vertical()
                    .id_salt("watermark-modal-params")
                    .auto_shrink([false, false])
                    .show(&mut body, |ui| {
                        ui.set_width(SIDE_W);
                        ui.spacing_mut().item_spacing.y = 10.0;
                        field_label(ui, &theme, "水印文字");
                        if text_input(ui, &theme, &mut params.text, "输入水印内容", SIDE_W).changed()
                        {
                            changed = true;
                        }
                        field_label(ui, &theme, &format!("字号（{}px）", params.font_size.round()));
                        let mut font_size = params.font_size as f32;
                        if slider_compact(ui, &theme, &mut font_size, 6.0..=300.0, SIDE_W).changed() {
                            params.font_size = font_size.round() as f64;
                            changed = true;
                        }
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("颜色")
                                    .font(fonts::regular(13.0))
                                    .color(theme.muted()),
                            );
                            let mut rgb = parse_hex_color(&params.color);
                            if ui.color_edit_button_srgb(&mut rgb).changed() {
                                params.color = format_hex_color(rgb);
                                changed = true;
                            }
                            ui.label(
                                egui::RichText::new(params.color.to_uppercase())
                                    .font(fonts::mono(12.0))
                                    .color(theme.muted()),
                            );
                        });
                        field_label(
                            ui,
                            &theme,
                            &format!("不透明度（{}%）", params.opacity.round()),
                        );
                        let mut opacity = params.opacity as f32;
                        if slider_compact(ui, &theme, &mut opacity, 1.0..=100.0, SIDE_W).changed() {
                            params.opacity = opacity.round() as f64;
                            changed = true;
                        }
                        field_label(ui, &theme, "位置");
                        let gap = 4.0;
                        let cell_w = (SIDE_W - gap * 2.0) / 3.0;
                        for row in 0..3 {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for col in 0..3 {
                                    let position = WATERMARK_POSITIONS[row * 3 + col];
                                    let active = params.position == position;
                                    if button_sized_w(
                                        ui,
                                        cx,
                                        if active {
                                            ButtonKind::Primary
                                        } else {
                                            ButtonKind::Secondary
                                        },
                                        ButtonSize::Sm,
                                        position_label(position),
                                        None,
                                        true,
                                        cell_w,
                                    )
                                    .clicked()
                                    {
                                        params.position = position.to_owned();
                                        changed = true;
                                    }
                                }
                            });
                        }
                        if button_sized_w(
                            ui,
                            cx,
                            if params.position == TILE_POSITION {
                                ButtonKind::Primary
                            } else {
                                ButtonKind::Secondary
                            },
                            ButtonSize::Sm,
                            "平铺整图",
                            None,
                            true,
                            SIDE_W,
                        )
                        .on_hover_text("沿旋转方向铺满整张图（防盗图）；建议配 -30° 旋转 + 低不透明度")
                        .clicked()
                        {
                            params.position = TILE_POSITION.to_owned();
                            changed = true;
                        }
                        field_label(ui, &theme, &format!("边距（{}px）", params.margin.round()));
                        let mut margin = params.margin as f32;
                        if slider_compact(ui, &theme, &mut margin, 0.0..=300.0, SIDE_W).changed() {
                            params.margin = margin.round() as f64;
                            changed = true;
                        }
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("旋转（{}°）", params.rotation.round()))
                                    .font(fonts::regular(13.0))
                                    .color(theme.muted()),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    "归零",
                                    Some("RotateCcw"),
                                    true,
                                )
                                .clicked()
                                {
                                    params.rotation = 0.0;
                                    changed = true;
                                }
                            });
                        });
                        let mut rotation = params.rotation as f32;
                        if slider_compact(ui, &theme, &mut rotation, -90.0..=90.0, SIDE_W).changed()
                        {
                            params.rotation = rotation.round() as f64;
                            changed = true;
                        }
                        if checkbox(
                            ui,
                            &theme,
                            &mut auto,
                            "生成时烙进图片（工作流合成）",
                        )
                        .changed()
                        {
                            state.watermark_auto = auto;
                            state.persist(
                                crate::state::KEY_WATERMARK_AUTO,
                                serde_json::Value::Bool(auto),
                            );
                        }
                        ui.label(
                            egui::RichText::new(
                                "开启后水印直接合成进 ComfyUI 出图文件（含落盘原图），与文字特效同机制；需保持 ComfyUI 在线，调整参数后约 1 秒自动上传水印层。关闭或烙入失败时回退为仅前端叠加。",
                            )
                            .font(fonts::regular(12.0))
                            .color(theme.muted()),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let close_w = 64.0;
                            let dl_w = (SIDE_W - close_w - 8.0).max(120.0);
                            let ready = state
                                .watermark_modal
                                .as_ref()
                                .is_some_and(|m| m.base.is_some());
                            if button_sized_w(
                                ui,
                                cx,
                                ButtonKind::Primary,
                                ButtonSize::Sm,
                                "下载 PNG",
                                Some("Download"),
                                ready,
                                dl_w,
                            )
                            .clicked()
                            {
                                download = true;
                            }
                            if button_sized_w(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "关闭",
                                None,
                                true,
                                close_w,
                            )
                            .clicked()
                            {
                                close = true;
                            }
                        });
                    });
            });
        },
    );
    if outcome.closed {
        close = true;
    }
    if changed {
        state.watermark_params = params.clone();
        state.persist(
            crate::state::KEY_WATERMARK_PARAMS,
            serde_json::to_value(&params).unwrap_or(serde_json::Value::Null),
        );
    }
    if download {
        match download_watermarked(state, &state.watermark_params.clone()) {
            Ok(()) => {
                let now = ctx.input(|i| i.time);
                state.push_toast(
                    xyz_ui::widgets::ToastKind::Success,
                    "水印图已导出",
                    String::new(),
                    now,
                );
            }
            Err(err) => {
                let now = ctx.input(|i| i.time);
                state.push_toast(
                    xyz_ui::widgets::ToastKind::Error,
                    "水印图导出失败",
                    err,
                    now,
                );
            }
        }
    }
    if close {
        state.close_watermark_modal();
    }
}

fn field_label(ui: &mut Ui, theme: &Theme, text: &str) {
    ui.label(
        egui::RichText::new(text)
            .font(fonts::regular(13.0))
            .color(theme.muted()),
    );
}

fn default_download_name(source: &str) -> String {
    let filename = source
        .split("filename=")
        .nth(1)
        .and_then(|rest| rest.split('&').next())
        .map(percent_decode)
        .filter(|name| !name.is_empty());
    match filename {
        Some(name) => {
            let stem = name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(&name);
            format!("{stem}-水印.png")
        }
        None => format!(
            "watermark-{}.png",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ),
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&value[i + 1..i + 3], 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn download_watermarked(state: &AppState, params: &WatermarkParams) -> Result<(), String> {
    let modal = state
        .watermark_modal
        .as_ref()
        .ok_or_else(|| "水印弹窗未打开".to_owned())?;
    let base = modal
        .base
        .as_ref()
        .ok_or_else(|| "图片尚未加载完成".to_owned())?;
    let image = crate::watermark::apply_watermark_to_color_image(base, params)?;
    let [w, h] = image.resolution();
    let mut rgba = Vec::with_capacity(w * h * 4);
    for pixel in image.pixels() {
        let [r, g, b, a] = pixel.to_srgba_unmultiplied();
        rgba.extend_from_slice(&[r, g, b, a]);
    }
    let png = crate::watermark::encode_png(w as u32, h as u32, rgba)?;
    let name = default_download_name(&modal.source);
    if let Some(path) = rfd::FileDialog::new()
        .add_filter("PNG 图片", &["png"])
        .set_file_name(name)
        .save_file()
    {
        std::fs::write(path, png).map_err(|err| err.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_name_uses_filename_param() {
        assert_eq!(
            default_download_name("/comfy/api/view?filename=ComfyUI_00009_.png&type=output"),
            "ComfyUI_00009_-水印.png"
        );
        assert!(default_download_name("http://example.com/a.png").starts_with("watermark-"));
    }

    #[test]
    fn percent_decode_handles_utf8() {
        assert_eq!(percent_decode("a%20b.png"), "a b.png");
    }
}
