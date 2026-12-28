//! NoobAI 左侧五个页签：角色 / 画师 / 场景服装 / 细节 / 拼装。

use egui::{
    Align, Align2, Color32, Context, CornerRadius, Id, Layout, Rect, Sense, Stroke, Ui, Vec2,
};
use serde_json::{json, Value};
use xyz_core::anima_library::encode_uri_component;
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button_sized, checkbox, ellipsize, rounded_image, rounded_rect, select, text_area, text_input,
    text_width, ButtonKind, ButtonSize, ToastKind, UiCtx,
};

use super::modals::{cover_uv, gen_image_texture};
use super::{
    flatten_tags, level_label, level_label_by_index, level_num, option_level, option_tags,
    option_zh, spawn_get, spawn_patch_state, spawn_post, spawn_roll, split_csv, LEVELS,
};
use crate::state::AppState;

const PAGE_CHARS: usize = 60;
const PAGE_ARTISTS: usize = 60;
const PAGE_OUTFITS: usize = 48;
const PAGE_SCENES: usize = 48;

fn hash_hue(text: &str) -> f32 {
    let mut hue: u32 = 0;
    for ch in text.chars() {
        hue = (hue.wrapping_mul(31).wrapping_add(ch as u32)) % 360;
    }
    hue as f32
}

fn hsl_color(h: f32, s: f32, l: f32) -> Color32 {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    Color32::from_rgb(
        ((r + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

pub fn show_tab(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    match state.noobai.tab.as_str() {
        "artists" => artists_tab(ui, cx, state, rect, now),
        "scene" => scene_tab(ui, cx, state, rect, now),
        "detail" => detail_tab(ui, cx, state, rect, now),
        "assemble" => assemble_tab(ui, cx, state, rect, now),
        _ => chars_tab(ui, cx, state, rect, now),
    }
}

fn toolbar_frame(ui: &mut Ui, theme: &Theme, add: impl FnOnce(&mut Ui)) -> f32 {
    let start = ui.cursor().min.y;
    let width = ui.available_width();
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(width - 24.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                add(ui);
            });
        });
    let height = ui.cursor().min.y - start;
    let rect = Rect::from_min_size(
        egui::pos2(ui.max_rect().left(), start),
        Vec2::new(ui.max_rect().width(), height),
    );
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, theme.border()),
    );
    height
}

fn banner(ui: &mut Ui, theme: &Theme, accent: bool, add: impl FnOnce(&mut Ui)) {
    let width = ui.available_width();
    let fill = if accent {
        theme.accent_soft()
    } else {
        Color32::TRANSPARENT
    };
    egui::Frame::new()
        .fill(fill)
        .inner_margin(egui::Margin::symmetric(12, 6))
        .show(ui, |ui| {
            ui.set_width(width - 24.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                add(ui);
            });
        });
}

fn chip_button(ui: &mut Ui, theme: &Theme, label: &str, active: bool) -> egui::Response {
    let font = fonts::regular(11.5);
    let w = text_width(ui, label, font.clone()) + 16.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::click());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        6,
        if active {
            theme.accent_soft()
        } else if resp.hovered() {
            theme.surface_hover()
        } else {
            theme.surface_alt()
        },
        Some(Stroke::new(
            1.0,
            if active {
                theme.accent()
            } else {
                theme.border()
            },
        )),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        ellipsize(ui, label, font.clone(), w - 8.0),
        font,
        if active { theme.accent() } else { theme.text() },
    );
    resp
}

fn toggle_button(ui: &mut Ui, theme: &Theme, label: &str, active: bool) -> egui::Response {
    let font = fonts::regular(12.0);
    let w = text_width(ui, label, font.clone()) + 20.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        6,
        if active {
            theme.accent_soft()
        } else if resp.hovered() {
            theme.surface_hover()
        } else {
            theme.surface()
        },
        Some(Stroke::new(
            1.0,
            if active {
                theme.accent()
            } else {
                theme.border()
            },
        )),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        font,
        if active { theme.accent() } else { theme.text() },
    );
    resp
}

fn pager(ui: &mut Ui, cx: &mut UiCtx, theme: &Theme, shown: usize, total: usize) -> bool {
    let mut clicked = false;
    ui.add_space(8.0);
    ui.vertical_centered(|ui| {
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            &format!("加载更多（已显示 {shown} / {total}）"),
            None,
            true,
        )
        .clicked()
        {
            clicked = true;
        }
    });
    let _ = theme;
    clicked
}

fn empty_note(ui: &mut Ui, theme: &Theme, title: &str, hint: &str) {
    ui.add_space(24.0);
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(fonts::bold(13.0))
                .color(theme.text()),
        );
        ui.label(
            egui::RichText::new(hint)
                .font(fonts::regular(11.5))
                .color(theme.muted()),
        );
    });
}

fn fav_star(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    kind: &str,
    id: &str,
    rect: Rect,
    now: f64,
) {
    let favs = state.noobai.favorites(kind);
    let on = favs.contains(id);
    let resp = ui.interact(rect, Id::unique(("noobai-fav", kind, id)), Sense::click());
    if resp.hovered() || on {
        let painter = ui.painter().clone();
        painter.circle_filled(
            rect.center(),
            rect.width() / 2.0,
            Color32::from_black_alpha(120),
        );
        cx.icon(
            ui,
            "Star",
            rect.shrink(rect.width() * 0.22),
            if on {
                Color32::from_rgb(0xfb, 0xbf, 0x24)
            } else {
                Color32::from_white_alpha(220)
            },
        );
    }
    if resp.clicked() {
        let mut set = favs;
        if !set.remove(id) {
            set.insert(id.to_owned());
        }
        let mut list: Vec<String> = set.into_iter().collect();
        list.sort();
        let key = match kind {
            "char" => "char_favorites",
            "outfit" => "outfit_favorites",
            "scene" => "scene_favorites",
            "artist" => "artist_favorites",
            _ => "char_favorites",
        };
        spawn_patch_state(ui.ctx(), state, json!({ key: list }));
        let _ = now;
    }
}

// ── 角色 ────────────────────────────────────────────────────────────

fn chars_tab(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let child = &mut child;
    toolbar_frame(child, &theme, |ui| {
        let mut query = state.noobai.chars_query.clone();
        if text_input(
            ui,
            &theme,
            &mut query,
            "搜索角色 / 作品 / 中文名（含全量索引）",
            220.0,
        )
        .changed()
        {
            state.noobai.chars_query = query.clone();
            state.noobai.chars_shown = PAGE_CHARS;
            state
                .noobai
                .pref_set("chars.query", Value::String(query.clone()), now);
            if !query.trim().is_empty() {
                state.noobai.chars_seq += 1;
                state.noobai.chars_loading = true;
                let seq = state.noobai.chars_seq;
                let path = format!(
                    "/api/character_search?q={}&limit=120",
                    encode_uri_component(query.trim())
                );
                spawn_get(&ctx, state, "char_search", path);
                let _ = seq;
            } else {
                state.noobai.chars_results = None;
                state.noobai.chars_index_total = 0;
                state.noobai.chars_loading = false;
            }
        }
        let works = state
            .noobai
            .characters
            .get("works")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut work_opts: Vec<(String, String)> = vec![(String::new(), "全部作品".to_owned())];
        for w in &works {
            let work = w
                .get("work")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let zh = w
                .get("work_zh")
                .and_then(Value::as_str)
                .unwrap_or(&work)
                .to_owned();
            let count = w.get("count").and_then(Value::as_i64).unwrap_or(0);
            work_opts.push((work, format!("{zh}（{count}）")));
        }
        let mut work = state.noobai.chars_work.clone();
        let work_ref: Vec<(String, &str)> = work_opts
            .iter()
            .map(|(v, l)| (v.clone(), l.as_str()))
            .collect();
        if select(ui, &theme, "noobai-chars-work", &mut work, &work_ref, 150.0) {
            state.noobai.chars_work = work.clone();
            state.noobai.chars_shown = PAGE_CHARS;
            state
                .noobai
                .pref_set("chars.work", Value::String(work), now);
        }
        let mut gender = state.noobai.chars_gender.clone();
        let gender_opts = [
            (String::new(), "全部性别"),
            ("female".to_owned(), "仅看女性"),
            ("male".to_owned(), "仅看男性"),
        ];
        let gender_ref: Vec<(String, &str)> =
            gender_opts.iter().map(|(v, l)| (v.clone(), *l)).collect();
        if select(
            ui,
            &theme,
            "noobai-chars-gender",
            &mut gender,
            &gender_ref,
            110.0,
        ) {
            state.noobai.chars_gender = gender.clone();
            state.noobai.chars_shown = PAGE_CHARS;
            state
                .noobai
                .pref_set("chars.gender", Value::String(gender), now);
        }
        let only_fav = state.noobai.chars_only_fav;
        if toggle_button(ui, &theme, "只看收藏", only_fav).clicked() {
            state.noobai.chars_only_fav = !only_fav;
            state.noobai.chars_shown = PAGE_CHARS;
            state
                .noobai
                .pref_set("chars.onlyFav", Value::Bool(!only_fav), now);
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "随机一位",
            None,
            true,
        )
        .clicked()
        {
            let pool = chars_filtered(state);
            if pool.is_empty() {
                state.push_toast(ToastKind::Error, "当前筛选没有角色", "", now);
            } else {
                let pick = &pool[(xyz_core::anima_library::random_seed() as usize) % pool.len()];
                let tag = pick
                    .get("tag")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                state
                    .noobai
                    .set_setting("selected_roles", Value::String(tag), now);
            }
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "清空选择",
            None,
            true,
        )
        .clicked()
        {
            state
                .noobai
                .set_setting("selected_roles", Value::String(String::new()), now);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let selected = state.noobai.selected_roles().len();
            let label = if state.noobai.chars_loading {
                "正在搜索全量索引…".to_owned()
            } else if selected > 0 {
                format!("已选 {selected} / 2")
            } else {
                String::new()
            };
            if !label.is_empty() {
                ui.label(
                    egui::RichText::new(label)
                        .font(fonts::regular(11.5))
                        .color(theme.muted()),
                );
            }
        });
    });
    // 已选 / 最近
    let selected = state.noobai.selected_roles();
    let recents: Vec<String> = state
        .noobai
        .recents("char")
        .into_iter()
        .filter(|id| chars_find(state, id).is_some())
        .take(8)
        .collect();
    if !selected.is_empty() || !recents.is_empty() {
        let mut remove: Option<String> = None;
        let mut pick_recent: Option<String> = None;
        if !recents.is_empty() {
            banner(child, &theme, false, |ui| {
                ui.label(
                    egui::RichText::new("最近：")
                        .font(fonts::regular(11.5))
                        .color(theme.muted()),
                );
                for id in &recents {
                    let label = chars_find(state, id)
                        .and_then(|c| c.get("zh").and_then(Value::as_str).map(str::to_owned))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| id.clone());
                    if chip_button(ui, &theme, &label, false).clicked() {
                        pick_recent = Some(id.clone());
                    }
                }
            });
        }
        if !selected.is_empty() {
            banner(child, &theme, true, |ui| {
                ui.label(
                    egui::RichText::new("已选角色：")
                        .font(fonts::regular(12.0))
                        .color(theme.text()),
                );
                for tag in &selected {
                    let label = chars_find(state, tag)
                        .and_then(|c| c.get("zh").and_then(Value::as_str).map(str::to_owned))
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| tag.clone());
                    if chip_button(ui, &theme, &label, true)
                        .on_hover_text(format!("{tag}（点击移除）"))
                        .clicked()
                    {
                        remove = Some(tag.clone());
                    }
                }
                ui.label(
                    egui::RichText::new("最多 2 位；已选角色优先于「每次自动换人」")
                        .font(fonts::regular(11.0))
                        .color(theme.muted()),
                );
            });
        }
        if let Some(tag) = pick_recent {
            state
                .noobai
                .set_setting("selected_roles", Value::String(tag), now);
        }
        if let Some(tag) = remove {
            let next: Vec<String> = state
                .noobai
                .selected_roles()
                .into_iter()
                .filter(|t| t != &tag)
                .collect();
            state
                .noobai
                .set_setting("selected_roles", Value::String(next.join("|")), now);
        }
    }
    // 列表
    let all = chars_filtered(state);
    let shown = state.noobai.chars_shown.max(PAGE_CHARS);
    let list: Vec<Value> = all.iter().take(shown).cloned().collect();
    let total = all.len();
    let mut toggle: Option<String> = None;
    let mut fav_click: Option<String> = None;
    egui::ScrollArea::vertical()
        .id_salt("noobai-chars-scroll")
        .auto_shrink([false, false])
        .content_margin(egui::Margin::symmetric(14, 0))
        .show(child, |ui| {
            ui.add_space(8.0);
            if state.noobai.chars_loading {
                ui.label(
                    egui::RichText::new("正在搜索全量角色索引…")
                        .font(fonts::regular(11.5))
                        .color(theme.muted()),
                );
            } else if !state.noobai.chars_query.is_empty() && state.noobai.chars_results.is_some() {
                let n = state
                    .noobai
                    .chars_results
                    .as_ref()
                    .map(Vec::len)
                    .unwrap_or(0);
                ui.label(
                    egui::RichText::new(format!(
                        "全量索引命中 {} 位 · 已显示 {n} 位（继续输入可缩小范围）",
                        state.noobai.chars_index_total
                    ))
                    .font(fonts::regular(11.5))
                    .color(theme.muted()),
                );
            }
            if list.is_empty() {
                if state.noobai.chars_only_fav {
                    empty_note(ui, &theme, "还没有收藏的角色", "点卡片右上角星标收藏");
                } else {
                    empty_note(
                        ui,
                        &theme,
                        "没有匹配的角色",
                        "试试只输入一两个字，或换一个作品筛选",
                    );
                }
                return;
            }
            let gap = 8.0;
            let avail = ui.available_width();
            let cols = (((avail + gap) / (196.0 + gap)).floor() as usize).max(1);
            let card_w = ((avail - gap * (cols - 1) as f32) / cols as f32).max(150.0);
            let card_h = 104.0;
            let mut index = 0usize;
            while index < list.len() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for _ in 0..cols {
                        if index >= list.len() {
                            break;
                        }
                        let c = &list[index];
                        index += 1;
                        let tag = c.get("tag").and_then(Value::as_str).unwrap_or("");
                        let zh = c.get("zh").and_then(Value::as_str).unwrap_or("");
                        let name = if zh.is_empty() { tag } else { zh };
                        let work_zh = c.get("work_zh").and_then(Value::as_str).unwrap_or("");
                        let work = c.get("work").and_then(Value::as_str).unwrap_or("");
                        let sub = if work_zh.is_empty() { work } else { work_zh };
                        let py = c.get("pinyin_abbr").and_then(Value::as_str).unwrap_or("");
                        let level = c.get("level").and_then(Value::as_i64).unwrap_or(0);
                        let on = selected.iter().any(|t| t == tag);
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                        let painter = ui.painter().clone();
                        let fill = if on {
                            theme.accent_soft()
                        } else if resp.hovered() {
                            theme.surface_hover()
                        } else {
                            theme.surface()
                        };
                        rounded_rect(
                            &painter,
                            rect,
                            8,
                            fill,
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
                        if on {
                            painter.rect_filled(
                                Rect::from_min_size(
                                    egui::pos2(rect.left(), rect.top() + 10.0),
                                    Vec2::new(2.0, rect.height() - 20.0),
                                ),
                                CornerRadius::same(2),
                                theme.accent(),
                            );
                        }
                        let avatar = Rect::from_min_size(
                            egui::pos2(rect.left() + 10.0, rect.top() + 9.0),
                            Vec2::splat(28.0),
                        );
                        rounded_rect(
                            &painter,
                            avatar,
                            6,
                            hsl_color(hash_hue(tag), 0.42, 0.44),
                            None,
                        );
                        let initial: String = name.chars().take(1).collect();
                        painter.text(
                            avatar.center(),
                            Align2::CENTER_CENTER,
                            initial,
                            fonts::bold(13.0),
                            Color32::WHITE,
                        );
                        let name_x = avatar.right() + 8.0;
                        let name_w = (rect.right() - 34.0 - name_x).max(30.0);
                        painter.text(
                            egui::pos2(name_x, rect.top() + 20.0),
                            Align2::LEFT_CENTER,
                            ellipsize(ui, name, fonts::bold(13.0), name_w),
                            fonts::bold(13.0),
                            theme.text(),
                        );
                        if !py.is_empty() {
                            let py_w = text_width(ui, py, fonts::mono(10.0)) + 8.0;
                            let py_rect = Rect::from_min_size(
                                egui::pos2(name_x, rect.top() + 32.0),
                                Vec2::new(py_w, 15.0),
                            );
                            rounded_rect(&painter, py_rect, 4, theme.surface_hover(), None);
                            painter.text(
                                py_rect.center(),
                                Align2::CENTER_CENTER,
                                py,
                                fonts::mono(10.0),
                                theme.muted(),
                            );
                        }
                        painter.text(
                            egui::pos2(name_x, rect.top() + 56.0),
                            Align2::LEFT_CENTER,
                            ellipsize(ui, sub, fonts::regular(11.5), name_w),
                            fonts::regular(11.5),
                            theme.muted(),
                        );
                        let appearance = c
                            .get("appearance")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        let mut tx = rect.left() + 10.0;
                        let tag_y = rect.bottom() - 24.0;
                        for item in appearance.iter().take(3) {
                            let text = item.as_str().unwrap_or("");
                            if text.is_empty() {
                                continue;
                            }
                            let w = text_width(ui, text, fonts::mono(10.5)) + 10.0;
                            if tx + w > rect.right() - 10.0 {
                                break;
                            }
                            let tag_rect =
                                Rect::from_min_size(egui::pos2(tx, tag_y), Vec2::new(w, 17.0));
                            rounded_rect(&painter, tag_rect, 4, theme.surface_hover(), None);
                            painter.text(
                                tag_rect.center(),
                                Align2::CENTER_CENTER,
                                text,
                                fonts::mono(10.5),
                                theme.muted(),
                            );
                            tx += w + 4.0;
                        }
                        if level > 0 {
                            let lv = format!("L{level}");
                            let lv_w = text_width(ui, &lv, fonts::regular(10.0)) + 10.0;
                            let lv_rect = Rect::from_min_size(
                                egui::pos2(rect.right() - 10.0 - lv_w, rect.bottom() - 26.0),
                                Vec2::new(lv_w, 16.0),
                            );
                            rounded_rect(&painter, lv_rect, 8, theme.warning_soft(), None);
                            painter.text(
                                lv_rect.center(),
                                Align2::CENTER_CENTER,
                                lv,
                                fonts::regular(10.0),
                                theme.warning(),
                            );
                        }
                        let star_rect = Rect::from_min_size(
                            egui::pos2(rect.right() - 30.0, rect.top() + 5.0),
                            Vec2::splat(24.0),
                        );
                        let star_resp = ui.interact(
                            star_rect,
                            Id::unique(("noobai-char-fav", tag)),
                            Sense::click(),
                        );
                        if star_resp.clicked() {
                            fav_click = Some(tag.to_owned());
                        } else if resp.clicked() {
                            toggle = Some(tag.to_owned());
                        }
                        fav_star(ui, cx, state, "char", tag, star_rect, now);
                    }
                });
                ui.add_space(gap);
            }
            if total > list.len() && pager(ui, cx, &theme, list.len(), total) {
                state.noobai.chars_shown = shown + PAGE_CHARS;
            }
        });
    if let Some(tag) = toggle {
        let mut set = state.noobai.selected_roles();
        if let Some(pos) = set.iter().position(|t| t == &tag) {
            set.remove(pos);
        } else if set.len() >= 2 {
            state.push_toast(ToastKind::Error, "最多同时选择 2 位角色", "", now);
        } else {
            set.push(tag.clone());
            push_recent(state, &ctx, "char", &tag);
        }
        state
            .noobai
            .set_setting("selected_roles", Value::String(set.join("|")), now);
    }
    let _ = fav_click;
}

