//! S2.22 弹窗：外部工具启动器、通知设置、欢迎弹窗（对齐 `LauncherDialog.tsx` / `NotifierSettingsPanel.tsx` / `WelcomeModal.tsx`）。

use egui::{
    Align, Align2, Color32, Context, Id, Layout, Rect, ScrollArea, Sense, Stroke, Ui, Vec2,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use xyz_ui::fonts;
use xyz_ui::widgets::{
    button, button_sized, checkbox, divider, ellipsize, modal, modal_actions, muted_label,
    rounded_rect, section_title, text_input, ButtonKind, ButtonSize, ToastKind, UiCtx,
};

use crate::api::LocalApi;
use crate::state::AppState;

pub const NOTIFIER_KEY: &str = "comfyui_notifier";
pub const WELCOME_KEY: &str = "comfyui_xyz_welcome_seen";

pub const BUILTIN_ICONS: &[&str] = &[
    "Terminal",
    "Globe",
    "FolderOpen",
    "Image",
    "Music",
    "Video",
    "FileText",
    "Wrench",
    "Bot",
    "Keyboard",
    "Monitor",
    "Gamepad2",
    "Sparkles",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotifierSettings {
    #[serde(default = "default_true")]
    pub desktop_notifications: bool,
    #[serde(default = "default_true")]
    pub sound: bool,
    #[serde(default = "default_true")]
    pub notify_when_hidden: bool,
}

fn default_true() -> bool {
    true
}

impl Default for NotifierSettings {
    fn default() -> Self {
        Self {
            desktop_notifications: true,
            sound: true,
            notify_when_hidden: true,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherTool {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LauncherForm {
    pub id: Option<String>,
    pub name: String,
    pub path: String,
    pub args: String,
    pub icon: String,
}

impl LauncherForm {
    pub fn from_tool(tool: &LauncherTool) -> Self {
        Self {
            id: Some(tool.id.clone()),
            name: tool.name.clone(),
            path: tool.path.clone(),
            args: tool.args.clone().unwrap_or_default(),
            icon: tool.icon.clone().unwrap_or_default(),
        }
    }

    pub fn payload(&self) -> Value {
        let mut map = serde_json::Map::new();
        if let Some(id) = &self.id {
            map.insert("id".to_owned(), Value::String(id.clone()));
        }
        map.insert(
            "name".to_owned(),
            Value::String(self.name.trim().to_owned()),
        );
        map.insert(
            "path".to_owned(),
            Value::String(self.path.trim().to_owned()),
        );
        map.insert(
            "args".to_owned(),
            Value::String(self.args.trim().to_owned()),
        );
        map.insert("icon".to_owned(), Value::String(self.icon.clone()));
        Value::Object(map)
    }
}

#[derive(Default)]
pub struct LauncherState {
    pub tools: Vec<LauncherTool>,
    pub loading: bool,
    pub loaded: bool,
    pub form: Option<LauncherForm>,
    pub saving: bool,
    pub icon_busy: bool,
    pub error: Option<String>,
    pub confirm_delete: Option<String>,
    pub icon_tex: Option<(String, egui::TextureHandle)>,
}

#[derive(Default)]
pub struct ModalsState {
    pub notifier: NotifierSettings,
    pub launcher: LauncherState,
}

impl ModalsState {
    pub fn load_notifier(&mut self, value: &Value) {
        if let Ok(settings) = serde_json::from_value::<NotifierSettings>(value.clone()) {
            self.notifier = settings;
        }
    }
}

pub fn parse_launcher_tools(value: &Value) -> Result<Vec<LauncherTool>, String> {
    if value.get("success").and_then(Value::as_bool) == Some(false) {
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("加载工具列表失败")
            .to_owned());
    }
    Ok(value
        .get("tools")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| serde_json::from_value::<LauncherTool>(item.clone()).ok())
                .collect()
        })
        .unwrap_or_default())
}

pub fn fetch_launcher_tools(api: &LocalApi) -> Result<Vec<LauncherTool>, String> {
    let value = api.get_json("/xyz/launcher")?;
    parse_launcher_tools(&value)
}

pub fn save_launcher_tool(api: &LocalApi, form: &LauncherForm) -> Result<(), String> {
    let payload = form.payload();
    let value = if form.id.is_some() {
        api.put_json("/xyz/launcher", &payload)?
    } else {
        api.post_json("/xyz/launcher", &payload)?
    };
    if value.get("success").and_then(Value::as_bool) == Some(false) {
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("保存失败")
            .to_owned());
    }
    Ok(())
}

pub fn delete_launcher_tool(api: &LocalApi, id: &str) -> Result<(), String> {
    let value = api.delete_json(&format!("/xyz/launcher?id={}", url_encode(id)), &json!({}))?;
    if value.get("success").and_then(Value::as_bool) == Some(false) {
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("删除失败")
            .to_owned());
    }
    Ok(())
}

