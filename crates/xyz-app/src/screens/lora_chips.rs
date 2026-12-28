//! LoRA 卡片式选择器（对齐 `LoraChips.tsx` + `.lora-selection-card` 样式）与「简易 LoRA 管理器」弹窗。
//!
//! 卡片：100px 高，左 97×97 预览（封面裁剪 + 圆角），右侧名称 / 启用复选 / 移除按钮 / 强度滑杆 / 数值框；
//! 悬停显示拖拽手柄（GripVertical）可重排；点击预览打开 LoRA 详情（全局弹窗）。

use egui::{
    Align, Align2, Color32, Context, CornerRadius, Id, Layout, Rect, Sense, Stroke, StrokeKind, Ui,
    Vec2,
};
use xyz_core::lora_manager::{
    get_item_nsfw_level, get_media_nsfw_level, get_nsfw_level_name, is_video_path,
    lora_syntax_name, normalize_preview, pick_card_preview_media, should_blur_nsfw_level, LoraItem,
};
use xyz_core::workflow::LoraSelection;
use xyz_ui::fonts;
use xyz_ui::widgets::{
    button, button_sized, modal, modal_actions, muted_label, rounded_image, rounded_rect,
    text_input, ButtonKind, ButtonSize, UiCtx,
};

use crate::state::AppState;

/// 「简易 LoRA 管理器」弹窗状态（目标面板 + 搜索词）。
#[derive(Default)]
pub struct SimpleLoraState {
    pub target: Option<String>,
    pub query: String,
}

#[derive(Default)]
pub struct LoraChipsOutcome {
    pub changed: bool,
    pub detail: Option<LoraSelection>,
}

fn cover_uv(image: Vec2, rect: Vec2) -> (f32, f32, f32, f32) {
    if image.x <= 0.0 || image.y <= 0.0 || rect.x <= 0.0 || rect.y <= 0.0 {
        return (0.0, 0.0, 1.0, 1.0);
    }
    let img_aspect = image.x / image.y;
    let rect_aspect = rect.x / rect.y;
    if img_aspect > rect_aspect {
        let frac = (rect_aspect / img_aspect).clamp(0.0, 1.0);
        let u0 = (1.0 - frac) / 2.0;
        (u0, 0.0, u0 + frac, 1.0)
    } else {
        let frac = (img_aspect / rect_aspect).clamp(0.0, 1.0);
        (0.0, 0.0, 1.0, frac)
    }
}

fn find_lora_item<'a>(state: &'a AppState, lora: &LoraSelection) -> Option<&'a LoraItem> {
    let items = &state.lora_tab.result.items;
    if let Some(hash) = lora.sha256.as_deref().filter(|h| !h.is_empty()) {
        if let Some(item) = items.iter().find(|item| {
            item.sha256
                .as_deref()
                .is_some_and(|h| h.eq_ignore_ascii_case(hash))
        }) {
            return Some(item);
        }
    }
    if let Some(path) = lora.file_path.as_deref().filter(|p| !p.is_empty()) {
        if let Some(item) = items.iter().find(|item| item.file_path == path) {
            return Some(item);
        }
    }
    items
        .iter()
        .find(|item| lora_syntax_name(item) == lora.name || item.model_name == lora.name)
}

fn selection_preview_src(state: &AppState, lora: &LoraSelection) -> Option<String> {
    if let Some(url) = lora.preview_url.as_deref().filter(|v| !v.is_empty()) {
        let src = normalize_preview("/comfy", Some(url));
        if !src.is_empty() {
            return Some(src);
        }
    }
    let item = find_lora_item(state, lora)?;
    let local = state.lora_local_files(item);
    let preview = pick_card_preview_media(item, &local);
    let raw = preview
        .path
        .as_deref()
        .filter(|v| !v.is_empty())
        .or_else(|| preview.url.as_deref().filter(|v| !v.is_empty()))?;
    let src = normalize_preview("/comfy", Some(raw));
    if src.is_empty() {
        None
    } else {
        Some(src)
    }
}