fn push_recent(state: &mut AppState, ctx: &Context, kind: &str, id: &str) {
    let key = match kind {
        "char" => "recent_chars",
        "outfit" => "recent_outfits",
        "scene" => "recent_scenes",
        "artist" => "recent_artists",
        _ => return,
    };
    let mut list = state.noobai.recents(kind);
    list.retain(|x| x != id);
    list.insert(0, id.to_owned());
    list.truncate(12);
    spawn_patch_state(ctx, state, json!({ key: list }));
}

fn chars_find(state: &AppState, tag: &str) -> Option<Value> {
    let list = state
        .noobai
        .characters
        .get("characters")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some(hit) = list
        .iter()
        .find(|c| c.get("tag").and_then(Value::as_str) == Some(tag))
    {
        return Some(hit.clone());
    }
    state
        .noobai
        .chars_results
        .as_ref()
        .and_then(|res| {
            res.iter()
                .find(|c| c.get("tag").and_then(Value::as_str) == Some(tag))
        })
        .cloned()
}

fn chars_filtered(state: &AppState) -> Vec<Value> {
    let q = state.noobai.chars_query.trim().to_lowercase();
    let work = state.noobai.chars_work.clone();
    let gender = state.noobai.chars_gender.clone();
    let only_fav = state.noobai.chars_only_fav;
    let favs = state.noobai.favorites("char");
    let pool: Vec<Value> = if !q.is_empty() && state.noobai.chars_results.is_some() {
        state.noobai.chars_results.clone().unwrap_or_default()
    } else {
        state
            .noobai
            .characters
            .get("characters")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    pool.into_iter()
        .filter(|c| {
            let tag = c.get("tag").and_then(Value::as_str).unwrap_or("");
            if only_fav && !favs.contains(tag) {
                return false;
            }
            if !work.is_empty() && c.get("work").and_then(Value::as_str) != Some(work.as_str()) {
                return false;
            }
            let core = c.get("core").and_then(Value::as_str).unwrap_or("");
            if gender == "male" && !core.contains("1boy") {
                return false;
            }
            if gender == "female" && core.contains("1boy") {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            let zh = c.get("zh").and_then(Value::as_str).unwrap_or("");
            let work_zh = c.get("work_zh").and_then(Value::as_str).unwrap_or("");
            let py = c.get("pinyin_abbr").and_then(Value::as_str).unwrap_or("");
            let work = c.get("work").and_then(Value::as_str).unwrap_or("");
            let aliases = c
                .get("aliases")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut fields: Vec<String> = vec![
                tag.to_owned(),
                zh.to_owned(),
                work.to_owned(),
                work_zh.to_owned(),
                py.to_owned(),
            ];
            for a in aliases {
                if let Some(s) = a.as_str() {
                    fields.push(s.to_owned());
                }
            }
            fields
                .iter()
                .any(|s| !s.is_empty() && s.to_lowercase().contains(&q))
        })
        .collect()
}

// ── 画师 ────────────────────────────────────────────────────────────

fn artists_tab(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let total_all = state
        .noobai
        .artists
        .get("total_index_count")
        .and_then(Value::as_i64)
        .unwrap_or(42197);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let child = &mut child;
    toolbar_frame(child, &theme, |ui| {
        let scope = state.noobai.artists_scope.clone();
        if toggle_button(ui, &theme, "🌟 精选名家 (600)", scope != "all").clicked()
            && scope == "all"
        {
            state.noobai.artists_scope = "curated".to_owned();
            state.noobai.artists_shown = PAGE_ARTISTS;
            state
                .noobai
                .pref_set("artists.scope", Value::String("curated".to_owned()), now);
            if !state.noobai.artists_query.trim().is_empty() {
                let q = state.noobai.artists_query.trim().to_owned();
                state.noobai.artists_loading = true;
                spawn_get(
                    &ctx,
                    state,
                    "artist_search",
                    format!(
                        "/api/artist_search?q={}&scope=curated&style={}&sort={}&limit=120",
                        encode_uri_component(&q),
                        encode_uri_component(&state.noobai.artists_style),
                        encode_uri_component(&state.noobai.artists_sort)
                    ),
                );
            } else {
                state.noobai.artists_results = None;
                state.noobai.artists_loading = false;
            }
        }
        if toggle_button(
            ui,
            &theme,
            &format!("📚 全量索引 ({total_all} 位)"),
            scope == "all",
        )
        .clicked()
            && scope != "all"
        {
            state.noobai.artists_scope = "all".to_owned();
            state.noobai.artists_shown = PAGE_ARTISTS;
            state
                .noobai
                .pref_set("artists.scope", Value::String("all".to_owned()), now);
            let q = state.noobai.artists_query.trim().to_owned();
            state.noobai.artists_loading = true;
            spawn_get(
                &ctx,
                state,
                "artist_search",
                format!(
                    "/api/artist_search?q={}&scope=all&style={}&sort={}&limit=120",
                    encode_uri_component(&q),
                    encode_uri_component(&state.noobai.artists_style),
                    encode_uri_component(&state.noobai.artists_sort)
                ),
            );
        }
        let mut query = state.noobai.artists_query.clone();
        if text_input(
            ui,
            &theme,
            &mut query,
            &format!("搜索画师（中文/英文/拼音），含 {total_all} 全量画师库…"),
            220.0,
        )
        .changed()
        {
            state.noobai.artists_query = query.clone();
            state.noobai.artists_shown = PAGE_ARTISTS;
            state
                .noobai
                .pref_set("artists.query", Value::String(query.clone()), now);
            if !query.trim().is_empty() || state.noobai.artists_scope == "all" {
                state.noobai.artists_loading = true;
                spawn_get(
                    &ctx,
                    state,
                    "artist_search",
                    format!(
                        "/api/artist_search?q={}&scope={}&style={}&sort={}&limit=120",
                        encode_uri_component(query.trim()),
                        encode_uri_component(&state.noobai.artists_scope),
                        encode_uri_component(&state.noobai.artists_style),
                        encode_uri_component(&state.noobai.artists_sort)
                    ),
                );
            } else {
                state.noobai.artists_results = None;
                state.noobai.artists_index_total = 0;
                state.noobai.artists_loading = false;
            }
        }
        let styles: Vec<String> = state
            .noobai
            .artists
            .get("styles")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_else(|| {
                vec![
                    "唯美厚涂".to_owned(),
                    "二次元萌系".to_owned(),
                    "轻小说插画".to_owned(),
                    "赛博机械".to_owned(),
                    "经典复古".to_owned(),
                    "水彩梦幻".to_owned(),
                ]
            });
        let mut style_opts: Vec<(String, String)> = vec![(String::new(), "全部风格".to_owned())];
        for s in &styles {
            style_opts.push((s.clone(), s.clone()));
        }
        let mut style = state.noobai.artists_style.clone();
        let style_ref: Vec<(String, &str)> = style_opts
            .iter()
            .map(|(v, l)| (v.clone(), l.as_str()))
            .collect();
        if select(
            ui,
            &theme,
            "noobai-artists-style",
            &mut style,
            &style_ref,
            120.0,
        ) {
            state.noobai.artists_style = style.clone();
            state.noobai.artists_shown = PAGE_ARTISTS;
            state
                .noobai
                .pref_set("artists.style", Value::String(style.clone()), now);
            if !state.noobai.artists_query.trim().is_empty() || state.noobai.artists_scope == "all"
            {
                state.noobai.artists_loading = true;
                spawn_get(
                    &ctx,
                    state,
                    "artist_search",
                    format!(
                        "/api/artist_search?q={}&scope={}&style={}&sort={}&limit=120",
                        encode_uri_component(state.noobai.artists_query.trim()),
                        encode_uri_component(&state.noobai.artists_scope),
                        encode_uri_component(&style),
                        encode_uri_component(&state.noobai.artists_sort)
                    ),
                );
            }
        }
        let mut sort = state.noobai.artists_sort.clone();
        let sort_opts = [
            ("hot".to_owned(), "按热度 (作品数)"),
            ("name".to_owned(), "按名称排序"),
        ];
        let sort_ref: Vec<(String, &str)> =
            sort_opts.iter().map(|(v, l)| (v.clone(), *l)).collect();
        if select(
            ui,
            &theme,
            "noobai-artists-sort",
            &mut sort,
            &sort_ref,
            130.0,
        ) {
            state.noobai.artists_sort = sort.clone();
            state.noobai.artists_shown = PAGE_ARTISTS;
            state
                .noobai
                .pref_set("artists.sort", Value::String(sort.clone()), now);
            if !state.noobai.artists_query.trim().is_empty() || state.noobai.artists_scope == "all"
            {
                state.noobai.artists_loading = true;
                spawn_get(
                    &ctx,
                    state,
                    "artist_search",
                    format!(
                        "/api/artist_search?q={}&scope={}&style={}&sort={}&limit=120",
                        encode_uri_component(state.noobai.artists_query.trim()),
                        encode_uri_component(&state.noobai.artists_scope),
                        encode_uri_component(&state.noobai.artists_style),
                        encode_uri_component(&sort)
                    ),
                );
            }
        }
        let only_fav = state.noobai.artists_only_fav;
        if toggle_button(ui, &theme, "只看收藏", only_fav).clicked() {
            state.noobai.artists_only_fav = !only_fav;
            state.noobai.artists_shown = PAGE_ARTISTS;
            state
                .noobai
                .pref_set("artists.onlyFav", Value::Bool(!only_fav), now);
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "随机画师",
            None,
            true,
        )
        .clicked()
        {
            if state.noobai.artists_scope == "all" {
                spawn_get(
                    &ctx,
                    state,
                    "artist_random",
                    format!(
                        "/api/artist_random?scope=all&style={}",
                        encode_uri_component(&state.noobai.artists_style)
                    ),
                );
            } else {
                let pool = artists_filtered(state);
                if pool.is_empty() {
                    state.push_toast(ToastKind::Error, "当前筛选没有画师", "", now);
                } else {
                    let pick =
                        &pool[(xyz_core::anima_library::random_seed() as usize) % pool.len()];
                    let tag = pick
                        .get("tag")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let zh = pick
                        .get("zh")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&tag)
                        .to_owned();
                    state
                        .noobai
                        .set_setting("selected_artists", Value::String(tag), now);
                    state.push_toast(ToastKind::Info, "已选择画师", zh, now);
                }
            }
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "清空选择",
            None,
            true,
        )
        .clicked()
        {
            state
                .noobai
                .set_setting("selected_artists", Value::String(String::new()), now);
        }
        let mut auto_pick = state.noobai.setting_bool("artist_pick", false);
        if checkbox(ui, &theme, &mut auto_pick, "自动随机抽取画师").changed() {
            state
                .noobai
                .set_setting("artist_pick", Value::Bool(auto_pick), now);
        }
    });
    // 范围说明横幅
    banner(child, &theme, false, |ui| {
        let text = if state.noobai.artists_scope == "all" {
            format!(
                "📚 全量索引模式：已接入 Danbooru 全网 {total_all} 位画师（按帖子量热度从高到低排列，支持无限分页浏览）"
            )
        } else {
            "🌟 精选名家模式：已展示 600 位核心顶流名家（配中文译名、双图悬停切图、风格标签与风格解析）。需要浏览全网画师请点上方【全量索引】或直接搜索。".to_owned()
        };
        ui.label(
            egui::RichText::new(text)
                .font(fonts::regular(11.5))
                .color(theme.muted()),
        );
    });
    let selected = state.noobai.selected_artists();
    let recents = state.noobai.recents("artist");
    if !selected.is_empty() {
        let mut remove: Option<String> = None;
        banner(child, &theme, true, |ui| {
            ui.label(
                egui::RichText::new("已选画师：")
                    .font(fonts::regular(12.0))
                    .color(theme.text()),
            );
            for tag in &selected {
                let label = artists_find(state, tag)
                    .and_then(|a| a.get("zh").and_then(Value::as_str).map(str::to_owned))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| tag.clone());
                if chip_button(ui, &theme, &label, true)
                    .on_hover_text("点击移除画师")
                    .clicked()
                {
                    remove = Some(tag.clone());
                }
            }
            ui.label(
                egui::RichText::new("最多 2 位；支持 WLOP、深井凉介、Ciloranko 等融合风格")
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
        });
        if let Some(tag) = remove {
            let next: Vec<String> = selected.iter().filter(|t| *t != &tag).cloned().collect();
            state
                .noobai
                .set_setting("selected_artists", Value::String(next.join(", ")), now);
        }
    }
    if !recents.is_empty() {
        let mut pick: Option<String> = None;
        banner(child, &theme, false, |ui| {
            ui.label(
                egui::RichText::new("最近使用：")
                    .font(fonts::regular(11.5))
                    .color(theme.muted()),
            );
            for tag in recents.iter().take(10) {
                let label = artists_find(state, tag)
                    .and_then(|a| a.get("zh").and_then(Value::as_str).map(str::to_owned))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| tag.clone());
                if chip_button(ui, &theme, &label, false)
                    .on_hover_text(format!("点击选择 {tag}"))
                    .clicked()
                {
                    pick = Some(tag.clone());
                }
            }
        });
        if let Some(tag) = pick {
            let mut next = state.noobai.selected_artists();
            if let Some(pos) = next.iter().position(|t| t == &tag) {
                next.remove(pos);
            } else {
                if next.len() >= 2 {
                    next.remove(0);
                }
                next.push(tag.clone());
                push_recent(state, &ctx, "artist", &tag);
            }
            state
                .noobai
                .set_setting("selected_artists", Value::String(next.join(", ")), now);
        }
    }
    let is_server_mode =
        state.noobai.artists_scope == "all" || !state.noobai.artists_query.trim().is_empty();
    let all = artists_filtered(state);
    let shown = state.noobai.artists_shown.max(PAGE_ARTISTS);
    let list: Vec<Value> = if is_server_mode {
        all.clone()
    } else {
        all.iter().take(shown).cloned().collect()
    };
    let total = all.len();
    let mut toggle: Option<String> = None;
    let mut hovered_artist: Option<String> = None;
    egui::ScrollArea::vertical()
        .id_salt("noobai-artists-scroll")
        .auto_shrink([false, false])
        .content_margin(egui::Margin::symmetric(14, 0))
        .show(child, |ui| {
            ui.add_space(8.0);
            if state.noobai.artists_loading {
                ui.label(
                    egui::RichText::new(format!("正在从 {total_all} 位全量画师库检索…"))
                        .font(fonts::regular(11.5))
                        .color(theme.muted()),
                );
            } else if !state.noobai.artists_query.trim().is_empty()
                && state.noobai.artists_results.is_some()
            {
                let n = state
                    .noobai
                    .artists_results
                    .as_ref()
                    .map(Vec::len)
                    .unwrap_or(0);
                ui.label(
                    egui::RichText::new(format!(
                        "全量索引命中 {} 位 · 已显示 {n} 位（继续输入缩小范围）",
                        state.noobai.artists_index_total
                    ))
                    .font(fonts::regular(11.5))
                    .color(theme.muted()),
                );
            }
            if list.is_empty() {
                if state.noobai.artists_only_fav {
                    empty_note(ui, &theme, "还没有收藏的画师", "点卡片右上角星标收藏");
                } else {
                    empty_note(
                        ui,
                        &theme,
                        "没有匹配的画师",
                        "试试输入中文名、拼音缩写或英文 tag 搜索",
                    );
                }
                return;
            }
            let gap = 10.0;
            let avail = ui.available_width();
            let cols = (((avail + gap) / (185.0 + gap)).floor() as usize).max(1);
            let card_w = ((avail - gap * (cols - 1) as f32) / cols as f32).max(150.0);
            let cover_h = card_w * 4.0 / 3.0;
            let card_h = 8.0 + cover_h + 7.0 + 40.0 + 7.0 + 30.0 + 7.0 + 16.0 + 8.0;
            let mut index = 0usize;
            while index < list.len() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for _ in 0..cols {
                        if index >= list.len() {
                            break;
                        }
                        let a = &list[index];
                        index += 1;
                        let tag = a.get("tag").and_then(Value::as_str).unwrap_or("");
                        let zh = a.get("zh").and_then(Value::as_str).unwrap_or("");
                        let name = if zh.is_empty() { tag } else { zh };
                        let py = a.get("pinyin_abbr").and_then(Value::as_str).unwrap_or("");
                        let style = a.get("style").and_then(Value::as_str).unwrap_or("");
                        let desc = a.get("desc").and_then(Value::as_str).unwrap_or("");
                        let post_count = a.get("post_count").and_then(Value::as_i64).unwrap_or(0);
                        let has_thumb =
                            a.get("has_thumb").and_then(Value::as_bool).unwrap_or(false);
                        let id = a.get("id").and_then(Value::as_str).unwrap_or("");
                        let on = selected.iter().any(|t| t == tag);
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                        let painter = ui.painter().clone();
                        let fill = if on {
                            theme.accent_soft()
                        } else if resp.hovered() {
                            theme.surface_hover()
                        } else {
                            theme.surface()
                        };
                        rounded_rect(
                            &painter,
                            rect,
                            8,
                            fill,
                            Some(Stroke::new(
                                if on { 2.0 } else { 1.0 },
                                if on {
                                    theme.accent()
                                } else if resp.hovered() {
                                    theme.border_strong()
                                } else {
                                    theme.border()
                                },
                            )),
                        );
                        let cover = Rect::from_min_size(
                            rect.min + Vec2::splat(8.0),
                            Vec2::new(card_w - 16.0, cover_h),
                        );
                        rounded_rect(&painter, cover, 6, Color32::from_black_alpha(90), None);
                        let mut drew_thumb = false;
                        if has_thumb && !id.is_empty() {
                            let variant = if state.noobai.artist_hover.as_deref() == Some(tag) {
                                "p2"
                            } else {
                                "p1"
                            };
                            let url = format!("/api/artist_thumb?id={id}&v={variant}");
                            if let Some((tex_id, size)) = gen_image_texture(ui.ctx(), state, &url) {
                                let (u0, v0, u1, v1) = cover_uv(size, cover.size());
                                rounded_image(
                                    &painter,
                                    tex_id,
                                    cover,
                                    CornerRadius::same(6),
                                    Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1)),
                                    Color32::WHITE,
                                );
                                drew_thumb = true;
                            }
                        }
                        if !drew_thumb {
                            let av = Rect::from_center_size(
                                egui::pos2(cover.center().x, cover.center().y - 12.0),
                                Vec2::splat(40.0),
                            );
                            painter.circle_filled(
                                av.center(),
                                20.0,
                                hsl_color(hash_hue(tag), 0.62, 0.66),
                            );
                            let initial: String =
                                name.chars().take(1).collect::<String>().to_uppercase();
                            painter.text(
                                av.center(),
                                Align2::CENTER_CENTER,
                                initial,
                                fonts::bold(18.0),
                                Color32::WHITE,
                            );
                            painter.text(
                                egui::pos2(cover.center().x, cover.center().y + 22.0),
                                Align2::CENTER_CENTER,
                                ellipsize(ui, tag, fonts::mono(10.5), cover.width() - 12.0),
                                fonts::mono(10.5),
                                theme.muted(),
                            );
                        }
                        if !style.is_empty() {
                            let w = text_width(ui, style, fonts::regular(10.0)) + 10.0;
                            let badge = Rect::from_min_size(
                                cover.min + Vec2::new(6.0, 6.0),
                                Vec2::new(w, 16.0),
                            );
                            rounded_rect(&painter, badge, 4, Color32::from_black_alpha(165), None);
                            painter.text(
                                badge.center(),
                                Align2::CENTER_CENTER,
                                style,
                                fonts::regular(10.0),
                                Color32::from_rgb(0xd7, 0xbd, 0xe2),
                            );
                        }
                        let star_rect = Rect::from_min_size(
                            egui::pos2(cover.right() - 30.0, cover.top() + 5.0),
                            Vec2::splat(24.0),
                        );
                        let star_resp = ui.interact(
                            star_rect,
                            Id::unique(("noobai-artist-fav", tag)),
                            Sense::click(),
                        );
                        fav_star(ui, cx, state, "artist", tag, star_rect, now);
                        let info_y = cover.bottom() + 7.0;
                        painter.text(
                            egui::pos2(rect.left() + 8.0, info_y + 8.0),
                            Align2::LEFT_CENTER,
                            ellipsize(ui, name, fonts::bold(13.0), card_w - 60.0),
                            fonts::bold(13.0),
                            theme.text(),
                        );
                        if !py.is_empty() {
                            let py_w = text_width(ui, py, fonts::mono(10.0)) + 8.0;
                            let py_rect = Rect::from_min_size(
                                egui::pos2(rect.right() - 8.0 - py_w, info_y + 1.0),
                                Vec2::new(py_w, 15.0),
                            );
                            rounded_rect(&painter, py_rect, 4, theme.surface_hover(), None);
                            painter.text(
                                py_rect.center(),
                                Align2::CENTER_CENTER,
                                py,
                                fonts::mono(10.0),
                                theme.muted(),
                            );
                        }
                        let tag_rect = Rect::from_min_size(
                            egui::pos2(rect.left() + 8.0, info_y + 22.0),
                            Vec2::new(card_w - 16.0, 18.0),
                        );
                        rounded_rect(&painter, tag_rect, 4, theme.surface_hover(), None);
                        painter.text(
                            egui::pos2(tag_rect.left() + 5.0, tag_rect.center().y),
                            Align2::LEFT_CENTER,
                            ellipsize(ui, tag, fonts::mono(11.0), tag_rect.width() - 10.0),
                            fonts::mono(11.0),
                            theme.muted(),
                        );
                        let desc_y = info_y + 46.0;
                        let desc_text = if !desc.is_empty() {
                            desc.to_owned()
                        } else if post_count > 0 {
                            format!("Danbooru 收录作品 {post_count} 篇")
                        } else {
                            String::new()
                        };
                        if !desc_text.is_empty() {
                            let galley = ui.painter().layout(
                                desc_text,
                                fonts::regular(11.0),
                                theme.muted(),
                                card_w - 16.0,
                            );
                            let clip = painter.with_clip_rect(Rect::from_min_size(
                                egui::pos2(rect.left() + 8.0, desc_y),
                                Vec2::new(card_w - 16.0, 30.0),
                            ));
                            clip.galley(
                                egui::pos2(rect.left() + 8.0, desc_y),
                                galley,
                                theme.muted(),
                            );
                        }
                        let meta_y = rect.bottom() - 18.0;
                        if !style.is_empty() {
                            let w = text_width(ui, style, fonts::regular(10.0)) + 10.0;
                            let badge = Rect::from_min_size(
                                egui::pos2(rect.left() + 8.0, meta_y),
                                Vec2::new(w, 16.0),
                            );
                            rounded_rect(
                                &painter,
                                badge,
                                4,
                                Color32::from_rgba_unmultiplied(142, 68, 173, 51),
                                Some(Stroke::new(
                                    1.0,
                                    Color32::from_rgba_unmultiplied(142, 68, 173, 102),
                                )),
                            );
                            painter.text(
                                badge.center(),
                                Align2::CENTER_CENTER,
                                style,
                                fonts::regular(10.0),
                                Color32::from_rgb(0xd7, 0xbd, 0xe2),
                            );
                        }
                        if post_count > 0 {
                            painter.text(
                                egui::pos2(rect.right() - 8.0, meta_y + 8.0),
                                Align2::RIGHT_CENTER,
                                format!("{post_count} 篇"),
                                fonts::regular(10.5),
                                theme.muted(),
                            );
                        }
                        if resp.hovered() {
                            hovered_artist = Some(tag.to_owned());
                        }
                        if star_resp.clicked() {
                            // fav_star 已处理
                        } else if resp.clicked() {
                            toggle = Some(tag.to_owned());
                        }
                    }
                });
                ui.add_space(gap);
            }
            if !is_server_mode && total > list.len() && pager(ui, cx, &theme, list.len(), total) {
                state.noobai.artists_shown = shown + PAGE_ARTISTS;
            }
        });
    if state.noobai.artist_hover != hovered_artist {
        state.noobai.artist_hover = hovered_artist;
    }
    if let Some(tag) = toggle {
        let mut next = state.noobai.selected_artists();
        if let Some(pos) = next.iter().position(|t| t == &tag) {
            next.remove(pos);
        } else {
            if next.len() >= 2 {
                next.remove(0);
            }
            next.push(tag.clone());
            push_recent(state, &ctx, "artist", &tag);
        }
        state
            .noobai
            .set_setting("selected_artists", Value::String(next.join(", ")), now);
    }
}

