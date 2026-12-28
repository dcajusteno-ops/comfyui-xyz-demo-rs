//! 场景库 + 勾选池工具条（`WardrobeSceneLibrary.tsx` / `WardrobePickPoolBar.tsx`）。

use std::collections::BTreeSet;

use egui::{Align, Layout, Rect, Sense, Stroke, Ui, Vec2};
use xyz_core::wardrobe::near::{near_part_of, near_slim_profile};
use xyz_core::wardrobe::scenes::{
    next_scene_aspect, scene_aspect_with_overlay, scene_groups, scene_list,
};
use xyz_core::wardrobe::{Scene, WardrobeData};
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button_sized, checkbox, muted_label, rounded_image, rounded_rect, select, text_input,
    ButtonKind, ButtonSize, UiCtx,
};

use crate::screens::wardrobe::WardrobeState;
use crate::state::AppState;

const TAB_GROUP: [(&str, &[&str]); 5] = [
    ("pair", &["sfw", "nsfw"]),
    ("pose", &["pose"]),
    ("art", &["art"]),
    ("weapon", &["weapon"]),
    ("near", &["near"]),
];

fn allowed_groups(tab: &str) -> &'static [&'static str] {
    TAB_GROUP
        .iter()
        .find(|(id, _)| *id == tab)
        .map(|(_, groups)| *groups)
        .unwrap_or(&[])
}

fn pose_category(theme: &str) -> String {
    if theme.contains("瑜伽") {
        "瑜伽".to_owned()
    } else if theme.contains("伸展") {
        "伸展".to_owned()
    } else if !theme.is_empty() {
        "基础姿势".to_owned()
    } else {
        String::new()
    }
}

fn sub_value(scene: &Scene, tab: &str) -> String {
    match tab {
        "art" => scene.bg.clone(),
        "weapon" => scene.work.clone(),
        "near" => near_part_of(Some(scene)),
        "pose" => pose_category(&scene.theme),
        _ => String::new(),
    }
}

fn aspect_label(value: &str) -> &'static str {
    match value {
        "portrait" => "竖",
        "landscape" => "横",
        _ => "通",
    }
}

