//! S2.11 图片识别页签（对齐 `TaggingPanel.tsx` + `FolderField.tsx` + `MobileSyncFeed.tsx`
//! + `MobileConnectDialog.tsx` + `MobileQrBox.tsx`）。
//!
//! 5 个 tab：WD 单图 / CL 单图 / CL 批量 / WD 批量 / 手机同步；参数分别存 `comfyui_wd14_params`、
//! `comfyui_wd_tags`、`comfyui_wd14_tab`、`comfyui_cl_single_params`、`comfyui_cl_batch_params`、
//! `comfyui_wd_batch_params`。手机同步用 1s 轮询 `/api/mobile/tasks` 替代前端 SSE（见 PORT_DIFF）。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use egui::{Align, Align2, Color32, Context, Id, Layout, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::Value;
use xyz_core::tagging::{
    time_ago, ClBatchParams, ClSingleParams, Wd14Params, WdBatchParams, DEFAULT_TAG_IMAGE_FOLDER,
    TAGGING_TABS,
};
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, checkbox, divider, field, modal, modal_actions, muted_label,
    number_input, pill, rounded_rect, select, select_str, text_input, ButtonKind, ButtonSize,
    UiCtx,
};

use crate::api::LocalApi;
use crate::generation::JobMeta;
use crate::state::{AppEvent, AppState};

pub const WD14_PARAMS_KEY: &str = "comfyui_wd14_params";
pub const WD_TAGS_KEY: &str = "comfyui_wd_tags";
pub const WD14_TAB_KEY: &str = "comfyui_wd14_tab";
pub const CL_SINGLE_PARAMS_KEY: &str = "comfyui_cl_single_params";
pub const CL_BATCH_PARAMS_KEY: &str = "comfyui_cl_batch_params";
pub const WD_BATCH_PARAMS_KEY: &str = "comfyui_wd_batch_params";

const COPY_WD_TAGS: &str = "wd-tags";

#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileTask {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub image_name: String,
    #[serde(default)]
    pub mime: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub params: serde_json::Map<String, Value>,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub prompt_id: Option<String>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub started_at: Option<String>,
    #[serde(default)]
    pub finished_at: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MobileInfo {
    pub mobile_url: String,
    pub lan_ip: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QrMatrix {
    pub width: usize,
    pub dark: Vec<bool>,
}

impl QrMatrix {
    pub fn encode(text: &str) -> Option<Self> {
        let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
        let width = code.width();
        let dark = code
            .to_colors()
            .into_iter()
            .map(|color| color == qrcode::Color::Dark)
            .collect();
        Some(Self { width, dark })
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FolderBrowse {
    pub path: Option<String>,
    pub parent: Option<String>,
    pub folders: Vec<String>,
    pub error: String,
    pub loading: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct FolderBrowseData {
    pub path: Option<String>,
    pub parent: Option<String>,
    pub folders: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaggingJobKind {
    Wd14,
    ClSingle,
    BatchCl,
    BatchWd,
}

impl TaggingJobKind {
    pub fn is_batch(self) -> bool {
        matches!(self, Self::BatchCl | Self::BatchWd)
    }

    pub fn fail_title(self) -> &'static str {
        match self {
            Self::Wd14 => "WD1.4 识别失败",
            Self::ClSingle => "CL 单图识别失败",
            Self::BatchCl | Self::BatchWd => "批量打标失败",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TaggingJob {
    pub kind: TaggingJobKind,
    pub total: usize,
    pub index: usize,
    pub success: usize,
}

pub struct TaggingTabState {
    pub wd14: Wd14Params,
    pub wd_file: Option<PathBuf>,
    pub wd_tags: String,
    pub tab: String,
    pub cl_file: Option<PathBuf>,
    pub cl_single: ClSingleParams,
    pub cl_batch: ClBatchParams,
    pub wd_batch: WdBatchParams,
    pub show_connect: bool,
    pub mobile_tasks: Vec<MobileTask>,
    pub mobile_loading: bool,
    pub mobile_loaded: bool,
    pub mobile_last_poll: f64,
    pub mobile_info: Option<MobileInfo>,
    pub mobile_info_loading: bool,
    pub mobile_info_error: String,
    pub qr: Option<QrMatrix>,
    pub expanded: HashSet<String>,
    pub apply_targets: HashMap<String, String>,
    pub copied_id: Option<String>,
    pub copied_until: f64,
    pub copied_url_until: f64,
    pub folder_browse: HashMap<String, FolderBrowse>,
    pub job: Option<TaggingJob>,
    pub confirm_clear: bool,
    pub status: String,
    pub status_until: f64,
    pub mobile_seeded: bool,
}

impl Default for TaggingTabState {
    fn default() -> Self {
        Self {
            wd14: Wd14Params::default(),
            wd_file: None,
            wd_tags: String::new(),
            tab: "single".to_owned(),
            cl_file: None,
            cl_single: ClSingleParams::default(),
            cl_batch: ClBatchParams::default(),
            wd_batch: WdBatchParams::default(),
            show_connect: false,
            mobile_tasks: Vec::new(),
            mobile_loading: false,
            mobile_loaded: false,
            mobile_last_poll: 0.0,
            mobile_info: None,
            mobile_info_loading: false,
            mobile_info_error: String::new(),
            qr: None,
            expanded: HashSet::new(),
            apply_targets: HashMap::new(),
            copied_id: None,
            copied_until: 0.0,
            copied_url_until: 0.0,
            folder_browse: HashMap::new(),
            job: None,
            confirm_clear: false,
            status: String::new(),
            status_until: 0.0,
            mobile_seeded: false,
        }
    }
}

pub fn job_meta(label: &str) -> JobMeta {
    JobMeta {
        label: label.to_owned(),
        width: 0,
        height: 0,
        steps: 0,
        seed: 0,
    }
}

pub fn parse_mobile_tasks(value: &Value) -> Result<Vec<MobileTask>, String> {
    let list = value
        .get("tasks")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(list
        .into_iter()
        .filter_map(|item| serde_json::from_value::<MobileTask>(item).ok())
        .collect())
}

pub fn parse_mobile_info(value: &Value) -> Result<MobileInfo, String> {
    if !value
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("获取局域网地址失败")
            .to_owned());
    }
    let data = value.get("data").cloned().unwrap_or(Value::Null);
    Ok(MobileInfo {
        mobile_url: data
            .get("mobileUrl")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        lan_ip: data
            .get("lanIp")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
    })
}

pub fn parse_folder_browse(value: &Value) -> Result<FolderBrowseData, String> {
    if !value
        .get("success")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("目录读取失败")
            .to_owned());
    }
    Ok(FolderBrowseData {
        path: value.get("path").and_then(Value::as_str).map(str::to_owned),
        parent: value
            .get("parent")
            .and_then(Value::as_str)
            .map(str::to_owned),
        folders: value
            .get("folders")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
    })
}

pub fn upload_image_file(api: &LocalApi, path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|err| err.to_string())?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "image.png".to_owned());
    let part = reqwest::blocking::multipart::Part::bytes(bytes).file_name(name);
    let form = reqwest::blocking::multipart::Form::new()
        .part("image", part)
        .text("type", "input")
        .text("overwrite", "true");
    let value = api.post_multipart("/comfy/api/upload/image", form)?;
    value
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "上传响应缺少 name".to_owned())
}