fn artists_find(state: &AppState, tag: &str) -> Option<Value> {
    let list = state
        .noobai
        .artists
        .get("artists")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some(hit) = list
        .iter()
        .find(|a| a.get("tag").and_then(Value::as_str) == Some(tag))
    {
        return Some(hit.clone());
    }
    state
        .noobai
        .artists_results
        .as_ref()
        .and_then(|res| {
            res.iter()
                .find(|a| a.get("tag").and_then(Value::as_str) == Some(tag))
        })
        .cloned()
}

fn artists_filtered(state: &AppState) -> Vec<Value> {
    let scope = state.noobai.artists_scope.clone();
    let query = state.noobai.artists_query.trim().to_owned();
    if scope == "all" || !query.is_empty() {
        return state.noobai.artists_results.clone().unwrap_or_default();
    }
    let list = state
        .noobai
        .artists
        .get("artists")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let style = state.noobai.artists_style.clone();
    let only_fav = state.noobai.artists_only_fav;
    let favs = state.noobai.favorites("artist");
    let sort = state.noobai.artists_sort.clone();
    let mut pool: Vec<Value> = list
        .into_iter()
        .filter(|a| {
            let tag = a.get("tag").and_then(Value::as_str).unwrap_or("");
            if !style.is_empty() && a.get("style").and_then(Value::as_str) != Some(style.as_str()) {
                return false;
            }
            if only_fav && !favs.contains(tag) {
                return false;
            }
            true
        })
        .collect();
    if sort == "name" {
        pool.sort_by(|a, b| {
            let ka = a
                .get("zh")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .or_else(|| a.get("tag").and_then(Value::as_str))
                .unwrap_or("");
            let kb = b
                .get("zh")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .or_else(|| b.get("tag").and_then(Value::as_str))
                .unwrap_or("");
            ka.to_lowercase().cmp(&kb.to_lowercase())
        });
    } else {
        pool.sort_by(|a, b| {
            let ca = a.get("post_count").and_then(Value::as_i64).unwrap_or(0);
            let cb = b.get("post_count").and_then(Value::as_i64).unwrap_or(0);
            cb.cmp(&ca)
        });
    }
    pool
}

// ── 场景服装 ────────────────────────────────────────────────────────