pub fn scene_library(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) -> bool {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let api = state.api.clone();
    let tx = state.tx.clone();
    let mut changed = false;
    let mut apply_scene: Option<String> = None;
    let mut apply_near: Option<String> = None;
    let mut clear_scene = false;
    let mut restore_near = false;
    let mut toggle_fav: Option<String> = None;
    let mut set_pick_mode: Option<String> = None;
    let mut toggle_pick: Option<String> = None;
    let mut select_all: Vec<String> = Vec::new();
    let mut clear_pick = false;
    let mut cycle_aspect: Option<String> = None;

    {
        let WardrobeState {
            data,
            ui: wui,
            favorites,
            scene_fav_only,
            scene_aspect,
            scene_sub,
            scene_thumb_ids,
            thumbs,
            pending_thumbs,
            failed_thumbs,
            ..
        } = &mut state.wardrobe;
        let Some(data) = data.as_ref() else {
            return false;
        };
        let tab = wui.ui.scene_tab.clone();
        let groups = scene_groups(data);
        let scenes = scene_list(data);
        let allowed = allowed_groups(&tab);
        let fav_scenes: BTreeSet<&String> = favorites.scenes.iter().collect();
        let query = wui.ui.scene_query.trim().to_lowercase();
        let group = wui.ui.scene_group.clone();

        let mut sub_values: BTreeSet<String> = BTreeSet::new();
        for scene in scenes
            .iter()
            .filter(|s| allowed.contains(&s.group.as_str()))
        {
            let value = sub_value(scene, &tab);
            if !value.is_empty() {
                sub_values.insert(value);
            }
        }
        let sub_options: Vec<String> = sub_values.into_iter().collect();
        let active_sub = if sub_options.iter().any(|v| v == scene_sub) {
            scene_sub.clone()
        } else {
            "all".to_owned()
        };

        let filtered: Vec<&Scene> = scenes
            .iter()
            .filter(|scene| {
                if !allowed.contains(&scene.group.as_str()) {
                    return false;
                }
                if tab == "pair" && scene.group != group {
                    return false;
                }
                if active_sub != "all" && sub_value(scene, &tab) != active_sub {
                    return false;
                }
                if *scene_fav_only && !fav_scenes.contains(&scene.id) {
                    return false;
                }
                if *scene_aspect != "all" {
                    let value = scene_aspect_with_overlay(data, &wui.ui.aspect_override, &scene.id);
                    if value != *scene_aspect && value != "both" {
                        return false;
                    }
                }
                if query.is_empty() {
                    return true;
                }
                scene.zh.to_lowercase().contains(&query)
                    || scene.desc.to_lowercase().contains(&query)
                    || scene.theme.to_lowercase().contains(&query)
                    || scene.work_zh.to_lowercase().contains(&query)
                    || scene.weapon.to_lowercase().contains(&query)
                    || scene.id.to_lowercase().contains(&query)
            })
            .collect();

        let active_scene: Option<String> = wui.weights.options.get("n_canon").and_then(|bag| {
            bag.iter()
                .find(|(_, weight)| **weight >= 3.0)
                .map(|(key, _)| key.clone())
        });

        // 工具条（`.wd-scenes-toolbar`：粘顶条，surface-alt 底 + 下边框）
        let bar = egui::Frame::new()
            .fill(theme.surface_alt())
            .inner_margin(egui::Margin::symmetric(10, 9))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    if tab == "pair" {
                        for item in groups.iter().filter(|g| allowed.contains(&g.id.as_str())) {
                            if xyz_ui::widgets::pill(ui, &theme, &item.title, group == item.id)
                                .clicked()
                            {
                                wui.ui.scene_group = item.id.clone();
                                changed = true;
                            }
                        }
                    } else {
                        let label = match tab.as_str() {
                            "near" => "部位",
                            "art" => "底色",
                            "weapon" => "作品",
                            _ => "分类",
                        };
                        ui.label(
                            egui::RichText::new(label)
                                .font(fonts::regular(11.0))
                                .color(theme.muted()),
                        );
                        let total = scenes
                            .iter()
                            .filter(|s| allowed.contains(&s.group.as_str()))
                            .count();
                        let mut opts: Vec<(String, String)> =
                            vec![("all".to_owned(), format!("全部（{total}）"))];
                        for value in &sub_options {
                            opts.push((value.clone(), value.clone()));
                        }
                        let pairs: Vec<(String, &str)> =
                            opts.iter().map(|(v, l)| (v.clone(), l.as_str())).collect();
                        let mut sub = active_sub.clone();
                        if select(ui, &theme, "wd-scene-sub", &mut sub, &pairs, 160.0) {
                            *scene_sub = sub;
                            changed = true;
                        }
                    }
                    let mut q = wui.ui.scene_query.clone();
                    let hint = if tab == "weapon" {
                        "搜武器 / 作品"
                    } else {
                        "搜场景"
                    };
                    if text_input(ui, &theme, &mut q, hint, 180.0).changed() {
                        wui.ui.scene_query = q;
                        changed = true;
                    }
                    for (value, label) in
                        [("all", "全部"), ("portrait", "竖屏"), ("landscape", "横屏")]
                    {
                        if xyz_ui::widgets::pill(ui, &theme, label, scene_aspect == value).clicked()
                        {
                            *scene_aspect = value.to_owned();
                            changed = true;
                        }
                    }
                    let mut fav_only = *scene_fav_only;
                    if checkbox(ui, &theme, &mut fav_only, "仅收藏").changed() {
                        *scene_fav_only = fav_only;
                        changed = true;
                    }
                    let mut show_thumbs = wui.ui.show_scene_thumbs;
                    if checkbox(ui, &theme, &mut show_thumbs, "预览图")
                        .on_hover_text("在卡片里展示场景预览图（v6.19；缺图的条目不展示）")
                        .changed()
                    {
                        wui.ui.show_scene_thumbs = show_thumbs;
                        changed = true;
                    }
                    if active_scene.is_some()
                        && button_sized(
                            ui,
                            cx,
                            ButtonKind::Ghost,
                            ButtonSize::Sm,
                            "✕ 清除已套用场景",
                            None,
                            true,
                        )
                        .clicked()
                    {
                        clear_scene = true;
                    }
                    if wui.near_base.is_some()
                        && button_sized(
                            ui,
                            cx,
                            ButtonKind::Ghost,
                            ButtonSize::Sm,
                            "还原特写前的权重",
                            Some("RotateCcw"),
                            true,
                        )
                        .clicked()
                    {
                        restore_near = true;
                    }
                });
                ui.add_space(4.0);
                let pick = egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(2, 0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if tab == "pair" {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                let mut scene_pick = wui.scene_pick;
                                if checkbox(
                                    ui,
                                    &theme,
                                    &mut scene_pick,
                                    "随机抽取场景搭配（按当前 NSFW 档位，必出）",
                                )
                                .on_hover_text("勾上 = 必出一条本档场景；不勾 = 一条都不出")
                                .changed()
                                {
                                    wui.scene_pick = scene_pick;
                                    changed = true;
                                }
                                muted_label(
                                    ui,
                                    &theme,
                                    "场景卡片「套用」是显式指定，与这个开关互不替代",
                                );
                            });
                        } else {
                            let pick_mode = tab.clone();
                            let visible_ids: Vec<String> =
                                filtered.iter().map(|s| s.id.clone()).collect();
                            if pick_pool_bar(
                                ui,
                                cx,
                                &theme,
                                wui,
                                &pick_mode,
                                &visible_ids,
                                &mut set_pick_mode,
                                &mut select_all,
                                &mut clear_pick,
                            ) {
                                changed = true;
                            }
                        }
                    });
                let pick_rect = pick.response.rect;
                let dash = Stroke::new(1.0, theme.border());
                let mut x = pick_rect.left();
                while x < pick_rect.right() {
                    let x2 = (x + 6.0).min(pick_rect.right());
                    ui.painter().line_segment(
                        [
                            egui::pos2(x, pick_rect.bottom()),
                            egui::pos2(x2, pick_rect.bottom()),
                        ],
                        dash,
                    );
                    x += 10.0;
                }
                ui.add_space(8.0);
            });
        let bar_rect = bar.response.rect;
        ui.painter().line_segment(
            [bar_rect.left_bottom(), bar_rect.right_bottom()],
            Stroke::new(1.0, theme.border()),
        );

        egui::ScrollArea::vertical()
            .id_salt("wd-scenes-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // 场景卡片网格（`.wd-scene-grid`：minmax(250px, 1fr)，gap 8，padding 10）
                let show_thumbs = wui.ui.show_scene_thumbs;
                let picked: Vec<String> = if wui.pick_pool.mode == tab {
                    wui.pick_pool.ids.clone()
                } else {
                    Vec::new()
                };
                let pick_mode = if tab == "pair" { "" } else { tab.as_str() };
                let gap = 8.0;
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(10, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let inner_w = ui.available_width();
                        let min_w = 250.0;
                        let cols = (((inner_w + gap) / (min_w + gap)).floor() as usize).max(1);
                        let card_w = ((inner_w - gap * (cols - 1) as f32) / cols as f32).max(160.0);
                        let mut index = 0;
                        while index < filtered.len() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for _ in 0..cols {
                                    if index >= filtered.len() {
                                        break;
                                    }
                                    let scene = filtered[index];
                                    index += 1;
                                    let value = scene_aspect_with_overlay(
                                        data,
                                        &wui.ui.aspect_override,
                                        &scene.id,
                                    );
                                    let is_user = wui.ui.aspect_override.contains_key(&scene.id);
                                    let profile = if tab == "near" {
                                        near_slim_profile(data, Some(scene))
                                    } else {
                                        None
                                    };
                                    let is_picked = picked.iter().any(|id| id == &scene.id);
                                    let is_active =
                                        active_scene.as_deref() == Some(scene.id.as_str());
                                    let has_thumb =
                                        show_thumbs && scene_thumb_ids.contains(&scene.id);
                                    let inner_w = card_w - 16.0;
                                    let (est_w, est_h) = if value == "landscape" {
                                        (440.0_f32, 248.0_f32)
                                    } else {
                                        (247.0_f32, 440.0_f32)
                                    };
                                    let est_scale = (inner_w / est_w).min(220.0 / est_h);
                                    let disp_h = est_h * est_scale;
                                    let mut card_h = 92.0;
                                    if has_thumb {
                                        card_h += disp_h + 8.0;
                                    }
                                    if !scene.desc.is_empty() {
                                        card_h += 18.0;
                                    }
                                    if profile.is_some() {
                                        card_h += 18.0;
                                    }
                                    let (rect, _) = ui.allocate_exact_size(
                                        Vec2::new(card_w, card_h),
                                        Sense::hover(),
                                    );
                                    let painter = ui.painter().clone();
                                    let visible = ui.clip_rect().expand(240.0).intersects(rect);
                                    let thumb_tex = if has_thumb && visible {
                                        let url = format!(
                                            "/data/wardrobe/scene-thumbs/{}.webp",
                                            scene.id
                                        );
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
                                    rounded_rect(
                                        &painter,
                                        rect,
                                        8,
                                        if is_active {
                                            theme.accent_soft()
                                        } else {
                                            theme.surface_alt()
                                        },
                                        Some(Stroke::new(
                                            1.0,
                                            if is_active || is_picked {
                                                theme.accent()
                                            } else {
                                                theme.border()
                                            },
                                        )),
                                    );
                                    let mut y = rect.top() + 8.0;
                                    // 头行：L 徽标 + 标题 + 勾选 + 套用 + 收藏
                                    let lv_label = format!("L{}", scene.level);
                                    let lv_w = xyz_ui::widgets::text_width(
                                        ui,
                                        &lv_label,
                                        fonts::regular(10.0),
                                    ) + 10.0;
                                    let lv_rect = Rect::from_min_size(
                                        egui::pos2(rect.left() + 8.0, y),
                                        Vec2::new(lv_w, 16.0),
                                    );
                                    rounded_rect(&painter, lv_rect, 4, theme.accent_soft(), None);
                                    painter.text(
                                        lv_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        &lv_label,
                                        fonts::regular(10.0),
                                        theme.accent(),
                                    );
                                    let title_x = lv_rect.right() + 6.0;
                                    let title_w = (rect.right() - 8.0 - title_x - 96.0).max(40.0);
                                    let title_shown = xyz_ui::widgets::ellipsize(
                                        ui,
                                        &scene.zh,
                                        fonts::bold(12.0),
                                        title_w,
                                    );
                                    painter.text(
                                        egui::pos2(title_x, y + 8.0),
                                        egui::Align2::LEFT_CENTER,
                                        title_shown,
                                        fonts::bold(12.0),
                                        theme.text(),
                                    );
                                    let mut x = rect.right() - 8.0;
                                    // 收藏
                                    let fav_rect = Rect::from_min_size(
                                        egui::pos2(x - 22.0, y - 2.0),
                                        Vec2::splat(22.0),
                                    );
                                    let fav_resp = ui.interact(
                                        fav_rect,
                                        ui.scope_id().with(("scene-fav", &scene.id)),
                                        Sense::click(),
                                    );
                                    let fav_on = fav_scenes.contains(&scene.id);
                                    cx.icon(
                                        ui,
                                        if fav_on { "Star" } else { "Heart" },
                                        fav_rect.shrink(4.0),
                                        if fav_on {
                                            theme.accent()
                                        } else {
                                            theme.muted()
                                        },
                                    );
                                    if fav_resp.clicked() {
                                        toggle_fav = Some(scene.id.clone());
                                    }
                                    x -= 26.0;
                                    // 套用
                                    let apply_w = 52.0;
                                    let apply_rect = Rect::from_min_size(
                                        egui::pos2(x - apply_w, y - 3.0),
                                        Vec2::new(apply_w, 22.0),
                                    );
                                    let apply_resp = ui.interact(
                                        apply_rect,
                                        ui.scope_id().with(("scene-apply", &scene.id)),
                                        Sense::click(),
                                    );
                                    rounded_rect(
                                        &painter,
                                        apply_rect,
                                        6,
                                        if apply_resp.hovered() {
                                            theme.accent()
                                        } else {
                                            theme.surface_hover()
                                        },
                                        Some(Stroke::new(1.0, theme.border())),
                                    );
                                    painter.text(
                                        apply_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "套用",
                                        fonts::regular(11.0),
                                        if apply_resp.hovered() {
                                            theme.white()
                                        } else {
                                            theme.text()
                                        },
                                    );
                                    if apply_resp
                                        .on_hover_text(if profile.is_some() {
                                            "套用并收紧取景（关段 / 清字段 / 钉人数）"
                                        } else {
                                            "套用这条场景"
                                        })
                                        .clicked()
                                    {
                                        if tab == "near" {
                                            apply_near = Some(scene.id.clone());
                                        } else {
                                            apply_scene = Some(scene.id.clone());
                                        }
                                    }
                                    x -= apply_w + 4.0;
                                    if !pick_mode.is_empty() {
                                        let pick_rect = Rect::from_min_size(
                                            egui::pos2(x - 20.0, y - 2.0),
                                            Vec2::splat(20.0),
                                        );
                                        let pick_resp = ui.interact(
                                            pick_rect,
                                            ui.scope_id().with(("scene-pick", &scene.id)),
                                            Sense::click(),
                                        );
                                        rounded_rect(
                                            &painter,
                                            pick_rect,
                                            4,
                                            if is_picked {
                                                theme.accent()
                                            } else {
                                                theme.input_bg()
                                            },
                                            Some(Stroke::new(1.0, theme.border())),
                                        );
                                        if is_picked {
                                            cx.icon(
                                                ui,
                                                "Check",
                                                pick_rect.shrink(3.0),
                                                theme.white(),
                                            );
                                        }
                                        if pick_resp.clicked() {
                                            toggle_pick = Some(scene.id.clone());
                                        }
                                    }
                                    y += 22.0;
                                    if has_thumb {
                                        let shot_rect = Rect::from_min_size(
                                            egui::pos2(rect.left() + 8.0, y + 6.0),
                                            Vec2::new(inner_w, disp_h),
                                        );
                                        rounded_rect(
                                            &painter,
                                            shot_rect,
                                            6,
                                            theme.surface_alt(),
                                            None,
                                        );
                                        if let Some(tex) = &thumb_tex {
                                            let size = tex.resolution_vec2();
                                            let scale = (inner_w / size.x).min(disp_h / size.y);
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
                                        y += disp_h + 8.0;
                                    }
                                    if !scene.desc.is_empty() {
                                        let desc = xyz_ui::widgets::ellipsize(
                                            ui,
                                            &scene.desc,
                                            fonts::regular(10.5),
                                            card_w - 16.0,
                                        );
                                        painter.text(
                                            egui::pos2(rect.left() + 8.0, y + 8.0),
                                            egui::Align2::LEFT_CENTER,
                                            desc,
                                            fonts::regular(10.5),
                                            theme.muted(),
                                        );
                                        y += 18.0;
                                    }
                                    // 标签行
                                    let mut tags: Vec<String> =
                                        scene.tags.iter().take(5).map(|(_, v)| v.clone()).collect();
                                    if !scene.extra.is_empty() {
                                        tags.push(scene.extra.clone());
                                    }
                                    let tags_text = tags.join(", ");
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
                                    y += 18.0;
                                    // 元信息行：画幅徽标 + 作品/武器/底色/主题/标记
                                    let badge_rect = Rect::from_min_size(
                                        egui::pos2(rect.left() + 8.0, y),
                                        Vec2::new(24.0, 18.0),
                                    );
                                    let badge_resp = ui.interact(
                                        badge_rect,
                                        ui.scope_id().with(("scene-aspect", &scene.id)),
                                        Sense::click(),
                                    );
                                    rounded_rect(
                                        &painter,
                                        badge_rect,
                                        4,
                                        if is_user {
                                            theme.accent_soft()
                                        } else {
                                            theme.surface_hover()
                                        },
                                        Some(Stroke::new(
                                            1.0,
                                            if is_user {
                                                theme.accent()
                                            } else {
                                                theme.border()
                                            },
                                        )),
                                    );
                                    painter.text(
                                        badge_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        aspect_label(&value),
                                        fonts::regular(10.5),
                                        if is_user {
                                            theme.accent()
                                        } else {
                                            theme.text()
                                        },
                                    );
                                    if badge_resp
                                        .on_hover_text(format!(
                                            "画幅：{}（点击循环 竖/横/通）",
                                            aspect_label(&value)
                                        ))
                                        .clicked()
                                    {
                                        cycle_aspect = Some(scene.id.clone());
                                    }
                                    let mut meta_parts: Vec<String> = Vec::new();
                                    if !scene.work_zh.is_empty() {
                                        meta_parts.push(format!("《{}》", scene.work_zh));
                                    }
                                    if !scene.weapon.is_empty() {
                                        meta_parts.push(scene.weapon.clone());
                                    }
                                    if !scene.bg.is_empty() {
                                        meta_parts.push(scene.bg.clone());
                                    }
                                    if !scene.theme.is_empty() {
                                        meta_parts.push(scene.theme.clone());
                                    }
                                    if scene.manual_only {
                                        meta_parts.push("仅手动".to_owned());
                                    }
                                    if scene.no_role {
                                        meta_parts.push("无角色".to_owned());
                                    }
                                    if scene.role_ok {
                                        meta_parts.push("角色生效".to_owned());
                                    }
                                    if !scene.count_lock.is_empty() {
                                        meta_parts.push(scene.count_lock.clone());
                                    }
                                    let meta = meta_parts.join(" · ");
                                    let meta_shown = xyz_ui::widgets::ellipsize(
                                        ui,
                                        &meta,
                                        fonts::regular(10.0),
                                        card_w - 48.0,
                                    );
                                    painter.text(
                                        egui::pos2(badge_rect.right() + 6.0, badge_rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        meta_shown,
                                        fonts::regular(10.0),
                                        theme.muted(),
                                    );
                                    y += 20.0;
                                    if let Some(profile) = &profile {
                                        let slim = format!(
                                            "收紧取景：关 {} 段 / 清 {} 个字段 / 人数「{}」{}",
                                            profile.sections.len(),
                                            profile.fields.len(),
                                            if scene.count_lock.is_empty() {
                                                "1girl, solo"
                                            } else {
                                                &scene.count_lock
                                            },
                                            if profile.drop_role {
                                                " / 清角色"
                                            } else {
                                                ""
                                            }
                                        );
                                        let shown = xyz_ui::widgets::ellipsize(
                                            ui,
                                            &slim,
                                            fonts::regular(10.0),
                                            card_w - 16.0,
                                        );
                                        painter.text(
                                            egui::pos2(rect.left() + 8.0, y + 8.0),
                                            egui::Align2::LEFT_CENTER,
                                            shown,
                                            fonts::regular(10.0),
                                            theme.accent(),
                                        );
                                    }
                                }
                            });
                        }
                        if filtered.is_empty() {
                            muted_label(ui, &theme, "没有匹配的场景");
                        }
                    });
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(12, 0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(format!("本组 {} 条", filtered.len()))
                                    .font(fonts::regular(10.5))
                                    .color(theme.muted()),
                            );
                        });
                    });
                ui.add_space(10.0);
            });
    }

    if let Some(id) = apply_scene {
        state.wardrobe_apply_scene(&id, ctx.input(|i| i.time));
    }
    if let Some(id) = apply_near {
        state.wardrobe_apply_near_scene(&id, ctx.input(|i| i.time));
    }
    if clear_scene {
        state.wardrobe_clear_scene(ctx.input(|i| i.time));
    }
    if restore_near {
        state.wardrobe_restore_near(ctx.input(|i| i.time));
    }
    if let Some(id) = toggle_fav {
        state.wardrobe_toggle_favorite_scene(&id);
    }
    if let Some(mode) = set_pick_mode {
        state.wardrobe_set_pick_pool_mode(&mode);
    }
    if let Some(id) = toggle_pick {
        state.wardrobe_toggle_pick_pool_id(&id);
    }
    if !select_all.is_empty() {
        for id in select_all {
            if !state.wardrobe.ui.pick_pool.ids.contains(&id) {
                state.wardrobe_toggle_pick_pool_id(&id);
            }
        }
    }
    if clear_pick {
        state.wardrobe_clear_pick_pool();
    }
    if let Some(id) = cycle_aspect {
        let current = {
            let wui = &state.wardrobe.ui;
            let data = state.wardrobe.data.as_ref();
            data.map(|d| scene_aspect_with_overlay(d, &wui.ui.aspect_override, &id))
                .unwrap_or_else(|| "both".to_owned())
        };
        let next = next_scene_aspect(&current).to_owned();
        state.wardrobe.ui.ui.aspect_override.insert(id, next);
        state.wardrobe_persist_state();
        changed = true;
    }
    changed
}

