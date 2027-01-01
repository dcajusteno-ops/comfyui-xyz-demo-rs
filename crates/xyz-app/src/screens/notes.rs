//! 记事本页签（S2.13）：左侧 260px 列表 + 右侧编辑器；2s 防抖自动保存（`/api/notes`，乐观并发 revision）。
//!
//! 与前端 `useNotes.ts` / `NotesManagerPanel.tsx` 对齐：搜索标题/正文/标签、标签筛选、标签 chips、
//! 附件图（最长边 400px JPEG data URL，最多 6 张）、删除确认、宽屏编辑（隐藏输出面板）。
//! 正文在原生端以纯文本编辑（前端 RichTextEditor 的 HTML 内容原样显示，记录在 PORT_DIFF_AND_TODO）。

use std::time::{SystemTime, UNIX_EPOCH};

use egui::{
    Align, Align2, Color32, Context, Id, Layout, Rect, ScrollArea, Sense, Stroke, Ui, Vec2,
};
use serde_json::{json, Value};
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, divider, ellipsize, icon_button, modal, modal_actions, muted_label, pill,
    rounded_image, rounded_rect, section_title, text_input, text_width, ButtonKind, ButtonSize,
    UiCtx,
};

use crate::state::AppState;

pub const MAX_IMAGES_PER_NOTE: usize = 6;
pub const IMAGE_MAX_SIDE: u32 = 400;
pub const IMAGE_QUALITY: u8 = 72;
pub const AUTOSAVE_SECS: f64 = 2.0;
pub const CONFLICT_TOAST_INTERVAL: f64 = 10.0;
pub const SIDEBAR_WIDTH: f32 = 260.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NoteItem {
    pub id: String,
    pub title: String,
    pub content: String,
    pub updated_at: i64,
    pub tags: Vec<String>,
    pub images: Vec<String>,
}

impl NoteItem {
    pub fn from_value(value: &Value) -> Option<Self> {
        let id = value.get("id").and_then(Value::as_str)?.to_owned();
        let title = value
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let content = value
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let updated_at = value.get("updatedAt").and_then(Value::as_i64).unwrap_or(0);
        let tags = string_list(value.get("tags"));
        let images = string_list(value.get("images"));
        Some(Self {
            id,
            title,
            content,
            updated_at,
            tags,
            images,
        })
    }

    pub fn to_value(&self) -> Value {
        let mut map = serde_json::Map::new();
        map.insert("id".to_owned(), Value::String(self.id.clone()));
        map.insert("title".to_owned(), Value::String(self.title.clone()));
        map.insert("content".to_owned(), Value::String(self.content.clone()));
        map.insert("updatedAt".to_owned(), json!(self.updated_at));
        if !self.tags.is_empty() {
            map.insert("tags".to_owned(), json!(self.tags));
        }
        if !self.images.is_empty() {
            map.insert("images".to_owned(), json!(self.images));
        }
        Value::Object(map)
    }
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotesSaveOutcome {
    Saved { revision: Option<i64> },
    Conflict { revision: Option<i64> },
    Failed(String),
}

pub struct NotesState {
    pub loaded: bool,
    pub loading: bool,
    pub notes: Vec<NoteItem>,
    pub active_id: Option<String>,
    pub revision: i64,
    pub search: String,
    pub saving: bool,
    pub saving_until: f64,
    pub dirty: bool,
    pub edit_seq: u64,
    pub last_edit: f64,
    pub wide: bool,
    pub tag_draft: String,
    pub preview_image: Option<String>,
    pub confirm_delete: Option<String>,
    pub last_conflict_toast: f64,
    pub thumbs: Vec<(String, egui::TextureHandle)>,
    pub preview_tex: Option<(String, egui::TextureHandle)>,
    pub zoom: f32,
    pub show_snippets: bool,
    pub fullscreen: bool,
    pub confirm_clear: bool,
    pub cursor: Option<usize>,
}

impl Default for NotesState {
    fn default() -> Self {
        Self {
            loaded: false,
            loading: false,
            notes: Vec::new(),
            active_id: None,
            revision: 0,
            search: String::new(),
            saving: false,
            saving_until: 0.0,
            dirty: false,
            edit_seq: 0,
            last_edit: 0.0,
            wide: false,
            tag_draft: String::new(),
            preview_image: None,
            confirm_delete: None,
            last_conflict_toast: -1.0e9,
            thumbs: Vec::new(),
            preview_tex: None,
            zoom: 16.0,
            show_snippets: false,
            fullscreen: false,
            confirm_clear: false,
            cursor: None,
        }
    }
}

impl NotesState {
    pub fn active_index(&self) -> Option<usize> {
        let id = self.active_id.as_deref()?;
        self.notes.iter().position(|n| n.id == id)
    }

    pub fn active_mut(&mut self) -> Option<&mut NoteItem> {
        let idx = self.active_index()?;
        self.notes.get_mut(idx)
    }

    /// 标记一次编辑：递增序号、记录时间、刷新当前笔记的 `updatedAt`。
    pub fn touch(&mut self, now: f64) {
        self.dirty = true;
        self.edit_seq += 1;
        self.last_edit = now;
        let stamp = now_ms();
        if let Some(note) = self.active_mut() {
            note.updated_at = stamp;
        }
    }

    pub fn add_note(&mut self, now: f64) -> String {
        let id = new_note_id();
        let note = NoteItem {
            id: id.clone(),
            title: "未命名笔记".to_owned(),
            content: String::new(),
            updated_at: now_ms(),
            tags: Vec::new(),
            images: Vec::new(),
        };
        self.notes.insert(0, note);
        self.active_id = Some(id.clone());
        self.touch(now);
        id
    }

