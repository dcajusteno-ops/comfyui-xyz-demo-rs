//! 角色库 + 服装预设弹窗（`WardrobeCharacterLibrary.tsx` / `WardrobeOutfitDialog.tsx`）。

use std::collections::HashSet;

use egui::{Align, Context, Id, Layout, Rect, Sense, Stroke, Ui, Vec2};
use xyz_core::wardrobe::characters::{outfit_rec, role_work_index, works_table};
use xyz_core::wardrobe::levels::field_by_key;
use xyz_core::wardrobe::outfit_triplet::OUTFIT_FIELDS;
use xyz_core::wardrobe::{Character, OutfitSet};
use xyz_ui::fonts;
use xyz_ui::widgets::{
    button, button_sized, checkbox, modal, modal_actions, muted_label, rounded_image, rounded_rect,
    select, text_area, text_input, ButtonKind, ButtonSize, UiCtx,
};

use crate::screens::wardrobe::{OutfitDialogState, WardrobeState};
use crate::state::AppState;

pub fn character_library(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) -> bool {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let api = state.api.clone();
    let tx = state.tx.clone();
    let mut changed = false;
    let mut open_outfit: Option<(String, String)> = None;
    let mut toggle_role: Option<String> = None;
    let mut toggle_fav: Option<String> = None;
    let mut toggle_work: Option<String> = None;

    {
        let WardrobeState {
            data,
            ui: wui,
            favorites,
            char_limit,
            char_filter_key,
            char_failed,
            thumbs,
            pending_thumbs,
            failed_thumbs,
            ..
        } = &mut state.wardrobe;
        let Some(data) = data.as_ref() else {
            return false;
        };
        let characters = &data.merged_characters;
        let works = works_table(data);
        let work_index = role_work_index(data);
        let fav_chars: HashSet<&String> = favorites.characters.iter().collect();
        let fav_works: HashSet<&String> = favorites.works.iter().collect();

        let query = wui.ui.char_query.trim().to_lowercase();
        let work_id = wui.ui.char_work.clone();
        let filter_key = format!(
            "{}|{}|{}|{}|{}",
            query, work_id, wui.ui.char_fav_only, wui.ui.char_sort, wui.ui.char_page_size
        );
        if *char_filter_key != filter_key {
            *char_filter_key = filter_key;
            *char_limit = wui.ui.char_page_size.max(1) as usize;
        }

        let mut filtered: Vec<&Character> = characters
            .iter()
            .filter(|c| {
                if wui.ui.char_fav_only && !fav_chars.contains(&c.tag) {
                    return false;
                }
                if !work_id.is_empty()
                    && work_index
                        .get(&c.trigger.trim().to_lowercase())
                        .map(String::as_str)
                        != Some(work_id.as_str())
                {
                    return false;
                }
                if query.is_empty() {
                    return true;
                }
                c.name.to_lowercase().contains(&query)
                    || c.tag.to_lowercase().contains(&query)
                    || c.zh.to_lowercase().contains(&query)
                    || c.trigger.to_lowercase().contains(&query)
            })
            .collect();
        if wui.ui.char_sort == "name" {
            filtered.sort_by(|a, b| {
                a.name
                    .to_lowercase()
                    .cmp(&b.name.to_lowercase())
                    .then_with(|| a.name.cmp(&b.name))
            });
        } else {
            filtered.sort_by_key(|c| std::cmp::Reverse(c.pop));
        }

        // 工具栏（`.wd-chars-toolbar`：粘顶条，surface-alt 底 + 下边框）
        let bar = egui::Frame::new()
            .fill(theme.surface_alt())
            .inner_margin(egui::Margin::symmetric(10, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    let mut q = wui.ui.char_query.clone();
                    if text_input(ui, &theme, &mut q, "搜角色（中文 / 英文 / tag）", 220.0)
                        .changed()
                    {
                        wui.ui.char_query = q;
                        changed = true;
                    }
                    let mut sorted_works: Vec<&xyz_core::wardrobe::Work> = works.iter().collect();
                    sorted_works.sort_by_key(|w| !fav_works.contains(&w.id));
                    let mut work_opts: Vec<(String, String)> =
                        vec![(String::new(), format!("全部作品（{}）", characters.len()))];
                    for w in &sorted_works {
                        let star = if fav_works.contains(&w.id) {
                            "★ "
                        } else {
                            ""
                        };
                        let label = if w.zh.is_empty() { &w.en } else { &w.zh };
                        work_opts.push((w.id.clone(), format!("{star}{label}（{}）", w.count)));
                    }
                    let pairs: Vec<(String, &str)> = work_opts
                        .iter()
                        .map(|(v, l)| (v.clone(), l.as_str()))
                        .collect();
                    let mut work = wui.ui.char_work.clone();
                    if select(ui, &theme, "wd-char-work", &mut work, &pairs, 200.0) {
                        wui.ui.char_work = work;
                        changed = true;
                    }
                    let current_work = works.iter().find(|w| w.id == wui.ui.char_work);
                    let is_fav_work = current_work
                        .map(|w| fav_works.contains(&w.id))
                        .unwrap_or(false);
                    if button_sized(
                        ui,
                        cx,
                        if is_fav_work {
                            ButtonKind::Primary
                        } else {
                            ButtonKind::Secondary
                        },
                        ButtonSize::Sm,
                        "",
                        Some("Star"),
                        current_work.is_some(),
                    )
                    .on_hover_text(if current_work.is_some() {
                        if is_fav_work {
                            "取消收藏该作品"
                        } else {
                            "收藏该作品"
                        }
                    } else {
                        "先选一个作品"
                    })
                    .clicked()
                    {
                        if let Some(w) = current_work {
                            toggle_work = Some(w.id.clone());
                        }
                    }
                    let mut fav_only = wui.ui.char_fav_only;
                    if checkbox(ui, &theme, &mut fav_only, "仅收藏").changed() {
                        wui.ui.char_fav_only = fav_only;
                        changed = true;
                    }
                    let mut sort = wui.ui.char_sort.clone();
                    if select(
                        ui,
                        &theme,
                        "wd-char-sort",
                        &mut sort,
                        &[("pop".to_owned(), "按人气"), ("name".to_owned(), "按名称")],
                        110.0,
                    ) {
                        wui.ui.char_sort = sort;
                        changed = true;
                    }
                });
            });
        let bar_rect = bar.response.rect;
        ui.painter().line_segment(
            [bar_rect.left_bottom(), bar_rect.right_bottom()],
            Stroke::new(1.0, theme.border()),
        );

        egui::ScrollArea::vertical()
            .id_salt("wd-chars-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !favorites.works.is_empty() {
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(10, 0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                ui.label(
                                    egui::RichText::new("收藏的作品")
                                        .font(fonts::regular(11.0))
                                        .color(theme.muted()),
                                );
                                for slug in favorites.works.iter().take(12) {
                                    let work = works.iter().find(|w| &w.id == slug);
                                    let label = work
                                        .map(|w| {
                                            if !w.zh.is_empty() {
                                                w.zh.clone()
                                            } else if !w.en.is_empty() {
                                                w.en.clone()
                                            } else {
                                                slug.clone()
                                            }
                                        })
                                        .unwrap_or_else(|| slug.clone());
                                    let active = wui.ui.char_work == *slug;
                                    let resp = xyz_ui::widgets::pill(
                                        ui,
                                        &theme,
                                        &format!("★ {label}"),
                                        active,
                                    )
                                    .on_hover_text("点击筛选该作品");
                                    if resp.clicked() {
                                        wui.ui.char_work =
                                            if active { String::new() } else { slug.clone() };
                                        changed = true;
                                    }
                                }
                            });
                        });
                    ui.add_space(8.0);
                }

                // 已选栏（`.wd-selected-bar`）
                let sel = egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                            ui.label(
                                egui::RichText::new(format!(
                                    "已选 {} / 8 位",
                                    wui.selected_roles.len()
                                ))
                                .font(fonts::regular(12.0))
                                .color(theme.text()),
                            );
                            for trigger in &wui.selected_roles {
                                let short =
                                    trigger.split(',').next().unwrap_or("").trim().to_owned();
                                if xyz_ui::widgets::pill(ui, &theme, &format!("{short} ✕"), false)
                                    .on_hover_text("移除")
                                    .clicked()
                                {
                                    toggle_role = Some(trigger.clone());
                                }
                            }
                            if !wui.selected_roles.is_empty() {
                                let label = "清除已选";
                                let w =
                                    xyz_ui::widgets::text_width(ui, label, fonts::regular(12.0))
                                        + 8.0;
                                let (rect, resp) =
                                    ui.allocate_exact_size(Vec2::new(w, 20.0), Sense::click());
                                ui.painter().text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    label,
                                    fonts::regular(12.0),
                                    if resp.hovered() {
                                        theme.accent()
                                    } else {
                                        theme.muted()
                                    },
                                );
                                if resp.clicked() {
                                    wui.selected_roles.clear();
                                    changed = true;
                                }
                            }
                        });
                    });
                let sel_rect = sel.response.rect;
                ui.painter().line_segment(
                    [sel_rect.left_bottom(), sel_rect.right_bottom()],
                    Stroke::new(1.0, theme.border()),
                );

                // 角色网格（`.wd-char-grid`：minmax(112px, 1fr)，gap 8，padding 10）
                let limit = (*char_limit).max(1);
                let shown: Vec<&Character> = filtered.iter().take(limit).copied().collect();
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(10, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let gap = 8.0;
                        let inner_w = ui.available_width();
                        let min_w = 112.0;
                        let cols = (((inner_w + gap) / (min_w + gap)).floor() as usize).max(1);
                        let card_w = ((inner_w - gap * (cols - 1) as f32) / cols as f32).max(80.0);
                        let card_h = card_w + 38.0;
                        let mut index = 0;
                        while index < shown.len() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for _ in 0..cols {
                                    if index >= shown.len() {
                                        break;
                                    }
                                    let character = shown[index];
                                    index += 1;
                                    let selected =
                                        wui.selected_roles.iter().any(|t| t == &character.trigger);
                                    let favorite = fav_chars.contains(&character.tag);
                                    let disabled = !selected && wui.selected_roles.len() >= 8;
                                    let rec = outfit_rec(data, &character.tag);
                                    let outfit_enabled =
                                        rec.map(|r| !r.enabled.is_empty()).unwrap_or(false);
                                    let official_count = rec
                                        .map(|r| r.list.iter().filter(|i| i.official).count())
                                        .unwrap_or(0);
                                    let failed = char_failed.contains(&character.thumb)
                                        || character.thumb.is_empty();
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(card_w, card_h),
                                        Sense::click(),
                                    );
                                    let painter = ui.painter().clone();
                                    // 用 rect_contains_pointer：悬停到收藏/服装按钮时卡片仍算 hover，
                                    // 否则按钮会因卡片失去 hover 而消失（egui 只把最上层交互控件标记为 hovered）。
                                    let hovered = ui.rect_contains_pointer(rect);
                                    let opacity = if disabled { 0.45 } else { 1.0 };
                                    rounded_rect(
                                        &painter,
                                        rect,
                                        8,
                                        if selected {
                                            theme.accent_soft()
                                        } else {
                                            theme.surface_alt()
                                        },
                                        Some(Stroke::new(
                                            1.0,
                                            if selected {
                                                theme.accent()
                                            } else {
                                                theme.border()
                                            },
                                        )),
                                    );
                                    let thumb_rect = Rect::from_min_size(
                                        rect.min + Vec2::splat(1.0),
                                        Vec2::new(card_w - 2.0, card_w - 2.0),
                                    );
                                    let url = if failed {
                                        None
                                    } else {
                                        Some(format!(
                                            "/data/wardrobe/thumbs/{}.webp",
                                            character.thumb
                                        ))
                                    };
                                    let visible = ui.clip_rect().expand(240.0).intersects(rect);
                                    let texture = url.as_deref().and_then(|u| {
                                        if !visible {
                                            return None;
                                        }
                                        crate::screens::wardrobe::wardrobe_thumb_for(
                                            &ctx,
                                            &api,
                                            &tx,
                                            thumbs,
                                            pending_thumbs,
                                            failed_thumbs,
                                            u,
                                        )
                                    });
                                    if let Some(tex) = texture {
                                        let size = tex.resolution_vec2();
                                        let (u0, v0, u1, v1) = cover_uv(size, thumb_rect.size());
                                        let tint = egui::Color32::from_white_alpha(
                                            (255.0 * opacity) as u8,
                                        );
                                        rounded_image(
                                            &painter,
                                            tex.id(),
                                            thumb_rect,
                                            egui::CornerRadius {
                                                nw: 7,
                                                ne: 7,
                                                sw: 0,
                                                se: 0,
                                            },
                                            Rect::from_min_max(
                                                egui::pos2(u0, v0),
                                                egui::pos2(u1, v1),
                                            ),
                                            tint,
                                        );
                                    } else {
                                        rounded_rect(
                                            &painter,
                                            thumb_rect,
                                            6,
                                            theme.surface_hover(),
                                            None,
                                        );
                                        let initials: String =
                                            character.name.chars().take(2).collect();
                                        painter.text(
                                            thumb_rect.center(),
                                            egui::Align2::CENTER_CENTER,
                                            initials,
                                            fonts::bold(18.0),
                                            theme.muted(),
                                        );
                                    }
                                    // 收藏按钮（hover 或已收藏时显示）
                                    if hovered || favorite {
                                        let fav_rect = Rect::from_min_size(
                                            rect.right_top() + Vec2::new(-25.0, 3.0),
                                            Vec2::splat(22.0),
                                        );
                                        let fav_resp = ui.interact(
                                            fav_rect,
                                            ui.scope_id().with(("fav", &character.tag)),
                                            Sense::click(),
                                        );
                                        painter.circle_filled(
                                            fav_rect.center(),
                                            11.0,
                                            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 107),
                                        );
                                        cx.icon(
                                            ui,
                                            if favorite { "Star" } else { "Heart" },
                                            fav_rect.shrink(4.5),
                                            if favorite {
                                                egui::Color32::from_rgb(0xfb, 0xbf, 0x24)
                                            } else {
                                                theme.white()
                                            },
                                        );
                                        if fav_resp.clicked() {
                                            toggle_fav = Some(character.tag.clone());
                                        }
                                    }
                                    // 服装预设按钮（hover 或已启用时显示）
                                    if hovered || outfit_enabled {
                                        let outfit_rect = Rect::from_min_size(
                                            rect.left_top() + Vec2::new(3.0, 3.0),
                                            Vec2::splat(22.0),
                                        );
                                        let outfit_resp = ui.interact(
                                            outfit_rect,
                                            ui.scope_id().with(("outfit", &character.tag)),
                                            Sense::click(),
                                        );
                                        painter.circle_filled(
                                            outfit_rect.center(),
                                            11.0,
                                            egui::Color32::from_rgba_unmultiplied(0, 0, 0, 107),
                                        );
                                        cx.icon(
                                            ui,
                                            "Shirt",
                                            outfit_rect.shrink(4.5),
                                            if outfit_enabled {
                                                egui::Color32::from_rgb(0x34, 0xd3, 0x99)
                                            } else {
                                                theme.white()
                                            },
                                        );
                                        if outfit_resp.clicked() {
                                            open_outfit = Some((
                                                character.tag.clone(),
                                                if character.zh.is_empty() {
                                                    character.name.clone()
                                                } else {
                                                    character.zh.clone()
                                                },
                                            ));
                                        }
                                    }
                                    let name = if character.zh.is_empty() {
                                        character.name.clone()
                                    } else {
                                        character.zh.clone()
                                    };
                                    let name_shown = xyz_ui::widgets::ellipsize(
                                        ui,
                                        &name,
                                        fonts::regular(11.5),
                                        card_w - 12.0,
                                    );
                                    painter.text(
                                        egui::pos2(rect.left() + 6.0, thumb_rect.bottom() + 12.0),
                                        egui::Align2::LEFT_CENTER,
                                        name_shown,
                                        fonts::regular(11.5),
                                        theme.text(),
                                    );
                                    let work_shown = xyz_ui::widgets::ellipsize(
                                        ui,
                                        &character.work,
                                        fonts::regular(9.5),
                                        card_w - 12.0,
                                    );
                                    painter.text(
                                        egui::pos2(rect.left() + 6.0, thumb_rect.bottom() + 26.0),
                                        egui::Align2::LEFT_CENTER,
                                        work_shown,
                                        fonts::regular(9.5),
                                        theme.muted(),
                                    );
                                    if official_count > 0 {
                                        let label = format!("官方 {official_count}");
                                        let font = fonts::bold(9.0);
                                        let w =
                                            xyz_ui::widgets::text_width(ui, &label, font.clone())
                                                + 10.0;
                                        let badge_rect = Rect::from_min_size(
                                            egui::pos2(
                                                rect.right() - 6.0 - w,
                                                rect.bottom() - 6.0 - 14.0,
                                            ),
                                            Vec2::new(w, 14.0),
                                        );
                                        rounded_rect(
                                            &painter,
                                            badge_rect,
                                            4,
                                            xyz_ui::color::with_alpha_factor(theme.accent(), 0.16),
                                            Some(Stroke::new(
                                                1.0,
                                                xyz_ui::color::with_alpha_factor(
                                                    theme.accent(),
                                                    0.35,
                                                ),
                                            )),
                                        );
                                        painter.text(
                                            badge_rect.center(),
                                            egui::Align2::CENTER_CENTER,
                                            &label,
                                            font,
                                            theme.accent(),
                                        );
                                    }
                                    if resp.clicked() && !disabled {
                                        toggle_role = Some(character.trigger.clone());
                                    }
                                    resp.on_hover_text(&character.trigger);
                                }
                            });
                        }
                        if shown.is_empty() {
                            muted_label(ui, &theme, "没有匹配的角色");
                        }
                    });

                if limit < filtered.len() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(2.0);
                        let label = format!("加载更多（{}）", filtered.len() - limit);
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Secondary,
                            ButtonSize::Sm,
                            &label,
                            None,
                            true,
                        )
                        .clicked()
                        {
                            *char_limit = limit + wui.ui.char_page_size.max(1) as usize;
                        }
                        ui.add_space(10.0);
                    });
                }
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(12, 0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "共 {} 位（{} 部作品）· 显示 {} 位",
                                    filtered.len(),
                                    works.len(),
                                    shown.len()
                                ))
                                .font(fonts::regular(10.5))
                                .color(theme.muted()),
                            );
                        });
                    });
                ui.add_space(10.0);
            });
    }

    if let Some(trigger) = toggle_role {
        state.wardrobe_toggle_role(&trigger);
    }
    if let Some(tag) = toggle_fav {
        state.wardrobe_toggle_favorite_character(&tag);
    }
    if let Some(slug) = toggle_work {
        state.wardrobe_toggle_favorite_work(&slug);
    }
    if let Some((role_tag, role_name)) = open_outfit {
        state.wardrobe.outfit_dialog = Some(OutfitDialogState {
            role_tag,
            role_name,
            editing: None,
            is_new: false,
            tags_text: String::new(),
        });
    }
    changed
}