/// 从 LoRA 选择项打开详情弹窗（对齐 TS `handleOpenLoraDetail`：列表里能找到就用原条目，
/// 否则用选择项构造一个伪 `LoraItem`）。
pub fn open_selection_detail(state: &mut AppState, ctx: &Context, lora: &LoraSelection) {
    if let Some(item) = find_lora_item(state, lora).cloned() {
        state.lora_open_detail(ctx, item);
        return;
    }
    let file_name = lora
        .name
        .rsplit('/')
        .next()
        .unwrap_or(&lora.name)
        .to_owned();
    let item = LoraItem {
        file_path: lora.file_path.clone().unwrap_or_else(|| lora.name.clone()),
        file_name: file_name.clone(),
        model_name: lora
            .display_name
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or(file_name),
        preview_url: lora.preview_url.clone(),
        sha256: lora.sha256.clone(),
        ..Default::default()
    };
    state.lora_open_detail(ctx, item);
}

/// 绘制 LoRA 卡片网格；返回是否修改了列表以及是否点击了预览（打开详情）。
pub fn lora_chips(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    loras: &mut Vec<LoraSelection>,
) -> LoraChipsOutcome {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let mut outcome = LoraChipsOutcome::default();
    if loras.is_empty() {
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), Sense::hover());
        let painter = ui.painter().clone();
        rounded_rect(&painter, rect, 7, theme.surface_alt(), None);
        let stroke = Stroke::new(1.0, theme.border_strong());
        let pts = [
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
            rect.left_top(),
        ];
        painter.extend(egui::Shape::dashed_line(&pts, stroke, 5.0, 4.0));
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "未选择 LoRA",
            fonts::regular(13.0),
            theme.muted(),
        );
        ui.add_space(14.0);
        return outcome;
    }
    let gap = 12.0;
    let avail = ui.available_width();
    let cols = (((avail + gap) / (300.0 + gap)).floor() as usize).max(1);
    let card_w = ((avail - gap * (cols - 1) as f32) / cols as f32).max(200.0);
    let card_h = 100.0;
    let rows = loras.len().div_ceil(cols);
    let total_h = rows as f32 * card_h + rows.saturating_sub(1) as f32 * gap;
    let (area, _) = ui.allocate_exact_size(Vec2::new(avail, total_h), Sense::hover());
    let origin = area.min;
    let rect_at = |index: usize| -> Rect {
        let col = index % cols;
        let row = index / cols;
        Rect::from_min_size(
            origin + Vec2::new(col as f32 * (card_w + gap), row as f32 * (card_h + gap)),
            Vec2::new(card_w, card_h),
        )
    };
    let drag_id = Id::unique("lora-chips-drag");
    let mut dragging: Option<usize> = ui.memory(|m| m.data.get_temp::<usize>(drag_id));
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let primary_down = ui.input(|i| i.pointer.primary_down());
    if dragging.is_some() && !primary_down {
        dragging = None;
        ui.memory_mut(|m| m.data.remove::<usize>(drag_id));
    }
    let settings = state.lora_settings();
    let mut remove: Option<usize> = None;
    for (index, lora) in loras.iter_mut().enumerate() {
        let rect = rect_at(index);
        let hovered = ui.rect_contains_pointer(rect);
        let active = lora.active;
        let painter = ui.painter().clone();
        let fill = if hovered {
            theme.surface_hover()
        } else {
            theme.surface_alt()
        };
        let border = if hovered {
            theme.accent()
        } else {
            theme.border()
        };
        rounded_rect(&painter, rect, 10, fill, None);
        let preview = Rect::from_min_size(rect.min + Vec2::splat(1.5), Vec2::new(97.0, 97.0));
        let left_round = CornerRadius {
            nw: 8,
            ne: 0,
            sw: 8,
            se: 0,
        };
        painter.rect_filled(preview, left_round, theme.surface());
        let src = selection_preview_src(state, lora);
        let item = find_lora_item(state, lora).cloned();
        let fallback_level = item
            .as_ref()
            .map(|it| get_item_nsfw_level(it, None))
            .unwrap_or(0);
        let level = item
            .as_ref()
            .map(|it| {
                let local = state.lora_local_files(it);
                let media = pick_card_preview_media(it, &local);
                get_media_nsfw_level(&media, fallback_level)
            })
            .unwrap_or(fallback_level);
        let blur = should_blur_nsfw_level(level, Some(&settings));
        let revealed = src.as_deref().is_some_and(|s| state.lora_is_revealed(s));
        let is_blurred = blur && !revealed;
        let is_video = src.as_deref().is_some_and(is_video_path);
        if let Some(src) = src.as_deref() {
            if !src.is_empty() && ui.clip_rect().expand(240.0).intersects(rect) {
                state.ensure_image(&ctx, src);
            }
        }
        let mut show_clicked = false;
        if is_blurred {
            painter.rect_filled(preview, left_round, Color32::from_rgb(22, 24, 30));
            painter.text(
                egui::pos2(preview.center().x, preview.center().y - 12.0),
                Align2::CENTER_CENTER,
                format!("NSFW {}", get_nsfw_level_name(level)),
                fonts::bold(10.0),
                theme.text(),
            );
            let show_rect = Rect::from_center_size(
                egui::pos2(preview.center().x, preview.center().y + 12.0),
                Vec2::new(44.0, 20.0),
            );
            let show_resp = ui.interact(
                show_rect,
                Id::unique(("lora-chip-show", index)),
                Sense::click(),
            );
            rounded_rect(
                &painter,
                show_rect,
                5,
                if show_resp.hovered() {
                    theme.accent_hover()
                } else {
                    theme.accent()
                },
                None,
            );
            painter.text(
                show_rect.center(),
                Align2::CENTER_CENTER,
                "Show",
                fonts::bold(10.0),
                theme.white(),
            );
            if show_resp.clicked() {
                show_clicked = true;
            }
        } else if is_video {
            cx.icon(
                ui,
                "Film",
                Rect::from_center_size(preview.center(), Vec2::splat(24.0)),
                theme.muted(),
            );
        } else if let Some(src) = src.as_deref() {
            if let Some((tex_id, size)) = state
                .textures
                .get(src)
                .map(|texture| (texture.id(), texture.resolution_vec2()))
            {
                let (u0, v0, u1, v1) = cover_uv(size, preview.size());
                let tint = if active {
                    Color32::WHITE
                } else {
                    Color32::from_white_alpha(128)
                };
                rounded_image(
                    &painter,
                    tex_id,
                    preview,
                    left_round,
                    Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1)),
                    tint,
                );
            } else {
                cx.icon(
                    ui,
                    "Layers",
                    Rect::from_center_size(preview.center(), Vec2::splat(24.0)),
                    theme.muted(),
                );
            }
        } else {
            cx.icon(
                ui,
                "Layers",
                Rect::from_center_size(preview.center(), Vec2::splat(24.0)),
                theme.muted(),
            );
        }
        painter.line_segment(
            [preview.right_top(), preview.right_bottom()],
            Stroke::new(1.0, theme.border()),
        );
        painter.rect_stroke(
            rect,
            CornerRadius::same(10),
            Stroke::new(1.5, border),
            StrokeKind::Inside,
        );
        let info = Rect::from_min_max(
            egui::pos2(preview.right() + 1.0, rect.top() + 1.5),
            egui::pos2(rect.right() - 1.5, rect.bottom() - 1.5),
        );
        let pad_x = 14.0;
        let header_top = info.top() + 10.0;
        let remove_rect = Rect::from_min_size(
            egui::pos2(info.right() - pad_x - 24.0, header_top),
            Vec2::splat(24.0),
        );
        let check_rect = Rect::from_min_size(
            egui::pos2(remove_rect.left() - 6.0 - 16.0, header_top + 4.0),
            Vec2::splat(16.0),
        );
        let name_w = (check_rect.left() - 8.0 - (info.left() + pad_x)).max(20.0);
        let name = lora
            .display_name
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if !lora.name.is_empty() {
                    lora.name.clone()
                } else {
                    lora.file_path
                        .as_deref()
                        .and_then(|p| p.rsplit(['\\', '/']).next())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("（未命名 LoRA）")
                        .to_owned()
                }
            });
        let name = xyz_ui::widgets::ellipsize(ui, &name, fonts::bold(13.0), name_w);
        painter.text(
            egui::pos2(info.left() + pad_x, header_top + 12.0),
            Align2::LEFT_CENTER,
            name,
            fonts::bold(13.0),
            if active { theme.text() } else { theme.muted() },
        );
        let check_resp = ui.interact(
            check_rect,
            Id::unique(("lora-chip-active", index)),
            Sense::click(),
        );
        rounded_rect(
            &painter,
            check_rect,
            3,
            if active {
                theme.accent()
            } else {
                theme.surface()
            },
            Some(Stroke::new(
                1.2,
                if active {
                    theme.accent()
                } else if check_resp.hovered() {
                    theme.border_strong()
                } else {
                    theme.border()
                },
            )),
        );
        if active {
            cx.icon(ui, "Check", check_rect.shrink(2.5), Color32::WHITE);
        }
        let remove_resp = ui.interact(
            remove_rect,
            Id::unique(("lora-chip-remove", index)),
            Sense::click(),
        );
        rounded_rect(
            &painter,
            remove_rect,
            6,
            if remove_resp.hovered() {
                theme.danger()
            } else {
                theme.surface_hover()
            },
            Some(Stroke::new(
                1.0,
                if remove_resp.hovered() {
                    theme.danger()
                } else {
                    theme.border()
                },
            )),
        );
        cx.icon(
            ui,
            "X",
            remove_rect.shrink(5.0),
            if remove_resp.hovered() {
                theme.white()
            } else {
                theme.muted()
            },
        );
        let controls_bottom = info.bottom() - 10.0;
        let num_rect = Rect::from_min_size(
            egui::pos2(info.right() - pad_x - 48.0, controls_bottom - 22.0),
            Vec2::new(48.0, 22.0),
        );
        let slider_rect = Rect::from_min_max(
            egui::pos2(info.left() + pad_x, controls_bottom - 22.0),
            egui::pos2(num_rect.left() - 10.0, controls_bottom),
        );
        let track = Rect::from_min_size(
            egui::pos2(slider_rect.left(), slider_rect.center().y - 2.0),
            Vec2::new(slider_rect.width(), 4.0),
        );
        let slider_resp = ui.interact(
            slider_rect,
            Id::unique(("lora-chip-slider", index)),
            Sense::click_and_drag(),
        );
        if (slider_resp.dragged() || slider_resp.clicked())
            && slider_resp.interact_pointer_pos().is_some()
        {
            if let Some(pos) = slider_resp.interact_pointer_pos() {
                let t = ((pos.x - track.left()) / track.width().max(1.0)).clamp(0.0, 1.0);
                let v = (-2.0 + t * 4.0) as f64;
                let strength = ((v * 20.0).round() / 20.0).clamp(-2.0, 2.0);
                if (strength - lora.strength).abs() > 1e-9 {
                    lora.strength = strength;
                    lora.clip_strength = strength;
                    outcome.changed = true;
                }
            }
        }
        rounded_rect(&painter, track, 2, theme.border_strong(), None);
        let t = ((lora.strength + 2.0) / 4.0).clamp(0.0, 1.0) as f32;
        let fill_w = track.width() * t;
        if fill_w > 0.5 {
            let fill = Rect::from_min_size(track.min, Vec2::new(fill_w, 4.0));
            rounded_rect(
                &painter,
                fill,
                2,
                if lora.strength >= 0.0 {
                    theme.accent()
                } else {
                    theme.danger()
                },
                None,
            );
        }
        let thumb = egui::pos2(track.left() + fill_w, track.center().y);
        painter.circle_filled(thumb, 5.0, theme.surface());
        painter.circle_stroke(thumb, 5.0, Stroke::new(1.0, theme.border_strong()));
        rounded_rect(
            &painter,
            num_rect,
            4,
            theme.surface_alt(),
            Some(Stroke::new(1.0, theme.border())),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(num_rect.shrink2(Vec2::new(2.0, 1.0)))
                .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
        );
        {
            let visuals = child.visuals_mut();
            visuals.override_text_color = Some(theme.accent());
            visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
            visuals.widgets.hovered.bg_fill = Color32::TRANSPARENT;
            visuals.widgets.active.bg_fill = Color32::TRANSPARENT;
            visuals.widgets.inactive.bg_stroke = Stroke::NONE;
            visuals.widgets.hovered.bg_stroke = Stroke::NONE;
            visuals.widgets.active.bg_stroke = Stroke::NONE;
            visuals.extreme_bg_color = theme.surface_alt();
            visuals.selection.bg_fill = theme.accent_soft();
        }
        let mut num = lora.strength;
        let num_resp = child.add(
            egui::DragValue::new(&mut num)
                .range(-10.0..=10.0)
                .speed(0.05)
                .fixed_decimals(2)
                .update_while_editing(false),
        );
        if num_resp.changed() && (num - lora.strength).abs() > 1e-9 {
            lora.strength = num;
            lora.clip_strength = num;
            outcome.changed = true;
        }
        let handle_rect =
            Rect::from_min_size(rect.min + Vec2::new(7.5, 7.5), Vec2::new(20.0, 20.0));
        let pointer_in_handle = pointer.is_some_and(|p| handle_rect.contains(p));
        let preview_resp = ui.interact(
            preview,
            Id::unique(("lora-chip-preview", index)),
            Sense::click(),
        );
        if preview_resp.clicked() && !pointer_in_handle && !is_blurred && dragging.is_none() {
            outcome.detail = Some(lora.clone());
        }
        if show_clicked {
            if let Some(src) = src.as_deref() {
                state.lora_toggle_reveal(src);
            }
        }
        if check_resp.clicked() {
            lora.active = !lora.active;
            outcome.changed = true;
        }
        if remove_resp.clicked() {
            remove = Some(index);
        }
        if hovered || dragging == Some(index) {
            let handle_resp = ui.interact(
                handle_rect,
                Id::unique(("lora-chip-handle", index)),
                Sense::drag(),
            );
            rounded_rect(
                &painter,
                handle_rect,
                4,
                theme.surface(),
                Some(Stroke::new(1.0, theme.border())),
            );
            cx.icon(ui, "GripVertical", handle_rect.shrink(4.0), theme.muted());
            if handle_resp.drag_started() {
                dragging = Some(index);
                ui.memory_mut(|m| m.data.insert_temp(drag_id, index));
            }
        }
    }
    if let Some(from) = dragging {
        if primary_down {
            if let Some(pos) = pointer {
                for target in 0..loras.len() {
                    if target != from && rect_at(target).contains(pos) {
                        loras.swap(from, target);
                        ui.memory_mut(|m| m.data.insert_temp(drag_id, target));
                        outcome.changed = true;
                        break;
                    }
                }
            }
        } else {
            ui.memory_mut(|m| m.data.remove::<usize>(drag_id));
        }
    }
    if let Some(index) = remove {
        if index < loras.len() {
            loras.remove(index);
            outcome.changed = true;
        }
    }
    ui.add_space(20.0);
    outcome
}