    pub fn delete_note(&mut self, id: &str, now: f64) {
        self.notes.retain(|n| n.id != id);
        if self.active_id.as_deref() == Some(id) {
            self.active_id = self.notes.first().map(|n| n.id.clone());
        }
        self.touch(now);
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 10 位 base36 随机 id（对齐前端 `Math.random().toString(36).slice(2)` 的形态）。
pub fn new_note_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let mut x = nanos ^ (nanos >> 29) ^ 0x9e37_79b9_7f4a_7c15;
    const ALPHABET: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = String::with_capacity(10);
    for _ in 0..10 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.push(ALPHABET[(x % 36) as usize] as char);
    }
    out
}

/// 解析 `GET /api/notes` 的 `{success, data: {notes, revision}}`。
pub fn parse_notes_response(value: &Value) -> Result<(Vec<NoteItem>, i64), String> {
    if value.get("success").and_then(Value::as_bool) == Some(false) {
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("加载笔记失败")
            .to_owned());
    }
    let data = value.get("data").cloned().unwrap_or(Value::Null);
    let notes = data
        .get("notes")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(NoteItem::from_value).collect())
        .unwrap_or_default();
    let revision = data.get("revision").and_then(Value::as_i64).unwrap_or(0);
    Ok((notes, revision))
}

/// 搜索过滤：标题 / 正文 / 标签（大小写不敏感），返回原数组下标。
pub fn filter_notes(notes: &[NoteItem], search: &str) -> Vec<usize> {
    let query = search.trim().to_lowercase();
    if query.is_empty() {
        return (0..notes.len()).collect();
    }
    notes
        .iter()
        .enumerate()
        .filter(|(_, n)| {
            n.title.to_lowercase().contains(&query)
                || n.content.to_lowercase().contains(&query)
                || n.tags.iter().any(|t| t.to_lowercase().contains(&query))
        })
        .map(|(i, _)| i)
        .collect()
}

/// 全部标签（去重、保持首次出现顺序）。
pub fn all_tags(notes: &[NoteItem]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for note in notes {
        for tag in &note.tags {
            if !out.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                out.push(tag.clone());
            }
        }
    }
    out
}

/// 添加标签：去空白、忽略大小写去重；返回是否新增。
pub fn add_tag(tags: &mut Vec<String>, raw: &str) -> bool {
    let tag = raw.trim();
    if tag.is_empty() || tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
        return false;
    }
    tags.push(tag.to_owned());
    true
}

/// 本地时间 `YYYY-MM-DD HH:mm`。
pub fn format_time(ms: i64) -> String {
    let offset = time::OffsetDateTime::now_local()
        .map(|dt| dt.offset())
        .unwrap_or(time::UtcOffset::UTC);
    let Ok(dt) = time::OffsetDateTime::from_unix_timestamp(ms / 1000) else {
        return String::new();
    };
    let dt = dt.to_offset(offset);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        dt.year(),
        u8::from(dt.month()),
        dt.day(),
        dt.hour(),
        dt.minute()
    )
}

/// 快捷片段（对齐 TS `RichTextEditor.tsx` 的 `COMMON_SNIPPETS`）。
pub const COMMON_SNIPPETS: [(&str, &str); 4] = [
    ("大师级", "masterpiece, best quality, highres, "),
    ("写实", "photorealistic, ultra detailed, 8k uhd, "),
    (
        "二次元",
        "anime style, vibrant colors, ",
    ),
    (
        "负面提示词",
        "lowres, bad anatomy, bad hands, text, error, missing fingers, extra digit, fewer digits, cropped, worst quality, low quality, normal quality, jpeg artifacts, signature, watermark, username, blurry, ",
    ),
];

/// 本地时间 `YYYY-MM-DD HH:mm:ss`（时间戳片段用）。
pub fn format_datetime(ms: i64) -> String {
    let offset = time::OffsetDateTime::now_local()
        .map(|dt| dt.offset())
        .unwrap_or(time::UtcOffset::UTC);
    let Ok(dt) = time::OffsetDateTime::from_unix_timestamp(ms / 1000) else {
        return String::new();
    };
    let dt = dt.to_offset(offset);
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        dt.year(),
        u8::from(dt.month()),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second()
    )
}

/// 清理格式：去掉 HTML 标签、还原 `&nbsp;` 并 trim（对齐 TS `cleanupHtml`）。
pub fn cleanup_html(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut in_tag = false;
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_tag {
            if ch == '>' {
                in_tag = false;
            }
            continue;
        }
        if ch == '<' {
            let next = chars.peek().copied();
            if next.is_some_and(|c| c.is_ascii_alphabetic() || c == '/' || c == '!') {
                in_tag = true;
                continue;
            }
        }
        out.push(ch);
    }
    out.replace("&nbsp;", " ").trim().to_owned()
}

pub fn show_header(_ui: &mut Ui, _cx: &mut UiCtx, _state: &mut AppState) {}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ui.input(|i| i.time);
    if state.notes.saving && state.notes.saving_until > 0.0 && now > state.notes.saving_until {
        state.notes.saving = false;
        state.notes.saving_until = 0.0;
    }
    if state.notes.fullscreen && state.notes.active_index().is_some() {
        let rect = ctx.content_rect();
        egui::Area::new(Id::unique("notes-fullscreen"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .show(&ctx, |ui| {
                ui.set_width(rect.width());
                ui.set_height(rect.height());
                let painter = ui.painter().clone();
                painter.rect_filled(rect, 0.0, theme.surface_alt());
                egui::Frame::new()
                    .fill(theme.surface_alt())
                    .inner_margin(egui::Margin::same(20))
                    .show(ui, |ui| {
                        ui.set_width(rect.width() - 40.0);
                        ui.set_height(rect.height() - 40.0);
                        editor(ui, cx, state, now);
                    });
            });
        confirm_delete_modal(&ctx, cx, state, now);
        confirm_clear_modal(&ctx, cx, state, now);
        preview_modal(&ctx, cx, state);
        return;
    }
    let total_h = ui.available_height().max(320.0);
    let total_w = ui.available_width();
    ui.allocate_ui_with_layout(
        Vec2::new(total_w, total_h),
        Layout::left_to_right(Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 0.0);
            ui.allocate_ui_with_layout(
                Vec2::new(SIDEBAR_WIDTH, total_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(SIDEBAR_WIDTH);
                    sidebar(ui, cx, state, now);
                },
            );
            let (line, _) = ui.allocate_exact_size(Vec2::new(1.0, total_h), Sense::hover());
            ui.painter().line_segment(
                [line.left_top(), line.left_bottom()],
                Stroke::new(1.0, theme.border()),
            );
            let editor_w = (total_w - SIDEBAR_WIDTH - 1.0).max(240.0);
            ui.allocate_ui_with_layout(
                Vec2::new(editor_w, total_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(editor_w);
                    editor(ui, cx, state, now);
                },
            );
        },
    );
    confirm_delete_modal(&ctx, cx, state, now);
    confirm_clear_modal(&ctx, cx, state, now);
    preview_modal(&ctx, cx, state);
}