fn cover_uv(size: Vec2, target: Vec2) -> (f32, f32, f32, f32) {
    if size.x <= 0.0 || size.y <= 0.0 || target.x <= 0.0 || target.y <= 0.0 {
        return (0.0, 0.0, 1.0, 1.0);
    }
    let src_ratio = size.x / size.y;
    let dst_ratio = target.x / target.y;
    if src_ratio > dst_ratio {
        let w = dst_ratio / src_ratio;
        let u0 = (1.0 - w) / 2.0;
        (u0, 0.0, u0 + w, 1.0)
    } else {
        let h = src_ratio / dst_ratio;
        let v0 = (1.0 - h) / 2.0;
        (0.0, v0, 1.0, v0 + h)
    }
}

/// 角色服装预设弹窗（`WardrobeOutfitDialog.tsx`）。
pub fn outfit_dialog(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let Some(dialog) = state.wardrobe.outfit_dialog.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let Some(data) = state.wardrobe.data.as_ref() else {
        return;
    };
    let record = outfit_rec(data, &dialog.role_tag)
        .cloned()
        .unwrap_or_default();
    let templates = data.outfit_templates.outfits.clone();
    let list = record.list.clone();
    let enabled = record.enabled.clone();

    let mut enable: Option<String> = None;
    let mut save: Option<(OutfitSet, bool)> = None;
    let mut delete: Option<String> = None;
    let mut close = false;
    let mut dialog = dialog;

    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("wardrobe-outfit-dialog"),
        "角色服装预设",
        720.0,
        |ui, cx| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(&dialog.role_name)
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
            });
            let status = if enabled.is_empty() {
                "未启用 —— 服装按随机权重抽取".to_owned()
            } else {
                let name = list
                    .iter()
                    .find(|row| row.id == enabled)
                    .map(|row| {
                        if row.zh.is_empty() {
                            row.id.clone()
                        } else {
                            row.zh.clone()
                        }
                    })
                    .unwrap_or_else(|| enabled.clone());
                format!("当前已启用：{name}（其余服装字段闭麦）")
            };
            ui.label(
                egui::RichText::new(status)
                    .font(fonts::regular(12.0))
                    .color(if enabled.is_empty() {
                        theme.muted()
                    } else {
                        theme.accent()
                    }),
            );
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .id_salt("wd-outfit-list")
                .max_height(220.0)
                .show(ui, |ui| {
                    if list.is_empty() {
                        muted_label(ui, &theme, "这个角色还没有服装预设");
                    }
                    for item in &list {
                        let on = enabled == item.id;
                        ui.horizontal(|ui| {
                            let (dot_rect, dot_resp) =
                                ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                            let center = dot_rect.center();
                            ui.painter().circle_stroke(
                                center,
                                7.0,
                                Stroke::new(
                                    1.5,
                                    if on {
                                        theme.accent()
                                    } else {
                                        theme.border_strong()
                                    },
                                ),
                            );
                            if on {
                                ui.painter().circle_filled(center, 4.0, theme.accent());
                            }
                            if dot_resp.clicked() {
                                enable = Some(if on { String::new() } else { item.id.clone() });
                            }
                            let name = if item.zh.is_empty() {
                                item.id.clone()
                            } else {
                                item.zh.clone()
                            };
                            ui.label(
                                egui::RichText::new(name)
                                    .font(fonts::bold(12.5))
                                    .color(theme.text()),
                            );
                            let mut meta = format!("L{}", item.level.unwrap_or(0));
                            if item.verified {
                                meta.push_str(" · 已实测");
                            }
                            meta.push_str(&format!(" · {}", item.id));
                            if item.official {
                                meta.push_str(" · 官方");
                            }
                            ui.label(
                                egui::RichText::new(meta)
                                    .font(fonts::regular(11.0))
                                    .color(theme.muted()),
                            );
                            let tags: Vec<String> = item.tags.iter().take(5).cloned().collect();
                            ui.label(
                                egui::RichText::new(tags.join(", "))
                                    .font(fonts::regular(11.0))
                                    .color(theme.muted()),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if item.official {
                                    let (rect, _) =
                                        ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                                    cx.icon(ui, "Lock", rect.shrink(4.0), theme.muted());
                                } else if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Ghost,
                                    ButtonSize::Sm,
                                    "",
                                    Some("Trash2"),
                                    true,
                                )
                                .on_hover_text("删除这一套")
                                .clicked()
                                {
                                    delete = Some(item.id.clone());
                                }
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Ghost,
                                    ButtonSize::Sm,
                                    "编辑",
                                    None,
                                    true,
                                )
                                .clicked()
                                {
                                    dialog.editing = Some(item.clone());
                                    dialog.tags_text = item.tags.join(", ");
                                    dialog.is_new = false;
                                }
                            });
                        });
                    }
                });
            ui.horizontal(|ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Ghost,
                    ButtonSize::Sm,
                    "＋ 新增一套",
                    Some("Plus"),
                    true,
                )
                .clicked()
                {
                    dialog.editing = Some(OutfitSet {
                        id: String::new(),
                        zh: String::new(),
                        cat: String::new(),
                        level: Some(0),
                        tags: Vec::new(),
                        fields: Default::default(),
                        drop: OUTFIT_FIELDS.iter().map(|s| (*s).to_owned()).collect(),
                        verified: false,
                        note: String::new(),
                        official: false,
                    });
                    dialog.tags_text.clear();
                    dialog.is_new = true;
                }
                if !enabled.is_empty()
                    && button_sized(
                        ui,
                        cx,
                        ButtonKind::Ghost,
                        ButtonSize::Sm,
                        "✕ 取消启用",
                        None,
                        true,
                    )
                    .clicked()
                {
                    enable = Some(String::new());
                }
            });
            if let Some(editing) = dialog.editing.clone() {
                ui.add_space(6.0);
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(if dialog.is_new {
                            "新增一套".to_owned()
                        } else {
                            format!("编辑：{}", editing.id)
                        })
                        .font(fonts::bold(12.5))
                        .color(theme.text()),
                    );
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Ghost,
                        ButtonSize::Sm,
                        "收起",
                        None,
                        true,
                    )
                    .clicked()
                    {
                        dialog.editing = None;
                    }
                });
                let mut editing = editing;
                let mut edited = false;
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("标识 id")
                                .font(fonts::regular(11.0))
                                .color(theme.muted()),
                        );
                        if dialog.is_new {
                            if text_input(ui, &theme, &mut editing.id, "default", 150.0).changed() {
                                edited = true;
                            }
                        } else {
                            ui.add(
                                egui::TextEdit::singleline(&mut editing.id)
                                    .desired_width(150.0)
                                    .font(fonts::regular(13.0))
                                    .text_color(theme.muted())
                                    .frame(
                                        egui::Frame::new()
                                            .fill(theme.surface_alt())
                                            .stroke(Stroke::new(1.0, theme.border()))
                                            .corner_radius(egui::CornerRadius::same(8))
                                            .inner_margin(egui::Margin::symmetric(10, 8)),
                                    )
                                    .interactive(false),
                            );
                        }
                    });
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("名称")
                                .font(fonts::regular(11.0))
                                .color(theme.muted()),
                        );
                        if text_input(ui, &theme, &mut editing.zh, "", 180.0).changed() {
                            edited = true;
                        }
                    });
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("档位")
                                .font(fonts::regular(11.0))
                                .color(theme.muted()),
                        );
                        let mut level = editing.level.unwrap_or(0).to_string();
                        let opts: Vec<(String, &str)> = (0..=4)
                            .map(|n| (n.to_string(), ["L0", "L1", "L2", "L3", "L4"][n as usize]))
                            .collect();
                        if select(ui, &theme, "wd-outfit-level", &mut level, &opts, 90.0) {
                            editing.level = level.parse::<i64>().ok();
                            edited = true;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new("额外标签（逗号分隔，走 extra 尾部通道）")
                        .font(fonts::regular(11.0))
                        .color(theme.muted()),
                );
                if text_area(
                    ui,
                    &theme,
                    &mut dialog.tags_text,
                    "white tank top, black skirt",
                    2,
                    ui.available_width(),
                )
                .changed()
                {
                    edited = true;
                }
                ui.add_space(4.0);
                let gap = 8.0;
                let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(120.0);
                let mut row_items: Vec<(String, String)> = Vec::new();
                for key in OUTFIT_FIELDS {
                    let label = field_by_key(data, key)
                        .map(|(_, f)| f.lab.clone())
                        .unwrap_or_else(|| key.to_owned());
                    row_items.push((key.to_owned(), label));
                }
                let mut idx = 0;
                while idx < row_items.len() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for _ in 0..3 {
                            if idx >= row_items.len() {
                                break;
                            }
                            let (key, label) = row_items[idx].clone();
                            idx += 1;
                            let (rect, _) =
                                ui.allocate_exact_size(Vec2::new(col_w, 56.0), Sense::hover());
                            let mut child = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(rect)
                                    .layout(Layout::top_down(Align::LEFT)),
                            );
                            child.label(
                                egui::RichText::new(label)
                                    .font(fonts::regular(11.0))
                                    .color(theme.muted()),
                            );
                            let mut value = editing.fields.get(&key).cloned().unwrap_or_default();
                            let mut opts: Vec<(String, String)> =
                                vec![(String::new(), "不指定".to_owned())];
                            if let Some((_, field)) = field_by_key(data, &key) {
                                for (zh, en) in &field.opts {
                                    let label = if zh.is_empty() || zh == en {
                                        en.clone()
                                    } else {
                                        format!("{zh}｜{en}")
                                    };
                                    opts.push((en.clone(), label));
                                }
                            }
                            let pairs: Vec<(String, &str)> =
                                opts.iter().map(|(v, l)| (v.clone(), l.as_str())).collect();
                            if select(
                                &mut child,
                                &theme,
                                ("wd-outfit-field", &key),
                                &mut value,
                                &pairs,
                                col_w,
                            ) {
                                if value.is_empty() {
                                    editing.fields.remove(&key);
                                } else {
                                    editing.fields.insert(key.clone(), value);
                                }
                                edited = true;
                            }
                        }
                    });
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                    ui.label(
                        egui::RichText::new("一键模板")
                            .font(fonts::regular(11.0))
                            .color(theme.muted()),
                    );
                    for template in &templates {
                        let label = if template.zh.is_empty() {
                            template.id.clone()
                        } else {
                            template.zh.clone()
                        };
                        if xyz_ui::widgets::pill(ui, &theme, &label, false)
                            .on_hover_text(if template.note.is_empty() {
                                template.zh.clone()
                            } else {
                                template.note.clone()
                            })
                            .clicked()
                        {
                            editing = OutfitSet {
                                id: template.id.clone(),
                                zh: template.zh.clone(),
                                cat: String::new(),
                                level: template.level,
                                tags: template.tags.clone(),
                                fields: template.fields.clone(),
                                drop: if template.drop.is_empty() {
                                    OUTFIT_FIELDS.iter().map(|s| (*s).to_owned()).collect()
                                } else {
                                    template.drop.clone()
                                },
                                verified: template.verified,
                                note: template.note.clone(),
                                official: false,
                            };
                            dialog.tags_text = template.tags.join(", ");
                            dialog.is_new = true;
                            edited = true;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if button(
                        ui,
                        cx,
                        ButtonKind::Primary,
                        if dialog.is_new {
                            "保存为新的一套"
                        } else {
                            "保存修改"
                        },
                        None,
                        true,
                    )
                    .clicked()
                    {
                        let tags: Vec<String> = dialog
                            .tags_text
                            .split(',')
                            .map(|t| t.trim().to_lowercase())
                            .filter(|t| !t.is_empty())
                            .collect();
                        let mut item = editing.clone();
                        item.tags = tags;
                        save = Some((item, dialog.is_new));
                        dialog.editing = None;
                    }
                    muted_label(ui, &theme, "启用后 13 个服装字段闭麦，随机抽不到别的衣服");
                });
                if edited {
                    dialog.editing = Some(editing);
                }
            }
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Primary, "完成", None, true).clicked() {
                    close = true;
                }
            });
        },
    );

    if let Some(id) = enable {
        state.wardrobe_toggle_outfit(&dialog.role_tag, &id, now);
    }
    if let Some((item, is_new)) = save {
        state.wardrobe_save_outfit(&dialog.role_tag, item, is_new, now);
    }
    if let Some(id) = delete {
        state.wardrobe_remove_outfit(&dialog.role_tag, &id, now);
    }
    if close || outcome.closed || !outcome.open {
        state.wardrobe.outfit_dialog = None;
    } else {
        state.wardrobe.outfit_dialog = Some(dialog);
    }
}