pub fn spawn_upload_tagging_image(
    ctx: &Context,
    state: &AppState,
    kind: TaggingJobKind,
    path: PathBuf,
) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = upload_image_file(&api, &path);
        let _ = tx.send(AppEvent::TaggingUploaded { kind, result });
        ctx.request_repaint();
    });
}

pub fn spawn_fetch_mobile_tasks(ctx: &Context, state: &AppState) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = api
            .get_json("/api/mobile/tasks")
            .and_then(|value| parse_mobile_tasks(&value));
        let _ = tx.send(AppEvent::MobileTasks(result));
        ctx.request_repaint();
    });
}

pub fn spawn_fetch_mobile_info(ctx: &Context, state: &AppState) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = api
            .get_json("/api/mobile/info")
            .and_then(|value| parse_mobile_info(&value));
        let _ = tx.send(AppEvent::MobileInfo(result));
        ctx.request_repaint();
    });
}

pub fn spawn_delete_mobile_task(ctx: &Context, state: &AppState, id: String) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = api
            .delete_json(&format!("/api/mobile/tasks/{id}"), &Value::Null)
            .map(|_| ());
        let _ = tx.send(AppEvent::MobileTaskDeleted(result));
        ctx.request_repaint();
    });
}

pub fn spawn_clear_mobile_tasks(ctx: &Context, state: &AppState) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = api
            .delete_json("/api/mobile/tasks", &Value::Null)
            .map(|_| ());
        let _ = tx.send(AppEvent::MobileTasksCleared(result));
        ctx.request_repaint();
    });
}

pub fn spawn_browse_folder(ctx: &Context, state: &AppState, key: String, path: String) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let encoded = xyz_core::exampleimages::query_escape(&path);
        let result = api
            .get_json(&format!("/xyz/fs/folders?path={encoded}"))
            .and_then(|value| parse_folder_browse(&value));
        let _ = tx.send(AppEvent::FolderBrowse { key, result });
        ctx.request_repaint();
    });
}

enum ImagePick {
    Browse,
    File(PathBuf),
}

fn is_image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif"
            )
        })
        .unwrap_or(false)
}

fn dashed_rect(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
    let corners = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    for pair in corners.windows(2) {
        painter.extend(egui::Shape::dashed_line(pair, stroke, 6.0, 4.0));
    }
}

fn row2(ui: &mut Ui, gap: f32, col_w: f32, height: f32, mut add: impl FnMut(&mut Ui, usize, f32)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for col in 0..2 {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(col_w, height), Sense::hover());
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            add(&mut child, col, col_w);
        }
    });
}

fn f64_input(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    speed: f64,
    width: f32,
) -> bool {
    ui.add_sized(
        [width, 34.0],
        egui::DragValue::new(value)
            .range(range)
            .speed(speed)
            .max_decimals(2)
            .update_while_editing(false),
    )
    .on_hover_text("可拖拽调整，或点击直接输入")
    .changed()
}

fn image_picker(
    ui: &mut Ui,
    theme: &Theme,
    width: f32,
    file: Option<&Path>,
    image_name: &str,
    hint: &str,
) -> Option<ImagePick> {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 76.0), Sense::click());
    let painter = ui.painter().clone();
    let hovered = response.hovered();
    let fill = if hovered {
        theme.accent_soft()
    } else {
        theme.surface_alt()
    };
    let stroke_color = if hovered {
        theme.accent()
    } else {
        theme.border()
    };
    rounded_rect(&painter, rect, 4, fill, None);
    dashed_rect(&painter, rect, Stroke::new(2.0, stroke_color));
    let center = rect.center();
    if let Some(path) = file {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        painter.text(
            center,
            Align2::CENTER_CENTER,
            name,
            fonts::regular(13.0),
            theme.text(),
        );
    } else if !image_name.is_empty() {
        painter.text(
            egui::pos2(center.x, center.y - 10.0),
            Align2::CENTER_CENTER,
            format!("已选：{image_name}"),
            fonts::regular(13.0),
            theme.text(),
        );
        painter.text(
            egui::pos2(center.x, center.y + 12.0),
            Align2::CENTER_CENTER,
            hint,
            fonts::regular(12.0),
            theme.muted(),
        );
    } else {
        painter.text(
            center,
            Align2::CENTER_CENTER,
            "点击或拖拽图片到此处",
            fonts::regular(13.0),
            theme.muted(),
        );
    }
    if response.clicked() {
        return Some(ImagePick::Browse);
    }
    if response.hovered() {
        let dropped = ui.ctx().input(|input| input.raw.dropped_files.clone());
        if let Some(path) = dropped
            .iter()
            .map(|file| file.path().to_path_buf())
            .find(|path| is_image_path(path))
        {
            return Some(ImagePick::File(path));
        }
    }
    None
}

