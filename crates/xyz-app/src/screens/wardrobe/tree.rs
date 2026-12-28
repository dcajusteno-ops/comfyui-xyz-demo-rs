//! 参数树（`WardrobeTree.tsx` / `WardrobeSectionRow.tsx` / `WardrobeFieldRow.tsx` / `WardrobeOptionDrawer.tsx`）。

use egui::{Align, Layout, Sense, Stroke, Ui, Vec2};
use xyz_core::wardrobe::levels::{
    option_level, section_eligible, section_floor_level, section_max_level,
};
use xyz_core::wardrobe::rng::clamp_prob;
use xyz_core::wardrobe::weights::{field_weight, section_weight, WEIGHT_MAX};
use xyz_core::wardrobe::{Field, Section, WardrobeData};
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button_sized, checkbox, muted_label, rounded_rect, slider_compact, text_input, text_width,
    ButtonKind, ButtonSize, UiCtx,
};

use crate::screens::wardrobe::persist::WardrobeUiState;
use crate::screens::wardrobe::WardrobeState;
use crate::state::AppState;

pub struct DrawerState<'a> {
    pub field: &'a mut Option<String>,
    pub query: &'a mut String,
    pub in_level_only: &'a mut bool,
}

/// 参数树头部（`WardrobeTree.tsx` 的 `.wd-tree-head`，粘在滚动区上方）。
pub fn tree_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) -> bool {
    let theme = cx.theme.clone();
    let WardrobeState { data, ui: wui, .. } = &mut state.wardrobe;
    let Some(data) = data.as_ref() else {
        return false;
    };
    let mut changed = false;
    let all_ids: Vec<String> = data.pools.sections.iter().map(|s| s.id.clone()).collect();
    let all_open = all_ids
        .iter()
        .all(|id| wui.ui.expanded.iter().any(|e| e == id));
    let header_rect = ui.available_width();
    ui.horizontal(|ui| {
        ui.set_width(header_rect);
        ui.label(
            egui::RichText::new(format!("参数树 · {} 段", data.pools.sections.len()))
                .font(fonts::regular(12.0))
                .color(theme.muted()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = if all_open {
                "全部收起"
            } else {
                "全部展开"
            };
            let w = text_width(ui, label, fonts::regular(12.0)) + 8.0;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 20.0), Sense::click());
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
                wui.ui.expanded = if all_open {
                    Vec::new()
                } else {
                    all_ids.clone()
                };
                changed = true;
            }
        });
    });
    changed
}

/// 参数树各段（滚动区内容）。
pub fn tree_rows(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, lv: i64) -> bool {
    let WardrobeState {
        data,
        ui: wui,
        option_field,
        option_query,
        option_in_level_only,
        ..
    } = &mut state.wardrobe;
    let Some(data) = data.as_ref() else {
        return false;
    };
    let mut drawer = DrawerState {
        field: option_field,
        query: option_query,
        in_level_only: option_in_level_only,
    };
    let mut changed = false;
    for section in &data.pools.sections {
        if section_row(ui, cx, data, wui, &mut drawer, section, lv) {
            changed = true;
        }
    }
    changed
}

/// 权重数值（对齐 TS `.wd-weight-value`：26px 右对齐 10.5px muted）。
fn weight_value(ui: &mut Ui, theme: &Theme, weight: f64) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(26.0, 18.0), Sense::hover());
    ui.painter().text(
        rect.right_center(),
        egui::Align2::RIGHT_CENTER,
        format!("{weight:.1}"),
        fonts::regular(10.5),
        theme.muted(),
    );
}

