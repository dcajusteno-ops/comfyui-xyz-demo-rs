//! 图片灯箱（对齐 TS `ImageLightbox.tsx`）：缩放 / 平移 / 水印入口 / 复制地址 / 下载 / 关闭。

use egui::{Color32, Context, Id, Order, Rect, Sense, Stroke, Vec2};
use xyz_ui::fonts;
use xyz_ui::widgets::{rounded_rect, UiCtx};

use crate::state::AppState;

const TOOLBAR_BTN: f32 = 32.0;

pub fn show(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, path: &str) -> bool {
    let theme = cx.theme.clone();
    let overlay_key = if state.watermark_overlay_active() {
        Some(state.watermark_overlay_key(path))
    } else {
        None
    };
    if overlay_key.is_some() {
        state.ensure_watermarked_image(ctx, path);
    } else {
        state.ensure_image(ctx, path);
    }
    let display_key = overlay_key.unwrap_or_else(|| path.to_owned());
    let can_watermark = path.starts_with("/comfy/api/view");
    let mut close = false;
    let mut open_watermark = false;
    let mut copy_url = false;
    let mut download = false;

    egui::Area::new(Id::unique("lightbox"))
        .order(Order::Foreground)
        .fixed_pos(egui::pos2(0.0, 0.0))
        .show(ctx, |ui| {
            let screen = ctx.content_rect();
            ui.set_min_size(screen.size());
            let painter = ui.painter().clone();
            painter.rect_filled(
                screen,
                egui::CornerRadius::ZERO,
                Color32::from_black_alpha(200),
            );

            let last_path: Option<String> =
                ui.memory(|m| m.data.get_temp(Id::unique("lightbox-path")));
            if last_path.as_deref() != Some(path) {
                ui.memory_mut(|m| {
                    m.data
                        .insert_temp(Id::unique("lightbox-path"), path.to_owned());
                    m.data.insert_temp(Id::unique("lightbox-zoom"), 1.0f32);
                    m.data
                        .insert_temp(Id::unique("lightbox-offset"), Vec2::ZERO);
                });
            }
            let mut zoom: f32 = ui
                .memory(|m| m.data.get_temp(Id::unique("lightbox-zoom")))
                .unwrap_or(1.0);
            let mut offset: Vec2 = ui
                .memory(|m| m.data.get_temp(Id::unique("lightbox-offset")))
                .unwrap_or(Vec2::ZERO);
            let (plus, minus, zero, esc) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals),
                    i.key_pressed(egui::Key::Minus),
                    i.key_pressed(egui::Key::Num0),
                    i.key_pressed(egui::Key::Escape),
                )
            });
            if plus {
                zoom = (zoom * 1.15).min(8.0);
            }
            if minus {
                zoom = (zoom / 1.15).max(0.25);
                if zoom <= 1.0 {
                    offset = Vec2::ZERO;
                }
            }
            if zero {
                zoom = 1.0;
                offset = Vec2::ZERO;
            }
            if esc {
                close = true;
            }

            let content = Rect::from_center_size(
                screen.center(),
                Vec2::new(screen.width() * 0.96, screen.height() * 0.92),
            );
            // 注意交互层级：egui 中后注册的同层 interact 会优先截获点击。
            // 顺序必须是 backdrop（最底）→ media（中间）→ toolbar（最顶），
            // 否则 backdrop 会吞掉工具栏按钮点击和图片拖动/双击。
            let backdrop = ui.interact(screen, Id::unique("lightbox-backdrop"), Sense::click());
            rounded_rect(
                &painter,
                content,
                12,
                theme.surface_solid(),
                Some(Stroke::new(1.0, theme.border())),
            );
            let media = content.shrink(14.0);
            let matte = if theme.is_dark() {
                Color32::from_rgb(15, 17, 23)
            } else {
                Color32::from_rgb(232, 230, 226)
            };
            rounded_rect(&painter, media, 8, matte, None);

            // 计算工具栏矩形（先算几何，用于排除鼠标滚轮/缩放冲突）
            let mut items: Vec<(&str, &str)> = vec![
                ("ZoomIn", "放大 (+)"),
                ("ZoomOut", "缩小 (-)"),
                ("RefreshCw", "重置 (0 / 双击)"),
            ];
            let mut divider_after = vec![3usize];
            if can_watermark {
                items.push(("Stamp", "添加文字水印"));
            }
            items.push(("Copy", "复制图片地址"));
            items.push(("Download", "下载图片"));
            divider_after.push(items.len());
            items.push(("X", "关闭 (Esc)"));
            let gap = 4.0;
            let divider_w = 9.0;
            let pad = 6.0;
            let pct_w = 54.0;
            let mut inner_w = pct_w + gap;
            for (i, _) in items.iter().enumerate() {
                if i > 0 {
                    inner_w += if divider_after.contains(&i) {
                        divider_w
                    } else {
                        gap
                    };
                }
                inner_w += TOOLBAR_BTN;
            }
            let toolbar_w = inner_w + pad * 2.0;
            let toolbar_h = TOOLBAR_BTN + pad * 2.0;
            let toolbar = Rect::from_min_size(
                egui::pos2(content.right() - 16.0 - toolbar_w, content.top() + 16.0),
                Vec2::new(toolbar_w, toolbar_h),
            );

            let pointer_pos = ui.input(|i| i.pointer.hover_pos());
            let over_media = pointer_pos.is_some_and(|p| media.contains(p) && !toolbar.contains(p));
            let old_zoom = zoom;
            let mut zoom_anchor = media.center();
            if over_media {
                let (scroll_y, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
                if (pinch - 1.0).abs() > 0.001 {
                    zoom = (zoom * pinch).clamp(0.25, 8.0);
                    if let Some(p) = pointer_pos {
                        zoom_anchor = p;
                    }
                } else if scroll_y.abs() > 0.1 {
                    let factor = scroll_zoom_factor(scroll_y);
                    zoom = (zoom * factor).clamp(0.25, 8.0);
                    if let Some(p) = pointer_pos {
                        zoom_anchor = p;
                    }
                }
            }
            if (zoom - old_zoom).abs() > 0.0001 && old_zoom > 0.0 {
                let ratio = zoom / old_zoom;
                let rel = zoom_anchor - media.center();
                offset = rel - (rel - offset) * ratio;
            }
            let media_resp =
                ui.interact(media, Id::unique("lightbox-media"), Sense::click_and_drag());
            if media_resp.double_clicked() {
                if (zoom - 1.0).abs() < 0.05 {
                    let anchor = media_resp
                        .interact_pointer_pos()
                        .unwrap_or_else(|| media.center());
                    let rel = anchor - media.center();
                    zoom = 2.0;
                    offset = -rel;
                } else {
                    zoom = 1.0;
                    offset = Vec2::ZERO;
                }
            }
            if zoom > 1.0 && media_resp.dragged() {
                offset += media_resp.drag_delta();
            }
            if zoom <= 1.0 {
                offset = Vec2::ZERO;
            }
            let tex_info = state
                .textures
                .get(&display_key)
                .map(|tex| (tex.id(), tex.resolution_vec2()))
                .or_else(|| {
                    if display_key == path {
                        None
                    } else {
                        state
                            .textures
                            .get(path)
                            .map(|tex| (tex.id(), tex.resolution_vec2()))
                    }
                });
            if let Some((tex_id, size)) = tex_info {
                let fit = ((media.width() * 0.94) / size.x.max(1.0))
                    .min((media.height() * 0.94) / size.y.max(1.0))
                    .min(1.0);
                let scale = fit * zoom;
                let img_size = size * scale;
                let max_ox = ((img_size.x - media.width()).max(0.0) * 0.5) + 48.0;
                let max_oy = ((img_size.y - media.height()).max(0.0) * 0.5) + 48.0;
                if zoom > 1.0 {
                    offset.x = offset.x.clamp(-max_ox, max_ox);
                    offset.y = offset.y.clamp(-max_oy, max_oy);
                }
                let image_rect = Rect::from_center_size(media.center() + offset, img_size);
                let clipped = painter.with_clip_rect(media);
                clipped.rect_filled(
                    image_rect.expand(2.0),
                    egui::CornerRadius::same(8),
                    Color32::from_black_alpha(70),
                );
                // 棋盘格仅绘制在图片区域内（透明 PNG 可见，又不干扰整个视口背景）
                let checker_a = if theme.is_dark() {
                    Color32::from_rgb(42, 45, 54)
                } else {
                    Color32::from_rgb(245, 245, 245)
                };
                let checker_b = if theme.is_dark() {
                    Color32::from_rgb(56, 60, 70)
                } else {
                    Color32::from_rgb(218, 218, 218)
                };
                let img_clip = painter.with_clip_rect(image_rect.intersect(media));
                img_clip.rect_filled(image_rect, egui::CornerRadius::ZERO, checker_a);
                let cell = 14.0;
                let mut row = 0;
                let mut y = image_rect.top();
                while y < image_rect.bottom() {
                    let mut col = 0;
                    let mut x = image_rect.left();
                    while x < image_rect.right() {
                        if (row + col) % 2 == 0 {
                            let r = Rect::from_min_max(
                                egui::pos2(x, y),
                                egui::pos2(
                                    (x + cell).min(image_rect.right()),
                                    (y + cell).min(image_rect.bottom()),
                                ),
                            );
                            img_clip.rect_filled(r, egui::CornerRadius::ZERO, checker_b);
                        }
                        x += cell;
                        col += 1;
                    }
                    y += cell;
                    row += 1;
                }
                clipped.image(
                    tex_id,
                    image_rect,
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                painter.text(
                    media.center(),
                    egui::Align2::CENTER_CENTER,
                    "加载中…",
                    fonts::regular(13.0),
                    theme.muted(),
                );
            }

            // 工具栏（最顶层交互）
            rounded_rect(
                &painter,
                toolbar,
                10,
                theme.surface_solid(),
                Some(Stroke::new(1.0, theme.border())),
            );
            let mut x = toolbar.left() + pad;
            let pct_rect = Rect::from_min_size(
                egui::pos2(x, toolbar.center().y - TOOLBAR_BTN / 2.0),
                Vec2::new(pct_w, TOOLBAR_BTN),
            );
            let pct_resp = ui
                .interact(pct_rect, Id::unique("lightbox-tool-pct"), Sense::click())
                .on_hover_text("点击重置为 100%");
            if pct_resp.hovered() {
                rounded_rect(&painter, pct_rect, 6, theme.surface_hover(), None);
            }
            painter.text(
                pct_rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("{}%", (zoom * 100.0).round() as i32),
                fonts::mono(11.5),
                theme.text(),
            );
            if pct_resp.clicked() {
                zoom = 1.0;
                offset = Vec2::ZERO;
            }
            x += pct_w + gap;
            for (i, (icon, tooltip)) in items.iter().enumerate() {
                if i > 0 {
                    if divider_after.contains(&i) {
                        let dx = x + (divider_w - 1.0) / 2.0;
                        painter.line_segment(
                            [
                                egui::pos2(dx, toolbar.center().y - 10.0),
                                egui::pos2(dx, toolbar.center().y + 10.0),
                            ],
                            Stroke::new(1.0, theme.border()),
                        );
                        x += divider_w;
                    } else {
                        x += gap;
                    }
                }
                let rect = Rect::from_min_size(
                    egui::pos2(x, toolbar.center().y - TOOLBAR_BTN / 2.0),
                    Vec2::splat(TOOLBAR_BTN),
                );
                let resp = ui.interact(rect, Id::unique(("lightbox-tool", *icon)), Sense::click());
                if resp.hovered() {
                    rounded_rect(
                        &painter,
                        rect,
                        6,
                        theme.surface_hover(),
                        Some(Stroke::new(1.0, theme.border())),
                    );
                }
                cx.icon(
                    ui,
                    icon,
                    Rect::from_center_size(rect.center(), Vec2::splat(18.0)),
                    if resp.hovered() {
                        theme.text()
                    } else {
                        theme.muted()
                    },
                );
                let resp = resp.on_hover_text(*tooltip);
                if resp.clicked() {
                    match *icon {
                        "ZoomIn" => zoom = (zoom * 1.15).min(8.0),
                        "ZoomOut" => {
                            zoom = (zoom / 1.15).max(0.25);
                            if zoom <= 1.0 {
                                offset = Vec2::ZERO;
                            }
                        }
                        "RefreshCw" => {
                            zoom = 1.0;
                            offset = Vec2::ZERO;
                        }
                        "Stamp" => open_watermark = true,
                        "Copy" => copy_url = true,
                        "Download" => download = true,
                        "X" => close = true,
                        _ => {}
                    }
                }
                x += TOOLBAR_BTN;
            }
            ui.memory_mut(|m| {
                m.data.insert_temp(Id::unique("lightbox-zoom"), zoom);
                m.data.insert_temp(Id::unique("lightbox-offset"), offset);
            });

            // 点击面板外（背景）关闭
            if backdrop.clicked()
                && !content.contains(backdrop.interact_pointer_pos().unwrap_or(screen.center()))
            {
                close = true;
            }
        });

    if copy_url {
        ctx.copy_text(path.to_owned());
    }
    if open_watermark {
        state.open_watermark_modal(ctx, path);
    }
    if download {
        download_image(ctx, state, path);
    }
    close
}