fn scene_tab(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let outfits_count = state
        .noobai
        .outfits
        .get("outfits")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let scenes_count = state
        .noobai
        .scenes
        .get("scenes")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let child = &mut child;
    // 二级分段
    let seg_h = 36.0;
    let seg_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), seg_h));
    let painter = child.painter().clone();
    painter.line_segment(
        [seg_rect.left_bottom(), seg_rect.right_bottom()],
        Stroke::new(1.0, theme.border()),
    );
    let mut x = seg_rect.left() + 12.0;
    for (id, label, count) in [
        ("outfits", "服装", outfits_count),
        ("scenes", "场景", scenes_count),
    ] {
        let active = state.noobai.sub_scene == id;
        let font = if active {
            fonts::bold(12.0)
        } else {
            fonts::regular(12.0)
        };
        let w = text_width(child, label, font.clone())
            + text_width(child, &count.to_string(), fonts::mono(10.5))
            + 26.0;
        let btn_rect = Rect::from_min_size(egui::pos2(x, seg_rect.top() + 6.0), Vec2::new(w, 24.0));
        let resp = child.interact(btn_rect, Id::unique(("noobai-seg", id)), Sense::click());
        rounded_rect(
            &painter,
            btn_rect,
            6,
            if active || resp.hovered() {
                theme.surface_hover()
            } else {
                Color32::TRANSPARENT
            },
            None,
        );
        painter.text(
            egui::pos2(btn_rect.left() + 10.0, btn_rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            if active { theme.text() } else { theme.muted() },
        );
        painter.text(
            egui::pos2(btn_rect.right() - 10.0, btn_rect.center().y),
            Align2::RIGHT_CENTER,
            count.to_string(),
            fonts::mono(10.5),
            theme.muted(),
        );
        if resp.clicked() {
            state.noobai.sub_scene = id.to_owned();
            state
                .noobai
                .pref_set("sub.scene", Value::String(id.to_owned()), now);
        }
        x += w + 2.0;
    }
    let sub_rect = Rect::from_min_max(egui::pos2(rect.left(), seg_rect.bottom()), rect.max);
    let mut sub = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(sub_rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    if state.noobai.sub_scene == "outfits" {
        outfits_pane(&mut sub, cx, state, sub_rect, now);
    } else {
        scenes_pane(&mut sub, cx, state, sub_rect, now);
    }
}

fn outfits_pane(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let child = &mut child;
    toolbar_frame(child, &theme, |ui| {
        let mut query = state.noobai.outfits_query.clone();
        if text_input(ui, &theme, &mut query, "搜索服装 / 标签", 200.0).changed() {
            state.noobai.outfits_query = query.clone();
            state.noobai.outfits_shown = PAGE_OUTFITS;
            state
                .noobai
                .pref_set("outfits.query", Value::String(query), now);
        }
        let cats = state
            .noobai
            .outfits
            .get("categories")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut cat_opts: Vec<(String, String)> = vec![(String::new(), "全部分类".to_owned())];
        for c in &cats {
            let id = c.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
            let zh = c
                .get("zh")
                .and_then(Value::as_str)
                .unwrap_or(&id)
                .to_owned();
            cat_opts.push((id, zh));
        }
        let mut cat = state.noobai.outfits_cat.clone();
        let cat_ref: Vec<(String, &str)> = cat_opts
            .iter()
            .map(|(v, l)| (v.clone(), l.as_str()))
            .collect();
        if select(ui, &theme, "noobai-outfits-cat", &mut cat, &cat_ref, 130.0) {
            state.noobai.outfits_cat = cat.clone();
            state.noobai.outfits_shown = PAGE_OUTFITS;
            state
                .noobai
                .pref_set("outfits.cat", Value::String(cat), now);
        }
        let only_fav = state.noobai.outfits_only_fav;
        if toggle_button(ui, &theme, "只看收藏", only_fav).clicked() {
            state.noobai.outfits_only_fav = !only_fav;
            state.noobai.outfits_shown = PAGE_OUTFITS;
            state
                .noobai
                .pref_set("outfits.onlyFav", Value::Bool(!only_fav), now);
        }
        let active = state.noobai.active_outfit();
        if !active.is_empty()
            && button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "停用当前套装",
                None,
                true,
            )
            .clicked()
        {
            spawn_patch_state(&ctx, state, json!({"active_outfit": ""}));
            state.noobai.stale = true;
        }
    });
    let active = state.noobai.active_outfit();
    if !active.is_empty() {
        let name = state
            .noobai
            .outfits
            .get("outfits")
            .and_then(Value::as_array)
            .and_then(|list| {
                list.iter()
                    .find(|o| o.get("id").and_then(Value::as_str) == Some(active.as_str()))
            })
            .and_then(|o| o.get("zh").and_then(Value::as_str))
            .unwrap_or(&active)
            .to_owned();
        banner(child, &theme, true, |ui| {
            ui.label(
                egui::RichText::new("启用中：")
                    .font(fonts::regular(12.0))
                    .color(theme.text()),
            );
            ui.label(
                egui::RichText::new(name)
                    .font(fonts::bold(12.0))
                    .color(theme.accent()),
            );
            ui.label(
                egui::RichText::new("整套接管上装 / 下装 / 腿部 / 鞋子；角色官方服饰优先")
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
        });
    }
    // 单件覆盖
    let overrides = state.noobai.overrides();
    let mut override_change: Option<(String, String)> = None;
    egui::CollapsingHeader::new(
        egui::RichText::new("单件覆盖")
            .font(fonts::bold(12.0))
            .color(theme.text()),
    )
    .id_salt("noobai-outfit-override")
    .show(child, |ui| {
        ui.label(
            egui::RichText::new("优先于随机服装")
                .font(fonts::regular(11.0))
                .color(theme.muted()),
        );
        for (slot, label) in [("top", "上装"), ("bottom", "下装")] {
            let key = format!("outfit.{slot}");
            let Some((field, _)) = state.noobai.field_by_key(&key) else {
                continue;
            };
            let opts = field
                .get("opts")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut sel_opts: Vec<(String, String)> = vec![(String::new(), "不覆盖".to_owned())];
            for opt in &opts {
                sel_opts.push((option_tags(opt), option_zh(opt)));
            }
            let current = overrides
                .get(slot)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let mut value = current.clone();
            let sel_ref: Vec<(String, &str)> = sel_opts
                .iter()
                .map(|(v, l)| (v.clone(), l.as_str()))
                .collect();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(label)
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                if select(
                    ui,
                    &theme,
                    ("noobai-override", slot),
                    &mut value,
                    &sel_ref,
                    200.0,
                ) && value != current
                {
                    override_change = Some((slot.to_owned(), value.clone()));
                }
            });
        }
    });
    if let Some((slot, tags)) = override_change {
        let mut next = overrides.clone();
        next.insert(slot, Value::String(tags.clone()));
        spawn_patch_state(&ctx, state, json!({"overrides": Value::Object(next)}));
        state.noobai.stale = true;
        state.push_toast(
            ToastKind::Success,
            if tags.is_empty() {
                "已取消覆盖"
            } else {
                "已设置单件覆盖"
            },
            "",
            now,
        );
    }
    // 最近
    let recents: Vec<String> = state
        .noobai
        .recents("outfit")
        .into_iter()
        .filter(|id| {
            state
                .noobai
                .outfits
                .get("outfits")
                .and_then(Value::as_array)
                .is_some_and(|list| {
                    list.iter()
                        .any(|o| o.get("id").and_then(Value::as_str) == Some(id.as_str()))
                })
        })
        .take(8)
        .collect();
    if !recents.is_empty() {
        let mut pick: Option<String> = None;
        banner(child, &theme, false, |ui| {
            ui.label(
                egui::RichText::new("最近：")
                    .font(fonts::regular(11.5))
                    .color(theme.muted()),
            );
            for id in &recents {
                let label = state
                    .noobai
                    .outfits
                    .get("outfits")
                    .and_then(Value::as_array)
                    .and_then(|list| {
                        list.iter()
                            .find(|o| o.get("id").and_then(Value::as_str) == Some(id.as_str()))
                    })
                    .and_then(|o| o.get("zh").and_then(Value::as_str))
                    .unwrap_or(id)
                    .to_owned();
                if chip_button(ui, &theme, &label, false).clicked() {
                    pick = Some(id.clone());
                }
            }
        });
        if let Some(id) = pick {
            spawn_patch_state(&ctx, state, json!({"active_outfit": id}));
            state.noobai.stale = true;
        }
    }
    let all = outfits_filtered(state);
    let shown = state.noobai.outfits_shown.max(PAGE_OUTFITS);
    let list: Vec<Value> = all.iter().take(shown).cloned().collect();
    let total = all.len();
    let active = state.noobai.active_outfit();
    let mut set_active: Option<String> = None;
    egui::ScrollArea::vertical()
        .id_salt("noobai-outfits-scroll")
        .auto_shrink([false, false])
        .content_margin(egui::Margin::symmetric(14, 0))
        .show(child, |ui| {
            ui.add_space(8.0);
            if list.is_empty() {
                if state.noobai.outfits_only_fav {
                    empty_note(ui, &theme, "还没有收藏的服装", "点卡片星标收藏");
                } else {
                    empty_note(ui, &theme, "没有匹配的服装", "换个关键词或分类试试");
                }
                return;
            }
            let gap = 8.0;
            let avail = ui.available_width();
            let cols = (((avail + gap) / (232.0 + gap)).floor() as usize).max(1);
            let card_w = ((avail - gap * (cols - 1) as f32) / cols as f32).max(170.0);
            let card_h = 132.0;
            let mut index = 0usize;
            while index < list.len() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for _ in 0..cols {
                        if index >= list.len() {
                            break;
                        }
                        let o = &list[index];
                        index += 1;
                        let id = o.get("id").and_then(Value::as_str).unwrap_or("");
                        let zh = o.get("zh").and_then(Value::as_str).unwrap_or("");
                        let cat = o.get("cat").and_then(Value::as_str).unwrap_or("");
                        let level = o.get("level").and_then(Value::as_i64).unwrap_or(0);
                        let on = id == active;
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                        let painter = ui.painter().clone();
                        rounded_rect(
                            &painter,
                            rect,
                            8,
                            if on {
                                theme.accent_soft()
                            } else if resp.hovered() {
                                theme.surface_hover()
                            } else {
                                theme.surface()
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
                        painter.text(
                            egui::pos2(rect.left() + 10.0, rect.top() + 18.0),
                            Align2::LEFT_CENTER,
                            ellipsize(ui, zh, fonts::bold(13.0), card_w - 50.0),
                            fonts::bold(13.0),
                            theme.text(),
                        );
                        if level > 0 {
                            let lv = format!("L{level}");
                            let lv_w = text_width(ui, &lv, fonts::regular(10.0)) + 10.0;
                            let lv_rect = Rect::from_min_size(
                                egui::pos2(rect.right() - 10.0 - lv_w, rect.top() + 10.0),
                                Vec2::new(lv_w, 16.0),
                            );
                            rounded_rect(&painter, lv_rect, 8, theme.warning_soft(), None);
                            painter.text(
                                lv_rect.center(),
                                Align2::CENTER_CENTER,
                                lv,
                                fonts::regular(10.0),
                                theme.warning(),
                            );
                        }
                        let cat_label = state
                            .noobai
                            .outfits
                            .get("categories")
                            .and_then(Value::as_array)
                            .and_then(|list| {
                                list.iter()
                                    .find(|c| c.get("id").and_then(Value::as_str) == Some(cat))
                            })
                            .and_then(|c| c.get("zh").and_then(Value::as_str))
                            .unwrap_or(cat)
                            .to_owned();
                        painter.text(
                            egui::pos2(rect.left() + 10.0, rect.top() + 38.0),
                            Align2::LEFT_CENTER,
                            ellipsize(ui, &cat_label, fonts::regular(11.5), card_w - 20.0),
                            fonts::regular(11.5),
                            theme.muted(),
                        );
                        let tags = o
                            .get("tags")
                            .and_then(Value::as_object)
                            .map(|map| {
                                map.values()
                                    .filter_map(Value::as_str)
                                    .take(5)
                                    .map(str::to_owned)
                                    .collect::<Vec<_>>()
                            })
                            .unwrap_or_default();
                        let mut tx = rect.left() + 10.0;
                        let mut ty = rect.top() + 50.0;
                        for tag in &tags {
                            let w = text_width(ui, tag, fonts::mono(10.5)) + 10.0;
                            if tx + w > rect.right() - 10.0 {
                                tx = rect.left() + 10.0;
                                ty += 20.0;
                                if ty > rect.bottom() - 44.0 {
                                    break;
                                }
                            }
                            let tag_rect =
                                Rect::from_min_size(egui::pos2(tx, ty), Vec2::new(w, 17.0));
                            rounded_rect(&painter, tag_rect, 4, theme.surface_hover(), None);
                            painter.text(
                                tag_rect.center(),
                                Align2::CENTER_CENTER,
                                tag,
                                fonts::mono(10.5),
                                theme.muted(),
                            );
                            tx += w + 4.0;
                        }
                        let star_rect = Rect::from_min_size(
                            egui::pos2(rect.left() + 8.0, rect.bottom() - 32.0),
                            Vec2::splat(24.0),
                        );
                        let star_resp = ui.interact(
                            star_rect,
                            Id::unique(("noobai-outfit-fav", id)),
                            Sense::click(),
                        );
                        fav_star(ui, cx, state, "outfit", id, star_rect, now);
                        let btn_w = 96.0;
                        let btn_rect = Rect::from_min_size(
                            egui::pos2(rect.right() - 10.0 - btn_w, rect.bottom() - 32.0),
                            Vec2::new(btn_w, 24.0),
                        );
                        let btn_resp = ui.interact(
                            btn_rect,
                            Id::unique(("noobai-outfit-use", id)),
                            Sense::click(),
                        );
                        rounded_rect(
                            &painter,
                            btn_rect,
                            6,
                            if on {
                                theme.accent()
                            } else if btn_resp.hovered() {
                                theme.surface_hover()
                            } else {
                                theme.surface_alt()
                            },
                            Some(Stroke::new(
                                1.0,
                                if on { theme.accent() } else { theme.border() },
                            )),
                        );
                        painter.text(
                            btn_rect.center(),
                            Align2::CENTER_CENTER,
                            if on { "停用" } else { "启用整套" },
                            fonts::regular(11.5),
                            if on { theme.white() } else { theme.text() },
                        );
                        if btn_resp.clicked() {
                            if on {
                                set_active = Some(String::new());
                            } else {
                                set_active = Some(id.to_owned());
                                push_recent(state, &ctx, "outfit", id);
                            }
                        } else if star_resp.clicked() {
                            // fav_star 已处理
                        } else if resp.clicked() {
                            set_active = Some(if on { String::new() } else { id.to_owned() });
                        }
                    }
                });
                ui.add_space(gap);
            }
            if total > list.len() && pager(ui, cx, &theme, list.len(), total) {
                state.noobai.outfits_shown = shown + PAGE_OUTFITS;
            }
        });
    if let Some(id) = set_active {
        spawn_patch_state(&ctx, state, json!({"active_outfit": id}));
        state.noobai.stale = true;
        state.push_toast(
            ToastKind::Success,
            if id.is_empty() {
                "已停用服装库"
            } else {
                "已启用整套服装"
            },
            "",
            now,
        );
    }
}

fn outfits_filtered(state: &AppState) -> Vec<Value> {
    let q = state.noobai.outfits_query.trim().to_lowercase();
    let cat = state.noobai.outfits_cat.clone();
    let only_fav = state.noobai.outfits_only_fav;
    let favs = state.noobai.favorites("outfit");
    state
        .noobai
        .outfits
        .get("outfits")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|o| {
            let id = o.get("id").and_then(Value::as_str).unwrap_or("");
            if only_fav && !favs.contains(id) {
                return false;
            }
            if !cat.is_empty() && o.get("cat").and_then(Value::as_str) != Some(cat.as_str()) {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            let zh = o.get("zh").and_then(Value::as_str).unwrap_or("");
            let mut hay = format!("{zh} {id}").to_lowercase();
            if let Some(tags) = o.get("tags").and_then(Value::as_object) {
                for v in tags.values() {
                    if let Some(s) = v.as_str() {
                        hay.push(' ');
                        hay.push_str(&s.to_lowercase());
                    }
                }
            }
            hay.contains(&q)
        })
        .collect()
}