/// 字段锁按钮（对齐 TS `.wd-lock`：24×24 圆角 6；锁定 = 强调色图标 + 强调色描边 + accent-soft 底）。
fn lock_button(ui: &mut Ui, cx: &mut UiCtx, theme: &Theme, locked: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    let painter = ui.painter().clone();
    if locked {
        rounded_rect(
            &painter,
            rect,
            6,
            theme.accent_soft(),
            Some(Stroke::new(1.0, theme.accent())),
        );
    } else if resp.hovered() {
        rounded_rect(&painter, rect, 6, theme.surface_hover(), None);
    }
    cx.icon(
        ui,
        if locked { "Lock" } else { "LockOpen" },
        rect.shrink(5.0),
        if locked {
            theme.accent()
        } else {
            theme.muted()
        },
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn section_row(
    ui: &mut Ui,
    cx: &mut UiCtx,
    data: &WardrobeData,
    wui: &mut WardrobeUiState,
    drawer: &mut DrawerState,
    section: &Section,
    lv: i64,
) -> bool {
    let theme = cx.theme.clone();
    let mut changed = false;
    let expanded = wui.ui.expanded.iter().any(|id| id == &section.id);
    let allowed = section_eligible(data, section, lv);
    let enabled = !wui.disabled_sections.iter().any(|id| id == &section.id) && allowed;
    let weight = wui
        .weights
        .sections
        .get(&section.id)
        .copied()
        .unwrap_or(1.0);
    let floor = section_floor_level(data, &section.id);
    let max = section_max_level(data, &section.id);

    let frame = egui::Frame::new()
        .fill(if !allowed {
            theme.surface_alt()
        } else {
            egui::Color32::TRANSPARENT
        })
        .inner_margin(egui::Margin::symmetric(8, 6));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (chev_rect, chev_resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
            cx.icon(
                ui,
                if expanded {
                    "ChevronDown"
                } else {
                    "ChevronRight"
                },
                chev_rect,
                theme.muted(),
            );
            let meta = if section.id == "canon" {
                format!("{} 字段 · 场景含 L0", section.fields.len())
            } else {
                format!("{} 字段 · L{floor}–L{max}", section.fields.len())
            };
            let spacing = ui.spacing().item_spacing.x;
            let meta_w = text_width(ui, &meta, fonts::regular(10.5));
            let fixed_w = 16.0 + meta_w + 84.0 + 26.0 + 16.0 + spacing * 5.0;
            let title_w = (ui.available_width() - fixed_w).max(40.0);
            let (title_rect, title_resp) =
                ui.allocate_exact_size(Vec2::new(title_w, 20.0), Sense::click());
            let title = xyz_ui::widgets::ellipsize(ui, &section.title, fonts::bold(12.5), title_w);
            ui.painter().text(
                title_rect.left_center(),
                egui::Align2::LEFT_CENTER,
                title,
                fonts::bold(12.5),
                theme.text(),
            );
            if chev_resp.clicked() || title_resp.clicked() {
                if expanded {
                    wui.ui.expanded.retain(|id| id != &section.id);
                } else {
                    wui.ui.expanded.push(section.id.clone());
                }
                changed = true;
            }
            ui.label(
                egui::RichText::new(meta)
                    .font(fonts::regular(10.5))
                    .color(theme.muted()),
            );
            let mut w = weight as f32;
            let resp = ui.add_enabled_ui(allowed, |ui| {
                slider_compact(ui, &theme, &mut w, 0.0..=3.0, 84.0)
            });
            if resp.inner.changed() && allowed {
                let value = ((w as f64) * 10.0).round() / 10.0;
                wui.weights.sections.insert(section.id.clone(), value);
                changed = true;
            }
            weight_value(ui, &theme, weight);
            let mut on = enabled;
            let cb = checkbox(ui, &theme, &mut on, "");
            if cb.changed() && allowed {
                if wui.disabled_sections.iter().any(|id| id == &section.id) {
                    wui.disabled_sections.retain(|id| id != &section.id);
                } else {
                    wui.disabled_sections.push(section.id.clone());
                }
                changed = true;
            }
        });
        if !allowed {
            ui.label(
                egui::RichText::new(format!("本档不可用（需 ≥ L{floor}）"))
                    .font(fonts::regular(11.0))
                    .color(theme.warning()),
            );
        }
        if expanded && enabled {
            ui.add_space(2.0);
            for field in &section.fields {
                if field_row(ui, cx, data, wui, drawer, &section.id, field, lv) {
                    changed = true;
                }
            }
        }
    });
    changed
}