pub fn run_launcher_tool(api: &LocalApi, id: &str) -> Result<(), String> {
    let value = api.post_json("/xyz/launcher/run", &json!({ "id": id }))?;
    if value.get("success").and_then(Value::as_bool) == Some(false) {
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("启动失败")
            .to_owned());
    }
    Ok(())
}

pub fn extract_launcher_icon(api: &LocalApi, path: &str) -> Result<String, String> {
    let value = api.post_json("/xyz/launcher/icon", &json!({ "path": path }))?;
    if value.get("success").and_then(Value::as_bool) == Some(false) {
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("图标提取失败")
            .to_owned());
    }
    value
        .get("icon")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "图标响应缺少 icon".to_owned())
}

fn url_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn ensure_icon_texture(ctx: &Context, state: &mut AppState, icon: &str) {
    if !icon.starts_with("data:") {
        return;
    }
    let stale = state
        .modals
        .launcher
        .icon_tex
        .as_ref()
        .is_none_or(|(key, _)| key != icon);
    if !stale {
        return;
    }
    if let Ok(bytes) = xyz_media::decode_data_url(icon) {
        if let Ok(image) = xyz_media::decode_image(&bytes) {
            let texture = ctx.load_texture("launcher-icon", image, egui::TextureOptions::LINEAR);
            state.modals.launcher.icon_tex = Some((icon.to_owned(), texture));
        }
    }
}

fn draw_tool_icon(ui: &mut Ui, cx: &mut UiCtx, state: &AppState, icon: Option<&str>, rect: Rect) {
    let theme = cx.theme.clone();
    let icon = icon.unwrap_or("");
    if icon.starts_with("data:") {
        if let Some((key, texture)) = &state.modals.launcher.icon_tex {
            if key == icon {
                let size = texture.resolution_vec2();
                let scale = (rect.width() / size.x.max(1.0))
                    .min(rect.height() / size.y.max(1.0))
                    .min(1.0);
                let draw = Vec2::new(size.x * scale, size.y * scale);
                let img_rect = Rect::from_center_size(rect.center(), draw);
                ui.painter().image(
                    texture.id(),
                    img_rect,
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                return;
            }
        }
    }
    let name = if BUILTIN_ICONS.contains(&icon) {
        icon
    } else {
        "Terminal"
    };
    cx.icon(ui, name, rect, theme.accent());
}

pub fn show_launcher(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) -> bool {
    let theme = cx.theme.clone();
    let mut close = false;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("launcher-modal"),
        "外部工具",
        640.0,
        |ui, cx: &mut UiCtx| {
            let editing = state.modals.launcher.form.is_some();
            if editing {
                launcher_form(ui, cx, state, ctx);
            } else {
                launcher_list(ui, cx, state, ctx);
            }
            ui.add_space(8.0);
            divider(ui, &theme);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                muted_label(
                    ui,
                    &theme,
                    "工具配置存 data/launcher-tools.json；启动不经过 ComfyUI，离线可用。",
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked() {
                        close = true;
                    }
                });
            });
        },
    );
    if outcome.closed || !outcome.open {
        close = true;
    }
    if close {
        state.modals.launcher.form = None;
        state.modals.launcher.confirm_delete = None;
        return true;
    }
    launcher_confirm_delete(ctx, cx, state);
    false
}