fn output_textarea(ui: &mut Ui, cx: &mut UiCtx, theme: &Theme, value: &str, copied: bool) -> bool {
    let width = ui.available_width();
    let inner_w = (width - 20.0).max(80.0);
    let galley = ui.painter().layout(
        value.to_owned(),
        fonts::regular(13.0),
        theme.text(),
        inner_w,
    );
    let height = (galley.size().y + 16.0).max(96.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        8,
        theme.input_bg(),
        Some(Stroke::new(1.0, theme.border())),
    );
    let clip = painter.with_clip_rect(rect.shrink(10.0));
    clip.galley(
        egui::pos2(rect.left() + 10.0, rect.top() + 8.0),
        galley,
        theme.text(),
    );
    let mut copy = false;
    if !value.is_empty() {
        let btn_rect = Rect::from_min_size(
            egui::pos2(rect.right() - 78.0, rect.top() + 8.0),
            Vec2::new(70.0, 30.0),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(btn_rect)
                .layout(Layout::top_down(Align::LEFT)),
        );
        if button_sized(
            &mut child,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            if copied { "已复制" } else { "复制" },
            Some(if copied { "Check" } else { "Copy" }),
            true,
        )
        .clicked()
        {
            copy = true;
        }
    }
    copy
}

fn clamped_text(ui: &mut Ui, theme: &Theme, text: &str, max_height: Option<f32>) {
    let width = ui.available_width();
    let galley = ui
        .painter()
        .layout(text.to_owned(), fonts::regular(12.0), theme.muted(), width);
    let full_h = galley.size().y;
    let height = max_height.map(|limit| full_h.min(limit)).unwrap_or(full_h);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter().with_clip_rect(rect);
    painter.galley(rect.min, galley, theme.muted());
}

fn folder_row_height(entry: Option<&FolderBrowse>) -> f32 {
    let Some(entry) = entry else {
        return 62.0;
    };
    if !entry.error.is_empty() {
        62.0 + 24.0
    } else if entry.path.is_some() {
        62.0 + 34.0
    } else {
        62.0
    }
}

#[allow(clippy::too_many_arguments)]
fn folder_field(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    key: &str,
    label: &str,
    value: &mut String,
    placeholder: &str,
    width: f32,
) -> bool {
    let mut changed = false;
    let mut browse: Option<String> = None;
    let mut append: Option<String> = None;
    let mut go_parent: Option<String> = None;
    let entry = state
        .tagging_tab
        .folder_browse
        .get(key)
        .cloned()
        .unwrap_or_default();
    field(ui, theme, label, |ui| {
        ui.horizontal(|ui| {
            if text_input(ui, theme, value, placeholder, (width - 44.0).max(80.0)).changed() {
                changed = true;
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "",
                Some("FolderOpen"),
                !entry.loading,
            )
            .on_hover_text("浏览该目录下的子目录")
            .clicked()
            {
                browse = Some(
                    entry
                        .path
                        .clone()
                        .unwrap_or_else(|| value.trim().to_owned()),
                );
            }
        });
        if let Some(path) = &entry.path {
            if entry.error.is_empty() {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(parent) = &entry.parent {
                        if pill(ui, theme, "上一级", false)
                            .on_hover_text(format!("上一级：{parent}"))
                            .clicked()
                        {
                            go_parent = Some(parent.clone());
                        }
                    }
                    if entry.folders.is_empty() {
                        muted_label(ui, theme, "（无子目录）");
                    }
                    for name in &entry.folders {
                        if pill(ui, theme, name, false)
                            .on_hover_text(format!("进入 {name}"))
                            .clicked()
                        {
                            append = Some(name.clone());
                        }
                    }
                });
            }
            let _ = path;
        }
        if !entry.error.is_empty() {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(&entry.error)
                    .font(fonts::regular(12.0))
                    .color(theme.danger()),
            );
        }
    });
    if let Some(path) = browse {
        state.browse_folder(ctx, key, &path);
    }
    if let Some(parent) = go_parent {
        let next = if parent.ends_with('\\') || parent.ends_with('/') {
            parent.clone()
        } else {
            format!("{parent}\\")
        };
        *value = next;
        changed = true;
        state.browse_folder(ctx, key, &parent);
    }
    if let Some(name) = append {
        let base = value.trim().trim_end_matches(['\\', '/']);
        *value = if base.is_empty() {
            format!("{name}\\")
        } else {
            format!("{base}\\{name}\\")
        };
        changed = true;
        if let Some(path) = &entry.path {
            let next = format!("{}\\{}", path.trim_end_matches(['\\', '/']), name);
            state.browse_folder(ctx, key, &next);
        }
    }
    changed
}

fn header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, theme: &Theme) {
    let mobile_count = state.tagging_tab.mobile_tasks.len();
    let current_tab = state.tagging_tab.tab.clone();
    let mut switch: Option<String> = None;
    let mut open_connect = false;
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        cx.icon(ui, "ScanSearch", rect, theme.accent());
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("图片识别")
                .font(fonts::bold(17.0))
                .color(theme.text()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let tabs: Vec<(String, String)> = TAGGING_TABS
                .iter()
                .map(|(id, label)| {
                    let text = if *id == "mobile_sync" && mobile_count > 0 {
                        format!("{label} ({mobile_count})")
                    } else {
                        (*label).to_owned()
                    };
                    ((*id).to_owned(), text)
                })
                .collect();
            for (id, label) in tabs.iter().rev() {
                let active = current_tab == *id;
                let kind = if active {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                };
                if button_sized(ui, cx, kind, ButtonSize::Sm, label, None, true).clicked()
                    && !active
                {
                    switch = Some(id.clone());
                }
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "手机连接",
                Some("Smartphone"),
                true,
            )
            .on_hover_text("手机扫码识图")
            .clicked()
            {
                open_connect = true;
            }
        });
    });
    if let Some(tab) = switch {
        state.tagging_tab.tab = tab.clone();
        state.persist_wd14_tab();
        if tab == "mobile_sync" {
            state.tagging_tab.mobile_last_poll = 0.0;
            state.tagging_tab.mobile_info_error.clear();
        }
    }
    if open_connect {
        state.tagging_tab.show_connect = true;
        state.tagging_tab.mobile_info_error.clear();
    }
}