fn sidebar(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    egui::Frame::new()
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            let inner_w = (SIDEBAR_WIDTH - 28.0).max(160.0);
            ui.set_width(inner_w);
            ui.set_max_width(inner_w);
            let mut add_clicked = false;
            ui.allocate_ui_with_layout(
                Vec2::new(inner_w, 30.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                    cx.icon(ui, "FileText", icon_rect, theme.text());
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("记事本")
                            .font(fonts::bold(14.0))
                            .color(theme.text()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Primary,
                            ButtonSize::Sm,
                            "新建",
                            Some("Plus"),
                            true,
                        )
                        .on_hover_text("新建一条空白笔记")
                        .clicked()
                        {
                            add_clicked = true;
                        }
                    });
                },
            );
            if add_clicked {
                state.notes.add_note(now);
                state.save_notes(&ctx, false);
            }

            ui.add_space(10.0);
            // 扣除 input_frame 左右内边距+边框 22px，避免搜索框溢出到右侧编辑区
            let search_w = (inner_w - 24.0).max(120.0);
            text_input(
                ui,
                &theme,
                &mut state.notes.search,
                "搜索笔记或标签...",
                search_w,
            );
            let tags = all_tags(&state.notes.notes);
            if !tags.is_empty() {
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for tag in tags {
                        let active = state.notes.search == tag;
                        if pill(ui, &theme, &tag, active).clicked() {
                            state.notes.search = if active { String::new() } else { tag.clone() };
                        }
                    }
                });
            }
            ui.add_space(8.0);
            divider(ui, &theme);
            ui.add_space(6.0);

            let filtered = filter_notes(&state.notes.notes, &state.notes.search);
            if filtered.is_empty() {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    muted_label(
                        ui,
                        &theme,
                        if state.notes.notes.is_empty() {
                            "暂无笔记"
                        } else {
                            "未找到匹配项"
                        },
                    );
                });
                return;
            }
            let list_h = (ui.available_height() - 18.0).max(120.0);
            ScrollArea::vertical()
                .id_salt("notes-list")
                .max_height(list_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for idx in filtered {
                        let note = state.notes.notes[idx].clone();
                        let selected = state.notes.active_id.as_deref() == Some(note.id.as_str());
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 62.0),
                            Sense::click(),
                        );
                        let painter = ui.painter().clone();
                        let fill = if selected {
                            theme.accent_soft()
                        } else if resp.hovered() {
                            theme.surface_alt()
                        } else {
                            Color32::TRANSPARENT
                        };
                        let stroke = if selected {
                            Some(Stroke::new(1.0, theme.accent()))
                        } else {
                            None
                        };
                        rounded_rect(&painter, rect, 8, fill, stroke);
                        let inner = rect.shrink2(Vec2::new(10.0, 8.0));
                        let title = ellipsize(
                            ui,
                            &note.title,
                            fonts::bold(13.0),
                            (inner.width() - 26.0).max(40.0),
                        );
                        painter.text(
                            inner.left_top(),
                            Align2::LEFT_TOP,
                            title,
                            fonts::bold(13.0),
                            theme.text(),
                        );
                        let preview: String = note
                            .content
                            .lines()
                            .next()
                            .unwrap_or("")
                            .chars()
                            .take(48)
                            .collect();
                        let preview = ellipsize(
                            ui,
                            &preview,
                            fonts::regular(11.0),
                            (inner.width() - 26.0).max(40.0),
                        );
                        painter.text(
                            inner.left_top() + Vec2::new(0.0, 20.0),
                            Align2::LEFT_TOP,
                            preview,
                            fonts::regular(11.0),
                            theme.muted(),
                        );
                        painter.text(
                            inner.left_bottom(),
                            Align2::LEFT_BOTTOM,
                            format_time(note.updated_at),
                            fonts::regular(10.0),
                            theme.muted(),
                        );
                        if !note.tags.is_empty() {
                            let joined = note
                                .tags
                                .iter()
                                .map(|t| format!("#{t}"))
                                .collect::<Vec<_>>()
                                .join(" ");
                            let tag_text = ellipsize(
                                ui,
                                &joined,
                                fonts::regular(10.0),
                                (inner.width() - 96.0).max(30.0),
                            );
                            painter.text(
                                inner.right_bottom(),
                                Align2::RIGHT_BOTTOM,
                                tag_text,
                                fonts::regular(10.0),
                                theme.accent(),
                            );
                        }
                        if resp.clicked() {
                            state.notes.active_id = Some(note.id.clone());
                        }
                        let del_rect = Rect::from_center_size(
                            egui::pos2(rect.right() - 18.0, rect.top() + 18.0),
                            Vec2::splat(22.0),
                        );
                        let del_resp = ui.interact(
                            del_rect,
                            Id::unique(("note-del", &note.id)),
                            Sense::click(),
                        );
                        if resp.hovered() || selected || del_resp.hovered() {
                            cx.icon(
                                ui,
                                "Trash2",
                                del_rect.shrink(4.0),
                                if del_resp.hovered() {
                                    theme.danger()
                                } else {
                                    theme.muted()
                                },
                            );
                        }
                        if del_resp.clicked() {
                            state.notes.confirm_delete = Some(note.id.clone());
                        }
                    }
                });
        });
}