fn launcher_list(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, ctx: &Context) {
    let theme = cx.theme.clone();
    ui.horizontal(|ui| {
        section_title(
            ui,
            &theme,
            &format!("工具列表（{}）", state.modals.launcher.tools.len()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "添加工具",
                Some("Plus"),
                true,
            )
            .clicked()
            {
                state.modals.launcher.form = Some(LauncherForm::default());
            }
        });
    });
    if let Some(err) = state.modals.launcher.error.clone() {
        ui.label(
            egui::RichText::new(err)
                .font(fonts::regular(12.0))
                .color(theme.danger()),
        );
    }
    ui.add_space(6.0);
    if state.modals.launcher.loading && state.modals.launcher.tools.is_empty() {
        muted_label(ui, &theme, "正在加载工具列表…");
        return;
    }
    if state.modals.launcher.tools.is_empty() {
        ui.add_space(20.0);
        ui.vertical_centered(|ui| {
            muted_label(ui, &theme, "还没有配置外部工具，点右上角「添加工具」");
        });
        return;
    }
    let tools = state.modals.launcher.tools.clone();
    let mut run_id: Option<(String, String)> = None;
    let mut edit_tool: Option<LauncherTool> = None;
    let mut delete_id: Option<String> = None;
    ScrollArea::vertical()
        .id_salt("launcher-tools")
        .max_height(300.0)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for tool in &tools {
                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::click());
                let painter = ui.painter().clone();
                rounded_rect(
                    &painter,
                    rect,
                    8,
                    if resp.hovered() {
                        theme.surface_hover()
                    } else {
                        theme.surface_alt()
                    },
                    Some(Stroke::new(1.0, theme.border())),
                );
                let icon_rect = Rect::from_center_size(
                    egui::pos2(rect.left() + 22.0, rect.center().y),
                    Vec2::splat(20.0),
                );
                draw_tool_icon(ui, cx, state, tool.icon.as_deref(), icon_rect);
                let text_left = rect.left() + 42.0;
                let text_w = (rect.width() - 42.0 - 110.0).max(80.0);
                painter.text(
                    egui::pos2(text_left, rect.top() + 16.0),
                    Align2::LEFT_CENTER,
                    ellipsize(ui, &tool.name, fonts::regular(13.0), text_w),
                    fonts::regular(13.0),
                    theme.text(),
                );
                painter.text(
                    egui::pos2(text_left, rect.top() + 33.0),
                    Align2::LEFT_CENTER,
                    ellipsize(ui, &tool.path, fonts::regular(11.0), text_w),
                    fonts::regular(11.0),
                    theme.muted(),
                );
                let mut x = rect.right() - 8.0;
                let mut slot = |w: f32| {
                    let r = Rect::from_center_size(
                        egui::pos2(x - w / 2.0, rect.center().y),
                        Vec2::new(w, 28.0),
                    );
                    x -= w + 4.0;
                    r
                };
                let del_rect = slot(30.0);
                let del = ui.interact(
                    del_rect,
                    Id::unique(("launcher-del", &tool.id)),
                    Sense::click(),
                );
                cx.icon(
                    ui,
                    "Trash2",
                    del_rect.shrink(6.0),
                    if del.hovered() {
                        theme.danger()
                    } else {
                        theme.muted()
                    },
                );
                if del.clicked() {
                    delete_id = Some(tool.id.clone());
                }
                let edit_rect = slot(30.0);
                let edit = ui.interact(
                    edit_rect,
                    Id::unique(("launcher-edit", &tool.id)),
                    Sense::click(),
                );
                cx.icon(
                    ui,
                    "SquarePen",
                    edit_rect.shrink(6.0),
                    if edit.hovered() {
                        theme.text()
                    } else {
                        theme.muted()
                    },
                );
                if edit.clicked() {
                    edit_tool = Some(tool.clone());
                }
                let run_rect = slot(30.0);
                let run = ui.interact(
                    run_rect,
                    Id::unique(("launcher-run", &tool.id)),
                    Sense::click(),
                );
                cx.icon(
                    ui,
                    "Play",
                    run_rect.shrink(6.0),
                    if run.hovered() {
                        theme.accent()
                    } else {
                        theme.text()
                    },
                );
                if run.clicked() || resp.double_clicked() {
                    run_id = Some((tool.id.clone(), tool.name.clone()));
                }
            }
        });
    if let Some((id, name)) = run_id {
        state.launcher_run(ctx, &id, &name);
    }
    if let Some(tool) = edit_tool {
        state.modals.launcher.form = Some(LauncherForm::from_tool(&tool));
    }
    if let Some(id) = delete_id {
        state.modals.launcher.confirm_delete = Some(id);
    }
}

