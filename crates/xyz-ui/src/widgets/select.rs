//! 下拉选择（对齐 `Select.tsx`：自绘弹层，键盘上下/回车/Esc 由 egui ComboBox 提供）。

use egui::{ComboBox, RichText, Ui};

use crate::fonts;
use crate::tokens::Theme;
use crate::widgets::ellipsize;

/// 单选下拉；返回是否发生变化。
pub fn select<T: PartialEq + Clone>(
    ui: &mut Ui,
    theme: &Theme,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    selected: &mut T,
    options: &[(T, &str)],
    width: f32,
) -> bool {
    let current = options
        .iter()
        .find(|(value, _)| value == selected)
        .map(|(_, label)| *label)
        .unwrap_or("");
    let mut changed = false;
    let font = fonts::regular(13.0);
    let shown = ellipsize(ui, current, font.clone(), (width - 64.0).max(40.0));
    ComboBox::from_id_salt(id_salt)
        .selected_text(RichText::new(shown).font(font).color(theme.text()))
        .width(width)
        .height(320.0)
        .show_ui(ui, |ui| {
            for (value, label) in options {
                if ui
                    .selectable_value(selected, value.clone(), *label)
                    .changed()
                {
                    changed = true;
                }
            }
        });
    changed
}

/// 字符串下拉（值即显示文本）。
pub fn select_str(
    ui: &mut Ui,
    theme: &Theme,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    selected: &mut String,
    options: &[String],
    width: f32,
) -> bool {
    let pairs: Vec<(String, &str)> = options.iter().map(|s| (s.clone(), s.as_str())).collect();
    select(ui, theme, id_salt, selected, &pairs, width)
}

/// 多选下拉（chips + 弹层，对齐 `MultiSelectField`）。
pub fn multi_select(
    ui: &mut Ui,
    theme: &Theme,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    selected: &mut Vec<String>,
    options: &[String],
    width: f32,
) -> bool {
    let mut changed = false;
    let summary = if selected.is_empty() {
        "未选择".to_owned()
    } else if selected.len() <= 2 {
        selected.join("、")
    } else {
        format!("{} 项", selected.len())
    };
    ComboBox::from_id_salt(id_salt)
        .selected_text(
            RichText::new(summary)
                .font(fonts::regular(13.0))
                .color(theme.text()),
        )
        .width(width)
        .height(320.0)
        .show_ui(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.small_button("全选").clicked() {
                    *selected = options.to_vec();
                    changed = true;
                }
                if ui.small_button("清空").clicked() {
                    selected.clear();
                    changed = true;
                }
            });
            ui.separator();
            for option in options {
                let mut on = selected.contains(option);
                if ui.checkbox(&mut on, option).changed() {
                    if on {
                        selected.push(option.clone());
                    } else {
                        selected.retain(|item| item != option);
                    }
                    changed = true;
                }
            }
        });
    changed
}