fn editor(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let Some(idx) = state.notes.active_index() else {
        let avail_h = ui.available_height().max(260.0);
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), avail_h), Sense::hover());
        let painter = ui.painter().clone();
        let center = rect.center();
        let circle =
            Rect::from_center_size(egui::pos2(center.x, center.y - 76.0), Vec2::splat(88.0));
        painter.circle_filled(circle.center(), 44.0, theme.surface());
        cx.icon(ui, "FileText", circle.shrink(20.0), theme.muted());
        painter.text(
            egui::pos2(center.x, center.y + 6.0),
            Align2::CENTER_CENTER,
            "请在左侧选择或新建笔记",
            fonts::regular(13.0),
            theme.muted(),
        );
        let btn_rect = Rect::from_center_size(
            egui::pos2(center.x, center.y + 58.0),
            Vec2::new(176.0, 40.0),
        );
        let resp = ui.interact(
            btn_rect,
            ui.scope_id().with("notes-empty-add"),
            Sense::click(),
        );
        let fill = if resp.hovered() {
            theme.accent_hover()
        } else {
            theme.accent()
        };
        rounded_rect(&painter, btn_rect, 8, fill, None);
        cx.icon(
            ui,
            "Plus",
            Rect::from_center_size(
                egui::pos2(btn_rect.center().x - 52.0, btn_rect.center().y),
                Vec2::splat(16.0),
            ),
            theme.white(),
        );
        painter.text(
            egui::pos2(btn_rect.center().x + 8.0, btn_rect.center().y),
            Align2::CENTER_CENTER,
            "新建第一条笔记",
            fonts::bold(14.0),
            theme.white(),
        );
        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            state.notes.add_note(now);
            state.save_notes(&ctx, false);
        }
        return;
    };
    let mut title = state.notes.notes[idx].title.clone();
    let mut content = state.notes.notes[idx].content.clone();
    let mut tags = state.notes.notes[idx].tags.clone();
    let mut images = state.notes.notes[idx].images.clone();
    let mut tag_draft = state.notes.tag_draft.clone();
    let mut changed = false;

    egui::Frame::new()
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (row, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::hover());
            let mut right = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(row)
                    .layout(Layout::right_to_left(Align::Center)),
            );
            let toggle_icon = if state.notes.wide {
                "Minimize"
            } else {
                "Maximize"
            };
            let toggle_tip = if state.notes.wide {
                "退出宽屏编辑"
            } else {
                "宽屏编辑（隐藏输出面板）"
            };
            if icon_button(
                &mut right,
                cx,
                toggle_icon,
                None,
                toggle_tip,
                state.notes.wide,
                true,
            )
            .clicked()
            {
                state.notes.wide = !state.notes.wide;
            }
            if state.notes.saving {
                muted_label(&mut right, &theme, "保存中…");
            } else if state.notes.dirty {
                muted_label(&mut right, &theme, "未保存");
            }
            let title_rect =
                Rect::from_min_max(row.min, egui::pos2(row.right() - 130.0, row.bottom()));
            let mut left = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(title_rect)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            if text_input(
                &mut left,
                &theme,
                &mut title,
                "笔记标题",
                (title_rect.width() - 24.0).max(100.0),
            )
            .changed()
            {
                changed = true;
            }

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let mut remove: Option<usize> = None;
                for (i, tag) in tags.iter().enumerate() {
                    let font = fonts::regular(11.0);
                    let tw = text_width(ui, tag, font.clone());
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(tw + 34.0, 24.0), Sense::click());
                    let painter = ui.painter().clone();
                    rounded_rect(
                        &painter,
                        rect,
                        12,
                        theme.accent_soft(),
                        Some(Stroke::new(1.0, theme.accent())),
                    );
                    painter.text(
                        egui::pos2(rect.left() + 10.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        tag,
                        font,
                        theme.accent(),
                    );
                    let x_rect = Rect::from_center_size(
                        egui::pos2(rect.right() - 12.0, rect.center().y),
                        Vec2::splat(14.0),
                    );
                    cx.icon(
                        ui,
                        "X",
                        x_rect,
                        if resp.hovered() {
                            theme.danger()
                        } else {
                            theme.accent()
                        },
                    );
                    if resp.clicked() {
                        remove = Some(i);
                    }
                }
                if let Some(i) = remove {
                    tags.remove(i);
                    changed = true;
                }
                let resp = text_input(ui, &theme, &mut tag_draft, "添加标签", 110.0);
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let add_clicked = button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "添加",
                    None,
                    !tag_draft.trim().is_empty(),
                )
                .clicked();
                if add_clicked || enter {
                    if add_tag(&mut tags, &tag_draft) {
                        changed = true;
                    }
                    tag_draft.clear();
                }
            });

            ui.add_space(8.0);
            let area_w = ui.available_width();
            let mut save_now = false;
            let mut clear_now = false;
            let mut import_now = false;
            let mut export_now = false;
            let mut insert_at_cursor: Option<String> = None;
            let mut replace_content: Option<String> = None;
            let mut zoom = state.notes.zoom;
            let mut show_snippets = state.notes.show_snippets;
            let mut fullscreen = state.notes.fullscreen;
            egui::Frame::new()
                .fill(theme.surface_alt())
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(10)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let toolbar_w = ui.available_width();
                    let toolbar_start = ui.cursor().min;
                    let zoom_box_w = 24.0 + 26.0 + 24.0 + 2.0;
                    let save_label = if state.notes.saving {
                        "已存"
                    } else {
                        "保存"
                    };
                    let save_icon = if state.notes.saving {
                        "CheckCircle2"
                    } else {
                        "Save"
                    };
                    let save_w =
                        (20.0 + 16.0 + 6.0 + text_width(ui, save_label, fonts::regular(12.0)))
                            .max(30.0);
                    let fs_w = 30.0;
                    let right_w = zoom_box_w + 8.0 + save_w + 8.0 + fs_w;
                    let single_row = toolbar_w >= 830.0;
                    let left_w = if single_row {
                        (toolbar_w - right_w - 8.0).max(120.0)
                    } else {
                        toolbar_w
                    };
                    let mut left = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(Rect::from_min_size(toolbar_start, Vec2::new(left_w, 320.0)))
                            .layout(Layout::top_down(Align::LEFT)),
                    );
                    left.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                    let mut row2_y = toolbar_start.y;
                    let show_io_buttons = |ui: &mut Ui, cx: &mut UiCtx| -> (bool, bool) {
                        let exp = button_sized(
                            ui,
                            cx,
                            ButtonKind::Ghost,
                            ButtonSize::Sm,
                            "导出",
                            Some("Download"),
                            true,
                        )
                        .clicked();
                        let imp = button_sized(
                            ui,
                            cx,
                            ButtonKind::Ghost,
                            ButtonSize::Sm,
                            "导入",
                            Some("Upload"),
                            true,
                        )
                        .clicked();
                        (exp, imp)
                    };
                    left.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Primary,
                            ButtonSize::Sm,
                            "复制到 ComfyUI",
                            Some("Copy"),
                            true,
                        )
                        .clicked()
                        {
                            ctx.copy_text(content.clone());
                        }
                        toolbar_divider(ui, &theme);
                        if button_sized(
                            ui,
                            cx,
                            if show_snippets {
                                ButtonKind::Primary
                            } else {
                                ButtonKind::Ghost
                            },
                            ButtonSize::Sm,
                            "快捷片段",
                            Some("Sparkles"),
                            true,
                        )
                        .clicked()
                        {
                            show_snippets = !show_snippets;
                        }
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Ghost,
                            ButtonSize::Sm,
                            "时间戳",
                            Some("Clock"),
                            true,
                        )
                        .clicked()
                        {
                            insert_at_cursor = Some(format!("\n[{}]\n", format_datetime(now_ms())));
                        }
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Ghost,
                            ButtonSize::Sm,
                            "清理格式",
                            Some("Eraser"),
                            true,
                        )
                        .clicked()
                        {
                            replace_content = Some(cleanup_html(&content));
                        }
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Ghost,
                            ButtonSize::Sm,
                            "清空内容",
                            Some("Trash2"),
                            true,
                        )
                        .clicked()
                        {
                            clear_now = true;
                        }
                        if single_row {
                            toolbar_divider(ui, &theme);
                            let (exp, imp) = show_io_buttons(ui, cx);
                            export_now |= exp;
                            import_now |= imp;
                        }
                    });
                    let left_h = left.min_rect().height().max(30.0);
                    let right_y = if single_row && left_h <= 34.0 {
                        toolbar_start.y
                    } else {
                        row2_y = toolbar_start.y + left_h + 6.0;
                        row2_y
                    };
                    if !single_row {
                        let io_rect = Rect::from_min_size(
                            egui::pos2(toolbar_start.x, row2_y),
                            Vec2::new((toolbar_w - right_w - 8.0).max(80.0), 30.0),
                        );
                        let mut io = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(io_rect)
                                .layout(Layout::left_to_right(Align::Center)),
                        );
                        io.spacing_mut().item_spacing.x = 8.0;
                        let (exp, imp) = show_io_buttons(&mut io, cx);
                        export_now |= exp;
                        import_now |= imp;
                    }
                    let right_rect = Rect::from_min_size(
                        egui::pos2(toolbar_start.x + toolbar_w - right_w, right_y),
                        Vec2::new(right_w, 30.0),
                    );
                    let mut right = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(right_rect)
                            .layout(Layout::left_to_right(Align::Center)),
                    );
                    right.spacing_mut().item_spacing.x = 8.0;
                    let zoom_rect =
                        Rect::from_min_size(right.cursor().min, Vec2::new(zoom_box_w, 28.0));
                    rounded_rect(
                        right.painter(),
                        zoom_rect,
                        6,
                        theme.surface_alt(),
                        Some(Stroke::new(1.0, theme.border())),
                    );
                    let zoom_out_rect = Rect::from_min_size(
                        zoom_rect.min + Vec2::new(1.0, 1.0),
                        Vec2::new(24.0, 26.0),
                    );
                    let zoom_out =
                        right.interact(zoom_out_rect, Id::unique("notes-zoom-out"), Sense::click());
                    cx.icon(
                        &right,
                        "Type",
                        Rect::from_center_size(zoom_out_rect.center(), Vec2::splat(13.0)),
                        if zoom > 12.0 {
                            if zoom_out.hovered() {
                                theme.text()
                            } else {
                                theme.muted()
                            }
                        } else {
                            theme.border()
                        },
                    );
                    if zoom_out.clicked() && zoom > 12.0 {
                        zoom = (zoom - 2.0).max(12.0);
                    }
                    let zoom_num_rect = Rect::from_min_size(
                        zoom_rect.min + Vec2::new(25.0, 1.0),
                        Vec2::new(26.0, 26.0),
                    );
                    right.painter().text(
                        zoom_num_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        format!("{zoom:.0}"),
                        fonts::regular(12.0),
                        theme.muted(),
                    );
                    let zoom_in_rect = Rect::from_min_size(
                        zoom_rect.min + Vec2::new(51.0, 1.0),
                        Vec2::new(24.0, 26.0),
                    );
                    let zoom_in =
                        right.interact(zoom_in_rect, Id::unique("notes-zoom-in"), Sense::click());
                    cx.icon(
                        &right,
                        "Type",
                        Rect::from_center_size(zoom_in_rect.center(), Vec2::splat(18.0)),
                        if zoom < 32.0 {
                            if zoom_in.hovered() {
                                theme.text()
                            } else {
                                theme.muted()
                            }
                        } else {
                            theme.border()
                        },
                    );
                    if zoom_in.clicked() && zoom < 32.0 {
                        zoom = (zoom + 2.0).min(32.0);
                    }
                    right.allocate_rect(zoom_rect, Sense::hover());
                    let saving = state.notes.saving;
                    if button_sized(
                        &mut right,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        save_label,
                        Some(save_icon),
                        !saving,
                    )
                    .clicked()
                    {
                        save_now = true;
                    }
                    if button_sized(
                        &mut right,
                        cx,
                        ButtonKind::Ghost,
                        ButtonSize::Sm,
                        "",
                        Some(if fullscreen { "Minimize" } else { "Maximize" }),
                        true,
                    )
                    .on_hover_text(if fullscreen {
                        "退出全屏"
                    } else {
                        "全屏模式"
                    })
                    .clicked()
                    {
                        fullscreen = !fullscreen;
                    }
                    let total_h = (right_y - toolbar_start.y) + 30.0;
                    ui.allocate_rect(
                        Rect::from_min_size(toolbar_start, Vec2::new(toolbar_w, total_h)),
                        Sense::hover(),
                    );
                    if show_snippets {
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            for (label, value) in COMMON_SNIPPETS {
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    label,
                                    Some("Zap"),
                                    true,
                                )
                                .clicked()
                                {
                                    insert_at_cursor = Some(value.to_owned());
                                }
                            }
                        });
                    }
                });
            ui.add_space(8.0);
            let attachments_h = if images.is_empty() { 38.0 } else { 128.0 };
            // 扣除编辑器外层 Frame 底边距（16px）与附件栏高度，保证正文区贴底且不触发整体滚动。
            let frame_h = (ui.available_height() - 16.0 - attachments_h).max(120.0);
            let scroll_h = (frame_h - 46.0).max(80.0);
            let count_text = format!(
                "{} 字符 | {} 单词",
                content.chars().count(),
                content.split_whitespace().count()
            );
            let rows = ((scroll_h / (zoom * 1.8)).max(4.0)) as usize;
            let output = egui::Frame::new()
                .fill(theme.surface())
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(12)
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| {
                    ui.set_width((area_w - 34.0).max(120.0));
                    let output = ScrollArea::vertical()
                        .id_salt("note-content")
                        .max_height(scroll_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            egui::TextEdit::multiline(&mut content)
                                .hint_text(
                                    egui::RichText::new("在这里记录您的提示词（Prompt）...")
                                        .color(theme.muted()),
                                )
                                .desired_width(ui.available_width())
                                .desired_rows(rows)
                                .font(fonts::mono(zoom))
                                .text_color(theme.text())
                                .frame(egui::Frame::NONE)
                                .show(ui)
                        })
                        .inner;
                    ui.add_space(4.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(&count_text)
                                .font(fonts::regular(11.0))
                                .color(theme.muted()),
                        );
                    });
                    output
                })
                .inner;
            if output.response.changed() {
                changed = true;
            }
            state.notes.cursor = output
                .cursor_range
                .map(|range| usize::from(range.primary.index));
            if let Some(text) = replace_content {
                if text != content {
                    content = text;
                    changed = true;
                }
            }
            if let Some(text) = insert_at_cursor {
                let char_idx = state.notes.cursor.unwrap_or(content.chars().count());
                let byte_idx = content
                    .char_indices()
                    .nth(char_idx)
                    .map(|(b, _)| b)
                    .unwrap_or(content.len());
                content.insert_str(byte_idx, &text);
                changed = true;
            }
            if clear_now {
                state.notes.confirm_clear = true;
            }
            if save_now {
                state.save_notes(&ctx, false);
            }
            if export_now {
                export_note(&content, &title);
            }
            if import_now {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("文本", &["txt"])
                    .pick_file()
                {
                    if let Ok(text) = std::fs::read_to_string(&path) {
                        content = text;
                        changed = true;
                    }
                }
            }
            state.notes.zoom = zoom;
            state.notes.show_snippets = show_snippets;
            state.notes.fullscreen = fullscreen;

            ui.add_space(8.0);
            let (row, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
            let mut right = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(row)
                    .layout(Layout::right_to_left(Align::Center)),
            );
            let can_add = images.len() < MAX_IMAGES_PER_NOTE;
            if button_sized(
                &mut right,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "添加图片",
                Some("ImagePlus"),
                can_add,
            )
            .clicked()
            {
                pick_image(&ctx, state);
            }
            let label_rect =
                Rect::from_min_max(row.min, egui::pos2(row.right() - 130.0, row.bottom()));
            let mut left = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(label_rect)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            section_title(
                &mut left,
                &theme,
                &format!("附件图 ({}/{})", images.len(), MAX_IMAGES_PER_NOTE),
            );

            if !images.is_empty() {
                ui.add_space(6.0);
                ensure_thumbs(&ctx, state, &images);
                let mut remove: Option<usize> = None;
                let mut preview: Option<String> = None;
                ui.horizontal_wrapped(|ui| {
                    for (i, data) in images.iter().enumerate() {
                        let tex = state
                            .notes
                            .thumbs
                            .iter()
                            .find(|(k, _)| k == data)
                            .map(|(_, t)| t.clone());
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::splat(84.0), Sense::click());
                        let painter = ui.painter().clone();
                        rounded_rect(
                            &painter,
                            rect,
                            8,
                            theme.surface_alt(),
                            Some(Stroke::new(1.0, theme.border())),
                        );
                        if let Some(tex) = tex {
                            let size = tex.resolution_vec2();
                            let scale = (84.0 / size.x.max(size.y).max(1.0)).min(1.0);
                            let draw = Vec2::new(size.x * scale, size.y * scale);
                            let img_rect = Rect::from_center_size(rect.center(), draw);
                            rounded_image(
                                &painter,
                                tex.id(),
                                img_rect,
                                egui::CornerRadius::same(8),
                                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        }
                        let x_rect = Rect::from_center_size(
                            egui::pos2(rect.right() - 11.0, rect.top() + 11.0),
                            Vec2::splat(18.0),
                        );
                        let x_resp = ui.interact(
                            x_rect,
                            Id::unique(("note-img-x", i, data.len())),
                            Sense::click(),
                        );
                        rounded_rect(&painter, x_rect, 9, Color32::from_black_alpha(150), None);
                        cx.icon(ui, "X", x_rect.shrink(3.0), Color32::WHITE);
                        if x_resp.clicked() {
                            remove = Some(i);
                        } else if resp.clicked() {
                            preview = Some(data.clone());
                        }
                    }
                });
                if let Some(i) = remove {
                    images.remove(i);
                    changed = true;
                }
                if let Some(data) = preview {
                    state.notes.preview_image = Some(data);
                }
            }
        });

    if changed {
        let note = &mut state.notes.notes[idx];
        note.title = title;
        note.content = content;
        note.tags = tags;
        note.images = images;
        state.notes.tag_draft = tag_draft;
        state.notes.touch(now);
    } else {
        state.notes.tag_draft = tag_draft;
    }
}