fn launcher_form(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, ctx: &Context) {
    let theme = cx.theme.clone();
    let Some(form) = state.modals.launcher.form.clone() else {
        return;
    };
    let mut form = form;
    let mut changed = false;
    section_title(
        ui,
        &theme,
        if form.id.is_some() {
            "编辑工具"
        } else {
            "添加工具"
        },
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let (label_rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 34.0), Sense::hover());
        ui.painter().text(
            egui::pos2(label_rect.left(), label_rect.center().y),
            Align2::LEFT_CENTER,
            "名称",
            fonts::regular(12.0),
            theme.text(),
        );
        if text_input(ui, &theme, &mut form.name, "例如：模型合并器", 420.0).changed() {
            changed = true;
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let (label_rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 34.0), Sense::hover());
        ui.painter().text(
            egui::pos2(label_rect.left(), label_rect.center().y),
            Align2::LEFT_CENTER,
            "路径",
            fonts::regular(12.0),
            theme.text(),
        );
        if text_input(
            ui,
            &theme,
            &mut form.path,
            "D:\\工具\\程序.exe、脚本.bat 或 http(s)://网址",
            420.0,
        )
        .changed()
        {
            changed = true;
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let (label_rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 34.0), Sense::hover());
        ui.painter().text(
            egui::pos2(label_rect.left(), label_rect.center().y),
            Align2::LEFT_CENTER,
            "参数",
            fonts::regular(12.0),
            theme.text(),
        );
        if text_input(ui, &theme, &mut form.args, "例如：--listen 0.0.0.0", 420.0).changed() {
            changed = true;
        }
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let is_exe = form.path.trim().to_lowercase().ends_with(".exe");
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            if state.modals.launcher.icon_busy {
                "提取中…"
            } else {
                "从 exe 提取图标"
            },
            Some("ImagePlus"),
            is_exe && !state.modals.launcher.icon_busy,
        )
        .clicked()
        {
            state.launcher_extract_icon(ctx, form.path.trim().to_owned());
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Ghost,
            ButtonSize::Sm,
            "清除图标",
            None,
            !form.icon.is_empty(),
        )
        .clicked()
        {
            form.icon.clear();
            changed = true;
        }
    });
    ui.add_space(8.0);
    ensure_icon_texture(ctx, state, &form.icon);
    ui.horizontal(|ui| {
        let (preview_rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
        let painter = ui.painter().clone();
        rounded_rect(
            &painter,
            preview_rect,
            8,
            theme.surface_alt(),
            Some(Stroke::new(1.0, theme.border())),
        );
        draw_tool_icon(
            ui,
            cx,
            state,
            if form.icon.is_empty() {
                None
            } else {
                Some(form.icon.as_str())
            },
            preview_rect.shrink(8.0),
        );
        let label = if form.icon.starts_with("data:") {
            "当前使用程序图标"
        } else if !form.icon.is_empty() {
            "当前使用内置图标"
        } else {
            "当前使用默认图标"
        };
        muted_label(ui, &theme, label);
    });
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        for name in BUILTIN_ICONS {
            let active = form.icon == *name;
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
            let painter = ui.painter().clone();
            rounded_rect(
                &painter,
                rect,
                6,
                if active {
                    theme.accent()
                } else if resp.hovered() {
                    theme.surface_hover()
                } else {
                    theme.surface_alt()
                },
                Some(Stroke::new(1.0, theme.border())),
            );
            cx.icon(
                ui,
                name,
                rect.shrink(7.0),
                if active { theme.white() } else { theme.muted() },
            );
            if resp.clicked() {
                form.icon = (*name).to_owned();
                changed = true;
            }
        }
    });
    if changed {
        state.modals.launcher.form = Some(form.clone());
    }
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        if button_sized(
            ui,
            cx,
            ButtonKind::Primary,
            ButtonSize::Md,
            if state.modals.launcher.saving {
                "保存中…"
            } else {
                "保存"
            },
            Some("Save"),
            !state.modals.launcher.saving,
        )
        .clicked()
        {
            state.launcher_save(ctx, form.clone());
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Md,
            "取消",
            None,
            true,
        )
        .clicked()
        {
            state.modals.launcher.form = None;
        }
    });
}

fn launcher_confirm_delete(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    let Some(id) = state.modals.launcher.confirm_delete.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let name = state
        .modals
        .launcher
        .tools
        .iter()
        .find(|t| t.id == id)
        .map(|t| t.name.clone())
        .unwrap_or_default();
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("launcher-delete-modal"),
        "删除外部工具",
        420.0,
        |ui, cx: &mut UiCtx| {
            muted_label(
                ui,
                &theme,
                &format!("确定要删除「{name}」吗？只移除启动器里的配置，不会删除原始文件。"),
            );
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Danger, "删除", Some("Trash2"), true).clicked() {
                    Some(true)
                } else if button(ui, cx, ButtonKind::Secondary, "取消", None, true).clicked() {
                    Some(false)
                } else {
                    None
                }
            })
        },
    );
    match result.flatten() {
        Some(true) => {
            state.launcher_delete(ctx, &id);
            state.modals.launcher.confirm_delete = None;
        }
        Some(false) => state.modals.launcher.confirm_delete = None,
        None => {
            if outcome.closed || !outcome.open {
                state.modals.launcher.confirm_delete = None;
            }
        }
    }
}