pub fn show(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ui.input(|input| input.time);
    if state.tagging_tab.status_until > 0.0 && now > state.tagging_tab.status_until {
        state.tagging_tab.status.clear();
        state.tagging_tab.status_until = 0.0;
    }
    header(ui, cx, state, &theme);
    ui.add_space(4.0);
    divider(ui, &theme);
    ui.add_space(10.0);

    let tab = state.tagging_tab.tab.clone();
    match tab.as_str() {
        "cl_single" => cl_single_form(ui, cx, state, &theme, &ctx, now),
        "cl_batch" => cl_batch_form(ui, cx, state, &theme, &ctx, now),
        "wd_batch" => wd_batch_form(ui, cx, state, &theme, &ctx, now),
        "mobile_sync" => mobile_feed(ui, cx, state, &theme, &ctx, now),
        _ => single_form(ui, cx, state, &theme, &ctx, now),
    }
    mobile_connect_modal(&ctx, cx, state);
    confirm_clear_modal(&ctx, cx, state);
}

fn form_frame<R>(ui: &mut Ui, theme: &Theme, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

fn single_form(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
) {
    let options = state.default_tab.options.clone();
    let mut params = state.tagging_tab.wd14.clone();
    let wd_file = state.tagging_tab.wd_file.clone();
    let wd_tags = state.tagging_tab.wd_tags.clone();
    let running = state.progress.running;
    let copied = state.tagging_tab.copied_id.as_deref() == Some(COPY_WD_TAGS)
        && now < state.tagging_tab.copied_until;
    let mut changed = false;
    let mut pick: Option<ImagePick> = None;
    let mut run = false;
    let mut copy = false;

    form_frame(ui, theme, |ui| {
        let gap = 14.0;
        let col_w = ((ui.available_width() - gap) / 2.0).max(180.0);
        row2(ui, gap, col_w, 92.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "图片", |ui| {
                    pick = image_picker(
                        ui,
                        theme,
                        w,
                        wd_file.as_deref(),
                        &params.image_name,
                        "来自输出面板「作为输入图」；点击或拖入本地图片可改用它",
                    );
                });
            }
            1 => {
                field(ui, theme, "模型", |ui| {
                    if select_str(
                        ui,
                        theme,
                        "tag-wd-model",
                        &mut params.model,
                        &options.wd_models,
                        w,
                    ) {
                        changed = true;
                    }
                });
            }
            _ => {}
        });
        row2(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "设备", |ui| {
                    if select_str(
                        ui,
                        theme,
                        "tag-wd-device",
                        &mut params.device,
                        &options.wd_devices,
                        w,
                    ) {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, theme, "阈值", |ui| {
                    if f64_input(ui, &mut params.threshold, 0.0..=1.0, 0.05, w) {
                        changed = true;
                    }
                });
            }
            _ => {}
        });
        row2(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "角色阈值", |ui| {
                    if f64_input(ui, &mut params.character_threshold, 0.0..=1.0, 0.05, w) {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, theme, "排除 tags", |ui| {
                    if text_input(ui, theme, &mut params.exclude_tags, "", w).changed() {
                        changed = true;
                    }
                });
            }
            _ => {}
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if checkbox(ui, theme, &mut params.replace_underscore, "替换下划线").changed() {
                changed = true;
            }
            ui.add_space(12.0);
            if checkbox(ui, theme, &mut params.trailing_comma, "末尾逗号").changed() {
                changed = true;
            }
        });
        ui.add_space(10.0);
        if output_textarea(ui, cx, theme, &wd_tags, copied) {
            copy = true;
        }
        ui.add_space(10.0);
        divider(ui, theme);
        ui.add_space(10.0);
        if button(
            ui,
            cx,
            ButtonKind::Primary,
            "开始单图识别",
            Some("ScanSearch"),
            !running,
        )
        .clicked()
        {
            run = true;
        }
    });

    if changed {
        state.tagging_tab.wd14 = params;
        state.persist_wd14_params();
    }
    if let Some(pick) = pick {
        match pick {
            ImagePick::Browse => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("图片", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
                    .pick_file()
                {
                    state.tagging_tab.wd_file = Some(path);
                }
            }
            ImagePick::File(path) => state.tagging_tab.wd_file = Some(path),
        }
    }
    if copy {
        ctx.copy_text(wd_tags.clone());
        state.tagging_tab.copied_id = Some(COPY_WD_TAGS.to_owned());
        state.tagging_tab.copied_until = now + 2.0;
    }
    if run {
        state.start_wd14(ctx);
    }
}