fn pick_image(ctx: &Context, state: &mut AppState) {
    let remaining = state
        .notes
        .active_index()
        .map(|idx| MAX_IMAGES_PER_NOTE.saturating_sub(state.notes.notes[idx].images.len()))
        .unwrap_or(0);
    if remaining == 0 {
        return;
    }
    let picked = rfd::FileDialog::new()
        .add_filter("图片", &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
        .pick_files();
    if let Some(paths) = picked {
        for path in paths.into_iter().take(remaining) {
            state.add_note_image(ctx, path);
        }
    }
}

fn toolbar_divider(ui: &mut Ui, theme: &Theme) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(1.0, 20.0), Sense::hover());
    ui.painter().line_segment(
        [rect.left_center(), rect.right_center()],
        Stroke::new(1.0, theme.border()),
    );
}

fn export_note(content: &str, title: &str) {
    let name = if title.trim().is_empty() {
        "note.txt".to_owned()
    } else {
        format!("{}.txt", title.trim())
    };
    if let Some(path) = rfd::FileDialog::new()
        .add_filter("文本", &["txt"])
        .set_file_name(name)
        .save_file()
    {
        let _ = std::fs::write(path, content);
    }
}

fn confirm_clear_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    if !state.notes.confirm_clear {
        return;
    }
    let theme = cx.theme.clone();
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("note-clear-modal"),
        "清空内容",
        420.0,
        |ui, cx: &mut UiCtx| {
            muted_label(ui, &theme, "确定要清空当前笔记的正文吗？此操作不可撤销。");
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
            if let Some(note) = state.notes.active_mut() {
                note.content.clear();
            }
            state.notes.touch(now);
            state.notes.confirm_clear = false;
            state.save_notes(ctx, false);
        }
        Some(false) => state.notes.confirm_clear = false,
        None => {
            if outcome.closed || !outcome.open {
                state.notes.confirm_clear = false;
            }
        }
    }
}

