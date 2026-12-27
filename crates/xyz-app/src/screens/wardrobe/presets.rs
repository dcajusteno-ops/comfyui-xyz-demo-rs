//! 命名预设（`WardrobePresetBar.tsx`）。

use egui::{Align, Layout, Sense, Ui, Vec2};
use xyz_core::wardrobe::weights::weight_stats;
use xyz_ui::fonts;
use xyz_ui::widgets::{button_sized, muted_label, text_input, ButtonKind, ButtonSize, UiCtx};

use crate::screens::wardrobe::persist::WardrobePreset;
use crate::screens::wardrobe::WardrobeState;
use crate::state::AppState;

pub fn preset_summary(preset: &WardrobePreset) -> String {
    let (_, _, _, total) = weight_stats(&preset.weights);
    let mut parts: Vec<String> = vec![preset.level.to_uppercase()];
    if total > 0 {
        parts.push(format!("{total} 项权重"));
    }
    if !preset.locks.is_empty() {
        parts.push(format!("锁 {}", preset.locks.len()));
    }
    if !preset.selected_roles.is_empty() {
        parts.push(format!("{} 位角色", preset.selected_roles.len()));
    }
    if preset.dry_skin.as_ref().map(|d| d.enabled).unwrap_or(false) {
        parts.push("干爽过滤".to_owned());
    }
    if let Some(pool) = &preset.pick_pool {
        if pool.enabled && !pool.ids.is_empty() {
            parts.push(format!("勾选池 {} 条", pool.ids.len()));
        }
    }
    parts.join(" · ")
}

pub fn preset_bar(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) -> bool {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    let mut changed = false;
    let mut save: Option<String> = None;
    let mut load: Option<String> = None;
    let mut delete: Option<String> = None;

    {
        let WardrobeState {
            presets,
            preset_name,
            ..
        } = &mut state.wardrobe;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let mut name = preset_name.clone();
            let resp = text_input(
                ui,
                &theme,
                &mut name,
                "预设名称（档位 / 权重 / 锁定 / 角色）",
                280.0,
            );
            if resp.changed() {
                *preset_name = name.clone();
                changed = true;
            }
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let can_save = !name.trim().is_empty();
            if button_sized(
                ui,
                cx,
                ButtonKind::Primary,
                ButtonSize::Md,
                "保存当前",
                Some("Save"),
                can_save,
            )
            .clicked()
                || (enter && can_save)
            {
                save = Some(name);
            }
        });
        ui.add_space(6.0);
        let mut items: Vec<&WardrobePreset> = presets.items.values().collect();
        items.sort_by_key(|p| std::cmp::Reverse(p.created_at));
        if items.is_empty() {
            muted_label(ui, &theme, "还没有命名预设");
        }
        for preset in items {
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
            let painter = ui.painter().clone();
            xyz_ui::widgets::rounded_rect(
                &painter,
                rect,
                8,
                theme.surface_alt(),
                Some(egui::Stroke::new(1.0, theme.border())),
            );
            let text_x = rect.left() + 10.0;
            let name_shown = xyz_ui::widgets::ellipsize(
                ui,
                &preset.name,
                fonts::bold(12.5),
                rect.width() - 160.0,
            );
            painter.text(
                egui::pos2(text_x, rect.top() + 14.0),
                egui::Align2::LEFT_CENTER,
                name_shown,
                fonts::bold(12.5),
                theme.text(),
            );
            let summary = xyz_ui::widgets::ellipsize(
                ui,
                &preset_summary(preset),
                fonts::regular(11.0),
                rect.width() - 160.0,
            );
            painter.text(
                egui::pos2(text_x, rect.top() + 32.0),
                egui::Align2::LEFT_CENTER,
                summary,
                fonts::regular(11.0),
                theme.muted(),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(egui::Rect::from_min_max(
                        egui::pos2(rect.right() - 140.0, rect.top() + 6.0),
                        egui::pos2(rect.right() - 6.0, rect.bottom() - 6.0),
                    ))
                    .layout(Layout::right_to_left(Align::Center)),
            );
            if button_sized(
                &mut child,
                cx,
                ButtonKind::Ghost,
                ButtonSize::Sm,
                "",
                Some("Trash2"),
                true,
            )
            .on_hover_text("删除预设")
            .clicked()
            {
                delete = Some(preset.id.clone());
            }
            if button_sized(
                &mut child,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "套用",
                None,
                true,
            )
            .clicked()
            {
                load = Some(preset.id.clone());
            }
        }
    }

    if let Some(name) = save {
        state.wardrobe_save_preset(&name, now);
        state.wardrobe.preset_name.clear();
        changed = true;
    }
    if let Some(id) = load {
        state.wardrobe_load_preset(&id, now);
        changed = true;
    }
    if let Some(id) = delete {
        state.wardrobe_delete_preset(&id);
        changed = true;
    }
    changed
}
