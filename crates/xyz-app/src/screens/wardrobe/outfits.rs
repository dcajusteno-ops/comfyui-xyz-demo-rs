//! 全局服装库（`WardrobeOutfitLibrary.tsx`）。

use egui::{Align, Layout, Rect, Sense, Stroke, Ui, Vec2};
use xyz_core::wardrobe::levels::field_by_key;
use xyz_core::wardrobe::outfit_library::{library_categories, library_items};
use xyz_core::wardrobe::WardrobeData;
use xyz_ui::fonts;
use xyz_ui::widgets::{
    button_sized, checkbox, muted_label, rounded_image, rounded_rect, select, text_input,
    ButtonKind, ButtonSize, UiCtx,
};

use crate::screens::wardrobe::WardrobeState;
use crate::state::AppState;

type PoolPatch = Box<dyn FnOnce(&mut xyz_core::wardrobe::outfit_library::OutfitPoolState)>;

pub fn outfit_library(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) -> bool {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let api = state.api.clone();
    let tx = state.tx.clone();
    let mut changed = false;
    let mut toggle_active: Option<String> = None;
    let mut set_override: Option<(String, String)> = None;
    let mut set_scene_override: Option<bool> = None;
    let mut pool_patch: Option<PoolPatch> = None;
    let mut set_thumbs: Option<bool> = None;

    {
        let WardrobeState {
            data,
            ui: wui,
            outfit_cat,
            outfit_query,
            outfit_show_fine,
            outfit_thumb_ids,
            thumbs,
            pending_thumbs,
            failed_thumbs,
            ..
        } = &mut state.wardrobe;
        let Some(data) = data.as_ref() else {
            return false;
        };
        let categories = library_categories(data);
        let items = library_items(data);
        let active = wui.outfit_library.active.clone();
        let active_item = items.iter().find(|item| item.id == active);
        let cat = outfit_cat.clone();
        let query = outfit_query.trim().to_lowercase();
        let filtered: Vec<&xyz_core::wardrobe::OutfitSet> = items
            .iter()
            .filter(|item| {
                if cat != "all" && item.cat != cat {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                item.zh.to_lowercase().contains(&query)
                    || item.id.to_lowercase().contains(&query)
                    || item.note.to_lowercase().contains(&query)
                    || item.tags.iter().any(|t| t.to_lowercase().contains(&query))
            })
            .collect();

        // 状态条
        let frame = egui::Frame::new()
            .fill(if active_item.is_some() {
                theme.accent_soft()
            } else {
                theme.surface_alt()
            })
            .stroke(Stroke::new(
                1.0,
                if active_item.is_some() {
                    theme.accent()
                } else {
                    theme.border()
                },
            ))
            .corner_radius(9)
            .inner_margin(egui::Margin::symmetric(12, 8));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                cx.icon(ui, "Shirt", icon_rect, theme.accent());
                ui.vertical(|ui| {
                    let title = active_item
                        .map(|item| {
                            if item.zh.is_empty() {
                                item.id.clone()
                            } else {
                                item.zh.clone()
                            }
                        })
                        .unwrap_or_else(|| "未启用服装库".to_owned());
                    ui.label(
                        egui::RichText::new(title)
                            .font(fonts::bold(13.0))
                            .color(theme.text()),
                    );
                    ui.label(
                        egui::RichText::new(if active_item.is_some() {
                            "当前启用 · 已接管服装字段，抽到的衣服只出这一套"
                        } else {
                            "服装走随机 / 角色预设；点下方卡片即可启用一套"
                        })
                        .font(fonts::regular(11.0))
                        .color(theme.muted()),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("{} 套", items.len()))
                            .font(fonts::regular(11.0))
                            .color(theme.muted()),
                    );
                    if let Some(item) = active_item {
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Secondary,
                            ButtonSize::Sm,
                            "✕ 关闭",
                            None,
                            true,
                        )
                        .clicked()
                        {
                            toggle_active = Some(item.id.clone());
                        }
                    }
                });
            });
        });
        ui.add_space(6.0);

        // 分类
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            if xyz_ui::widgets::pill(ui, &theme, "全部", cat == "all").clicked() {
                *outfit_cat = "all".to_owned();
                changed = true;
            }
            for c in categories {
                let resp =
                    xyz_ui::widgets::pill(ui, &theme, &c.zh, cat == c.id).on_hover_text(&c.desc);
                if resp.clicked() {
                    *outfit_cat = c.id.clone();
                    changed = true;
                }
            }
        });

        // 微调面板
        if *outfit_show_fine {
            let frame = egui::Frame::new()
                .fill(theme.surface_alt())
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(8)
                .inner_margin(egui::Margin::symmetric(10, 8));
            frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 6.0);
                    let sock_opts = option_list(data, "socks");
                    let sock_pairs: Vec<(String, &str)> = sock_opts
                        .iter()
                        .map(|(v, l)| (v.clone(), l.as_str()))
                        .collect();
                    let mut socks = wui.outfit_library.overrides.socks.clone();
                    ui.label(
                        egui::RichText::new("丝袜")
                            .font(fonts::regular(11.0))
                            .color(theme.muted()),
                    );
                    if select(ui, &theme, "wd-lib-socks", &mut socks, &sock_pairs, 180.0) {
                        set_override = Some(("socks".to_owned(), socks));
                    }
                    let shoe_opts = option_list(data, "shoes");
                    let shoe_pairs: Vec<(String, &str)> = shoe_opts
                        .iter()
                        .map(|(v, l)| (v.clone(), l.as_str()))
                        .collect();
                    let mut shoes = wui.outfit_library.overrides.shoes.clone();
                    ui.label(
                        egui::RichText::new("鞋子")
                            .font(fonts::regular(11.0))
                            .color(theme.muted()),
                    );
                    if select(ui, &theme, "wd-lib-shoes", &mut shoes, &shoe_pairs, 180.0) {
                        set_override = Some(("shoes".to_owned(), shoes));
                    }
                    let mut scene_override = wui.outfit_library.scene_override;
                    if checkbox(ui, &theme, &mut scene_override, "覆盖场景推荐服装")
                        .on_hover_text("打开后服装库会压过场景里写死的推荐服装")
                        .changed()
                    {
                        set_scene_override = Some(scene_override);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(10.0, 6.0);
                    let mut pool_enabled = wui.outfit_library.pool.enabled;
                    if checkbox(ui, &theme, &mut pool_enabled, "服装池随机")
                        .on_hover_text(
                            "按池随机：只从勾选的分类 / 档位里抽一套（测试时定 seed 可复现）",
                        )
                        .changed()
                    {
                        pool_patch = Some(Box::new(move |pool| pool.enabled = pool_enabled));
                    }
                    ui.label(
                        egui::RichText::new("最高档")
                            .font(fonts::regular(11.0))
                            .color(theme.muted()),
                    );
                    let mut max_level = wui.outfit_library.pool.max_level.to_string();
                    let opts: Vec<(String, &str)> = vec![
                        ("0".to_owned(), "全档"),
                        ("1".to_owned(), "L1"),
                        ("2".to_owned(), "L2"),
                        ("3".to_owned(), "L3"),
                        ("4".to_owned(), "L4"),
                    ];
                    if select(ui, &theme, "wd-lib-max-level", &mut max_level, &opts, 90.0) {
                        if let Ok(value) = max_level.parse::<i64>() {
                            pool_patch = Some(Box::new(move |pool| pool.max_level = value));
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                    for c in categories {
                        let on = wui.outfit_library.pool.cats.iter().any(|x| x == &c.id);
                        let resp =
                            xyz_ui::widgets::pill(ui, &theme, &c.zh, on).on_hover_text(if on {
                                "点一下移出池"
                            } else {
                                "点一下加入池"
                            });
                        if resp.clicked() {
                            let id = c.id.clone();
                            let adding = !on;
                            pool_patch = Some(Box::new(move |pool| {
                                if adding {
                                    if !pool.cats.contains(&id) {
                                        pool.cats.push(id);
                                    }
                                } else {
                                    pool.cats.retain(|x| x != &id);
                                }
                            }));
                        }
                    }
                });
                if wui.outfit_library.pool.enabled {
                    let last_item = items.iter().find(|item| item.id == wui.outfit_library.last);
                    let cats_label = if wui.outfit_library.pool.cats.is_empty() {
                        "全部类别".to_owned()
                    } else {
                        format!("{} 类", wui.outfit_library.pool.cats.len())
                    };
                    let last = last_item
                        .map(|item| {
                            format!(
                                " · 上次抽到「{}」",
                                if item.zh.is_empty() {
                                    item.id.clone()
                                } else {
                                    item.zh.clone()
                                }
                            )
                        })
                        .unwrap_or_default();
                    muted_label(
                        ui,
                        &theme,
                        &format!(
                            "{cats_label} · ≤ L{}{last}",
                            wui.outfit_library.pool.max_level
                        ),
                    );
                }
                muted_label(ui, &theme, "优先级：角色预设 › 服装库 › 随机");
            });
        }

        // 工具条
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            let mut q = outfit_query.clone();
            if text_input(ui, &theme, &mut q, "搜服装（名称 / 标签 / 备注）", 220.0).changed()
            {
                *outfit_query = q;
                changed = true;
            }
            let hint = if active_item.is_some() {
                format!("{} / {} 套", filtered.len(), items.len())
            } else {
                format!("{} / {} 套 · 点卡片启用", filtered.len(), items.len())
            };
            muted_label(ui, &theme, &hint);
            let mut show_thumbs = wui.ui.show_outfit_thumbs;
            if checkbox(ui, &theme, &mut show_thumbs, "预览图")
                .on_hover_text("在卡片里展示服装预览图（v6.21；缺图的条目不展示）")
                .changed()
            {
                set_thumbs = Some(show_thumbs);
            }
            let has_fine = !wui.outfit_library.overrides.socks.is_empty()
                || !wui.outfit_library.overrides.shoes.is_empty()
                || wui.outfit_library.scene_override;
            let fine_label = if has_fine {
                "微调 · 已设"
            } else {
                "微调"
            };
            if button_sized(
                ui,
                cx,
                if *outfit_show_fine || has_fine {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                },
                ButtonSize::Sm,
                fine_label,
                Some("SlidersHorizontal"),
                true,
            )
            .on_hover_text("丝袜 / 鞋子覆盖、是否压过场景推荐服装")
            .clicked()
            {
                *outfit_show_fine = !*outfit_show_fine;
                changed = true;
            }
        });
        ui.add_space(4.0);

        // 卡片列表（`.wd-outfit-lib-list`：minmax(300px, 1fr) 网格，内部滚动）
        let show_thumbs = wui.ui.show_outfit_thumbs;
        let gap = 8.0;
        egui::ScrollArea::vertical()
            .id_salt("wd-outfits-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if filtered.is_empty() {
                    ui.horizontal(|ui| {
                        muted_label(ui, &theme, "没有匹配的服装");
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Ghost,
                            ButtonSize::Sm,
                            "清除筛选",
                            None,
                            true,
                        )
                        .clicked()
                        {
                            *outfit_query = String::new();
                            *outfit_cat = "all".to_owned();
                            changed = true;
                        }
                    });
                }
                let inner_w = ui.available_width() - 4.0;
                let min_w = 300.0;
                let cols = (((inner_w + gap) / (min_w + gap)).floor() as usize).max(1);
                let card_w = ((inner_w - gap * (cols - 1) as f32) / cols as f32).max(180.0);
                let mut index = 0;
                while index < filtered.len() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for _ in 0..cols {
                            if index >= filtered.len() {
                                break;
                            }
                            let item = filtered[index];
                            index += 1;
                            let on = item.id == active;
                            let has_thumb = show_thumbs && outfit_thumb_ids.contains(&item.id);
                            let inner_w = card_w - 16.0;
                            let est_scale = (inner_w / 247.0_f32).min(150.0 / 440.0);
                            let est_h = 440.0 * est_scale;
                            let card_h = if has_thumb { 104.0 + est_h } else { 92.0 };
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                            let painter = ui.painter().clone();
                            let visible = ui.clip_rect().expand(240.0).intersects(rect);
                            rounded_rect(
                                &painter,
                                rect,
                                8,
                                if on {
                                    theme.accent_soft()
                                } else {
                                    theme.surface_alt()
                                },
                                Some(Stroke::new(
                                    1.0,
                                    if on {
                                        theme.accent()
                                    } else if resp.hovered() {
                                        theme.border_strong()
                                    } else {
                                        theme.border()
                                    },
                                )),
                            );
                            let mut y = rect.top() + 8.0;
                            let title = if item.zh.is_empty() {
                                item.id.clone()
                            } else {
                                item.zh.clone()
                            };
                            let title_shown = xyz_ui::widgets::ellipsize(
                                ui,
                                &title,
                                fonts::bold(12.5),
                                card_w - 96.0,
                            );
                            painter.text(
                                egui::pos2(rect.left() + 8.0, y + 9.0),
                                egui::Align2::LEFT_CENTER,
                                title_shown,
                                fonts::bold(12.5),
                                theme.text(),
                            );
                            let level_label = match item.level.unwrap_or(0) {
                                0 => "全档".to_owned(),
                                n => format!("L{n}"),
                            };
                            let lv_w =
                                xyz_ui::widgets::text_width(ui, &level_label, fonts::regular(10.0))
                                    + 10.0;
                            let lv_rect = Rect::from_min_size(
                                egui::pos2(rect.right() - 8.0 - lv_w, y + 1.0),
                                Vec2::new(lv_w, 16.0),
                            );
                            rounded_rect(&painter, lv_rect, 4, theme.accent_soft(), None);
                            painter.text(
                                lv_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                &level_label,
                                fonts::regular(10.0),
                                theme.accent(),
                            );
                            y += 22.0;
                            let cat_zh = categories
                                .iter()
                                .find(|c| c.id == item.cat)
                                .map(|c| c.zh.clone())
                                .unwrap_or_else(|| item.cat.clone());
                            let mut meta = cat_zh;
                            if on {
                                meta.push_str(" · 已启用");
                            }
                            painter.text(
                                egui::pos2(rect.left() + 8.0, y + 6.0),
                                egui::Align2::LEFT_CENTER,
                                meta,
                                fonts::regular(10.5),
                                if on { theme.accent() } else { theme.muted() },
                            );
                            y += 18.0;
                            if has_thumb {
                                let shot_rect = Rect::from_min_size(
                                    egui::pos2(rect.left() + 8.0, y + 4.0),
                                    Vec2::new(inner_w, est_h),
                                );
                                rounded_rect(&painter, shot_rect, 6, theme.surface_alt(), None);
                                let url = format!("/data/wardrobe/outfit-thumbs/{}.webp", item.id);
                                let tex = if visible {
                                    crate::screens::wardrobe::wardrobe_thumb_for(
                                        &ctx,
                                        &api,
                                        &tx,
                                        thumbs,
                                        pending_thumbs,
                                        failed_thumbs,
                                        &url,
                                    )
                                } else {
                                    None
                                };
                                if let Some(tex) = tex {
                                    let size = tex.resolution_vec2();
                                    let scale = (inner_w / size.x).min(150.0 / size.y);
                                    let img_rect = Rect::from_center_size(
                                        shot_rect.center(),
                                        Vec2::new(size.x * scale, size.y * scale),
                                    );
                                    rounded_image(
                                        &painter,
                                        tex.id(),
                                        img_rect,
                                        egui::CornerRadius::same(6),
                                        Rect::from_min_max(
                                            egui::pos2(0.0, 0.0),
                                            egui::pos2(1.0, 1.0),
                                        ),
                                        egui::Color32::WHITE,
                                    );
                                } else {
                                    rounded_rect(
                                        &painter,
                                        shot_rect,
                                        6,
                                        theme.surface_hover(),
                                        None,
                                    );
                                }
                                y += est_h + 8.0;
                            }
                            let tags: Vec<String> = item.tags.iter().take(4).cloned().collect();
                            let tags_text = if tags.is_empty() {
                                "没有标签（只闭麦服装字段）".to_owned()
                            } else {
                                tags.join(", ")
                            };
                            let shown = xyz_ui::widgets::ellipsize(
                                ui,
                                &tags_text,
                                fonts::regular(10.5),
                                card_w - 16.0,
                            );
                            painter.text(
                                egui::pos2(rect.left() + 8.0, y + 8.0),
                                egui::Align2::LEFT_CENTER,
                                shown,
                                fonts::regular(10.5),
                                theme.muted(),
                            );
                            if !item.note.is_empty() {
                                let note = xyz_ui::widgets::ellipsize(
                                    ui,
                                    &item.note,
                                    fonts::regular(10.0),
                                    card_w - 16.0,
                                );
                                painter.text(
                                    egui::pos2(rect.left() + 8.0, rect.bottom() - 10.0),
                                    egui::Align2::LEFT_CENTER,
                                    note,
                                    fonts::regular(10.0),
                                    theme.muted(),
                                );
                            }
                            if resp
                                .on_hover_text(if on {
                                    "点击取消启用"
                                } else {
                                    "点击启用这一套"
                                })
                                .clicked()
                            {
                                toggle_active = Some(item.id.clone());
                            }
                        }
                    });
                }
            });
    }

    if let Some(id) = toggle_active {
        state.wardrobe_toggle_library_active(&id);
    }
    if let Some((field, value)) = set_override {
        state.wardrobe_set_library_override(&field, &value);
    }
    if let Some(value) = set_scene_override {
        state.wardrobe_set_library_scene_override(value);
    }
    if let Some(patch) = pool_patch {
        state.wardrobe_set_library_pool(patch);
    }
    if let Some(value) = set_thumbs {
        state.wardrobe_set_outfit_thumbs_visible(value);
    }
    changed
}

fn option_list(data: &WardrobeData, field_key: &str) -> Vec<(String, String)> {
    let mut out = vec![(String::new(), "跟随套装".to_owned())];
    if let Some((_, field)) = field_by_key(data, field_key) {
        for (zh, en) in &field.opts {
            let label = if zh.is_empty() || zh == en {
                en.clone()
            } else {
                format!("{zh}｜{en}")
            };
            out.push((en.clone(), label));
        }
    }
    out
}