fn scenes_pane(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let child = &mut child;
    toolbar_frame(child, &theme, |ui| {
        let mut query = state.noobai.scenes_query.clone();
        if text_input(ui, &theme, &mut query, "搜索场景 / 标签", 180.0).changed() {
            state.noobai.scenes_query = query.clone();
            state.noobai.scenes_shown = PAGE_SCENES;
            state
                .noobai
                .pref_set("scenes.query", Value::String(query), now);
        }
        let groups = state
            .noobai
            .scenes
            .get("groups")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut group_opts: Vec<(String, String)> = vec![(String::new(), "全部分组".to_owned())];
        for g in &groups {
            let id = g.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
            let title = g
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or(&id)
                .to_owned();
            group_opts.push((id, title));
        }
        let mut group = state.noobai.scenes_group.clone();
        let group_ref: Vec<(String, &str)> = group_opts
            .iter()
            .map(|(v, l)| (v.clone(), l.as_str()))
            .collect();
        if select(
            ui,
            &theme,
            "noobai-scenes-group",
            &mut group,
            &group_ref,
            120.0,
        ) {
            state.noobai.scenes_group = group.clone();
            state.noobai.scenes_shown = PAGE_SCENES;
            state
                .noobai
                .pref_set("scenes.group", Value::String(group), now);
        }
        let mut level_opts: Vec<(String, String)> = vec![("all".to_owned(), "全部档位".to_owned())];
        for lv in LEVELS.iter().filter(|l| **l != "any") {
            level_opts.push(((*lv).to_owned(), level_label(lv).to_owned()));
        }
        let mut level = state.noobai.scenes_level.clone();
        let level_ref: Vec<(String, &str)> = level_opts
            .iter()
            .map(|(v, l)| (v.clone(), l.as_str()))
            .collect();
        if select(
            ui,
            &theme,
            "noobai-scenes-level",
            &mut level,
            &level_ref,
            110.0,
        ) {
            state.noobai.scenes_level = level.clone();
            state.noobai.scenes_shown = PAGE_SCENES;
            state
                .noobai
                .pref_set("scenes.level", Value::String(level), now);
        }
        let only_fav = state.noobai.scenes_only_fav;
        if toggle_button(ui, &theme, "只看收藏", only_fav).clicked() {
            state.noobai.scenes_only_fav = !only_fav;
            state.noobai.scenes_shown = PAGE_SCENES;
            state
                .noobai
                .pref_set("scenes.onlyFav", Value::Bool(!only_fav), now);
        }
        let mut auto_pick = state.noobai.setting_bool("scene_pick", false);
        if checkbox(ui, &theme, &mut auto_pick, "每次随机场景").changed() {
            state
                .noobai
                .set_setting("scene_pick", Value::Bool(auto_pick), now);
            state.noobai.stale = true;
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "清除套用",
            None,
            true,
        )
        .clicked()
        {
            state
                .noobai
                .set_setting("pick_pool_mode", Value::String(String::new()), now);
            state
                .noobai
                .set_setting("pick_pool_ids", Value::String(String::new()), now);
            state.noobai.stale = true;
            state.push_toast(ToastKind::Info, "已清除套用场景", "", now);
        }
    });
    let applied = split_csv(&state.noobai.setting_str("pick_pool_ids", ""));
    if !applied.is_empty() {
        let name = state
            .noobai
            .scenes
            .get("scenes")
            .and_then(Value::as_array)
            .and_then(|list| {
                list.iter()
                    .find(|s| s.get("id").and_then(Value::as_str) == Some(applied[0].as_str()))
            })
            .and_then(|s| s.get("zh").and_then(Value::as_str))
            .unwrap_or(&applied[0])
            .to_owned();
        let mut cancel = false;
        banner(child, &theme, true, |ui| {
            ui.label(
                egui::RichText::new("当前套用：")
                    .font(fonts::regular(12.0))
                    .color(theme.text()),
            );
            ui.label(
                egui::RichText::new(name)
                    .font(fonts::bold(12.0))
                    .color(theme.accent()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "取消",
                    None,
                    true,
                )
                .clicked()
                {
                    cancel = true;
                }
            });
        });
        if cancel {
            state
                .noobai
                .set_setting("pick_pool_mode", Value::String(String::new()), now);
            state
                .noobai
                .set_setting("pick_pool_ids", Value::String(String::new()), now);
            state.noobai.stale = true;
        }
    }
    let recents: Vec<String> = state
        .noobai
        .recents("scene")
        .into_iter()
        .filter(|id| {
            state
                .noobai
                .scenes
                .get("scenes")
                .and_then(Value::as_array)
                .is_some_and(|list| {
                    list.iter()
                        .any(|s| s.get("id").and_then(Value::as_str) == Some(id.as_str()))
                })
        })
        .take(8)
        .collect();
    if !recents.is_empty() {
        let mut pick: Option<String> = None;
        banner(child, &theme, false, |ui| {
            ui.label(
                egui::RichText::new("最近：")
                    .font(fonts::regular(11.5))
                    .color(theme.muted()),
            );
            for id in &recents {
                let label = state
                    .noobai
                    .scenes
                    .get("scenes")
                    .and_then(Value::as_array)
                    .and_then(|list| {
                        list.iter()
                            .find(|s| s.get("id").and_then(Value::as_str) == Some(id.as_str()))
                    })
                    .and_then(|s| s.get("zh").and_then(Value::as_str))
                    .unwrap_or(id)
                    .to_owned();
                if chip_button(ui, &theme, &label, false).clicked() {
                    pick = Some(id.clone());
                }
            }
        });
        if let Some(id) = pick {
            state
                .noobai
                .set_setting("pick_pool_mode", Value::String("scene".to_owned()), now);
            state
                .noobai
                .set_setting("pick_pool_ids", Value::String(id.clone()), now);
            push_recent(state, &ctx, "scene", &id);
            state.noobai.stale = true;
        }
    }
    let all = scenes_filtered(state);
    let shown = state.noobai.scenes_shown.max(PAGE_SCENES);
    let list: Vec<Value> = all.iter().take(shown).cloned().collect();
    let total = all.len();
    let current_level = level_num(&state.noobai.setting_str("nsfw_level", "sfw"));
    let mut apply: Option<String> = None;
    let mut preview: Option<String> = None;
    egui::ScrollArea::vertical()
        .id_salt("noobai-scenes-scroll")
        .auto_shrink([false, false])
        .content_margin(egui::Margin::symmetric(14, 0))
        .show(child, |ui| {
            ui.add_space(8.0);
            if list.is_empty() {
                if state.noobai.scenes_only_fav {
                    empty_note(ui, &theme, "还没有收藏的场景", "点卡片星标收藏");
                } else {
                    empty_note(ui, &theme, "没有匹配的场景", "换个关键词或分组试试");
                }
                return;
            }
            let gap = 8.0;
            let avail = ui.available_width();
            let cols = (((avail + gap) / (256.0 + gap)).floor() as usize).max(1);
            let card_w = ((avail - gap * (cols - 1) as f32) / cols as f32).max(190.0);
            let card_h = 148.0;
            let mut index = 0usize;
            while index < list.len() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for _ in 0..cols {
                        if index >= list.len() {
                            break;
                        }
                        let s = &list[index];
                        index += 1;
                        let id = s.get("id").and_then(Value::as_str).unwrap_or("");
                        let zh = s.get("zh").and_then(Value::as_str).unwrap_or("");
                        let group = s.get("group").and_then(Value::as_str).unwrap_or("");
                        let level = s.get("level").and_then(Value::as_i64).unwrap_or(0);
                        let eligible = current_level >= level;
                        let on = applied.iter().any(|x| x == id);
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                        let painter = ui.painter().clone();
                        let mut fill = if on {
                            theme.accent_soft()
                        } else if resp.hovered() {
                            theme.surface_hover()
                        } else {
                            theme.surface()
                        };
                        if !eligible {
                            fill = theme.surface_alt();
                        }
                        rounded_rect(
                            &painter,
                            rect,
                            8,
                            fill,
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
                        let fg = if eligible {
                            theme.text()
                        } else {
                            theme.muted()
                        };
                        painter.text(
                            egui::pos2(rect.left() + 10.0, rect.top() + 18.0),
                            Align2::LEFT_CENTER,
                            ellipsize(ui, zh, fonts::bold(13.0), card_w - 50.0),
                            fonts::bold(13.0),
                            fg,
                        );
                        if level > 0 {
                            let lv = format!("L{level}");
                            let lv_w = text_width(ui, &lv, fonts::regular(10.0)) + 10.0;
                            let lv_rect = Rect::from_min_size(
                                egui::pos2(rect.right() - 10.0 - lv_w, rect.top() + 10.0),
                                Vec2::new(lv_w, 16.0),
                            );
                            rounded_rect(&painter, lv_rect, 8, theme.warning_soft(), None);
                            painter.text(
                                lv_rect.center(),
                                Align2::CENTER_CENTER,
                                lv,
                                fonts::regular(10.0),
                                theme.warning(),
                            );
                        }
                        let group_label = state
                            .noobai
                            .scenes
                            .get("groups")
                            .and_then(Value::as_array)
                            .and_then(|list| {
                                list.iter()
                                    .find(|g| g.get("id").and_then(Value::as_str) == Some(group))
                            })
                            .and_then(|g| g.get("title").and_then(Value::as_str))
                            .unwrap_or(group)
                            .to_owned();
                        painter.text(
                            egui::pos2(rect.left() + 10.0, rect.top() + 38.0),
                            Align2::LEFT_CENTER,
                            ellipsize(ui, &group_label, fonts::regular(11.5), card_w - 20.0),
                            fonts::regular(11.5),
                            theme.muted(),
                        );
                        let mut flat: Vec<String> = Vec::new();
                        if let Some(tags) = s.get("tags").and_then(Value::as_object) {
                            for v in tags.values() {
                                if let Some(text) = v.as_str() {
                                    flat.extend(flatten_tags(text));
                                }
                            }
                        }
                        if let Some(extra) = s.get("extra").and_then(Value::as_str) {
                            flat.extend(flatten_tags(extra));
                        }
                        let mut tx = rect.left() + 10.0;
                        let mut ty = rect.top() + 50.0;
                        for tag in flat.iter().take(7) {
                            let w = text_width(ui, tag, fonts::mono(10.5)) + 10.0;
                            if tx + w > rect.right() - 10.0 {
                                tx = rect.left() + 10.0;
                                ty += 20.0;
                                if ty > rect.bottom() - 44.0 {
                                    break;
                                }
                            }
                            let tag_rect =
                                Rect::from_min_size(egui::pos2(tx, ty), Vec2::new(w, 17.0));
                            rounded_rect(&painter, tag_rect, 4, theme.surface_hover(), None);
                            painter.text(
                                tag_rect.center(),
                                Align2::CENTER_CENTER,
                                tag,
                                fonts::mono(10.5),
                                theme.muted(),
                            );
                            tx += w + 4.0;
                        }
                        let star_rect = Rect::from_min_size(
                            egui::pos2(rect.left() + 8.0, rect.bottom() - 32.0),
                            Vec2::splat(24.0),
                        );
                        let star_resp = ui.interact(
                            star_rect,
                            Id::unique(("noobai-scene-fav", id)),
                            Sense::click(),
                        );
                        fav_star(ui, cx, state, "scene", id, star_rect, now);
                        let btn_w = 56.0;
                        let preview_rect = Rect::from_min_size(
                            egui::pos2(rect.right() - 10.0 - btn_w, rect.bottom() - 32.0),
                            Vec2::new(btn_w, 24.0),
                        );
                        let use_rect = Rect::from_min_size(
                            egui::pos2(preview_rect.left() - 6.0 - btn_w, rect.bottom() - 32.0),
                            Vec2::new(btn_w, 24.0),
                        );
                        let use_resp = ui.interact(
                            use_rect,
                            Id::unique(("noobai-scene-use", id)),
                            Sense::click(),
                        );
                        let prev_resp = ui.interact(
                            preview_rect,
                            Id::unique(("noobai-scene-preview", id)),
                            Sense::click(),
                        );
                        for (r, label, r_resp) in [
                            (use_rect, "套用", &use_resp),
                            (preview_rect, "预览", &prev_resp),
                        ] {
                            rounded_rect(
                                &painter,
                                r,
                                6,
                                if !eligible {
                                    theme.surface_alt()
                                } else if r_resp.hovered() {
                                    theme.surface_hover()
                                } else {
                                    theme.surface_alt()
                                },
                                Some(Stroke::new(1.0, theme.border())),
                            );
                            painter.text(
                                r.center(),
                                Align2::CENTER_CENTER,
                                label,
                                fonts::regular(11.5),
                                if eligible {
                                    theme.text()
                                } else {
                                    theme.muted()
                                },
                            );
                        }
                        if eligible && use_resp.clicked() {
                            apply = Some(id.to_owned());
                        } else if eligible && prev_resp.clicked() {
                            preview = Some(id.to_owned());
                        } else if star_resp.clicked() {
                            // fav_star 已处理
                        }
                    }
                });
                ui.add_space(gap);
            }
            if total > list.len() && pager(ui, cx, &theme, list.len(), total) {
                state.noobai.scenes_shown = shown + PAGE_SCENES;
            }
        });
    if let Some(id) = apply {
        state
            .noobai
            .set_setting("pick_pool_mode", Value::String("scene".to_owned()), now);
        state
            .noobai
            .set_setting("pick_pool_ids", Value::String(id.clone()), now);
        push_recent(state, &ctx, "scene", &id);
        state.noobai.stale = true;
        state.push_toast(
            ToastKind::Success,
            "已套用场景，点「抽一次」查看效果",
            "",
            now,
        );
    }
    if let Some(id) = preview {
        spawn_roll(
            &ctx,
            state,
            Some(json!({"pick_pool_mode": "scene", "pick_pool_ids": id, "scene_pick": false})),
        );
    }
}

fn scenes_filtered(state: &AppState) -> Vec<Value> {
    let q = state.noobai.scenes_query.trim().to_lowercase();
    let group = state.noobai.scenes_group.clone();
    let lv = state.noobai.scenes_level.clone();
    let only_fav = state.noobai.scenes_only_fav;
    let favs = state.noobai.favorites("scene");
    let max_level = if lv == "all" {
        None
    } else {
        Some(level_num(&lv))
    };
    state
        .noobai
        .scenes
        .get("scenes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|s| {
            let id = s.get("id").and_then(Value::as_str).unwrap_or("");
            if only_fav && !favs.contains(id) {
                return false;
            }
            if !group.is_empty() && s.get("group").and_then(Value::as_str) != Some(group.as_str()) {
                return false;
            }
            if let Some(max) = max_level {
                let level = s.get("level").and_then(Value::as_i64).unwrap_or(0);
                if level > max {
                    return false;
                }
            }
            if q.is_empty() {
                return true;
            }
            let zh = s.get("zh").and_then(Value::as_str).unwrap_or("");
            let extra = s.get("extra").and_then(Value::as_str).unwrap_or("");
            let mut hay = format!("{zh} {id} {extra}").to_lowercase();
            if let Some(tags) = s.get("tags").and_then(Value::as_object) {
                for v in tags.values() {
                    if let Some(text) = v.as_str() {
                        hay.push(' ');
                        hay.push_str(&text.to_lowercase());
                    }
                }
            }
            hay.contains(&q)
        })
        .collect()
}

// ── 细节 ────────────────────────────────────────────────────────────