fn download_image(ctx: &Context, state: &mut AppState, path: &str) {
    let api = state.api.clone();
    let url = path.to_owned();
    let bytes = if url.starts_with("http://") || url.starts_with("https://") {
        api.get_url_status(&url, 20).and_then(|(status, bytes)| {
            if (200..300).contains(&status) {
                Ok(bytes)
            } else {
                Err(format!("HTTP {status}"))
            }
        })
    } else {
        api.get_bytes(&url)
    };
    let now = ctx.input(|i| i.time);
    match bytes {
        Ok(bytes) => {
            let name = download_name(&url);
            if let Some(target) = rfd::FileDialog::new()
                .add_filter("PNG 图片", &["png"])
                .set_file_name(name)
                .save_file()
            {
                match std::fs::write(&target, bytes) {
                    Ok(()) => state.push_toast(
                        xyz_ui::widgets::ToastKind::Success,
                        "图片已下载",
                        target.display().to_string(),
                        now,
                    ),
                    Err(err) => state.push_toast(
                        xyz_ui::widgets::ToastKind::Error,
                        "下载失败",
                        err.to_string(),
                        now,
                    ),
                }
            }
        }
        Err(err) => state.push_toast(xyz_ui::widgets::ToastKind::Error, "下载失败", err, now),
    }
}