fn cl_single_form(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
) {
    let options = state.default_tab.options.clone();
    let mut params = state.tagging_tab.cl_single.clone();
    let cl_file = state.tagging_tab.cl_file.clone();
    let wd_tags = state.tagging_tab.wd_tags.clone();
    let running = state.progress.running;
    let copied = state.tagging_tab.copied_id.as_deref() == Some(COPY_WD_TAGS)
        && now < state.tagging_tab.copied_until;
    let mut changed = false;
    let mut pick: Option<ImagePick> = None;
    let mut run = false;
    let mut copy = false;

    form_frame(ui, theme, |ui| {
        let gap = 14.0;
        let col_w = ((ui.available_width() - gap) / 2.0).max(180.0);
        row2(ui, gap, col_w, 92.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "图片", |ui| {
                    pick = image_picker(ui, theme, w, cl_file.as_deref(), "", "");
                });
            }
            1 => {
                field(ui, theme, "CL 模型", |ui| {
                    if select_str(
                        ui,
                        theme,
                        "tag-cl-model",
                        &mut params.model_name,
                        &options.cl_models,
                        w,
                    ) {
                        changed = true;
                    }
                });
            }
            _ => {}
        });
        row2(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "设备", |ui| {
                    if select_str(
                        ui,
                        theme,
                        "tag-cl-device",
                        &mut params.session_method,
                        &options.wd_devices,
                        w,
                    ) {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, theme, "General 阈值", |ui| {
                    if f64_input(ui, &mut params.general, 0.0..=1.0, 0.05, w) {
                        changed = true;
                    }
                });
            }
            _ => {}
        });
        row2(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "Character 阈值", |ui| {
                    if f64_input(ui, &mut params.character, 0.0..=1.0, 0.05, w) {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, theme, "Categories", |ui| {
                    if text_input(ui, theme, &mut params.categories, "", w).changed() {
                        changed = true;
                    }
                });
            }
            _ => {}
        });
        row2(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "排除 tags", |ui| {
                    if text_input(ui, theme, &mut params.exclude_tags, "", w).changed() {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, theme, " ", |ui| {
                    if checkbox(ui, theme, &mut params.replace_space, "替换空格为下划线").changed()
                    {
                        changed = true;
                    }
                });
            }
            _ => {}
        });
        ui.add_space(10.0);
        if output_textarea(ui, cx, theme, &wd_tags, copied) {
            copy = true;
        }
        ui.add_space(10.0);
        divider(ui, theme);
        ui.add_space(10.0);
        if button(
            ui,
            cx,
            ButtonKind::Primary,
            "开始 CL 单图识别",
            Some("ScanSearch"),
            !running,
        )
        .clicked()
        {
            run = true;
        }
    });

    if changed {
        state.tagging_tab.cl_single = params;
        state.persist_cl_single_params();
    }
    if let Some(pick) = pick {
        match pick {
            ImagePick::Browse => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("图片", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
                    .pick_file()
                {
                    state.tagging_tab.cl_file = Some(path);
                }
            }
            ImagePick::File(path) => state.tagging_tab.cl_file = Some(path),
        }
    }
    if copy {
        ctx.copy_text(wd_tags.clone());
        state.tagging_tab.copied_id = Some(COPY_WD_TAGS.to_owned());
        state.tagging_tab.copied_until = now + 2.0;
    }
    if run {
        state.start_cl_single(ctx);
    }
}

fn cl_batch_form(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    _now: f64,
) {
    let options = state.default_tab.options.clone();
    let mut params = state.tagging_tab.cl_batch.clone();
    let running = state.progress.running;
    let mut changed = false;
    let mut run = false;
    let image_h = folder_row_height(state.tagging_tab.folder_browse.get("cl_image"));
    let output_h = folder_row_height(state.tagging_tab.folder_browse.get("cl_output"));
    let folder_h = image_h.max(output_h);
    let image_placeholder = format!("例如: {DEFAULT_TAG_IMAGE_FOLDER}");

    form_frame(ui, theme, |ui| {
        let gap = 14.0;
        let col_w = ((ui.available_width() - gap) / 2.0).max(180.0);
        row2(ui, gap, col_w, folder_h, |ui, col, w| {
            let edited = match col {
                0 => folder_field(
                    ui,
                    cx,
                    state,
                    theme,
                    ctx,
                    "cl_image",
                    "图片目录",
                    &mut params.image_folder,
                    &image_placeholder,
                    w,
                ),
                1 => folder_field(
                    ui,
                    cx,
                    state,
                    theme,
                    ctx,
                    "cl_output",
                    "输出目录",
                    &mut params.output_folder,
                    "例如: ./ComfyUI-tag/cs",
                    w,
                ),
                _ => false,
            };
            if edited {
                changed = true;
            }
        });
        row2(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "前置提示词", |ui| {
                    if text_input(ui, theme, &mut params.prepend_text, "打标文本前置追加", w)
                        .changed()
                    {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, theme, "处理数量", |ui| {
                    if number_input(ui, theme, &mut params.run_count, 1..=9999, w).changed() {
                        changed = true;
                    }
                });
            }
            _ => {}
        });
        row2(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "CL 模型", |ui| {
                    if select_str(
                        ui,
                        theme,
                        "tag-clb-model",
                        &mut params.model_name,
                        &options.cl_models,
                        w,
                    ) {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, theme, "设备", |ui| {
                    if select_str(
                        ui,
                        theme,
                        "tag-clb-device",
                        &mut params.session_method,
                        &options.wd_devices,
                        w,
                    ) {
                        changed = true;
                    }
                });
            }
            _ => {}
        });
        row2(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "General 阈值", |ui| {
                    if f64_input(ui, &mut params.general, 0.0..=1.0, 0.05, w) {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, theme, "Character 阈值", |ui| {
                    if f64_input(ui, &mut params.character, 0.0..=1.0, 0.05, w) {
                        changed = true;
                    }
                });
            }
            _ => {}
        });
        row2(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "Categories", |ui| {
                    if text_input(ui, theme, &mut params.categories, "", w).changed() {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, theme, "排除 tags", |ui| {
                    if text_input(ui, theme, &mut params.exclude_tags, "", w).changed() {
                        changed = true;
                    }
                });
            }
            _ => {}
        });
        ui.add_space(4.0);
        if checkbox(ui, theme, &mut params.replace_space, "替换空格为下划线").changed() {
            changed = true;
        }
        ui.add_space(10.0);
        divider(ui, theme);
        ui.add_space(10.0);
        if button(
            ui,
            cx,
            ButtonKind::Primary,
            "开始 CL 批量打标",
            Some("ScanSearch"),
            !running,
        )
        .clicked()
        {
            run = true;
        }
    });

    if changed {
        state.tagging_tab.cl_batch = params;
        state.persist_cl_batch_params();
    }
    if run {
        state.start_batch_tagger(ctx, TaggingJobKind::BatchCl);
    }
}