fn detail_tab(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let child = &mut child;
    let seg_h = 36.0;
    let seg_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), seg_h));
    let painter = child.painter().clone();
    painter.line_segment(
        [seg_rect.left_bottom(), seg_rect.right_bottom()],
        Stroke::new(1.0, theme.border()),
    );
    let mut x = seg_rect.left() + 12.0;
    for (id, label) in [
        ("pose", "姿势"),
        ("camera", "构图光影"),
        ("style", "风格与参数"),
        ("fields", "全部字段"),
    ] {
        let active = state.noobai.sub_detail == id;
        let font = if active {
            fonts::bold(12.0)
        } else {
            fonts::regular(12.0)
        };
        let w = text_width(child, label, font.clone()) + 20.0;
        let btn_rect = Rect::from_min_size(egui::pos2(x, seg_rect.top() + 6.0), Vec2::new(w, 24.0));
        let resp = child.interact(
            btn_rect,
            Id::unique(("noobai-detail-seg", id)),
            Sense::click(),
        );
        rounded_rect(
            &painter,
            btn_rect,
            6,
            if active || resp.hovered() {
                theme.surface_hover()
            } else {
                Color32::TRANSPARENT
            },
            None,
        );
        painter.text(
            btn_rect.center(),
            Align2::CENTER_CENTER,
            label,
            font,
            if active { theme.text() } else { theme.muted() },
        );
        if resp.clicked() {
            state.noobai.sub_detail = id.to_owned();
            state
                .noobai
                .pref_set("sub.detail", Value::String(id.to_owned()), now);
        }
        x += w + 2.0;
    }
    let sub_rect = Rect::from_min_max(egui::pos2(rect.left(), seg_rect.bottom()), rect.max);
    let mut sub = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(sub_rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    match state.noobai.sub_detail.as_str() {
        "camera" => detail_camera(&mut sub, cx, state, sub_rect, now),
        "style" => detail_style(&mut sub, cx, state, sub_rect, now),
        "fields" => detail_fields(&mut sub, cx, state, sub_rect, now),
        _ => detail_pose(&mut sub, cx, state, sub_rect, now),
    }
}

fn detail_pose(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let child = &mut child;
    toolbar_frame(child, &theme, |ui| {
        let mode = state.noobai.pose_view.clone();
        if toggle_button(ui, &theme, "细分标签", mode != "scenes").clicked() && mode == "scenes"
        {
            state.noobai.pose_view = "tags".to_owned();
            state
                .noobai
                .pref_set("detail.poseView", Value::String("tags".to_owned()), now);
        }
        if toggle_button(ui, &theme, "预设组合", mode == "scenes").clicked() && mode != "scenes"
        {
            state.noobai.pose_view = "scenes".to_owned();
            state
                .noobai
                .pref_set("detail.poseView", Value::String("scenes".to_owned()), now);
        }
    });
    if state.noobai.pose_view == "scenes" {
        let picked = state.noobai.pose_picked.clone();
        let mut run: Option<Vec<String>> = None;
        let mut clear = false;
        let mut auto_toggle: Option<bool> = None;
        egui::ScrollArea::vertical()
            .id_salt("noobai-pose-scenes")
            .auto_shrink([false, false])
            .content_margin(egui::Margin::symmetric(14, 0))
            .show(child, |ui| {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    ui.label(
                        egui::RichText::new(
                            "勾选几条预设组合，再「从勾选随机」或勾上「每次运行自动随机」。",
                        )
                        .font(fonts::regular(11.5))
                        .color(theme.muted()),
                    );
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "从勾选随机",
                        None,
                        !picked.is_empty(),
                    )
                    .clicked()
                    {
                        run = Some(picked.clone());
                    }
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "清空勾选",
                        None,
                        !picked.is_empty(),
                    )
                    .clicked()
                    {
                        clear = true;
                    }
                });
                let mut auto = state.noobai.setting_str("pick_pool_mode", "") == "pose";
                if checkbox(ui, &theme, &mut auto, "每次运行自动随机").changed() {
                    auto_toggle = Some(auto);
                }
                ui.label(
                    egui::RichText::new(format!("已勾选 {} 条", picked.len()))
                        .font(fonts::regular(11.5))
                        .color(theme.muted()),
                );
                let scenes: Vec<Value> = state
                    .noobai
                    .scenes
                    .get("scenes")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|s| s.get("group").and_then(Value::as_str) == Some("pose"))
                    .collect();
                if scenes.is_empty() {
                    empty_note(ui, &theme, "姿势库里没有预设组合", "");
                    return;
                }
                let gap = 8.0;
                let avail = ui.available_width();
                let cols = (((avail + gap) / (256.0 + gap)).floor() as usize).max(1);
                let card_w = ((avail - gap * (cols - 1) as f32) / cols as f32).max(190.0);
                let card_h = 96.0;
                let mut index = 0usize;
                let mut toggle: Option<String> = None;
                while index < scenes.len() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for _ in 0..cols {
                            if index >= scenes.len() {
                                break;
                            }
                            let s = &scenes[index];
                            index += 1;
                            let id = s.get("id").and_then(Value::as_str).unwrap_or("");
                            let zh = s.get("zh").and_then(Value::as_str).unwrap_or("");
                            let level = s.get("level").and_then(Value::as_i64).unwrap_or(0);
                            let on = picked.iter().any(|p| p == id);
                            let (card_rect, resp) =
                                ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                            let painter = ui.painter().clone();
                            rounded_rect(
                                &painter,
                                card_rect,
                                8,
                                if on {
                                    theme.accent_soft()
                                } else if resp.hovered() {
                                    theme.surface_hover()
                                } else {
                                    theme.surface()
                                },
                                Some(Stroke::new(
                                    1.0,
                                    if on { theme.accent() } else { theme.border() },
                                )),
                            );
                            painter.text(
                                egui::pos2(card_rect.left() + 10.0, card_rect.top() + 18.0),
                                Align2::LEFT_CENTER,
                                ellipsize(ui, zh, fonts::bold(13.0), card_w - 50.0),
                                fonts::bold(13.0),
                                theme.text(),
                            );
                            if level > 0 {
                                let lv = format!("L{level}");
                                let lv_w = text_width(ui, &lv, fonts::regular(10.0)) + 10.0;
                                let lv_rect = Rect::from_min_size(
                                    egui::pos2(
                                        card_rect.right() - 10.0 - lv_w,
                                        card_rect.top() + 10.0,
                                    ),
                                    Vec2::new(lv_w, 16.0),
                                );
                                rounded_rect(&painter, lv_rect, 8, theme.warning_soft(), None);
                                painter.text(
                                    lv_rect.center(),
                                    Align2::CENTER_CENTER,
                                    lv,
                                    fonts::regular(10.0),
                                    theme.warning(),
                                );
                            }
                            let mut flat: Vec<String> = Vec::new();
                            if let Some(tags) = s.get("tags").and_then(Value::as_object) {
                                for v in tags.values() {
                                    if let Some(text) = v.as_str() {
                                        flat.extend(flatten_tags(text).into_iter().take(3));
                                    }
                                }
                            }
                            let mut tx = card_rect.left() + 10.0;
                            let mut ty = card_rect.top() + 38.0;
                            for tag in flat.iter().take(6) {
                                let w = text_width(ui, tag, fonts::mono(10.5)) + 10.0;
                                if tx + w > card_rect.right() - 10.0 {
                                    tx = card_rect.left() + 10.0;
                                    ty += 20.0;
                                    if ty > card_rect.bottom() - 22.0 {
                                        break;
                                    }
                                }
                                let tag_rect =
                                    Rect::from_min_size(egui::pos2(tx, ty), Vec2::new(w, 17.0));
                                rounded_rect(&painter, tag_rect, 4, theme.surface_hover(), None);
                                painter.text(
                                    tag_rect.center(),
                                    Align2::CENTER_CENTER,
                                    tag,
                                    fonts::mono(10.5),
                                    theme.muted(),
                                );
                                tx += w + 4.0;
                            }
                            if resp.clicked() {
                                toggle = Some(id.to_owned());
                            }
                        }
                    });
                    ui.add_space(gap);
                }
                if let Some(id) = toggle {
                    let mut next = state.noobai.pose_picked.clone();
                    if let Some(pos) = next.iter().position(|p| p == &id) {
                        next.remove(pos);
                    } else {
                        next.push(id);
                    }
                    state.noobai.pose_picked = next.clone();
                    state.noobai.pref_set("posePicked", json!(next), now);
                }
            });
        if clear {
            state.noobai.pose_picked.clear();
            state.noobai.pref_set("posePicked", json!([]), now);
        }
        if let Some(auto) = auto_toggle {
            if auto {
                if state.noobai.pose_picked.is_empty() {
                    state.push_toast(ToastKind::Error, "先勾选几条姿势", "", now);
                } else {
                    state.noobai.set_setting(
                        "pick_pool_mode",
                        Value::String("pose".to_owned()),
                        now,
                    );
                    state.noobai.set_setting(
                        "pick_pool_ids",
                        Value::String(state.noobai.pose_picked.join(",")),
                        now,
                    );
                }
            } else if state.noobai.setting_str("pick_pool_mode", "") == "pose" {
                state
                    .noobai
                    .set_setting("pick_pool_mode", Value::String(String::new()), now);
                state
                    .noobai
                    .set_setting("pick_pool_ids", Value::String(String::new()), now);
            }
            state.noobai.stale = true;
        }
        if let Some(ids) = run {
            spawn_roll(
                &ctx,
                state,
                Some(json!({"pick_pool_mode": "pose", "pick_pool_ids": ids.join(",")})),
            );
        }
        return;
    }
    let groups = [
        ("pose.stance", "身体站姿 / 坐卧体态"),
        ("pose.action", "手部交互 / 动作特写"),
        ("pose.head", "头部神态 / 视线方向"),
        ("pose.legs", "腿部造型 / 步态"),
        ("pose_nsfw.intimate", "私密情调 / 亲密体位"),
        ("pose_nsfw.explicit", "露骨姿态"),
    ];
    let mut clear_pose = false;
    egui::ScrollArea::vertical()
        .id_salt("noobai-pose-tags")
        .auto_shrink([false, false])
        .content_margin(egui::Margin::symmetric(14, 0))
        .show(child, |ui| {
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                ui.label(
                    egui::RichText::new("点击标签即把该字段锁定为必出（权重 3），再点一次取消。")
                        .font(fonts::regular(11.5))
                        .color(theme.muted()),
                );
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "清除姿势锁定",
                    None,
                    true,
                )
                .clicked()
                {
                    clear_pose = true;
                }
            });
            for (key, title) in groups {
                field_block(ui, cx, state, title, key, 14, now);
            }
        });
    if clear_pose {
        let keys: Vec<&str> = groups.iter().map(|(k, _)| *k).collect();
        state.noobai.clear_locks(&keys, now);
    }
}

fn detail_camera(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let child = &mut child;
    let mut clear = false;
    toolbar_frame(child, &theme, |ui| {
        ui.label(
            egui::RichText::new("点击选项 = 锁定为必出（权重 3）；再次点击取消。")
                .font(fonts::regular(11.5))
                .color(theme.muted()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "清除构图锁定",
                None,
                true,
            )
            .clicked()
            {
                clear = true;
            }
        });
    });
    let groups = [
        ("lighting.type", "光照类型"),
        ("camera.shot", "镜头景别"),
        ("camera.composition", "构图"),
        ("lighting.grade", "调色与后期"),
    ];
    egui::ScrollArea::vertical()
        .id_salt("noobai-camera-tags")
        .auto_shrink([false, false])
        .content_margin(egui::Margin::symmetric(14, 0))
        .show(child, |ui| {
            ui.add_space(8.0);
            for (key, title) in groups {
                field_block(ui, cx, state, title, key, 14, now);
            }
        });
    if clear {
        let keys: Vec<&str> = groups.iter().map(|(k, _)| *k).collect();
        state.noobai.clear_locks(&keys, now);
    }
}

fn detail_style(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let child = &mut child;
    egui::ScrollArea::vertical()
        .id_salt("noobai-style-scroll")
        .auto_shrink([false, false])
        .content_margin(egui::Margin::symmetric(14, 0))
        .show(child, |ui| {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("画质预设")
                    .font(fonts::bold(12.0))
                    .color(theme.muted()),
            );
            let profiles = state
                .noobai
                .pools
                .get("quality_profiles")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let current = state.noobai.setting_str("quality_profile", "NoobAI 标准");
            let gap = 8.0;
            let avail = ui.available_width();
            let cols = (((avail + gap) / (200.0 + gap)).floor() as usize).max(1);
            let card_w = ((avail - gap * (cols - 1) as f32) / cols as f32).max(150.0);
            let mut index = 0usize;
            while index < profiles.len() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for _ in 0..cols {
                        if index >= profiles.len() {
                            break;
                        }
                        let p = &profiles[index];
                        index += 1;
                        let name = p.get("name").and_then(Value::as_str).unwrap_or("");
                        let tags = p.get("tags").and_then(Value::as_str).unwrap_or("");
                        let on = current == name;
                        let (card_rect, resp) =
                            ui.allocate_exact_size(Vec2::new(card_w, 62.0), Sense::click());
                        let painter = ui.painter().clone();
                        rounded_rect(
                            &painter,
                            card_rect,
                            8,
                            if on {
                                theme.accent_soft()
                            } else if resp.hovered() {
                                theme.surface_hover()
                            } else {
                                theme.surface()
                            },
                            Some(Stroke::new(
                                1.0,
                                if on { theme.accent() } else { theme.border() },
                            )),
                        );
                        painter.text(
                            egui::pos2(card_rect.left() + 10.0, card_rect.top() + 18.0),
                            Align2::LEFT_CENTER,
                            ellipsize(ui, name, fonts::bold(12.5), card_w - 20.0),
                            fonts::bold(12.5),
                            theme.text(),
                        );
                        painter.text(
                            egui::pos2(card_rect.left() + 10.0, card_rect.top() + 40.0),
                            Align2::LEFT_CENTER,
                            ellipsize(
                                ui,
                                if tags.is_empty() {
                                    "不加画质串"
                                } else {
                                    tags
                                },
                                fonts::regular(11.0),
                                card_w - 20.0,
                            ),
                            fonts::regular(11.0),
                            theme.muted(),
                        );
                        if resp.clicked() {
                            state.noobai.set_setting(
                                "quality_profile",
                                Value::String(name.to_owned()),
                                now,
                            );
                            state.noobai.stale = true;
                        }
                    }
                });
                ui.add_space(gap);
            }
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("服装风格")
                    .font(fonts::bold(12.0))
                    .color(theme.muted()),
            );
            let styles: Vec<String> = state
                .noobai
                .pools
                .get("outfit_styles")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let mut style = state.noobai.setting_str("outfit_style", "随机");
            let style_opts: Vec<(String, &str)> =
                styles.iter().map(|s| (s.clone(), s.as_str())).collect();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("整套接管概率")
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                if !style_opts.is_empty()
                    && select(
                        ui,
                        &theme,
                        "noobai-outfit-style",
                        &mut style,
                        &style_opts,
                        140.0,
                    )
                {
                    state
                        .noobai
                        .set_setting("outfit_style", Value::String(style), now);
                    state.noobai.stale = true;
                }
                ui.label(
                    egui::RichText::new(
                        "「随机」有 30% 概率从服装库整套接管；「不限」纯随机单件。",
                    )
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
                );
            });
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("画面风格 / 题材 / 作品形态")
                    .font(fonts::bold(12.0))
                    .color(theme.muted()),
            );
            for key in ["style.medium", "style.theme", "style.art"] {
                let title = state
                    .noobai
                    .field_by_key(key)
                    .and_then(|(field, _)| {
                        field.get("lab").and_then(Value::as_str).map(str::to_owned)
                    })
                    .unwrap_or_else(|| key.to_owned());
                field_block(ui, cx, state, &title, key, 14, now);
            }
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("抽取参数")
                    .font(fonts::bold(12.0))
                    .color(theme.muted()),
            );
            param_rows(ui, cx, state, now);
        });
}