pub fn show_notifications(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) -> bool {
    let theme = cx.theme.clone();
    let mut close = false;
    let mut open_welcome = false;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("notifications-modal"),
        "通知",
        560.0,
        |ui, cx: &mut UiCtx| {
            // 完成提醒设置
            let (panel_rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
            let painter = ui.painter().clone();
            rounded_rect(
                &painter,
                panel_rect,
                8,
                theme.surface_alt(),
                Some(Stroke::new(1.0, theme.border())),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(panel_rect.shrink2(Vec2::new(12.0, 8.0)))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            child.label(
                egui::RichText::new("完成提醒")
                    .font(fonts::bold(12.0))
                    .color(theme.muted()),
            );
            let mut settings = state.modals.notifier.clone();
            let mut changed = false;
            if checkbox(
                &mut child,
                &theme,
                &mut settings.desktop_notifications,
                "桌面通知",
            )
            .changed()
            {
                changed = true;
            }
            if checkbox(&mut child, &theme, &mut settings.sound, "提示音").changed() {
                changed = true;
            }
            let mut hidden = settings.notify_when_hidden;
            if checkbox(&mut child, &theme, &mut hidden, "仅后台提醒").changed()
                && settings.desktop_notifications
            {
                settings.notify_when_hidden = hidden;
                changed = true;
            }
            if changed {
                state.notifier_update(settings);
            }
            ui.add_space(10.0);
            let (card_rect, card_resp) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::click());
            let painter = ui.painter().clone();
            rounded_rect(
                &painter,
                card_rect,
                8,
                theme.accent_soft(),
                Some(Stroke::new(1.0, theme.accent())),
            );
            painter.text(
                egui::pos2(card_rect.left() + 12.0, card_rect.top() + 18.0),
                Align2::LEFT_CENTER,
                "系统环境与模型依赖说明 (点击查看)",
                fonts::bold(13.0),
                theme.text(),
            );
            painter.text(
                egui::pos2(card_rect.left() + 12.0, card_rect.top() + 36.0),
                Align2::LEFT_CENTER,
                "查看运行本项目所需的 6 大核心插件与全部底层生图模型的下载地址。",
                fonts::regular(11.0),
                theme.muted(),
            );
            if card_resp.clicked() {
                open_welcome = true;
            }
            ui.add_space(10.0);
            section_title(ui, &theme, "通知记录");
            ui.add_space(4.0);
            let log = state.notification_log.clone();
            if log.is_empty() {
                muted_label(ui, &theme, "暂无其他通知");
            } else {
                ScrollArea::vertical()
                    .id_salt("notification-log")
                    .max_height(240.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for item in &log {
                            let border = match item.kind {
                                ToastKind::Success => {
                                    egui::Color32::from_rgba_unmultiplied(16, 185, 129, 102)
                                }
                                ToastKind::Error => {
                                    egui::Color32::from_rgba_unmultiplied(239, 68, 68, 102)
                                }
                                ToastKind::Warning => {
                                    egui::Color32::from_rgba_unmultiplied(245, 158, 11, 102)
                                }
                                ToastKind::Info => {
                                    egui::Color32::from_rgba_unmultiplied(59, 130, 246, 102)
                                }
                            };
                            let height = if item.message.is_empty() { 48.0 } else { 70.0 };
                            let (rect, _) = ui.allocate_exact_size(
                                Vec2::new(ui.available_width(), height),
                                Sense::hover(),
                            );
                            let painter = ui.painter().clone();
                            rounded_rect(
                                &painter,
                                rect,
                                12,
                                theme.toast_bg(),
                                Some(Stroke::new(1.0, border)),
                            );
                            painter.text(
                                egui::pos2(rect.left() + 16.0, rect.top() + 14.0),
                                Align2::LEFT_TOP,
                                ellipsize(ui, &item.title, fonts::bold(16.0), rect.width() - 32.0),
                                fonts::bold(16.0),
                                theme.toast_text(),
                            );
                            if !item.message.is_empty() {
                                painter.text(
                                    egui::pos2(rect.left() + 16.0, rect.top() + 40.0),
                                    Align2::LEFT_TOP,
                                    ellipsize(
                                        ui,
                                        &item.message,
                                        fonts::regular(13.0),
                                        rect.width() - 32.0,
                                    ),
                                    fonts::regular(13.0),
                                    theme.toast_muted(),
                                );
                            }
                            ui.add_space(8.0);
                        }
                    });
            }
            ui.add_space(8.0);
            divider(ui, &theme);
            ui.add_space(6.0);
            modal_actions(ui, |ui| {
                button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked()
            });
        },
    );
    if outcome.closed || !outcome.open {
        close = true;
    }
    if open_welcome {
        state.request_welcome();
        return true;
    }
    close
}

struct LinkEntry {
    name: &'static str,
    desc: &'static str,
    url: &'static str,
}

const CORE_PLUGINS: &[LinkEntry] = &[
    LinkEntry {
        name: "ComfyUI-Impact-Pack",
        desc: "提供人脸、手部等局部高清修复节点",
        url: "https://github.com/ltdrdata/ComfyUI-Impact-Pack",
    },
    LinkEntry {
        name: "rgthree-comfy",
        desc: "提供工作流内部的图像滑块对比节点",
        url: "https://github.com/rgthree/rgthree-comfy",
    },
    LinkEntry {
        name: "ComfyUI-WD14-Tagger",
        desc: "提供 WD1.4 提示词反推能力",
        url: "https://github.com/pythongosssss/ComfyUI-WD14-Tagger",
    },
    LinkEntry {
        name: "ComfyUI_Mira",
        desc: "提供 CL Tagger 提示词反推能力与附加组件",
        url: "https://github.com/mirabarukaso/ComfyUI_Mira",
    },
    LinkEntry {
        name: "ComfyUI-Prompt-Control",
        desc: "提供 LoRA 懒加载及提示词权重动态调度",
        url: "https://github.com/asagi4/comfyui-prompt-control",
    },
    LinkEntry {
        name: "ComfyUI-Danbooru-Gallery",
        desc: "提供 MultiCharacterEditorNode 多角色蒙版生成",
        url: "https://github.com/Aaalice233/ComfyUI-Danbooru-Gallery",
    },
    LinkEntry {
        name: "ComfyUI-Lora-Manager",
        desc: "提供原生的 LoRA 检索及元数据管理服务",
        url: "https://github.com/willmiao/ComfyUI-Lora-Manager",
    },
    LinkEntry {
        name: "was-node-suite-comfyui",
        desc: "提供 Text Concatenate 文本拼接等基础核心节点",
        url: "https://github.com/WASasquatch/was-node-suite-comfyui",
    },
    LinkEntry {
        name: "ComfyUI_yanc",
        desc: "提供目录读取及图片/文本批量存取扩展节点",
        url: "https://github.com/ALatentPlace/ComfyUI_yanc",
    },
];