fn wd_batch_form(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    _now: f64,
) {
    let options = state.default_tab.options.clone();
    let mut params = state.tagging_tab.wd_batch.clone();
    let running = state.progress.running;
    let mut changed = false;
    let mut run = false;
    let image_h = folder_row_height(state.tagging_tab.folder_browse.get("wd_image"));
    let output_h = folder_row_height(state.tagging_tab.folder_browse.get("wd_output"));
    let folder_h = image_h.max(output_h);
    let image_placeholder = format!("例如: {DEFAULT_TAG_IMAGE_FOLDER}");

    form_frame(ui, theme, |ui| {
        let gap = 14.0;
        let col_w = ((ui.available_width() - gap) / 2.0).max(180.0);
        row2(ui, gap, col_w, folder_h, |ui, col, w| {
            let edited = match col {
                0 => folder_field(
                    ui,
                    cx,
                    state,
                    theme,
                    ctx,
                    "wd_image",
                    "图片目录",
                    &mut params.image_folder,
                    &image_placeholder,
                    w,
                ),
                1 => folder_field(
                    ui,
                    cx,
                    state,
                    theme,
                    ctx,
                    "wd_output",
                    "输出目录",
                    &mut params.output_folder,
                    "例如: ./ComfyUI-tag/cs",
                    w,
                ),
                _ => false,
            };
            if edited {
                changed = true;
            }
        });
        row2(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "前置提示词", |ui| {
                    if text_input(ui, theme, &mut params.prepend_text, "打标文本前置追加", w)
                        .changed()
                    {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, theme, "处理数量", |ui| {
                    if number_input(ui, theme, &mut params.run_count, 1..=9999, w).changed() {
                        changed = true;
                    }
                });
            }
            _ => {}
        });
        row2(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "WD 模型", |ui| {
                    if select_str(
                        ui,
                        theme,
                        "tag-wdb-model",
                        &mut params.model,
                        &options.wd_models,
                        w,
                    ) {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, theme, "设备", |ui| {
                    if select_str(
                        ui,
                        theme,
                        "tag-wdb-device",
                        &mut params.device,
                        &options.wd_devices,
                        w,
                    ) {
                        changed = true;
                    }
                });
            }
            _ => {}
        });
        row2(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "阈值", |ui| {
                    if f64_input(ui, &mut params.threshold, 0.0..=1.0, 0.05, w) {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, theme, "角色阈值", |ui| {
                    if f64_input(ui, &mut params.character_threshold, 0.0..=1.0, 0.05, w) {
                        changed = true;
                    }
                });
            }
            _ => {}
        });
        row2(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "排除 tags", |ui| {
                    if text_input(ui, theme, &mut params.exclude_tags, "", w).changed() {
                        changed = true;
                    }
                });
            }
            1 => {
                field(ui, theme, " ", |ui| {
                    ui.horizontal(|ui| {
                        if checkbox(ui, theme, &mut params.replace_underscore, "替换下划线")
                            .changed()
                        {
                            changed = true;
                        }
                        ui.add_space(8.0);
                        if checkbox(ui, theme, &mut params.trailing_comma, "末尾逗号").changed()
                        {
                            changed = true;
                        }
                    });
                });
            }
            _ => {}
        });
        ui.add_space(10.0);
        divider(ui, theme);
        ui.add_space(10.0);
        if button(
            ui,
            cx,
            ButtonKind::Primary,
            "开始 WD 批量打标",
            Some("ScanSearch"),
            !running,
        )
        .clicked()
        {
            run = true;
        }
    });

    if changed {
        state.tagging_tab.wd_batch = params;
        state.persist_wd_batch_params();
    }
    if run {
        state.start_batch_tagger(ctx, TaggingJobKind::BatchWd);
    }
}