fn param_rows(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let theme = cx.theme.clone();
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(ui.available_rect_before_wrap())
            .layout(Layout::top_down(Align::LEFT)),
    );
    let child = &mut child;
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(child, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            let mut prob = state.noobai.setting_f64("base_prob", 0.6);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("字段概率")
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                if ui
                    .add(
                        egui::DragValue::new(&mut prob)
                            .range(0.0..=1.0)
                            .speed(0.05)
                            .fixed_decimals(2),
                    )
                    .changed()
                {
                    state.noobai.set_setting("base_prob", json!(prob), now);
                    state.noobai.stale = true;
                }
                ui.label(
                    egui::RichText::new("每个字段被抽中的基础概率")
                        .font(fonts::regular(11.0))
                        .color(theme.muted()),
                );
            });
            let mut tag_cap = state.noobai.setting_str("tag_cap", "自动");
            let caps: Vec<String> = state
                .noobai
                .pools
                .get("tag_cap_choices")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_else(|| vec!["自动".to_owned()]);
            let cap_opts: Vec<(String, &str)> =
                caps.iter().map(|s| (s.clone(), s.as_str())).collect();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("标签上限")
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                if select(ui, &theme, "noobai-tag-cap", &mut tag_cap, &cap_opts, 120.0) {
                    state
                        .noobai
                        .set_setting("tag_cap", Value::String(tag_cap), now);
                    state.noobai.stale = true;
                }
            });
            let mut appearance = state.noobai.setting_str("appearance_mode", "完整核心");
            let app_opts = [
                (
                    "完整核心".to_owned(),
                    "完整核心（发型 / 发长 / 标志服饰全锁）",
                ),
                ("仅发色瞳色".to_owned(), "仅发色 / 瞳色"),
                ("关闭".to_owned(), "关闭（完全随机）"),
            ];
            let app_ref: Vec<(String, &str)> =
                app_opts.iter().map(|(v, l)| (v.clone(), *l)).collect();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("角色还原")
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                if select(
                    ui,
                    &theme,
                    "noobai-appearance",
                    &mut appearance,
                    &app_ref,
                    220.0,
                ) {
                    state
                        .noobai
                        .set_setting("appearance_mode", Value::String(appearance), now);
                    state.noobai.stale = true;
                }
            });
            let mut outfit_prob = state.noobai.setting_f64("outfit_prob", 60.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("服装概率")
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                if ui
                    .add(
                        egui::DragValue::new(&mut outfit_prob)
                            .range(0.0..=100.0)
                            .speed(5.0),
                    )
                    .changed()
                {
                    state
                        .noobai
                        .set_setting("outfit_prob", json!(outfit_prob), now);
                    state.noobai.stale = true;
                }
                ui.label(
                    egui::RichText::new("「随机」风格时套用服装库的概率（%）")
                        .font(fonts::regular(11.0))
                        .color(theme.muted()),
                );
            });
            let mut neg_profile = state
                .noobai
                .setting_str("negative_profile", "自动（按档位）");
            let neg_opts = [
                ("自动（按档位）".to_owned(), "自动（按内容档位选择）"),
                ("NoobAI 官方".to_owned(), "NoobAI 官方"),
                (
                    "NoobAI 官方（不含 nsfw）".to_owned(),
                    "NoobAI 官方（不含 nsfw）",
                ),
                ("WAI 官方".to_owned(), "WAI 官方"),
                ("不加负面".to_owned(), "不输出负向词"),
                ("自定义追加".to_owned(), "仅用「负向补充」"),
            ];
            let neg_ref: Vec<(String, &str)> =
                neg_opts.iter().map(|(v, l)| (v.clone(), *l)).collect();
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("负向档位")
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                if select(
                    ui,
                    &theme,
                    "noobai-neg-profile",
                    &mut neg_profile,
                    &neg_ref,
                    200.0,
                ) {
                    state
                        .noobai
                        .set_setting("negative_profile", Value::String(neg_profile), now);
                    state.noobai.stale = true;
                }
            });
            let mut neg_extra = state.noobai.setting_str("negative_extra", "");
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("负向补充")
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                if text_input(ui, &theme, &mut neg_extra, "额外负向 tag，逗号分隔", 240.0).changed()
                {
                    state
                        .noobai
                        .set_setting("negative_extra", Value::String(neg_extra), now);
                    state.noobai.stale = true;
                }
            });
            let mut extra_body = state.noobai.setting_str("extra_body", "");
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("手写补充")
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                if text_input(
                    ui,
                    &theme,
                    &mut extra_body,
                    "手写正向 tag，始终追加在末尾",
                    240.0,
                )
                .changed()
                {
                    state
                        .noobai
                        .set_setting("extra_body", Value::String(extra_body), now);
                    state.noobai.stale = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 4.0);
                for (key, label, default) in [
                    ("rating_tag", "评分 tag", true),
                    ("avoid_repeat", "避免连抽重复", false),
                    ("appearance_follow", "官方发色 / 瞳色", true),
                    ("role_pick", "每次自动换人", false),
                ] {
                    let mut value = state.noobai.setting_bool(key, default);
                    if checkbox(ui, &theme, &mut value, label).changed() {
                        state.noobai.set_setting(key, Value::Bool(value), now);
                        state.noobai.stale = true;
                    }
                }
            });
        });
}

fn field_block(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    title: &str,
    key: &str,
    limit: usize,
    now: f64,
) {
    let theme = cx.theme.clone();
    let Some((field, _)) = state.noobai.field_by_key(key) else {
        return;
    };
    let opts = field
        .get("opts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let locked = state.noobai.is_locked(key);
    let locked_tags = if locked {
        opts.iter()
            .find(|o| (state.noobai.option_weight(key, &option_tags(o)) - 3.0).abs() < 1e-9)
            .map(option_tags)
            .unwrap_or_default()
    } else {
        String::new()
    };
    let locked_label = if locked && !locked_tags.is_empty() {
        opts.iter()
            .find(|o| option_tags(o) == locked_tags)
            .map(option_zh)
            .unwrap_or(locked_tags.clone())
    } else {
        String::new()
    };
    ui.add_space(8.0);
    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(title)
                        .font(fonts::bold(12.5))
                        .color(theme.text()),
                );
                ui.label(
                    egui::RichText::new(key)
                        .font(fonts::mono(10.5))
                        .color(theme.muted()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if locked
                        && button_sized(
                            ui,
                            cx,
                            ButtonKind::Secondary,
                            ButtonSize::Sm,
                            "清除",
                            None,
                            true,
                        )
                        .clicked()
                    {
                        state.noobai.unlock_field(key, &field, now);
                    }
                    if !locked_label.is_empty() {
                        ui.label(
                            egui::RichText::new(format!("锁定：{locked_label}"))
                                .font(fonts::regular(11.0))
                                .color(theme.accent()),
                        );
                    }
                });
            });
            ui.add_space(4.0);
            let current_level = level_num(&state.noobai.setting_str("nsfw_level", "sfw"));
            let mut expanded = state.noobai.detail_open.contains(&format!("block:{key}"));
            let show_all = limit == 0 || expanded;
            let visible: Vec<&Value> = if show_all {
                opts.iter().collect()
            } else {
                opts.iter().take(limit).collect()
            };
            let mut clicked: Option<String> = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for opt in &visible {
                    let tags = option_tags(opt);
                    let zh = option_zh(opt);
                    let level = option_level(opt);
                    let disabled = level > current_level;
                    let w = (text_width(ui, &zh, fonts::regular(11.5)) + 16.0)
                        .min(ui.available_width());
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
                    let painter = ui.painter().clone();
                    let weight = state.noobai.option_weight(key, &tags);
                    let is_locked = locked && locked_tags == tags;
                    let dim = locked && !is_locked;
                    let fill = if is_locked || (weight - 3.0).abs() < 1e-9 {
                        theme.accent()
                    } else if (weight - 2.0).abs() < 1e-9 {
                        theme.accent_soft()
                    } else if (weight - 0.0).abs() < 1e-9 {
                        theme.surface_alt()
                    } else if resp.hovered() {
                        theme.surface_hover()
                    } else {
                        theme.surface_alt()
                    };
                    let stroke = if is_locked || (weight - 2.0).abs() < 1e-9 {
                        theme.accent()
                    } else {
                        theme.border()
                    };
                    rounded_rect(&painter, rect, 6, fill, Some(Stroke::new(1.0, stroke)));
                    let text_color = if disabled || dim {
                        theme.muted()
                    } else if is_locked || (weight - 3.0).abs() < 1e-9 {
                        theme.white()
                    } else if (weight - 2.0).abs() < 1e-9 {
                        theme.accent()
                    } else {
                        theme.text()
                    };
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        ellipsize(ui, &zh, fonts::regular(11.5), w - 8.0),
                        fonts::regular(11.5),
                        text_color,
                    );
                    if (weight - 0.0).abs() < 1e-9 && !is_locked {
                        painter.line_segment(
                            [
                                egui::pos2(rect.left() + 6.0, rect.center().y),
                                egui::pos2(rect.right() - 6.0, rect.center().y),
                            ],
                            Stroke::new(1.0, theme.muted()),
                        );
                    }
                    if !disabled && resp.clicked() {
                        clicked = Some(tags.clone());
                    }
                }
                if !show_all && opts.len() > limit {
                    let label = format!("更多 {}", opts.len() - limit);
                    let w = text_width(ui, &label, fonts::regular(11.5)) + 16.0;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
                    let painter = ui.painter().clone();
                    rounded_rect(
                        &painter,
                        rect,
                        6,
                        theme.surface_alt(),
                        Some(Stroke::new(1.0, theme.border())),
                    );
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        label,
                        fonts::regular(11.5),
                        theme.muted(),
                    );
                    if resp.clicked() {
                        expanded = true;
                    }
                }
            });
            if expanded && !state.noobai.detail_open.contains(&format!("block:{key}")) {
                state.noobai.detail_open.insert(format!("block:{key}"));
            }
            if let Some(tags) = clicked {
                if locked && locked_tags == tags {
                    state.noobai.unlock_field(key, &field, now);
                } else {
                    state.noobai.lock_field(key, &tags, &field, now);
                }
            }
        });
}

fn detail_fields(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let child = &mut child;
    let mut clear_all = false;
    let mut reset = false;
    let mut preset: Option<String> = None;
    let mut expand_all = false;
    let mut collapse_all = false;
    toolbar_frame(child, &theme, |ui| {
        let mut query = state.noobai.detail_field_query.clone();
        if text_input(ui, &theme, &mut query, "搜索字段 / 标签 / 中文名", 180.0).changed()
        {
            state.noobai.detail_field_query = query.clone();
            state
                .noobai
                .pref_set("detail.fieldQuery", Value::String(query), now);
        }
        let mut preset_value = String::new();
        let preset_opts = [
            (String::new(), "权重预设…"),
            ("default".to_owned(), "默认"),
            ("scene".to_owned(), "重场景"),
            ("outfit".to_owned(), "重服装"),
            ("person".to_owned(), "重人物"),
        ];
        let preset_ref: Vec<(String, &str)> =
            preset_opts.iter().map(|(v, l)| (v.clone(), *l)).collect();
        if select(
            ui,
            &theme,
            "noobai-weight-preset",
            &mut preset_value,
            &preset_ref,
            110.0,
        ) && !preset_value.is_empty()
        {
            preset = Some(preset_value);
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "全部展开",
            None,
            true,
        )
        .clicked()
        {
            expand_all = true;
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "全部收起",
            None,
            true,
        )
        .clicked()
        {
            collapse_all = true;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button_sized(
                ui,
                cx,
                ButtonKind::Danger,
                ButtonSize::Sm,
                "清空全部",
                None,
                true,
            )
            .clicked()
            {
                clear_all = true;
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "恢复默认权重",
                None,
                true,
            )
            .clicked()
            {
                reset = true;
            }
        });
    });
    if let Some(preset) = preset {
        state.noobai.reset_weights(&preset, now);
        state.push_toast(
            ToastKind::Success,
            if preset == "default" {
                "已恢复默认权重"
            } else {
                "已套用权重预设"
            },
            "",
            now,
        );
    }
    if reset {
        state.noobai.reset_weights("default", now);
        state.push_toast(
            ToastKind::Success,
            "已恢复默认权重（锁定与禁用段未改动）",
            "",
            now,
        );
    }
    if clear_all {
        state.noobai.reset_weights("default", now);
        state
            .noobai
            .set_setting("lock_fields", Value::String(String::new()), now);
        state
            .noobai
            .set_setting("disabled_sections", Value::String(String::new()), now);
        state.noobai.save_weights(now);
        state.noobai.detail_open.clear();
        state.noobai.pref_set("detail.open", json!([]), now);
        state.noobai.stale = true;
        state.push_toast(ToastKind::Success, "已清空权重与锁定", "", now);
    }
    if expand_all {
        let ids: Vec<String> = state
            .noobai
            .pools
            .get("sections")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|s| s.get("id").and_then(Value::as_str).map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        state.noobai.detail_open = ids.iter().cloned().collect();
        state.noobai.pref_set("detail.open", json!(ids), now);
    }
    if collapse_all {
        state.noobai.detail_open.clear();
        state.noobai.pref_set("detail.open", json!([]), now);
    }
    let q = state.noobai.detail_field_query.trim().to_lowercase();
    let sections = state
        .noobai
        .pools
        .get("sections")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    egui::ScrollArea::vertical()
        .id_salt("noobai-fields-scroll")
        .auto_shrink([false, false])
        .content_margin(egui::Margin::symmetric(14, 0))
        .show(child, |ui| {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(
                    "权重 0 = 关闭 · 1 = 默认 · 2 = 加强 · 3 = 必出；锁定字段保证参与抽取。",
                )
                .font(fonts::regular(11.5))
                .color(theme.muted()),
            );
            if !q.is_empty() {
                ui.label(
                    egui::RichText::new(format!("搜索「{}」", state.noobai.detail_field_query))
                        .font(fonts::regular(11.5))
                        .color(theme.muted()),
                );
            }
            let mut shown = 0usize;
            for sec in &sections {
                let sec_id = sec
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned();
                let sec_title = sec
                    .get("title")
                    .or_else(|| sec.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or(&sec_id)
                    .to_owned();
                let fields: Vec<Value> = sec
                    .get("fields")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|f| {
                        if q.is_empty() {
                            return true;
                        }
                        let lab = f.get("lab").and_then(Value::as_str).unwrap_or("");
                        let key = f.get("key").and_then(Value::as_str).unwrap_or("");
                        if sec_title.to_lowercase().contains(&q)
                            || lab.to_lowercase().contains(&q)
                            || key.to_lowercase().contains(&q)
                        {
                            return true;
                        }
                        f.get("opts").and_then(Value::as_array).is_some_and(|opts| {
                            opts.iter().any(|o| {
                                option_zh(o).to_lowercase().contains(&q)
                                    || option_tags(o).to_lowercase().contains(&q)
                            })
                        })
                    })
                    .collect();
                if fields.is_empty() {
                    continue;
                }
                shown += 1;
                let open = !q.is_empty() || state.noobai.detail_open.contains(&sec_id);
                let sw = state.noobai.section_weight(&sec_id);
                let floor = sec.get("floor").and_then(Value::as_i64).unwrap_or(0);
                let header_rect = {
                    let (rect, _) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::hover());
                    rect
                };
                let painter = ui.painter().clone();
                rounded_rect(
                    &painter,
                    header_rect,
                    8,
                    if sw <= 0.0 {
                        theme.surface_alt()
                    } else {
                        theme.surface()
                    },
                    Some(Stroke::new(1.0, theme.border())),
                );
                let arrow_resp = ui.interact(
                    header_rect,
                    Id::unique(("noobai-sec-toggle", &sec_id)),
                    Sense::click(),
                );
                cx.icon(
                    ui,
                    if open { "ChevronDown" } else { "ChevronRight" },
                    Rect::from_center_size(
                        egui::pos2(header_rect.left() + 16.0, header_rect.center().y),
                        Vec2::splat(12.0),
                    ),
                    theme.muted(),
                );
                painter.text(
                    egui::pos2(header_rect.left() + 24.0, header_rect.center().y),
                    Align2::LEFT_CENTER,
                    ellipsize(ui, &sec_title, fonts::bold(12.5), 180.0),
                    fonts::bold(12.5),
                    theme.text(),
                );
                painter.text(
                    egui::pos2(header_rect.left() + 210.0, header_rect.center().y),
                    Align2::LEFT_CENTER,
                    format!(
                        "字段 {} · 档位 ≥ {}",
                        fields.len(),
                        level_label_by_index(floor)
                    ),
                    fonts::regular(11.0),
                    theme.muted(),
                );
                let toggle_rect = Rect::from_min_size(
                    egui::pos2(header_rect.right() - 190.0, header_rect.center().y - 11.0),
                    Vec2::new(60.0, 22.0),
                );
                let toggle_resp = ui.interact(
                    toggle_rect,
                    Id::unique(("noobai-sec-enabled", &sec_id)),
                    Sense::click(),
                );
                rounded_rect(
                    &painter,
                    toggle_rect,
                    6,
                    if sw > 0.0 {
                        theme.accent_soft()
                    } else {
                        theme.surface_alt()
                    },
                    Some(Stroke::new(
                        1.0,
                        if sw > 0.0 {
                            theme.accent()
                        } else {
                            theme.border()
                        },
                    )),
                );
                painter.text(
                    toggle_rect.center(),
                    Align2::CENTER_CENTER,
                    if sw > 0.0 { "已启用" } else { "已关闭" },
                    fonts::regular(11.0),
                    if sw > 0.0 {
                        theme.accent()
                    } else {
                        theme.muted()
                    },
                );
                // 步进器
                let step_rect = Rect::from_min_size(
                    egui::pos2(header_rect.right() - 120.0, header_rect.center().y - 11.0),
                    Vec2::new(110.0, 22.0),
                );
                let minus_rect = Rect::from_min_size(step_rect.min, Vec2::new(26.0, 22.0));
                let plus_rect = Rect::from_min_size(
                    egui::pos2(step_rect.right() - 26.0, step_rect.top()),
                    Vec2::new(26.0, 22.0),
                );
                let minus_resp = ui.interact(
                    minus_rect,
                    Id::unique(("noobai-sec-minus", &sec_id)),
                    Sense::click(),
                );
                let plus_resp = ui.interact(
                    plus_rect,
                    Id::unique(("noobai-sec-plus", &sec_id)),
                    Sense::click(),
                );
                for (r, label, enabled) in [
                    (minus_rect, "−", sw > 1e-9),
                    (plus_rect, "+", sw < 3.0 - 1e-9),
                ] {
                    rounded_rect(
                        &painter,
                        r,
                        5,
                        theme.surface_alt(),
                        Some(Stroke::new(1.0, theme.border())),
                    );
                    painter.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        label,
                        fonts::regular(12.0),
                        if enabled { theme.text() } else { theme.muted() },
                    );
                }
                painter.text(
                    step_rect.center(),
                    Align2::CENTER_CENTER,
                    format!("{sw:.1}"),
                    fonts::mono(11.0),
                    theme.text(),
                );
                if toggle_resp.clicked() {
                    let next = if sw > 0.0 { 0.0 } else { 1.0 };
                    state.noobai.set_section_weight(&sec_id, next, now);
                }
                if minus_resp.clicked() && sw > 1e-9 {
                    let next = ((sw - 0.5) * 100.0).round() / 100.0;
                    state
                        .noobai
                        .set_section_weight(&sec_id, next.clamp(0.0, 3.0), now);
                }
                if plus_resp.clicked() && sw < 3.0 - 1e-9 {
                    let next = ((sw + 0.5) * 100.0).round() / 100.0;
                    state
                        .noobai
                        .set_section_weight(&sec_id, next.clamp(0.0, 3.0), now);
                }
                if arrow_resp.clicked() {
                    if state.noobai.detail_open.contains(&sec_id) {
                        state.noobai.detail_open.remove(&sec_id);
                    } else {
                        state.noobai.detail_open.insert(sec_id.clone());
                    }
                    let open_list: Vec<String> = state.noobai.detail_open.iter().cloned().collect();
                    state.noobai.pref_set("detail.open", json!(open_list), now);
                }
                if open {
                    ui.add_space(4.0);
                    for field in &fields {
                        field_row(ui, cx, state, field, now);
                    }
                }
                ui.add_space(8.0);
            }
            if shown == 0 {
                empty_note(
                    ui,
                    &theme,
                    "没有匹配的字段",
                    "换个关键词，或清空搜索查看全部字段",
                );
            }
        });
}