#[allow(clippy::too_many_arguments)]
fn field_row(
    ui: &mut Ui,
    cx: &mut UiCtx,
    data: &WardrobeData,
    wui: &mut WardrobeUiState,
    drawer: &mut DrawerState,
    section_id: &str,
    field: &Field,
    lv: i64,
) -> bool {
    let theme = cx.theme.clone();
    let mut changed = false;
    let weight = field_weight(&wui.weights, &field.key);
    let locked = wui.locks.iter().any(|k| k == &field.key);
    let forced = wui.forced.get(&field.key).cloned();
    let open = wui.ui.open_field.as_deref() == Some(field.key.as_str());
    let is_role = field.key == "role";
    let probability = wui.base_prob * section_weight(&wui.weights, section_id) * weight;
    let probability_text = if field.req || weight >= WEIGHT_MAX {
        "必现".to_owned()
    } else if weight <= 0.0 {
        "永不".to_owned()
    } else {
        format!("p≈{}%", (clamp_prob(probability) * 100.0).round() as i64)
    };

    ui.horizontal(|ui| {
        let spacing = ui.spacing().item_spacing.x;
        let star_w = if field.req {
            text_width(ui, "*", fonts::regular(12.0)) + spacing
        } else {
            0.0
        };
        let fixed_w = 24.0 + 26.0 + 84.0 + 46.0 + spacing * 4.0 + star_w;
        let name_w = (ui.available_width() - fixed_w).max(70.0);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(name_w, 20.0), Sense::click());
        let mut x = rect.left();
        if !is_role {
            let chev = egui::Rect::from_min_size(
                rect.left_center() - Vec2::new(0.0, 7.0),
                Vec2::splat(14.0),
            );
            cx.icon(
                ui,
                if open { "ChevronDown" } else { "ChevronRight" },
                chev,
                theme.muted(),
            );
            x += 16.0;
        }
        let lab = xyz_ui::widgets::ellipsize(
            ui,
            &field.lab,
            fonts::regular(12.0),
            rect.right() - x - 10.0,
        );
        ui.painter().text(
            egui::pos2(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            lab,
            fonts::regular(12.0),
            theme.text(),
        );
        if field.req {
            ui.label(
                egui::RichText::new("*")
                    .font(fonts::regular(12.0))
                    .color(theme.danger()),
            );
        }
        if resp.clicked() && !is_role {
            if open {
                wui.ui.open_field = None;
            } else {
                wui.ui.open_field = Some(field.key.clone());
                if drawer.field.as_deref() != Some(field.key.as_str()) {
                    *drawer.field = Some(field.key.clone());
                    drawer.query.clear();
                    *drawer.in_level_only = false;
                }
            }
            changed = true;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let lock_resp = lock_button(ui, cx, &theme, locked).on_hover_text(if locked {
                "已锁定：本次不参与随机"
            } else {
                "锁定该字段（留给上游给值）"
            });
            if lock_resp.clicked() {
                if locked {
                    wui.locks.retain(|k| k != &field.key);
                } else {
                    wui.locks.push(field.key.clone());
                }
                changed = true;
            }
            if !is_role {
                weight_value(ui, &theme, weight);
                let mut w = weight as f32;
                let resp = slider_compact(ui, &theme, &mut w, 0.0..=3.0, 84.0);
                if resp.changed() {
                    let value = ((w as f64) * 10.0).round() / 10.0;
                    wui.weights.fields.insert(field.key.clone(), value);
                    changed = true;
                }
            }
            let prob_text = if is_role {
                "角色库".to_owned()
            } else {
                probability_text.clone()
            };
            let (prob_rect, _) = ui.allocate_exact_size(Vec2::new(46.0, 18.0), Sense::hover());
            ui.painter().text(
                prob_rect.right_center(),
                egui::Align2::RIGHT_CENTER,
                prob_text,
                fonts::regular(10.5),
                theme.muted(),
            );
        });
    });
    if !is_role {
        if let Some(forced) = &forced {
            ui.label(
                egui::RichText::new(format!("强制：{forced}"))
                    .font(fonts::regular(11.0))
                    .color(theme.accent()),
            );
        }
    }
    if !is_role && open && option_drawer(ui, cx, data, wui, drawer, field, lv, locked) {
        changed = true;
    }
    changed
}