fn ensure_thumbs(ctx: &Context, state: &mut AppState, images: &[String]) {
    state
        .notes
        .thumbs
        .retain(|(key, _)| images.iter().any(|img| img == key));
    for (i, data) in images.iter().enumerate() {
        if state.notes.thumbs.iter().any(|(k, _)| k == data) {
            continue;
        }
        let Ok(bytes) = xyz_media::decode_data_url(data) else {
            continue;
        };
        let Ok(image) = xyz_media::decode_image(&bytes) else {
            continue;
        };
        let texture = ctx.load_texture(
            format!("note-thumb-{i}-{}", data.len()),
            image,
            egui::TextureOptions::LINEAR,
        );
        state.notes.thumbs.push((data.clone(), texture));
    }
}

fn confirm_delete_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let Some(id) = state.notes.confirm_delete.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let title = state
        .notes
        .notes
        .iter()
        .find(|n| n.id == id)
        .map(|n| n.title.clone())
        .unwrap_or_default();
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("note-delete-modal"),
        "删除笔记",
        420.0,
        |ui, cx: &mut UiCtx| {
            muted_label(
                ui,
                &theme,
                &format!("确定要删除「{title}」吗？删除后将无法恢复。"),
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
            state.notes.delete_note(&id, now);
            state.notes.confirm_delete = None;
            state.save_notes(ctx, false);
        }
        Some(false) => state.notes.confirm_delete = None,
        None => {
            if outcome.closed || !outcome.open {
                state.notes.confirm_delete = None;
            }
        }
    }
}

