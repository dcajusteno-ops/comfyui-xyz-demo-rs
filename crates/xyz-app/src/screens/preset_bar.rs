//! 生成模板预设条（对齐 TS `PresetBar.tsx`：选择预设 + 应用 / 保存 / 改名 / 删除 / 导出 / 导入）。

use egui::Ui;
use serde_json::Value;
use xyz_ui::widgets::{button_sized, select, ButtonKind, ButtonSize, UiCtx};

use crate::screens::default::{Preset, PresetModal};
use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetTarget {
    Multi,
    Highres,
    Anima,
    Moss,
}

impl PresetTarget {
    fn key(self) -> &'static str {
        match self {
            PresetTarget::Multi => "multi",
            PresetTarget::Highres => "highres",
            PresetTarget::Anima => "anima",
            PresetTarget::Moss => "moss",
        }
    }

    fn selected(self, state: &AppState) -> String {
        match self {
            PresetTarget::Multi => state.multi_tab.selected_preset.clone(),
            PresetTarget::Highres => state.highres_tab.selected_preset.clone(),
            PresetTarget::Anima => state.anima_tab.selected_preset.clone(),
            PresetTarget::Moss => state.moss_tab.selected_preset.clone(),
        }
    }

    fn set_selected(self, state: &mut AppState, value: String) {
        match self {
            PresetTarget::Multi => state.multi_tab.selected_preset = value,
            PresetTarget::Highres => state.highres_tab.selected_preset = value,
            PresetTarget::Anima => state.anima_tab.selected_preset = value,
            PresetTarget::Moss => state.moss_tab.selected_preset = value,
        }
    }

    fn flash(self, state: &mut AppState, message: String, now: f64) {
        match self {
            PresetTarget::Multi => state.multi_tab.flash(message, now),
            PresetTarget::Highres => state.highres_tab.flash(message, now),
            PresetTarget::Anima => state.anima_tab.flash(message, now),
            PresetTarget::Moss => state.moss_tab.flash(message, now),
        }
    }

    fn set_modal(self, state: &mut AppState, modal: Option<PresetModal>) {
        match self {
            PresetTarget::Multi => state.multi_tab.preset_modal = modal,
            PresetTarget::Highres => state.highres_tab.preset_modal = modal,
            PresetTarget::Anima => state.anima_tab.preset_modal = modal,
            PresetTarget::Moss => state.moss_tab.preset_modal = modal,
        }
    }

    fn set_draft(self, state: &mut AppState, value: String) {
        match self {
            PresetTarget::Multi => state.multi_tab.preset_draft = value,
            PresetTarget::Highres => state.highres_tab.preset_draft = value,
            PresetTarget::Anima => state.anima_tab.preset_draft = value,
            PresetTarget::Moss => state.moss_tab.preset_draft = value,
        }
    }
}

pub enum PresetBarAction {
    None,
    Apply(Preset),
}