#[allow(clippy::too_many_arguments)]
fn option_drawer(
    ui: &mut Ui,
    cx: &mut UiCtx,
    data: &WardrobeData,
    wui: &mut WardrobeUiState,
    drawer: &mut DrawerState,
    field: &Field,
    lv: i64,
    locked: bool,
) -> bool {
    let theme = cx.theme.clone();
    let mut changed = false;
    let frame = egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(egui::Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(8, 6));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let mut query = drawer.query.clone();
            let resp = text_input(ui, &theme, &mut query, "搜选项（中文 / 英文）", 160.0);
            if resp.changed() {
                *drawer.query = query;
            }
            let mut in_level = *drawer.in_level_only;
            if checkbox(ui, &theme, &mut in_level, "仅本档").changed() {
                *drawer.in_level_only = in_level;
            }
        });
        let q = drawer.query.trim().to_lowercase();
        let rows: Vec<(String, String, i64)> = field
            .opts
            .iter()
            .map(|(zh, en)| (zh.clone(), en.clone(), option_level(data, &field.key, en)))
            .filter(|(_, _, level)| !*drawer.in_level_only || *level <= lv)
            .filter(|(zh, en, _)| {
                q.is_empty() || zh.to_lowercase().contains(&q) || en.to_lowercase().contains(&q)
            })
            .collect();
        ui.label(
            egui::RichText::new(format!("{} 项", rows.len()))
                .font(fonts::regular(11.0))
                .color(theme.muted()),
        );
        if rows.is_empty() {
            muted_label(ui, &theme, "没有匹配的选项");
        }
        for (zh, en, level) in rows {
            let key = en.to_lowercase();
            let weight = wui
                .weights
                .options
                .get(&field.key)
                .and_then(|m| m.get(&key))
                .copied()
                .unwrap_or(1.0);
            let forced = wui
                .forced
                .get(&field.key)
                .map(|v| v == &en)
                .unwrap_or(false);
            ui.horizontal(|ui| {
                let (chip_rect, _) = ui.allocate_exact_size(Vec2::new(28.0, 18.0), Sense::hover());
                rounded_rect(
                    ui.painter(),
                    chip_rect,
                    4,
                    if level > lv {
                        theme.surface_hover()
                    } else {
                        theme.accent_soft()
                    },
                    None,
                );
                ui.painter().text(
                    chip_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("L{level}"),
                    fonts::regular(10.0),
                    if level > lv {
                        theme.muted()
                    } else {
                        theme.accent()
                    },
                );
                let name_w = (ui.available_width() - 190.0).max(80.0);
                let (name_rect, _) =
                    ui.allocate_exact_size(Vec2::new(name_w, 20.0), Sense::hover());
                let label = if zh.is_empty() {
                    en.clone()
                } else {
                    zh.clone()
                };
                let shown = xyz_ui::widgets::ellipsize(ui, &label, fonts::regular(12.0), name_w);
                ui.painter().text(
                    name_rect.left_center(),
                    egui::Align2::LEFT_CENTER,
                    shown,
                    fonts::regular(12.0),
                    if level > lv {
                        theme.muted()
                    } else {
                        theme.text()
                    },
                );
                ui.interact(
                    name_rect,
                    ui.scope_id().with(("wd-opt-name", &en)),
                    Sense::hover(),
                )
                .on_hover_text(format!("{zh} / {en}"));
                let mut w = weight as f32;
                let resp = ui.add_enabled_ui(!locked, |ui| {
                    slider_compact(ui, &theme, &mut w, 0.0..=3.0, 84.0)
                });
                if resp.inner.changed() {
                    let value = ((w as f64) * 10.0).round() / 10.0;
                    let bag = wui.weights.options.entry(field.key.clone()).or_default();
                    bag.insert(key.clone(), value);
                    if value >= WEIGHT_MAX {
                        for (other, other_weight) in bag.iter_mut() {
                            if other != &key && *other_weight >= WEIGHT_MAX {
                                *other_weight = 1.0;
                            }
                        }
                    }
                    changed = true;
                }
                weight_value(ui, &theme, weight);
                let force_resp = button_sized(
                    ui,
                    cx,
                    if forced {
                        ButtonKind::Primary
                    } else {
                        ButtonKind::Ghost
                    },
                    ButtonSize::Sm,
                    "",
                    Some("Target"),
                    !locked,
                )
                .on_hover_text(if forced {
                    "取消强制"
                } else {
                    "强制本次使用该选项"
                });
                if force_resp.clicked() {
                    if forced {
                        wui.forced.remove(&field.key);
                    } else {
                        wui.forced.insert(field.key.clone(), en.clone());
                    }
                    changed = true;
                }
            });
        }
    });
    changed
}