fn preview_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    let Some(data) = state.notes.preview_image.clone() else {
        return;
    };
    let stale = state
        .notes
        .preview_tex
        .as_ref()
        .is_none_or(|(key, _)| key != &data);
    if stale {
        if let Ok(bytes) = xyz_media::decode_data_url(&data) {
            if let Ok(image) = xyz_media::decode_image(&bytes) {
                let texture = ctx.load_texture("note-preview", image, egui::TextureOptions::LINEAR);
                state.notes.preview_tex = Some((data.clone(), texture));
            }
        }
    }
    let texture = state.notes.preview_tex.as_ref().map(|(_, t)| t.clone());
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("note-preview-modal"),
        "图片预览",
        560.0,
        |ui, cx: &mut UiCtx| {
            if let Some(texture) = texture {
                let size = texture.resolution_vec2();
                let scale = (520.0 / size.x.max(1.0))
                    .min(420.0 / size.y.max(1.0))
                    .min(1.0);
                let draw = Vec2::new(size.x * scale, size.y * scale);
                let (rect, _) = ui.allocate_exact_size(draw, Sense::hover());
                ui.painter().image(
                    texture.id(),
                    rect,
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            modal_actions(ui, |ui| {
                button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked()
            })
        },
    );
    if outcome.closed || !outcome.open {
        state.notes.preview_image = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: &str, title: &str, content: &str, tags: &[&str]) -> NoteItem {
        NoteItem {
            id: id.to_owned(),
            title: title.to_owned(),
            content: content.to_owned(),
            updated_at: 1_700_000_000_000,
            tags: tags.iter().map(|t| (*t).to_owned()).collect(),
            images: Vec::new(),
        }
    }

    #[test]
    fn parses_notes_response_and_roundtrips() {
        let value = json!({
            "success": true,
            "data": {
                "revision": 3,
                "notes": [
                    {"id": "a1", "title": "标题", "content": "正文", "updatedAt": 1700000000000i64, "tags": ["工作"], "images": ["data:image/jpeg;base64,AAA"]},
                    {"id": "b2", "title": "无标签", "content": "", "updatedAt": 1700000001000i64}
                ]
            }
        });
        let (notes, revision) = parse_notes_response(&value).unwrap();
        assert_eq!(revision, 3);
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].tags, vec!["工作".to_owned()]);
        assert_eq!(notes[0].images.len(), 1);
        assert!(notes[1].tags.is_empty());
        let round = notes[0].to_value();
        assert_eq!(round["id"], "a1");
        assert_eq!(round["updatedAt"], 1_700_000_000_000i64);
        assert!(notes[1].to_value().get("tags").is_none());
        assert!(notes[1].to_value().get("images").is_none());
    }

    #[test]
    fn rejects_failed_response() {
        let value = json!({"success": false, "error": "boom"});
        assert_eq!(parse_notes_response(&value).unwrap_err(), "boom");
    }

    #[test]
    fn filters_by_title_content_and_tag() {
        let notes = vec![
            sample("1", "会议记录", "讨论了发布计划", &["工作"]),
            sample("2", "购物清单", "牛奶 面包", &["生活"]),
            sample("3", "灵感", "Prompt 关键词", &["工作", "AI"]),
        ];
        assert_eq!(filter_notes(&notes, ""), vec![0, 1, 2]);
        assert_eq!(filter_notes(&notes, "发布"), vec![0]);
        assert_eq!(filter_notes(&notes, "prompt"), vec![2]);
        assert_eq!(filter_notes(&notes, "工作"), vec![0, 2]);
        assert!(filter_notes(&notes, "不存在").is_empty());
    }

    #[test]
    fn collects_unique_tags_and_adds_case_insensitively() {
        let notes = vec![
            sample("1", "a", "", &["工作", "AI"]),
            sample("2", "b", "", &["ai", "生活"]),
        ];
        assert_eq!(
            all_tags(&notes),
            vec!["工作".to_owned(), "AI".to_owned(), "生活".to_owned()]
        );
        let mut tags = vec!["工作".to_owned()];
        assert!(!add_tag(&mut tags, "  工作 "));
        assert!(add_tag(&mut tags, " 新标签 "));
        assert_eq!(tags, vec!["工作".to_owned(), "新标签".to_owned()]);
        assert!(!add_tag(&mut tags, "   "));
    }

    #[test]
    fn add_and_delete_note_updates_active_and_dirty() {
        let mut state = NotesState::default();
        let id = state.add_note(10.0);
        assert_eq!(state.notes.len(), 1);
        assert_eq!(state.active_id.as_deref(), Some(id.as_str()));
        assert!(state.dirty);
        assert_eq!(state.edit_seq, 1);
        let second = state.add_note(11.0);
        assert_eq!(state.notes[0].id, second);
        state.delete_note(&second, 12.0);
        assert_eq!(state.notes.len(), 1);
        assert_eq!(state.active_id.as_deref(), Some(id.as_str()));
        state.delete_note(&id, 13.0);
        assert!(state.notes.is_empty());
        assert!(state.active_id.is_none());
    }

    #[test]
    fn note_ids_are_ten_base36_chars() {
        let id = new_note_id();
        assert_eq!(id.len(), 10);
        assert!(id.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_ne!(id, new_note_id());
    }

    #[test]
    fn cleanup_html_strips_tags_and_nbsp() {
        assert_eq!(
            cleanup_html("<p>hello&nbsp;<b>world</b></p> "),
            "hello world"
        );
        assert_eq!(cleanup_html("plain text"), "plain text");
        assert_eq!(cleanup_html("  a < b  "), "a < b");
    }

    #[test]
    fn datetime_includes_seconds_and_snippets_match_ts() {
        let text = format_datetime(1_700_000_000_000);
        assert_eq!(text.len(), 19, "格式应为 YYYY-MM-DD HH:mm:ss：{text}");
        assert_eq!(COMMON_SNIPPETS.len(), 4);
        assert_eq!(COMMON_SNIPPETS[0].0, "大师级");
        assert!(COMMON_SNIPPETS[3].1.starts_with("lowres, bad anatomy"));
    }

    #[test]
    fn formats_local_time() {
        let text = format_time(1_700_000_000_000);
        assert_eq!(text.len(), 16);
        assert_eq!(&text[4..5], "-");
        assert_eq!(&text[10..11], " ");
        assert_eq!(&text[13..14], ":");
    }
}