fn mobile_feed(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
) {
    let count = state.tagging_tab.mobile_tasks.len();
    let mut clear = false;
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        cx.icon(ui, "Smartphone", rect, theme.muted());
        ui.add_space(6.0);
        muted_label(ui, theme, &format!("手机上传共 {count} 条"));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "清空全部",
                Some("Trash2"),
                count > 0,
            )
            .clicked()
            {
                clear = true;
            }
        });
    });
    if clear {
        state.tagging_tab.confirm_clear = true;
    }
    ui.add_space(12.0);
    if count == 0 {
        let response = egui::Frame::new()
            .fill(theme.surface())
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(16, 20))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                    cx.icon(ui, "Smartphone", rect, theme.muted());
                    ui.add_space(8.0);
                    muted_label(ui, theme, "尚无手机上传的任务");
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "手机扫码（或手动输入下方地址）后上传识图，结果会实时同步到这里",
                        )
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                    );
                    ui.add_space(12.0);
                    qr_box(ui, cx, state, theme, ctx, now);
                });
            });
        dashed_rect(
            ui.painter(),
            response.response.rect,
            Stroke::new(2.0, theme.border()),
        );
        return;
    }
    let tasks = state.tagging_tab.mobile_tasks.clone();
    for task in &tasks {
        task_card(ui, cx, state, theme, ctx, now, task);
        ui.add_space(8.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn task_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
    task: &MobileTask,
) {
    let target = state
        .tagging_tab
        .apply_targets
        .get(&task.id)
        .cloned()
        .unwrap_or_else(|| "default".to_owned());
    let mut target_next = target.clone();
    let expanded = state.tagging_tab.expanded.contains(&task.id);
    let copied = state.tagging_tab.copied_id.as_deref() == Some(task.id.as_str())
        && now < state.tagging_tab.copied_until;
    let mut remove = false;
    let mut copy = false;
    let mut apply = false;
    let mut toggle_expand = false;
    let status_label = match task.status.as_str() {
        "queued" => "排队中",
        "running" => "识别中",
        "done" => "完成",
        "error" => "失败",
        "" => "未知",
        other => other,
    };
    let status_color = match task.status.as_str() {
        "running" => theme.accent(),
        "done" => theme.success(),
        "error" => theme.danger(),
        _ => theme.muted(),
    };
    let model_name = task
        .params
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let image_path = format!("/api/mobile/tasks/{}/image", task.id);
    if !state.tagging_tab.mobile_seeded {
        state.ensure_image(ctx, &image_path);
    }
    let texture = state.textures.get(&image_path).cloned();
    let now_ms = crate::screens::notes::now_ms();

    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (thumb_rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                rounded_rect(ui.painter(), thumb_rect, 6, theme.surface(), None);
                if let Some(tex) = &texture {
                    let size = tex.resolution_vec2();
                    let scale = (44.0 / size.x).max(44.0 / size.y);
                    let dest = Rect::from_center_size(thumb_rect.center(), size * scale);
                    let clip = ui.painter().with_clip_rect(thumb_rect);
                    clip.image(
                        tex.id(),
                        dest,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                ui.add_space(10.0);
                let buttons_w = if task.status == "done" { 150.0 } else { 44.0 };
                let info_w = (ui.available_width() - buttons_w).max(120.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(info_w, 44.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&task.image_name)
                                    .font(fonts::regular(13.0))
                                    .color(theme.text()),
                            )
                            .truncate(),
                        );
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            if task.status == "running" {
                                ui.add(egui::Spinner::new().size(11.0));
                            }
                            ui.label(
                                egui::RichText::new(status_label)
                                    .font(fonts::regular(11.0))
                                    .color(status_color),
                            );
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new(time_ago(&task.created_at, now_ms))
                                    .font(fonts::regular(11.0))
                                    .color(theme.muted()),
                            );
                            if !model_name.is_empty() {
                                ui.add_space(8.0);
                                ui.label(
                                    egui::RichText::new(&model_name)
                                        .font(fonts::regular(11.0))
                                        .color(theme.muted()),
                                );
                            }
                        });
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "",
                        Some("X"),
                        true,
                    )
                    .on_hover_text("删除")
                    .clicked()
                    {
                        remove = true;
                    }
                    if task.status == "done"
                        && button_sized(
                            ui,
                            cx,
                            ButtonKind::Secondary,
                            ButtonSize::Sm,
                            if copied { "已复制" } else { "复制" },
                            Some(if copied { "Check" } else { "Copy" }),
                            true,
                        )
                        .on_hover_text("复制 tags")
                        .clicked()
                    {
                        copy = true;
                    }
                });
            });
            if task.status == "done" {
                ui.add_space(8.0);
                divider(ui, theme);
                ui.add_space(8.0);
                clamped_text(
                    ui,
                    theme,
                    &task.tags,
                    if expanded { None } else { Some(40.0) },
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let opts: Vec<(String, &str)> = xyz_core::xyz::XYZ_TARGETS
                        .iter()
                        .map(|(id, label)| ((*id).to_owned(), *label))
                        .collect();
                    select(
                        ui,
                        theme,
                        ("tag-apply-target", &task.id),
                        &mut target_next,
                        &opts,
                        120.0,
                    );
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Primary,
                        ButtonSize::Sm,
                        "应用到工作流",
                        None,
                        true,
                    )
                    .clicked()
                    {
                        apply = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Secondary,
                            ButtonSize::Sm,
                            if expanded { "收起" } else { "展开全文" },
                            Some(if expanded { "ChevronUp" } else { "ChevronDown" }),
                            true,
                        )
                        .clicked()
                        {
                            toggle_expand = true;
                        }
                    });
                });
            }
            if task.status == "error" {
                ui.add_space(8.0);
                let err = task.error.clone().unwrap_or_else(|| "识别失败".to_owned());
                egui::Frame::new()
                    .fill(theme.danger_soft())
                    .corner_radius(6)
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            egui::RichText::new(err)
                                .font(fonts::regular(12.0))
                                .color(theme.danger()),
                        );
                    });
            }
        });

    if target_next != target {
        state
            .tagging_tab
            .apply_targets
            .insert(task.id.clone(), target_next.clone());
    }
    if copy {
        ctx.copy_text(task.tags.clone());
        state.tagging_tab.copied_id = Some(task.id.clone());
        state.tagging_tab.copied_until = now + 2.0;
    }
    if remove {
        state.remove_mobile_task(ctx, &task.id);
    }
    if apply {
        state.apply_mobile_tags(ctx, &task.tags, &target_next);
    }
    if toggle_expand {
        if expanded {
            state.tagging_tab.expanded.remove(&task.id);
        } else {
            state.tagging_tab.expanded.insert(task.id.clone());
        }
    }
}

fn qr_box(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
) {
    let error = state.tagging_tab.mobile_info_error.clone();
    let info = state.tagging_tab.mobile_info.clone();
    let qr = state.tagging_tab.qr.clone();
    let copied = now < state.tagging_tab.copied_url_until;
    if !error.is_empty() {
        egui::Frame::new()
            .fill(theme.danger_soft())
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(12, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new(format!("{error}（请确认已联网并刷新重试）"))
                        .font(fonts::regular(13.0))
                        .color(theme.danger()),
                );
            });
        return;
    }
    ui.vertical_centered(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(190.0), Sense::hover());
        let painter = ui.painter().clone();
        rounded_rect(
            &painter,
            rect,
            8,
            Color32::WHITE,
            Some(Stroke::new(1.0, theme.border())),
        );
        if let Some(qr) = &qr {
            let quiet = 4usize;
            let total = qr.width + quiet * 2;
            let module = 190.0 / total as f32;
            let origin = rect.min + Vec2::splat(module * quiet as f32);
            for y in 0..qr.width {
                for x in 0..qr.width {
                    if qr.dark[y * qr.width + x] {
                        let cell = Rect::from_min_size(
                            origin + Vec2::new(x as f32 * module, y as f32 * module),
                            Vec2::splat(module + 0.3),
                        );
                        painter.rect_filled(cell, 0.0, Color32::from_rgb(17, 24, 39));
                    }
                }
            }
        } else {
            dashed_rect(&painter, rect, Stroke::new(1.0, theme.border()));
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "二维码生成中…",
                fonts::regular(13.0),
                theme.muted(),
            );
        }
        if let Some(info) = &info {
            if !info.mobile_url.is_empty() {
                ui.add_space(10.0);
                let font = fonts::regular(13.0);
                let text_w = xyz_ui::widgets::text_width(ui, &info.mobile_url, font.clone());
                let row_w = 14.0 + 6.0 + text_w + 16.0;
                ui.allocate_ui_with_layout(
                    Vec2::new(row_w, 26.0),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                        cx.icon(ui, "Smartphone", icon_rect, theme.muted());
                        ui.add_space(6.0);
                        egui::Frame::new()
                            .fill(theme.surface_alt())
                            .corner_radius(6)
                            .inner_margin(egui::Margin::symmetric(8, 4))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(&info.mobile_url)
                                        .font(fonts::regular(13.0))
                                        .color(theme.text()),
                                );
                            });
                    },
                );
                ui.add_space(10.0);
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    if copied { "已复制" } else { "复制地址" },
                    Some(if copied { "Check" } else { "Copy" }),
                    true,
                )
                .clicked()
                {
                    ctx.copy_text(info.mobile_url.clone());
                    state.tagging_tab.copied_url_until = now + 2.0;
                }
            }
        }
    });
}