#[allow(clippy::too_many_arguments)]
fn pick_pool_bar(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    wui: &mut crate::screens::wardrobe::persist::WardrobeUiState,
    mode: &str,
    visible_ids: &[String],
    set_mode: &mut Option<String>,
    select_all: &mut Vec<String>,
    clear: &mut bool,
) -> bool {
    let mut changed = false;
    let on = wui.pick_pool.enabled && wui.pick_pool.mode == mode;
    let picked = if wui.pick_pool.mode == mode {
        wui.pick_pool.ids.len()
    } else {
        0
    };
    let label = match mode {
        "pose" => "姿势库",
        "art" => "艺术构图",
        "weapon" => "武器场景",
        _ => "特写搭配",
    };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
        let mut checked = on;
        if checkbox(
            ui,
            theme,
            &mut checked,
            &format!("每次运行自动随机（{label}）"),
        )
        .on_hover_text("打开后每次抽取从勾选的条目里随机换一条（不改你的权重）")
        .changed()
        {
            if checked {
                *set_mode = Some(mode.to_owned());
                *select_all = visible_ids.to_vec();
            } else {
                *set_mode = Some(String::new());
            }
            changed = true;
        }
        muted_label(ui, theme, &format!("已勾选 {picked} 条"));
        if button_sized(
            ui,
            cx,
            ButtonKind::Ghost,
            ButtonSize::Sm,
            "全选本页",
            Some("ListChecks"),
            true,
        )
        .clicked()
        {
            *select_all = visible_ids.to_vec();
            changed = true;
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Ghost,
            ButtonSize::Sm,
            "清空",
            Some("Eraser"),
            true,
        )
        .clicked()
        {
            *clear = true;
            changed = true;
        }
        if on {
            muted_label(ui, theme, "勾选池会压过显式套用的场景；每次抽取只换一条。");
        }
    });
    changed
}

#[allow(dead_code)]
fn _unused(_: &WardrobeData, _: &mut Ui, _: Layout, _: Align) {}