const CUSTOM_NODES: &[LinkEntry] = &[LinkEntry {
    name: "ComfyUI-DrawText-Advanced",
    desc: "提供高级文字绘制节点，支持文字旋转与无级字体加粗。请将项目源码中的此文件夹拷贝到 ComfyUI 的 custom_nodes 目录中并重启。",
    url: "https://github.com/dcajusteno-ops/comfyui-xyz-demo/tree/master/desktop-source/ComfyUI-DrawText-Advanced",
}];

const MODEL_FILES: &[LinkEntry] = &[
    LinkEntry {
        name: "face_yolov8m.pt",
        desc: "用于 Impact Pack 脸部修复（中等模型）。请放入 models/ultralytics/bbox/ 目录",
        url: "https://huggingface.co/Bingsu/adetailer/resolve/main/face_yolov8m.pt",
    },
    LinkEntry {
        name: "face_yolov8n.pt",
        desc: "用于 Impact Pack 脸部修复（轻量模型）。请放入 models/ultralytics/bbox/ 目录",
        url: "https://huggingface.co/Bingsu/adetailer/resolve/main/face_yolov8n.pt",
    },
    LinkEntry {
        name: "face_yolov8s.pt",
        desc: "用于 Impact Pack 脸部修复（小模型）。请放入 models/ultralytics/bbox/ 目录",
        url: "https://huggingface.co/Bingsu/adetailer/resolve/main/face_yolov8s.pt",
    },
    LinkEntry {
        name: "hand_yolov8n.pt",
        desc: "用于 Impact Pack 手部修复（轻量模型）。请放入 models/ultralytics/bbox/ 目录",
        url: "https://huggingface.co/Bingsu/adetailer/resolve/main/hand_yolov8n.pt",
    },
    LinkEntry {
        name: "hand_yolov8s.pt",
        desc: "用于 Impact Pack 手部修复（小模型）。请放入 models/ultralytics/bbox/ 目录",
        url: "https://huggingface.co/Bingsu/adetailer/resolve/main/hand_yolov8s.pt",
    },
    LinkEntry {
        name: "Eyeful_v2-Individual.pt",
        desc: "用于 Impact Pack 眼部修复（单眼检测）。请放入 models/ultralytics/bbox/ 目录",
        url: "https://civitai.com/models/150925/eyeful",
    },
    LinkEntry {
        name: "ntd11_anime_nsfw_segm_v5.pt",
        desc: "用于 Impact Pack NSFW修复（语义分割）。请放入 models/ultralytics/segm/ 目录",
        url: "https://civitai.com/models/261944",
    },
    LinkEntry {
        name: "sam_vit_b_01ec64.pth",
        desc: "用于精确遮罩生成（Segment Anything）。请放入 models/sams/ 目录",
        url: "https://dl.fbaipublicfiles.com/segment_anything/sam_vit_b_01ec64.pth",
    },
    LinkEntry {
        name: "wd-v1-4-moat-tagger-v2",
        desc: "用于 WD1.4 反推（Moat 模型）。通常自动下载，若失败请放入 models/taggers/ 目录",
        url: "https://huggingface.co/SmilingWolf/wd-v1-4-moat-tagger-v2",
    },
    LinkEntry {
        name: "wd-v1-4-vit-tagger-v2",
        desc: "用于 WD1.4 反推（ViT 模型）。通常自动下载，若失败请放入 models/taggers/ 目录",
        url: "https://huggingface.co/SmilingWolf/wd-v1-4-vit-tagger-v2",
    },
    LinkEntry {
        name: "wd-v1-4-swinv2-tagger-v2",
        desc: "用于 WD1.4 反推（SwinV2 模型）。通常自动下载，若失败请放入 models/taggers/ 目录",
        url: "https://huggingface.co/SmilingWolf/wd-v1-4-swinv2-tagger-v2",
    },
    LinkEntry {
        name: "wd-v1-4-convnextv2-tagger-v2",
        desc: "用于 WD1.4 反推（ConvNextV2 模型）。通常自动下载，若失败请放入 models/taggers/ 目录",
        url: "https://huggingface.co/SmilingWolf/wd-v1-4-convnextv2-tagger-v2",
    },
    LinkEntry {
        name: "cl_tagger_1_02.onnx",
        desc: "用于 CL Tagger 的图像反推核心模型。请放入 models/onnx/cl_tagger/ 目录",
        url: "https://github.com/mirabarukaso/ComfyUI_Mira",
    },
    LinkEntry {
        name: "cl_tagger_1_02_tag_mapping.json",
        desc: "这是 CL Tagger 模型必需的标签映射文件，必须与 onnx 模型同名并放在同一目录下。",
        url: "https://github.com/mirabarukaso/ComfyUI_Mira",
    },
];