fn mobile_connect_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    if !state.tagging_tab.show_connect {
        return;
    }
    let theme = cx.theme.clone();
    let now = ctx.input(|input| input.time);
    let (outcome, closed_btn) = modal(
        ctx,
        cx,
        Id::unique("mobile-connect-modal"),
        "手机连接",
        420.0,
        |ui, cx| {
            ui.label(
                egui::RichText::new(
                    "手机与电脑连接同一 Wi-Fi 后，扫码或输入上方地址，即可在手机上选图/拍照，由电脑的 WD1.4 识别并返回 tags；结果会实时同步到「手机同步」列表。",
                )
                .font(fonts::regular(13.0))
                .color(theme.muted()),
            );
            ui.add_space(10.0);
            qr_box(ui, cx, state, &theme, ctx, now);
            modal_actions(ui, |ui| {
                button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked()
            })
        },
    );
    if outcome.closed || closed_btn == Some(true) {
        state.tagging_tab.show_connect = false;
    }
}

fn confirm_clear_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    if !state.tagging_tab.confirm_clear {
        return;
    }
    let theme = cx.theme.clone();
    let count = state.tagging_tab.mobile_tasks.len();
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("mobile-clear-modal"),
        "清空全部",
        420.0,
        |ui, cx| {
            muted_label(
                ui,
                &theme,
                &format!("确定清空全部 {count} 条手机上传记录？"),
            );
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Danger, "清空", Some("Trash2"), true).clicked() {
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
            state.tagging_tab.confirm_clear = false;
            state.clear_mobile_tasks(ctx);
        }
        Some(false) => state.tagging_tab.confirm_clear = false,
        None => {
            if outcome.closed || !outcome.open {
                state.tagging_tab.confirm_clear = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_state_matches_use_tagging() {
        let state = TaggingTabState::default();
        assert_eq!(state.tab, "single");
        assert_eq!(state.wd14, Wd14Params::default());
        assert_eq!(state.cl_single, ClSingleParams::default());
        assert_eq!(state.cl_batch, ClBatchParams::default());
        assert_eq!(state.wd_batch, WdBatchParams::default());
        assert!(state.wd_tags.is_empty());
        assert!(state.mobile_tasks.is_empty());
        assert!(!state.show_connect);
    }

    #[test]
    fn parse_mobile_tasks_reads_camel_case() {
        let value = json!({
            "success": true,
            "tasks": [
                {
                    "id": "t1",
                    "imageName": "photo.png",
                    "mime": "image/png",
                    "size": 1234,
                    "status": "done",
                    "params": {"model": "wd-v1-4-moat-tagger-v2", "threshold": 0.35},
                    "tags": "1girl, solo",
                    "promptId": "p1",
                    "createdAt": "2026-12-27T10:00:00.000Z",
                    "startedAt": "2026-12-27T10:00:01.000Z",
                    "finishedAt": "2026-12-27T10:00:02.000Z"
                },
                {
                    "id": "t2",
                    "imageName": "bad.png",
                    "mime": "image/png",
                    "size": 10,
                    "status": "error",
                    "params": {},
                    "tags": "",
                    "error": "识别失败",
                    "createdAt": "2026-12-27T10:00:00.000Z"
                }
            ]
        });
        let tasks = parse_mobile_tasks(&value).unwrap();
        assert_eq!(tasks.len(), 2);
        assert_eq!(tasks[0].id, "t1");
        assert_eq!(tasks[0].image_name, "photo.png");
        assert_eq!(tasks[0].status, "done");
        assert_eq!(tasks[0].tags, "1girl, solo");
        assert_eq!(
            tasks[0].params.get("model").and_then(Value::as_str),
            Some("wd-v1-4-moat-tagger-v2")
        );
        assert_eq!(tasks[0].prompt_id.as_deref(), Some("p1"));
        assert_eq!(tasks[1].error.as_deref(), Some("识别失败"));
        assert!(tasks[1].prompt_id.is_none());
    }

    #[test]
    fn parse_mobile_info_handles_success_and_error() {
        let ok = json!({
            "success": true,
            "data": {"mobileUrl": "http://192.168.1.5:9999/#/mobile-tag", "lanIp": "192.168.1.5"}
        });
        let info = parse_mobile_info(&ok).unwrap();
        assert_eq!(info.mobile_url, "http://192.168.1.5:9999/#/mobile-tag");
        assert_eq!(info.lan_ip, "192.168.1.5");
        let err = parse_mobile_info(&json!({"success": false, "error": "无网络"})).unwrap_err();
        assert_eq!(err, "无网络");
    }

    #[test]
    fn parse_folder_browse_handles_success_and_error() {
        let ok = json!({
            "success": true,
            "path": "F:\\AI_lora",
            "parent": "F:\\",
            "folders": ["a", "b"]
        });
        let data = parse_folder_browse(&ok).unwrap();
        assert_eq!(data.path.as_deref(), Some("F:\\AI_lora"));
        assert_eq!(data.parent.as_deref(), Some("F:\\"));
        assert_eq!(data.folders, vec!["a".to_owned(), "b".to_owned()]);
        let err =
            parse_folder_browse(&json!({"success": false, "error": "open x: 找不到"})).unwrap_err();
        assert_eq!(err, "open x: 找不到");
    }

    #[test]
    fn qr_matrix_encodes_url() {
        let qr = QrMatrix::encode("http://192.168.1.5:9999/#/mobile-tag").unwrap();
        assert!(qr.width >= 21);
        assert_eq!(qr.dark.len(), qr.width * qr.width);
        assert!(qr.dark.iter().any(|dark| *dark));
        assert!(qr.dark.iter().any(|dark| !*dark));
    }

    #[test]
    fn job_meta_title_for_tagging() {
        let result = crate::generation::JobResult {
            prompt_id: "abcdef123456".to_owned(),
            images: Vec::new(),
            texts: Vec::new(),
            meta: Some(job_meta("WD1.4 识别")),
        };
        assert_eq!(result.title(), "WD1.4 识别");
    }
}