/// 根据单帧滚轮增量计算缩放倍率（指数映射，跨帧拆分累加结果严格一致）。
/// Windows 单格滚轮 `smooth_scroll_delta.y` 合计约 50px → `exp(0.1) ≈ 1.105×`（约 +10.5%/格）。
fn scroll_zoom_factor(scroll_y: f32) -> f32 {
    let clamped = scroll_y.clamp(-120.0, 120.0);
    (clamped * 0.002).exp()
}

fn download_name(source: &str) -> String {
    let filename = source
        .split("filename=")
        .nth(1)
        .and_then(|rest| rest.split('&').next())
        .filter(|name| !name.is_empty());
    match filename {
        Some(name) => name.to_owned(),
        None => format!(
            "image-{}.png",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::scroll_zoom_factor;

    #[test]
    fn scroll_zoom_is_smooth_and_additive_across_frames() {
        let single = scroll_zoom_factor(50.0);
        let split = (0..5).fold(1.0_f32, |acc, _| acc * scroll_zoom_factor(10.0));
        assert!((single - split).abs() < 1e-5);
        assert!(single > 1.08 && single < 1.13);
        let down = scroll_zoom_factor(-50.0);
        assert!((single * down - 1.0).abs() < 1e-5);
        assert!(scroll_zoom_factor(500.0) < 1.3);
    }
}