fn link_rows(ui: &mut Ui, theme: &xyz_ui::tokens::Theme, entries: &[LinkEntry]) {
    for entry in entries {
        let (rect, resp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click());
        let painter = ui.painter().clone();
        rounded_rect(
            &painter,
            rect,
            8,
            if resp.hovered() {
                theme.surface_hover()
            } else {
                theme.surface_alt()
            },
            Some(Stroke::new(1.0, theme.border())),
        );
        painter.text(
            egui::pos2(rect.left() + 10.0, rect.top() + 14.0),
            Align2::LEFT_CENTER,
            entry.name,
            fonts::bold(12.0),
            theme.accent(),
        );
        painter.text(
            egui::pos2(rect.left() + 10.0, rect.top() + 31.0),
            Align2::LEFT_CENTER,
            ellipsize(ui, entry.desc, fonts::regular(11.0), rect.width() - 20.0),
            fonts::regular(11.0),
            theme.muted(),
        );
        if resp.clicked() {
            xyz_platform::shell::open_url(entry.url);
        }
    }
}

pub fn show_welcome(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) -> bool {
    let theme = cx.theme.clone();
    let mut close = false;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("welcome-modal"),
        "欢迎使用 ComfyUI XYZ 控制台",
        620.0,
        |ui, cx: &mut UiCtx| {
            muted_label(
                ui,
                &theme,
                "本项目深度依赖以下 ComfyUI 第三方插件，请确保已正确安装：",
            );
            ui.add_space(8.0);
            let welcome_h = (ctx.content_rect().height() - 240.0).clamp(160.0, 420.0);
            ScrollArea::vertical()
                .id_salt("welcome-body")
                .max_height(welcome_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    section_title(ui, &theme, "核心插件列表");
                    ui.add_space(4.0);
                    link_rows(ui, &theme, CORE_PLUGINS);
                    ui.add_space(10.0);
                    section_title(ui, &theme, "本项目专属自定义节点 (需手动安装)");
                    ui.add_space(4.0);
                    link_rows(ui, &theme, CUSTOM_NODES);
                    ui.add_space(10.0);
                    section_title(ui, &theme, "核心模型文件下载");
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "⚠️ 注意： 下方的模型下载地址来自 HuggingFace 社区，随时可能因网络限制或原作者删除而失效。建议优先使用 ComfyUI Manager 进行自动安装，或自备网络环境下载。",
                        )
                        .font(fonts::regular(11.0))
                        .color(theme.warning()),
                    );
                    ui.add_space(4.0);
                    link_rows(ui, &theme, MODEL_FILES);
                });
            ui.add_space(8.0);
            divider(ui, &theme);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                muted_label(
                    ui,
                    &theme,
                    "提示：后续可随时在右上角的「通知队列」中重新查阅此列表",
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, cx, ButtonKind::Primary, "我知道了", None, true).clicked() {
                        close = true;
                    }
                });
            });
        },
    );
    if outcome.closed || !outcome.open {
        close = true;
    }
    if close {
        state.close_welcome();
        return true;
    }
    false
}