fn field_row(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, field: &Value, now: f64) {
    let theme = cx.theme.clone();
    let key = field.get("key").and_then(Value::as_str).unwrap_or("");
    let lab = field.get("lab").and_then(Value::as_str).unwrap_or(key);
    let req = field.get("req").and_then(Value::as_bool).unwrap_or(false);
    let opts = field
        .get("opts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let locked = state.noobai.is_locked(key);
    let weight = state.noobai.field_weight(key);
    ui.add_space(6.0);
    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(lab)
                        .font(fonts::bold(12.0))
                        .color(theme.text()),
                );
                ui.label(
                    egui::RichText::new(key)
                        .font(fonts::mono(10.5))
                        .color(theme.muted()),
                );
                if req {
                    ui.label(
                        egui::RichText::new("必出")
                            .font(fonts::regular(10.0))
                            .color(theme.accent()),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let plus_rect = Rect::from_min_size(
                        egui::pos2(ui.cursor().min.x - 26.0, ui.cursor().min.y),
                        Vec2::new(26.0, 22.0),
                    );
                    let _ = plus_rect;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(26.0, 22.0), Sense::click());
                    let painter = ui.painter().clone();
                    rounded_rect(
                        &painter,
                        rect,
                        5,
                        theme.surface_alt(),
                        Some(Stroke::new(1.0, theme.border())),
                    );
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "+",
                        fonts::regular(12.0),
                        if weight < 3.0 - 1e-9 {
                            theme.text()
                        } else {
                            theme.muted()
                        },
                    );
                    if resp.clicked() && weight < 3.0 - 1e-9 {
                        let next = ((weight + 0.5) * 100.0).round() / 100.0;
                        state
                            .noobai
                            .set_field_weight(key, next.clamp(0.0, 3.0), now);
                    }
                    let (val_rect, _) =
                        ui.allocate_exact_size(Vec2::new(34.0, 22.0), Sense::hover());
                    ui.painter().text(
                        val_rect.center(),
                        Align2::CENTER_CENTER,
                        format!("{weight:.1}"),
                        fonts::mono(11.0),
                        theme.text(),
                    );
                    let (minus_rect, minus_resp) =
                        ui.allocate_exact_size(Vec2::new(26.0, 22.0), Sense::click());
                    let painter = ui.painter().clone();
                    rounded_rect(
                        &painter,
                        minus_rect,
                        5,
                        theme.surface_alt(),
                        Some(Stroke::new(1.0, theme.border())),
                    );
                    painter.text(
                        minus_rect.center(),
                        Align2::CENTER_CENTER,
                        "−",
                        fonts::regular(12.0),
                        if weight > 1e-9 {
                            theme.text()
                        } else {
                            theme.muted()
                        },
                    );
                    if minus_resp.clicked() && weight > 1e-9 {
                        let next = ((weight - 0.5) * 100.0).round() / 100.0;
                        state
                            .noobai
                            .set_field_weight(key, next.clamp(0.0, 3.0), now);
                    }
                    let (lock_rect, lock_resp) =
                        ui.allocate_exact_size(Vec2::new(26.0, 22.0), Sense::click());
                    let painter = ui.painter().clone();
                    rounded_rect(
                        &painter,
                        lock_rect,
                        5,
                        if locked {
                            theme.accent_soft()
                        } else {
                            theme.surface_alt()
                        },
                        Some(Stroke::new(
                            1.0,
                            if locked {
                                theme.accent()
                            } else {
                                theme.border()
                            },
                        )),
                    );
                    cx.icon(
                        ui,
                        "Lock",
                        lock_rect.shrink(5.0),
                        if locked {
                            theme.accent()
                        } else {
                            theme.muted()
                        },
                    );
                    if lock_resp.clicked() {
                        let mut locks = state.noobai.lock_fields();
                        if let Some(pos) = locks.iter().position(|k| k == key) {
                            locks.remove(pos);
                        } else {
                            locks.push(key.to_owned());
                        }
                        state.noobai.set_setting(
                            "lock_fields",
                            Value::String(locks.join(",")),
                            now,
                        );
                    }
                });
            });
            ui.add_space(4.0);
            let current_level = level_num(&state.noobai.setting_str("nsfw_level", "sfw"));
            let mut clicked: Option<String> = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for opt in &opts {
                    let tags = option_tags(opt);
                    let zh = option_zh(opt);
                    let level = option_level(opt);
                    let disabled = level > current_level;
                    let w = (text_width(ui, &zh, fonts::regular(11.5)) + 16.0)
                        .min(ui.available_width());
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
                    let painter = ui.painter().clone();
                    let ow = state.noobai.option_weight(key, &tags);
                    let fill = if (ow - 3.0).abs() < 1e-9 {
                        theme.accent()
                    } else if (ow - 2.0).abs() < 1e-9 {
                        theme.accent_soft()
                    } else if (ow - 0.0).abs() < 1e-9 {
                        theme.surface_alt()
                    } else if resp.hovered() {
                        theme.surface_hover()
                    } else {
                        theme.surface_alt()
                    };
                    rounded_rect(
                        &painter,
                        rect,
                        6,
                        fill,
                        Some(Stroke::new(
                            1.0,
                            if (ow - 2.0).abs() < 1e-9 || (ow - 3.0).abs() < 1e-9 {
                                theme.accent()
                            } else {
                                theme.border()
                            },
                        )),
                    );
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        ellipsize(ui, &zh, fonts::regular(11.5), w - 8.0),
                        fonts::regular(11.5),
                        if disabled {
                            theme.muted()
                        } else if (ow - 3.0).abs() < 1e-9 {
                            theme.white()
                        } else if (ow - 2.0).abs() < 1e-9 {
                            theme.accent()
                        } else {
                            theme.text()
                        },
                    );
                    if (ow - 0.0).abs() < 1e-9 {
                        painter.line_segment(
                            [
                                egui::pos2(rect.left() + 6.0, rect.center().y),
                                egui::pos2(rect.right() - 6.0, rect.center().y),
                            ],
                            Stroke::new(1.0, theme.muted()),
                        );
                    }
                    if !disabled && resp.clicked() {
                        clicked = Some(tags.clone());
                    }
                }
            });
            if let Some(tags) = clicked {
                state.noobai.cycle_option_weight(key, &tags, now);
                state.noobai.stale = true;
            }
        });
}

// ── 拼装 ────────────────────────────────────────────────────────────

fn assemble_tab(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, rect: Rect, now: f64) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    let child = &mut child;
    toolbar_frame(child, &theme, |ui| {
        ui.label(
            egui::RichText::new("把随机正文与手写补充合并：可去重、互斥并限制档位。")
                .font(fonts::regular(11.5))
                .color(theme.muted()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "取当前结果",
                None,
                true,
            )
            .clicked()
            {
                if let Some(text) = state
                    .noobai
                    .last
                    .as_ref()
                    .and_then(|l| l.get("text"))
                    .and_then(Value::as_str)
                    .filter(|t| !t.is_empty())
                {
                    state.noobai.assemble_main = text.to_owned();
                    state
                        .noobai
                        .pref_set("assemble.main", Value::String(text.to_owned()), now);
                } else {
                    state.push_toast(ToastKind::Error, "还没有抽取结果", "", now);
                }
            }
        });
    });
    egui::ScrollArea::vertical()
        .id_salt("noobai-assemble-scroll")
        .auto_shrink([false, false])
        .content_margin(egui::Margin::symmetric(14, 0))
        .show(child, |ui| {
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("随机正文")
                    .font(fonts::bold(12.0))
                    .color(theme.muted()),
            );
            let mut main = state.noobai.assemble_main.clone();
            if text_area(
                ui,
                &theme,
                &mut main,
                "主提示词，例如 1girl, solo, ...",
                4,
                ui.available_width(),
            )
            .changed()
            {
                state.noobai.assemble_main = main.clone();
                state
                    .noobai
                    .pref_set("assemble.main", Value::String(main), now);
            }
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("手写补充")
                    .font(fonts::bold(12.0))
                    .color(theme.muted()),
            );
            let mut sup = state.noobai.assemble_supplement.clone();
            if text_area(
                ui,
                &theme,
                &mut sup,
                "补充 tag，逗号分隔",
                3,
                ui.available_width(),
            )
            .changed()
            {
                state.noobai.assemble_supplement = sup.clone();
                state
                    .noobai
                    .pref_set("assemble.supplement", Value::String(sup), now);
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                let mut mode = state.noobai.assemble_mode.clone();
                let mode_opts = [
                    ("追加到末尾".to_owned(), "追加到末尾"),
                    ("合并去重".to_owned(), "合并去重"),
                    ("仅透传 main".to_owned(), "仅透传 main"),
                ];
                let mode_ref: Vec<(String, &str)> =
                    mode_opts.iter().map(|(v, l)| (v.clone(), *l)).collect();
                ui.label(
                    egui::RichText::new("合并方式")
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                if select(ui, &theme, "noobai-assemble-mode", &mut mode, &mode_ref, 130.0) {
                    state.noobai.assemble_mode = mode.clone();
                    state
                        .noobai
                        .pref_set("assemble.mode", Value::String(mode), now);
                }
                let mut level = state.noobai.assemble_level.clone();
                let mut level_opts: Vec<(String, String)> =
                    vec![("不限".to_owned(), "不限档位".to_owned())];
                for lv in LEVELS.iter() {
                    level_opts.push((level_label(lv).to_owned(), level_label(lv).to_owned()));
                }
                let level_ref: Vec<(String, &str)> =
                    level_opts.iter().map(|(v, l)| (v.clone(), l.as_str())).collect();
                ui.label(
                    egui::RichText::new("档位上限")
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                if select(ui, &theme, "noobai-assemble-level", &mut level, &level_ref, 110.0) {
                    state.noobai.assemble_level = level.clone();
                    state
                        .noobai
                        .pref_set("assemble.level", Value::String(level), now);
                }
            });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Primary,
                    ButtonSize::Md,
                    "合并",
                    None,
                    !state.noobai.assemble_busy,
                )
                .clicked()
                {
                    state.noobai.assemble_busy = true;
                    let body = json!({
                        "main": state.noobai.assemble_main,
                        "supplement": state.noobai.assemble_supplement,
                        "mode": state.noobai.assemble_mode,
                        "max_level": state.noobai.assemble_level,
                    });
                    spawn_post(&ctx, state, "assemble", "/api/assemble", body);
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Md,
                    "复制结果",
                    None,
                    !state.noobai.assemble_result.is_empty(),
                )
                .clicked()
                {
                    ctx.copy_text(state.noobai.assemble_result.clone());
                    state.push_toast(ToastKind::Success, "已复制拼接结果", "", now);
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Md,
                    "用作正文",
                    None,
                    !state.noobai.assemble_result.is_empty(),
                )
                .clicked()
                {
                    let text = state.noobai.assemble_result.clone();
                    state.noobai.last = Some(json!({
                        "text": text,
                        "negative": "",
                        "cn_summary": "",
                        "report": Value::Null,
                        "source": "assemble",
                    }));
                    state.noobai.status = "来自拼接台 · 点「抽一次」可重新生成".to_owned();
                    state.noobai.status_error = false;
                    state.noobai.pref_set(
                        "lastResult",
                        json!({"text": text, "negative": "", "cn_summary": "", "report": Value::Null, "source": "assemble"}),
                        now,
                    );
                    state.push_toast(ToastKind::Success, "已送入右栏结果台", "", now);
                }
            });
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("拼接结果")
                    .font(fonts::bold(12.0))
                    .color(theme.muted()),
            );
            egui::Frame::new()
                .fill(theme.surface())
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(8)
                .inner_margin(egui::Margin::symmetric(10, 9))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let text = if state.noobai.assemble_result.is_empty() {
                        "（还没有拼接结果）".to_owned()
                    } else {
                        state.noobai.assemble_result.clone()
                    };
                    ui.label(
                        egui::RichText::new(text)
                            .font(fonts::mono(12.0))
                            .color(if state.noobai.assemble_result.is_empty() {
                                theme.muted()
                            } else {
                                theme.text()
                            }),
                    );
                });
        });
}