/// 渲染预设条（左到右：下拉、应用、保存、改名、删除、导出、导入）。
pub fn preset_bar(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    target: PresetTarget,
    now: f64,
) -> PresetBarAction {
    let target_key = target.key();
    let presets: Vec<Preset> = state
        .default_tab
        .presets
        .iter()
        .filter(|p| p.target == target_key)
        .cloned()
        .collect();
    let mut selected = target.selected(state);
    let mut options: Vec<(String, &str)> = vec![(
        String::new(),
        if presets.is_empty() {
            "暂无预设"
        } else {
            "选择预设…"
        },
    )];
    for preset in &presets {
        options.push((preset.id.clone(), preset.name.as_str()));
    }
    if select(
        ui,
        cx.theme,
        ("preset-select", target_key),
        &mut selected,
        &options,
        150.0,
    ) {
        target.set_selected(state, selected.clone());
    }
    let has_selected = !selected.is_empty();
    let mut apply = false;
    let mut save = false;
    let mut rename = false;
    let mut remove = false;
    let mut export = false;
    let mut import = false;
    if button_sized(
        ui,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "应用",
        Some("Play"),
        has_selected,
    )
    .clicked()
    {
        apply = true;
    }
    if button_sized(
        ui,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "保存",
        Some("Save"),
        true,
    )
    .clicked()
    {
        save = true;
    }
    if button_sized(
        ui,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "改名",
        Some("Pencil"),
        true,
    )
    .clicked()
    {
        rename = true;
    }
    if button_sized(
        ui,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "删除",
        Some("Trash2"),
        true,
    )
    .clicked()
    {
        remove = true;
    }
    if button_sized(
        ui,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "导出",
        Some("Download"),
        true,
    )
    .clicked()
    {
        export = true;
    }
    if button_sized(
        ui,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "导入",
        Some("Upload"),
        true,
    )
    .clicked()
    {
        import = true;
    }

    let mut action = PresetBarAction::None;
    let mut flash: Option<String> = None;
    if apply {
        if let Some(preset) = presets.iter().find(|p| p.id == selected) {
            action = PresetBarAction::Apply(preset.clone());
        } else {
            flash = Some("请先在下拉选择要应用的预设".to_owned());
        }
    }
    if save {
        target.set_draft(state, String::new());
        target.set_modal(state, Some(PresetModal::Save));
    }
    if rename {
        if let Some(preset) = presets.iter().find(|p| p.id == selected) {
            target.set_draft(state, preset.name.clone());
            target.set_modal(state, Some(PresetModal::Rename(preset.id.clone())));
        } else {
            flash = Some("请先在下拉选择要改名的预设".to_owned());
        }
    }
    if remove {
        if let Some(preset) = presets.iter().find(|p| p.id == selected) {
            state.default_tab.presets.retain(|p| p.id != preset.id);
            target.set_selected(state, String::new());
            state.persist_presets();
            flash = Some(format!("已删除「{}」", preset.name));
        } else {
            flash = Some("请先在下拉选择要删除的预设".to_owned());
        }
    }
    if export {
        let text = serde_json::to_string_pretty(&serde_json::json!({
            "version": 1,
            "exportedAt": "",
            "presets": presets,
        }))
        .unwrap_or_default();
        ui.ctx().copy_text(text);
        flash = Some("已导出预设 JSON 到剪贴板".to_owned());
    }
    if import {
        let text = ui
            .ctx()
            .input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Paste(s) => Some(s.clone()),
                    _ => None,
                })
            })
            .unwrap_or_default();
        if text.trim().is_empty() {
            flash = Some("剪贴板为空：请先复制预设 JSON 再点导入".to_owned());
        } else {
            match serde_json::from_str::<Value>(&text) {
                Ok(value) => {
                    let list = value
                        .get("presets")
                        .and_then(Value::as_array)
                        .cloned()
                        .or_else(|| value.as_array().cloned())
                        .unwrap_or_default();
                    let mut added = 0;
                    for item in list {
                        if let (Some(id), Some(name), Some(target), Some(snapshot)) = (
                            item.get("id").and_then(Value::as_str),
                            item.get("name").and_then(Value::as_str),
                            item.get("target").and_then(Value::as_str),
                            item.get("snapshot"),
                        ) {
                            if snapshot.is_object()
                                && !state.default_tab.presets.iter().any(|p| p.id == id)
                            {
                                state.default_tab.presets.push(Preset {
                                    id: id.to_owned(),
                                    name: name.to_owned(),
                                    target: target.to_owned(),
                                    snapshot: snapshot.clone(),
                                    created_at: item
                                        .get("createdAt")
                                        .and_then(Value::as_i64)
                                        .unwrap_or(0),
                                    updated_at: item
                                        .get("updatedAt")
                                        .and_then(Value::as_i64)
                                        .unwrap_or(0),
                                });
                                added += 1;
                            }
                        }
                    }
                    state.persist_presets();
                    flash = Some(format!("已导入 {added} 个预设"));
                }
                Err(_) => flash = Some("导入失败：不是合法 JSON".to_owned()),
            }
        }
    }
    if let Some(message) = flash {
        target.flash(state, message, now);
    }
    action
}