/// 任务队列面板（`QueuePanel.tsx`）：运行中 / 等待中列表，移除 pending、清空等待队列。
pub fn show_queue(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) -> bool {
    let theme = cx.theme.clone();
    let mut close = false;
    let running = state.queue_panel.running.clone();
    let pending = state.queue_panel.pending.clone();
    let loading = state.queue_panel.loading;
    let busy = state.queue_panel.busy;
    let loaded = state.queue_panel.loaded;
    let current_id = state.progress.prompt_id.clone();
    let mut remove: Option<String> = None;
    let mut clear = false;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("queue-modal"),
        "任务队列",
        460.0,
        |ui, cx: &mut UiCtx| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                cx.icon(ui, "ListOrdered", icon_rect, theme.muted());
                ui.label(
                    egui::RichText::new(format!(
                        "运行中 {} · 等待 {}",
                        running.len(),
                        pending.len()
                    ))
                    .font(fonts::regular(13.0))
                    .color(theme.muted()),
                );
                if loading {
                    ui.add(egui::Spinner::new().size(13.0));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Ghost,
                        ButtonSize::Sm,
                        "清空等待队列",
                        Some("Trash2"),
                        !busy && !pending.is_empty(),
                    )
                    .on_hover_text("清空全部等待中的任务（不影响当前运行）")
                    .clicked()
                    {
                        clear = true;
                    }
                });
            });
            ui.add_space(6.0);
            if loaded && running.is_empty() && pending.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(20.0);
                    muted_label(ui, &theme, "队列为空");
                    ui.add_space(20.0);
                });
            }
            for (prompt_id, _) in &running {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::hover());
                let painter = ui.painter().clone();
                rounded_rect(
                    &painter,
                    rect,
                    8,
                    theme.accent_soft(),
                    Some(Stroke::new(1.0, theme.border())),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink2(Vec2::new(10.0, 8.0)))
                        .layout(Layout::left_to_right(Align::Center)),
                );
                child.spacing_mut().item_spacing.x = 8.0;
                child.add(egui::Spinner::new().size(14.0));
                child.label(
                    egui::RichText::new(short_prompt_id(prompt_id))
                        .font(fonts::mono(12.0))
                        .color(theme.text()),
                );
                child.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let is_current = current_id.as_deref() == Some(prompt_id.as_str());
                    ui.label(
                        egui::RichText::new(if is_current {
                            "当前任务 · 运行中"
                        } else {
                            "运行中"
                        })
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                    );
                });
                ui.add_space(6.0);
            }
            for (index, (prompt_id, _)) in pending.iter().enumerate() {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::hover());
                let painter = ui.painter().clone();
                rounded_rect(
                    &painter,
                    rect,
                    8,
                    theme.surface_alt(),
                    Some(Stroke::new(1.0, theme.border())),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect.shrink2(Vec2::new(10.0, 6.0)))
                        .layout(Layout::left_to_right(Align::Center)),
                );
                child.spacing_mut().item_spacing.x = 8.0;
                let (num_rect, _) =
                    child.allocate_exact_size(Vec2::new(16.0, 20.0), Sense::hover());
                child.painter().text(
                    num_rect.center(),
                    Align2::CENTER_CENTER,
                    format!("{}", index + 1),
                    fonts::regular(12.0),
                    theme.muted(),
                );
                child.label(
                    egui::RichText::new(short_prompt_id(prompt_id))
                        .font(fonts::mono(12.0))
                        .color(theme.text()),
                );
                child.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Ghost,
                        ButtonSize::Sm,
                        "移除",
                        Some("X"),
                        !busy,
                    )
                    .on_hover_text("从队列移除该任务")
                    .clicked()
                    {
                        remove = Some(prompt_id.clone());
                    }
                });
                ui.add_space(6.0);
            }
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked() {
                    close = true;
                }
            });
        },
    );
    if let Some(id) = remove {
        state.queue_panel_remove(ctx, &id);
    }
    if clear {
        state.queue_panel_clear(ctx);
    }
    close || outcome.closed || !outcome.open
}

fn short_prompt_id(prompt_id: &str) -> String {
    prompt_id.chars().take(8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifier_settings_roundtrip_with_defaults() {
        let settings: NotifierSettings = serde_json::from_value(json!({})).unwrap();
        assert_eq!(settings, NotifierSettings::default());
        let settings: NotifierSettings =
            serde_json::from_value(json!({"desktopNotifications": false, "sound": false})).unwrap();
        assert!(!settings.desktop_notifications);
        assert!(!settings.sound);
        assert!(settings.notify_when_hidden);
        let value = serde_json::to_value(&settings).unwrap();
        assert_eq!(value["desktopNotifications"], false);
        assert_eq!(value["notifyWhenHidden"], true);
    }

    #[test]
    fn parses_launcher_tools_and_errors() {
        let value = json!({
            "success": true,
            "tools": [
                {"id": "t1", "name": "工具一", "path": "D:\\a.exe", "args": "--x", "icon": "Terminal"},
                {"id": "t2", "name": "工具二", "path": "https://example.com"}
            ]
        });
        let tools = parse_launcher_tools(&value).unwrap();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0].args.as_deref(), Some("--x"));
        assert!(tools[1].args.is_none());
        let err = parse_launcher_tools(&json!({"success": false, "error": "boom"})).unwrap_err();
        assert_eq!(err, "boom");
    }

    #[test]
    fn launcher_form_payload_and_roundtrip() {
        let tool = LauncherTool {
            id: "t1".to_owned(),
            name: "工具".to_owned(),
            path: "D:\\a.exe".to_owned(),
            args: Some("--x".to_owned()),
            icon: Some("Terminal".to_owned()),
        };
        let form = LauncherForm::from_tool(&tool);
        let payload = form.payload();
        assert_eq!(payload["id"], "t1");
        assert_eq!(payload["name"], "工具");
        assert_eq!(payload["args"], "--x");
        let fresh = LauncherForm {
            name: " 新工具 ".to_owned(),
            path: " C:\\b.bat ".to_owned(),
            ..LauncherForm::default()
        };
        let payload = fresh.payload();
        assert!(payload.get("id").is_none());
        assert_eq!(payload["name"], "新工具");
        assert_eq!(payload["path"], "C:\\b.bat");
    }

    #[test]
    fn url_encode_escapes_special_chars() {
        assert_eq!(url_encode("a b/c?d"), "a%20b%2Fc%3Fd");
        assert_eq!(url_encode("id-1_2.3~"), "id-1_2.3~");
    }

    #[test]
    fn builtin_icons_are_known_names() {
        assert_eq!(BUILTIN_ICONS.len(), 13);
        assert!(BUILTIN_ICONS.contains(&"Terminal"));
        assert!(BUILTIN_ICONS.contains(&"Sparkles"));
    }
}