/// 「简易 LoRA 管理器」弹窗（对齐 TS `simpleLoraTarget` → `LoraManagerPanel isSimple`）：
/// 搜索 + 列表 + 「添加」按钮；插入后关闭并 toast。
pub fn simple_lora_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    let Some(target) = state.simple_lora.target.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let label = crate::screens::lora::lora_target_label(&target);
    let title = format!("简易 LoRA 管理器 · 添加到「{label}」");
    let mut close = false;
    let mut insert: Option<LoraItem> = None;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("simple-lora-modal"),
        &title,
        720.0,
        |ui, cx| {
            if !state.lora_tab.loaded_once && !state.lora_tab.loading {
                state.lora_refresh(ctx);
            }
            let mut query = state.simple_lora.query.clone();
            if text_input(ui, &theme, &mut query, "搜索 LoRA", ui.available_width()).changed() {
                state.simple_lora.query = query;
            }
            let q = state.simple_lora.query.trim().to_lowercase();
            ui.add_space(4.0);
            if state.lora_tab.loading && state.lora_tab.result.items.is_empty() {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(14.0));
                    muted_label(ui, &theme, "正在加载 LoRA 列表…");
                });
            }
            let items: Vec<LoraItem> = state
                .lora_tab
                .result
                .items
                .iter()
                .filter(|item| {
                    q.is_empty()
                        || item.model_name.to_lowercase().contains(&q)
                        || item.file_name.to_lowercase().contains(&q)
                })
                .cloned()
                .collect();
            if items.is_empty() && !state.lora_tab.loading {
                muted_label(ui, &theme, "没有匹配的 LoRA");
            }
            egui::ScrollArea::vertical()
                .id_salt("simple-lora-scroll")
                .max_height(360.0)
                .show(ui, |ui| {
                    for item in &items {
                        ui.horizontal(|ui| {
                            let label = if item.model_name.is_empty() {
                                item.file_name.clone()
                            } else {
                                item.model_name.clone()
                            };
                            let shown =
                                xyz_ui::widgets::ellipsize(ui, &label, fonts::regular(12.5), 480.0);
                            ui.label(
                                egui::RichText::new(shown)
                                    .font(fonts::regular(12.5))
                                    .color(theme.text()),
                            )
                            .on_hover_text(&item.file_path);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Primary,
                                    ButtonSize::Sm,
                                    "添加",
                                    None,
                                    true,
                                )
                                .clicked()
                                {
                                    insert = Some(item.clone());
                                }
                            });
                        });
                    }
                });
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked() {
                    close = true;
                }
            });
        },
    );
    if let Some(item) = insert {
        state.lora_insert(ctx, &item, &target, 1.0);
        state.simple_lora.target = None;
    }
    if close || outcome.closed || !outcome.open {
        state.simple_lora.target = None;
    }
}
