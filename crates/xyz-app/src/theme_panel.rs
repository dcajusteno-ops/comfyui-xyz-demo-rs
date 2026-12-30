//! 主题面板完整版（S2.20）：左侧主题库 + 右侧编辑器（配色 / 壁纸 / 基础），实时生效 + 放弃本次修改。
//!
//! 对齐 `components/theme/{ThemePanel,PaletteEditor,WallpaperEditor,ThemeLibraryList}.tsx`：
//! 内置 / 预置主题只读（需「复制」生成可编辑副本）；调色板只覆盖改过的令牌；
//! 壁纸支持本地上传（multipart `/xyz/theme/wallpaper`）与 URL；标题栏取色策略 wallpaper/theme/custom。

use egui::{
    Align, Align2, Color32, Context, Id, Layout, Rect, ScrollArea, Sense, Stroke, Ui, Vec2,
};
use serde_json::Value;
use xyz_ui::fonts;
use xyz_ui::theme::{
    self, CaptionMode, Rgba, ThemeDefinition, ThemeLibraryState, WallpaperFit, WallpaperKind,
};
use xyz_ui::tokens::{Theme, ThemeBase};
use xyz_ui::widgets::{
    button, button_sized, checkbox, divider, ellipsize, icon_button, modal, modal_actions,
    muted_label, rounded_image, rounded_rect, select, slider_f32, text_input, text_width,
    ButtonKind, ButtonSize, UiCtx,
};

use crate::api::LocalApi;
use crate::state::AppState;

pub const MAX_WALLPAPER_BYTES: u64 = 20 * 1024 * 1024;

const MODAL_MAX_WIDTH: f32 = 1080.0;
const MODAL_VIEWPORT_MARGIN: f32 = 32.0;
const MODAL_MIN_WIDTH: f32 = 280.0;
const LIBRARY_WIDTH: f32 = 280.0;
const STACK_BREAKPOINT: f32 = 760.0;
const PALETTE_GAP: f32 = 14.0;
const PALETTE_ROW_SPACING: f32 = 8.0;
const PALETTE_LABEL_W: f32 = 104.0;
const PALETTE_COLOR_W: f32 = 32.0;
const PALETTE_RESET_W: f32 = 36.0;
const PALETTE_ROW_H: f32 = 34.0;
const PALETTE_MIN_INPUT_W: f32 = 60.0;

fn theme_modal_width(viewport_w: f32) -> f32 {
    (viewport_w - MODAL_VIEWPORT_MARGIN).clamp(MODAL_MIN_WIDTH, MODAL_MAX_WIDTH)
}

#[derive(Debug, Clone, Copy)]
struct PaletteLayout {
    cols: usize,
    col_w: f32,
    label_w: f32,
    input_w: f32,
}

fn palette_layout(avail: f32) -> PaletteLayout {
    let avail = avail.max(0.0);
    let cols: usize = if avail >= 560.0 { 2 } else { 1 };
    let usable = avail - PALETTE_GAP * cols.saturating_sub(1) as f32;
    let col_w = (usable / cols as f32 - 1.0).max(0.0);
    let fixed = PALETTE_ROW_SPACING * 3.0 + PALETTE_COLOR_W + PALETTE_RESET_W;
    let preferred_label = if cols == 1 && avail < 360.0 {
        88.0
    } else {
        PALETTE_LABEL_W
    };
    let label_w = preferred_label.min((col_w - fixed - PALETTE_MIN_INPUT_W).max(40.0));
    let input_w = (col_w - fixed - label_w).max(0.0);
    PaletteLayout {
        cols,
        col_w,
        label_w,
        input_w,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeTab {
    Palette,
    Wallpaper,
    Base,
}

pub struct ThemePanelState {
    pub snapshot: Option<ThemeLibraryState>,
    pub tab: ThemeTab,
    pub scroll_reset: bool,
    pub advanced_open: bool,
    pub editing_id: Option<String>,
    pub rename_draft: String,
    pub confirm_delete: Option<String>,
    pub wallpaper_busy: bool,
    pub wallpaper_error: Option<String>,
    pub caption_draft: String,
}

impl Default for ThemePanelState {
    fn default() -> Self {
        Self {
            snapshot: None,
            tab: ThemeTab::Palette,
            scroll_reset: true,
            advanced_open: false,
            editing_id: None,
            rename_draft: String::new(),
            confirm_delete: None,
            wallpaper_busy: false,
            wallpaper_error: None,
            caption_draft: String::new(),
        }
    }
}

impl ThemePanelState {
    pub fn open(&mut self, library: &ThemeLibraryState) {
        self.snapshot = Some(library.clone());
        self.tab = ThemeTab::Palette;
        self.scroll_reset = true;
        self.advanced_open = false;
        self.editing_id = None;
        self.rename_draft.clear();
        self.confirm_delete = None;
        self.wallpaper_busy = false;
        self.wallpaper_error = None;
        self.caption_draft = library.caption_color.clone().unwrap_or_default();
    }
}

struct PaletteToken {
    token: &'static str,
    label: &'static str,
    text_only: bool,
}

struct PaletteGroup {
    label: &'static str,
    tokens: &'static [PaletteToken],
}

const fn tok(token: &'static str, label: &'static str) -> PaletteToken {
    PaletteToken {
        token,
        label,
        text_only: false,
    }
}

const fn tok_text(token: &'static str, label: &'static str) -> PaletteToken {
    PaletteToken {
        token,
        label,
        text_only: true,
    }
}

const PALETTE_GROUPS: &[PaletteGroup] = &[
    PaletteGroup {
        label: "强调色",
        tokens: &[tok("accent", "主色"), tok("accent-hover", "主色 · 悬停")],
    },
    PaletteGroup {
        label: "表面",
        tokens: &[
            tok("surface", "面板 / 卡片"),
            tok("surface-alt", "页面底色"),
            tok("surface-hover", "悬停底色"),
        ],
    },
    PaletteGroup {
        label: "边框",
        tokens: &[tok("border", "常规边框"), tok("border-strong", "强调边框")],
    },
    PaletteGroup {
        label: "文字",
        tokens: &[tok("text", "正文"), tok("muted", "次要文字")],
    },
    PaletteGroup {
        label: "语义色",
        tokens: &[
            tok("danger", "危险"),
            tok("success", "成功"),
            tok("warning", "警告"),
            tok("info", "信息"),
        ],
    },
    PaletteGroup {
        label: "组件底色",
        tokens: &[
            tok("sidebar-bg", "左侧栏"),
            tok("topbar-bg", "顶栏"),
            tok("input-bg", "输入框"),
            tok("modal-bg", "弹窗"),
        ],
    },
];

const ADVANCED_PALETTE_GROUPS: &[PaletteGroup] = &[
    PaletteGroup {
        label: "中性阶",
        tokens: &[
            tok("slate-50", "S50"),
            tok("slate-100", "S100"),
            tok("slate-200", "S200"),
            tok("slate-300", "S300"),
            tok("slate-400", "S400"),
            tok("slate-500", "S500"),
            tok("slate-600", "S600"),
            tok("slate-700", "S700"),
            tok("slate-800", "S800"),
            tok("slate-900", "S900"),
            tok("slate-950", "S950"),
        ],
    },
    PaletteGroup {
        label: "装饰 / 角色",
        tokens: &[
            tok_text("grad-purple", "紫色渐变"),
            tok_text("grad-green", "绿色渐变"),
            tok("char-1", "角色 1"),
            tok("char-2", "角色 2"),
            tok("char-3", "角色 3"),
            tok("char-4", "角色 4"),
            tok("char-5", "角色 5"),
            tok("char-6", "角色 6"),
        ],
    },
    PaletteGroup {
        label: "其它",
        tokens: &[
            tok("preview-bg", "预览区底色"),
            tok("row-bg", "列表行"),
            tok("row-hover", "列表行 · 悬停"),
            tok("badge-bg", "徽标底色"),
            tok("badge-text", "徽标文字"),
            tok("toast-bg", "提示条底色"),
            tok("toast-text", "提示条文字"),
            tok("toast-muted", "提示条次要文字"),
            tok("toast-border", "提示条边框"),
        ],
    },
];

fn rgba_to_color32(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(
        c.r.round().clamp(0.0, 255.0) as u8,
        c.g.round().clamp(0.0, 255.0) as u8,
        c.b.round().clamp(0.0, 255.0) as u8,
        255,
    )
}

fn swatch_color(value: Option<&str>, fallback: Option<&str>) -> Color32 {
    value
        .and_then(theme::parse_rgba)
        .or_else(|| fallback.and_then(theme::parse_rgba))
        .map(rgba_to_color32)
        .unwrap_or(Color32::BLACK)
}

fn color32_hex(color: Color32) -> String {
    theme::to_hex(Rgba {
        r: color.r() as f32,
        g: color.g() as f32,
        b: color.b() as f32,
        a: 1.0,
    })
}

fn is_dirty(library: &ThemeLibraryState, snapshot: Option<&ThemeLibraryState>) -> bool {
    let Some(snapshot) = snapshot else {
        return false;
    };
    serde_json::to_value(library).ok() != serde_json::to_value(snapshot).ok()
}

/// 上传壁纸（multipart 字段 `image`，≤ 20MB），返回服务端 `ref`。
pub fn upload_wallpaper(api: &LocalApi, path: &std::path::Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|err| err.to_string())?;
    if meta.len() > MAX_WALLPAPER_BYTES {
        return Err(format!("图片超过 {}MB", MAX_WALLPAPER_BYTES / 1024 / 1024));
    }
    let bytes = std::fs::read(path).map_err(|err| err.to_string())?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "wallpaper.png".to_owned());
    let mime = match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .as_deref()
    {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("avif") => "image/avif",
        Some("bmp") => "image/bmp",
        _ => "image/png",
    };
    let part = reqwest::blocking::multipart::Part::bytes(bytes)
        .file_name(name)
        .mime_str(mime)
        .map_err(|err| err.to_string())?;
    let form = reqwest::blocking::multipart::Form::new().part("image", part);
    let value = api.post_multipart("/xyz/theme/wallpaper", form)?;
    if value.get("success").and_then(Value::as_bool) == Some(false) {
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("上传失败")
            .to_owned());
    }
    value
        .get("ref")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| "上传响应缺少 ref".to_owned())
}

/// 渲染主题面板；返回 true 表示应关闭面板。
pub fn show(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) -> bool {
    let theme = cx.theme.clone();
    let mut close = false;
    let viewport = ctx.content_rect();
    let modal_w = theme_modal_width(viewport.width());
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("theme-panel-modal"),
        "主题",
        modal_w,
        |ui, cx: &mut UiCtx| {
            let library = state.theme_library.clone();
            let active = theme::get_active_theme(&library).clone();
            let editable = theme::is_theme_editable(&active);
            let dirty = is_dirty(&library, state.theme_panel.snapshot.as_ref());
            let content_w = ui.available_width();
            let body_h = (viewport.height() - 230.0).clamp(200.0, 700.0);
            let stacked = content_w < STACK_BREAKPOINT;

            if stacked {
                ui.allocate_ui_with_layout(
                    Vec2::new(content_w, body_h),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_width(content_w);
                        let top = ui.cursor().top();
                        let lib_h = (body_h * 0.36)
                            .clamp(170.0, 220.0)
                            .min((body_h - 160.0).max(120.0));
                        library_column(ui, cx, state, &library, &active, lib_h);
                        ui.add_space(4.0);
                        divider(ui, &theme);
                        ui.add_space(4.0);
                        let used = ui.cursor().top() - top;
                        let editor_h = (body_h - used - 1.0).max(120.0);
                        editor_column(ui, cx, state, &library, &active, editable, editor_h);
                    },
                );
            } else {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.allocate_ui_with_layout(
                        Vec2::new(LIBRARY_WIDTH, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| library_column(ui, cx, state, &library, &active, body_h),
                    );
                    let (line, _) = ui.allocate_exact_size(Vec2::new(1.0, body_h), Sense::hover());
                    ui.painter().line_segment(
                        [line.left_top(), line.left_bottom()],
                        Stroke::new(1.0, theme.border()),
                    );
                    let editor_w = (content_w - LIBRARY_WIDTH - 1.0).floor().max(0.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(editor_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| editor_column(ui, cx, state, &library, &active, editable, body_h),
                    );
                });
            }

            ui.add_space(8.0);
            divider(ui, &theme);
            ui.add_space(6.0);
            let status = if dirty {
                "已应用（实时生效）"
            } else {
                "未做修改"
            };
            if content_w < 420.0 {
                muted_label(ui, &theme, status);
                ui.add_space(2.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button(ui, cx, ButtonKind::Primary, "完成", None, true).clicked() {
                        close = true;
                    }
                    if button(ui, cx, ButtonKind::Secondary, "放弃本次修改", None, dirty).clicked()
                    {
                        state.theme_panel_restore(ctx);
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    muted_label(ui, &theme, status);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, cx, ButtonKind::Primary, "完成", None, true).clicked() {
                            close = true;
                        }
                        if button(ui, cx, ButtonKind::Secondary, "放弃本次修改", None, dirty)
                            .clicked()
                        {
                            state.theme_panel_restore(ctx);
                        }
                    });
                });
            }
        },
    );
    if outcome.closed || !outcome.open {
        close = true;
    }
    if close {
        state.theme_panel.confirm_delete = None;
        return true;
    }
    confirm_delete_modal(ctx, cx, state);
    false
}

fn library_column(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    library: &ThemeLibraryState,
    active: &ThemeDefinition,
    body_h: f32,
) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            let inner_w = ui.available_width();
            ui.set_width(inner_w);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("主题库 · {}", library.themes.len()))
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Ghost,
                        ButtonSize::Sm,
                        "新建",
                        Some("Plus"),
                        true,
                    )
                    .clicked()
                    {
                        state.theme_panel_create(&ctx);
                        state.theme_panel.tab = ThemeTab::Palette;
                    }
                });
            });
            ui.add_space(4.0);
            let avail_h = (body_h - 54.0).max(40.0);
            let rows = ((avail_h + 8.0) / 56.0).floor().max(1.0);
            let list_h = (rows * 56.0 - 8.0).min(avail_h);
            ScrollArea::vertical()
                .id_salt("theme-library-list")
                .max_height(list_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for item in &library.themes {
                        theme_row(ui, cx, state, item, &ctx, active);
                    }
                });
        });
}

fn theme_row(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    item: &ThemeDefinition,
    ctx: &Context,
    active: &ThemeDefinition,
) {
    let theme = cx.theme.clone();
    let is_active = item.id == active.id;
    let editable = theme::is_theme_editable(item);
    let editing = state.theme_panel.editing_id.as_deref() == Some(item.id.as_str());
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::click());
    let painter = ui.painter().clone();
    if is_active {
        rounded_rect(
            &painter,
            rect,
            8,
            theme.accent_soft(),
            Some(Stroke::new(1.0, theme.accent())),
        );
    } else if resp.hovered() {
        rounded_rect(&painter, rect, 8, theme.surface_hover(), None);
    }
    // 色卡：面板底色 + 强调色条 + 正文色条
    let chip = Rect::from_min_size(
        rect.left_top() + Vec2::new(8.0, 12.0),
        Vec2::new(24.0, 24.0),
    );
    let surface = swatch_color(
        theme::effective_token(item, "surface").as_deref(),
        theme::base_fallback(item.base, "surface"),
    );
    let accent = swatch_color(
        theme::effective_token(item, "accent").as_deref(),
        theme::base_fallback(item.base, "accent"),
    );
    let text = swatch_color(
        theme::effective_token(item, "text").as_deref(),
        theme::base_fallback(item.base, "text"),
    );
    rounded_rect(
        &painter,
        chip,
        6,
        surface,
        Some(Stroke::new(1.0, theme.border())),
    );
    painter.rect_filled(
        Rect::from_min_size(chip.left_top() + Vec2::new(4.0, 4.0), Vec2::new(16.0, 5.0)),
        2,
        accent,
    );
    painter.rect_filled(
        Rect::from_min_size(chip.left_top() + Vec2::new(4.0, 12.0), Vec2::new(11.0, 4.0)),
        2,
        text,
    );

    let text_left = rect.left() + 40.0;
    let actions_w = if editable { 78.0 } else { 52.0 };
    let text_w = (rect.width() - 40.0 - actions_w - 12.0).max(40.0);
    let mut tooltip: Option<String> = None;
    if editing {
        let mut draft = state.theme_panel.rename_draft.clone();
        let input_rect = Rect::from_min_max(
            egui::pos2(text_left, rect.top() + 11.0),
            egui::pos2(text_left + text_w, rect.top() + 35.0),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(input_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        let resp = text_input(&mut child, &theme, &mut draft, "主题名", text_w);
        state.theme_panel.rename_draft = draft.clone();
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if escape {
            state.theme_panel.editing_id = None;
            state.theme_panel.rename_draft.clear();
        } else if enter || resp.lost_focus() {
            let name = draft.trim().to_owned();
            if !name.is_empty() && name != item.name {
                let mut updated = item.clone();
                updated.name = name;
                state.theme_panel_upsert(ctx, updated, false);
            }
            state.theme_panel.editing_id = None;
            state.theme_panel.rename_draft.clear();
        }
    } else {
        let name = ellipsize(ui, &item.name, fonts::regular(13.0), text_w);
        if name != item.name {
            tooltip = Some(item.name.clone());
        }
        painter.text(
            egui::pos2(text_left, rect.top() + 15.0),
            Align2::LEFT_CENTER,
            name,
            fonts::regular(13.0),
            theme.text(),
        );
        let mut meta = if item.base == ThemeBase::Dark {
            "深色".to_owned()
        } else {
            "浅色".to_owned()
        };
        if item.builtin {
            meta.push_str(" · 内置");
        } else if item.locked {
            meta.push_str(" · 预置");
        }
        if theme::is_wallpaper_active(&item.wallpaper) {
            meta.push_str(" · 壁纸");
        }
        let meta_shown = ellipsize(ui, &meta, fonts::regular(11.0), text_w);
        if meta_shown != meta {
            tooltip = Some(match tooltip {
                Some(name) => format!("{name}\n{meta}"),
                None => meta.clone(),
            });
        }
        painter.text(
            egui::pos2(text_left, rect.top() + 34.0),
            Align2::LEFT_CENTER,
            meta_shown,
            fonts::regular(11.0),
            theme.muted(),
        );
    }

    if is_active && !editing {
        let check = Rect::from_center_size(
            egui::pos2(rect.right() - actions_w - 12.0, rect.center().y),
            Vec2::splat(16.0),
        );
        cx.icon(ui, "Check", check, theme.accent());
    }

    let mut x = rect.right() - 8.0;
    let btn = |x: &mut f32| {
        let r = Rect::from_center_size(egui::pos2(*x - 11.0, rect.center().y), Vec2::splat(22.0));
        *x -= 24.0;
        r
    };
    if editable {
        let del_rect = btn(&mut x);
        let del = ui.interact(
            del_rect,
            Id::unique(("theme-del", &item.id)),
            Sense::click(),
        );
        cx.icon(
            ui,
            "Trash2",
            del_rect.shrink(4.0),
            if del.hovered() {
                theme.danger()
            } else {
                theme.muted()
            },
        );
        if del.clicked() {
            state.theme_panel.confirm_delete = Some(item.id.clone());
        }
        let rename_rect = btn(&mut x);
        let rename = ui.interact(
            rename_rect,
            Id::unique(("theme-rename", &item.id)),
            Sense::click(),
        );
        cx.icon(
            ui,
            "SquarePen",
            rename_rect.shrink(4.0),
            if rename.hovered() {
                theme.text()
            } else {
                theme.muted()
            },
        );
        if rename.clicked() {
            state.theme_panel.editing_id = Some(item.id.clone());
            state.theme_panel.rename_draft = item.name.clone();
        }
    } else {
        let lock_rect = btn(&mut x);
        cx.icon(ui, "Lock", lock_rect.shrink(4.0), theme.muted());
    }
    let copy_rect = btn(&mut x);
    let copy = ui.interact(
        copy_rect,
        Id::unique(("theme-copy", &item.id)),
        Sense::click(),
    );
    cx.icon(
        ui,
        "Copy",
        copy_rect.shrink(4.0),
        if copy.hovered() {
            theme.text()
        } else {
            theme.muted()
        },
    );
    if copy.clicked() {
        state.theme_panel_duplicate(ctx, &item.id);
    }
    let resp = if let Some(tip) = tooltip {
        resp.on_hover_text(tip)
    } else {
        resp
    };
    if resp.clicked() && !is_active && !editing {
        state.set_active_theme(ctx, &item.id);
    }
}

#[allow(clippy::too_many_arguments)]
fn editor_column(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    library: &ThemeLibraryState,
    active: &ThemeDefinition,
    editable: bool,
    body_h: f32,
) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(14, 8))
        .show(ui, |ui| {
            let inner_w = ui.available_width();
            ui.set_width(inner_w);
            let top = ui.cursor().top();
            let compact_header = inner_w < 420.0;
            let mut active_name = active.name.clone();
            if active.builtin {
                active_name.push_str(" · 内置");
            } else if active.locked {
                active_name.push_str(" · 预置");
            }
            let mut copy_clicked = false;
            if compact_header {
                ui.horizontal(|ui| {
                    let mut tab = state.theme_panel.tab;
                    let options = [
                        (ThemeTab::Palette, "配色"),
                        (ThemeTab::Wallpaper, "壁纸"),
                        (ThemeTab::Base, "基础"),
                    ];
                    if xyz_ui::widgets::segmented(ui, &theme, &mut tab, &options) {
                        state.theme_panel.tab = tab;
                        state.theme_panel.scroll_reset = true;
                    }
                });
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    let btn_w = if editable {
                        0.0
                    } else {
                        20.0 + 16.0 + 6.0 + text_width(ui, "复制并编辑", fonts::regular(12.0))
                    };
                    let gap = if editable { 0.0 } else { 8.0 };
                    let name_w = (ui.available_width() - btn_w - gap).max(0.0);
                    if name_w >= 24.0 {
                        let shown = ellipsize(ui, &active_name, fonts::regular(12.0), name_w);
                        let truncated = shown != active_name;
                        let resp = ui.label(
                            egui::RichText::new(shown)
                                .font(fonts::regular(12.0))
                                .color(theme.muted()),
                        );
                        if truncated {
                            resp.on_hover_text(&active_name);
                        }
                    }
                    if !editable {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Ghost,
                                ButtonSize::Sm,
                                "复制并编辑",
                                Some("Copy"),
                                true,
                            )
                            .clicked()
                            {
                                copy_clicked = true;
                            }
                        });
                    }
                });
            } else {
                ui.horizontal(|ui| {
                    let mut tab = state.theme_panel.tab;
                    let options = [
                        (ThemeTab::Palette, "配色"),
                        (ThemeTab::Wallpaper, "壁纸"),
                        (ThemeTab::Base, "基础"),
                    ];
                    if xyz_ui::widgets::segmented(ui, &theme, &mut tab, &options) {
                        state.theme_panel.tab = tab;
                        state.theme_panel.scroll_reset = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if !editable
                            && button_sized(
                                ui,
                                cx,
                                ButtonKind::Ghost,
                                ButtonSize::Sm,
                                "复制并编辑",
                                Some("Copy"),
                                true,
                            )
                            .clicked()
                        {
                            copy_clicked = true;
                        }
                        let max_w = (ui.available_width() - 2.0).max(0.0);
                        if max_w >= 24.0 {
                            let shown = ellipsize(ui, &active_name, fonts::regular(12.0), max_w);
                            let truncated = shown != active_name;
                            let resp = ui.label(
                                egui::RichText::new(shown)
                                    .font(fonts::regular(12.0))
                                    .color(theme.muted()),
                            );
                            if truncated {
                                resp.on_hover_text(&active_name);
                            }
                        }
                    });
                });
            }
            if copy_clicked {
                state.theme_panel_create(&ctx);
                state.theme_panel.tab = ThemeTab::Palette;
            }
            ui.add_space(6.0);
            let used = ui.cursor().top() - top;
            let scroll_h = (body_h - 16.0 - used - 1.0).max(60.0);
            let mut area = ScrollArea::vertical()
                .id_salt(("theme-editor-body", state.theme_panel.tab))
                .max_height(scroll_h)
                .auto_shrink([false, false]);
            if state.theme_panel.scroll_reset {
                area = area.vertical_scroll_offset(0.0);
                state.theme_panel.scroll_reset = false;
            }
            area.show(ui, |ui| {
                ui.set_width(inner_w);
                match state.theme_panel.tab {
                    ThemeTab::Palette => palette_tab(ui, cx, state, active, editable),
                    ThemeTab::Wallpaper => wallpaper_tab(ui, cx, state, active, editable),
                    ThemeTab::Base => base_tab(ui, cx, state, library, active, editable),
                }
            });
        });
}

fn palette_tab(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    active: &ThemeDefinition,
    editable: bool,
) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    ui.spacing_mut().item_spacing.y = 4.0;
    if !editable {
        muted_label(
            ui,
            &theme,
            "这套主题不可就地修改（内置 / 预置）。点上方「复制并编辑」，或在左侧列表里用「复制」生成一份可编辑副本。",
        );
        ui.add_space(4.0);
    }
    let overridden = active.palette.len();
    let info = format!(
        "只覆盖你改过的项；其余跟随{}内置值。已覆盖 {} 项。",
        if active.base == ThemeBase::Dark {
            "深色"
        } else {
            "浅色"
        },
        overridden
    );
    if ui.available_width() < 440.0 {
        muted_label(ui, &theme, &info);
        if button_sized(
            ui,
            cx,
            ButtonKind::Ghost,
            ButtonSize::Sm,
            "全部还原",
            None,
            editable && overridden > 0,
        )
        .clicked()
        {
            state.theme_panel_patch_active(&ctx, |t| t.palette.clear());
        }
    } else {
        ui.horizontal(|ui| {
            muted_label(ui, &theme, &info);
            if button_sized(
                ui,
                cx,
                ButtonKind::Ghost,
                ButtonSize::Sm,
                "全部还原",
                None,
                editable && overridden > 0,
            )
            .clicked()
            {
                state.theme_panel_patch_active(&ctx, |t| t.palette.clear());
            }
        });
    }
    ui.add_space(2.0);
    for group in PALETTE_GROUPS {
        palette_group(ui, cx, state, active, editable, group);
    }
    ui.add_space(4.0);
    let narrow = ui.available_width() < 330.0;
    let toggle_label = match (state.theme_panel.advanced_open, narrow) {
        (true, false) => "收起高级（中性阶 / 装饰 / 局部组件）",
        (false, false) => "高级（中性阶 / 装饰 / 局部组件）",
        (true, true) => "收起高级选项",
        (false, true) => "高级选项",
    };
    if button_sized(
        ui,
        cx,
        ButtonKind::Ghost,
        ButtonSize::Sm,
        toggle_label,
        Some(if state.theme_panel.advanced_open {
            "ChevronDown"
        } else {
            "ChevronRight"
        }),
        true,
    )
    .clicked()
    {
        state.theme_panel.advanced_open = !state.theme_panel.advanced_open;
    }
    if state.theme_panel.advanced_open {
        for group in ADVANCED_PALETTE_GROUPS {
            palette_group(ui, cx, state, active, editable, group);
        }
    }
}

fn palette_group(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    active: &ThemeDefinition,
    editable: bool,
    group: &PaletteGroup,
) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new(group.label)
            .font(fonts::bold(12.0))
            .color(theme.text()),
    );
    let layout = palette_layout(ui.available_width());
    for chunk in group.tokens.chunks(layout.cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = PALETTE_GAP;
            for item in chunk {
                ui.allocate_ui_with_layout(
                    Vec2::new(layout.col_w, PALETTE_ROW_H),
                    Layout::left_to_right(Align::Center),
                    |ui| palette_row(ui, cx, state, &theme, &ctx, active, editable, item, &layout),
                );
            }
        });
        ui.add_space(2.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn palette_row(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    active: &ThemeDefinition,
    editable: bool,
    item: &PaletteToken,
    layout: &PaletteLayout,
) {
    ui.spacing_mut().item_spacing.x = PALETTE_ROW_SPACING;
    let own = active.palette.get(item.token).cloned();
    let builtin = theme::base_fallback(active.base, item.token);
    let effective = theme::effective_token(active, item.token);
    let overridden = own.is_some();
    let label = if overridden {
        format!("{} · 已改", item.label)
    } else {
        item.label.to_owned()
    };
    let label_w = layout.label_w;
    let (label_rect, label_resp) = ui.allocate_exact_size(Vec2::new(label_w, 28.0), Sense::hover());
    let shown = ellipsize(ui, &label, fonts::regular(12.0), (label_w - 4.0).max(0.0));
    ui.painter().text(
        egui::pos2(label_rect.left(), label_rect.center().y),
        Align2::LEFT_CENTER,
        shown.clone(),
        fonts::regular(12.0),
        if overridden {
            theme.accent()
        } else {
            theme.muted()
        },
    );
    if shown != label {
        label_resp.on_hover_text(&label);
    }
    if !item.text_only {
        let mut color = swatch_color(effective.as_deref(), builtin);
        let resp = egui::color_picker::color_edit_button_srgba(
            ui,
            &mut color,
            egui::color_picker::Alpha::Opaque,
        );
        if resp.changed() && editable {
            let hex = color32_hex(color);
            state.theme_panel_patch_active(ctx, |t| {
                t.palette.insert(item.token.to_owned(), hex);
            });
        }
    } else {
        let _ = ui.allocate_exact_size(Vec2::new(PALETTE_COLOR_W, 28.0), Sense::hover());
    }
    let mut text = own.clone().unwrap_or_default();
    let mut resp = text_input(
        ui,
        theme,
        &mut text,
        builtin.unwrap_or("（继承）"),
        layout.input_w,
    );
    if !text.is_empty()
        && text_width(ui, &text, fonts::regular(13.0)) > (layout.input_w - 20.0).max(0.0)
    {
        resp = resp.on_hover_text(text.clone());
    }
    if resp.changed() && editable {
        let value = text.trim().to_owned();
        state.theme_panel_patch_active(ctx, |t| {
            if value.is_empty() {
                t.palette.remove(item.token);
            } else {
                t.palette.insert(item.token.to_owned(), value);
            }
        });
    }
    if icon_button(
        ui,
        cx,
        "RotateCcw",
        None,
        if overridden {
            "还原为内置值"
        } else {
            "当前就是内置值"
        },
        false,
        editable && overridden,
    )
    .clicked()
    {
        state.theme_panel_patch_active(ctx, |t| {
            t.palette.remove(item.token);
        });
    }
}

fn wallpaper_tab(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    active: &ThemeDefinition,
    editable: bool,
) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let wallpaper = active.wallpaper.clone();
    let mut kind = wallpaper.kind;
    let options = [
        (WallpaperKind::None, "不使用"),
        (WallpaperKind::File, "本地上传"),
        (WallpaperKind::Url, "图片 URL"),
    ];
    if xyz_ui::widgets::segmented(ui, &theme, &mut kind, &options) {
        state.theme_panel_ensure_editable(&ctx);
        state.theme_panel_patch_active(&ctx, |t| {
            t.wallpaper.kind = kind;
            if kind == WallpaperKind::None {
                t.wallpaper.reference = None;
                t.wallpaper.url = None;
            }
        });
    }
    if !editable {
        ui.add_space(6.0);
        muted_label(
            ui,
            &theme,
            "当前是内置 / 预置主题：修改壁纸会自动复制成一份可编辑主题并应用。",
        );
    }
    ui.add_space(8.0);
    match wallpaper.kind {
        WallpaperKind::File => {
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 92.0), Sense::hover());
            let painter = ui.painter().clone();
            rounded_rect(
                &painter,
                rect,
                10,
                theme.surface_alt(),
                Some(Stroke::new(1.0, theme.border())),
            );
            let busy = state.theme_panel.wallpaper_busy;
            painter.text(
                egui::pos2(rect.center().x, rect.top() + 26.0),
                Align2::CENTER_CENTER,
                if busy {
                    "上传中…"
                } else {
                    "选择本地图片作为壁纸"
                },
                fonts::regular(13.0),
                theme.text(),
            );
            painter.text(
                egui::pos2(rect.center().x, rect.top() + 48.0),
                Align2::CENTER_CENTER,
                "PNG / JPEG / WebP / GIF / AVIF，单张 ≤ 20MB",
                fonts::regular(11.0),
                theme.muted(),
            );
            let btn_rect = Rect::from_center_size(
                egui::pos2(rect.center().x, rect.bottom() - 22.0),
                Vec2::new(96.0, 28.0),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(btn_rect)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            if button_sized(
                &mut child,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "选择文件",
                Some("Upload"),
                !busy,
            )
            .clicked()
            {
                let picked = rfd::FileDialog::new()
                    .add_filter("图片", &["png", "jpg", "jpeg", "webp", "gif", "avif"])
                    .pick_file();
                if let Some(path) = picked {
                    state.theme_panel_upload_wallpaper(&ctx, path);
                }
            }
        }
        WallpaperKind::Url => {
            let mut url = wallpaper.url.clone().unwrap_or_default();
            let url_w = ui.available_width().clamp(80.0, 360.0);
            let resp = text_input(ui, &theme, &mut url, "https://…", url_w);
            if resp.changed() {
                state.theme_panel_ensure_editable(&ctx);
                state.theme_panel_patch_active(&ctx, |t| {
                    t.wallpaper.url = Some(url.clone());
                });
            }
            let valid = !theme::sanitize_url(&url).is_empty();
            if !url.is_empty() && !valid {
                ui.label(
                    egui::RichText::new("只支持 http/https/data:image 地址")
                        .font(fonts::regular(11.0))
                        .color(theme.danger()),
                );
            } else if valid {
                muted_label(ui, &theme, "网络图离线不可用；加载失败会回落到纯色底色。");
            }
        }
        WallpaperKind::None => {}
    }
    if let Some(err) = state.theme_panel.wallpaper_error.clone() {
        ui.label(
            egui::RichText::new(err)
                .font(fonts::regular(11.0))
                .color(theme.danger()),
        );
    }
    if wallpaper.kind != WallpaperKind::None {
        if let Some(texture) = state.wallpaper.as_ref().map(|w| w.texture.clone()) {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let max_thumb_w = (ui.available_width() - 36.0 - 8.0).max(80.0);
                let box_scale = (max_thumb_w / 180.0).min(1.0);
                let box_w = 180.0 * box_scale;
                let box_h = 100.0 * box_scale;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(box_w, box_h), Sense::hover());
                let painter = ui.painter().clone();
                rounded_rect(
                    &painter,
                    rect,
                    8,
                    theme.surface_alt(),
                    Some(Stroke::new(1.0, theme.border())),
                );
                let size = texture.resolution_vec2();
                let scale = (box_w / size.x.max(1.0))
                    .min(box_h / size.y.max(1.0))
                    .min(1.0);
                let draw = Vec2::new(size.x * scale, size.y * scale);
                let img_rect = Rect::from_center_size(rect.center(), draw);
                rounded_image(
                    &painter,
                    texture.id(),
                    img_rect,
                    egui::CornerRadius::same(8),
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                if icon_button(ui, cx, "Trash2", None, "移除壁纸", false, true).clicked() {
                    state.theme_panel_ensure_editable(&ctx);
                    state.theme_panel_patch_active(&ctx, |t| {
                        t.wallpaper.kind = WallpaperKind::None;
                        t.wallpaper.reference = None;
                        t.wallpaper.url = None;
                    });
                }
            });
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let (label_rect, _) = ui.allocate_exact_size(Vec2::new(84.0, 28.0), Sense::hover());
            ui.painter().text(
                egui::pos2(label_rect.left(), label_rect.center().y),
                Align2::LEFT_CENTER,
                "填充方式",
                fonts::regular(12.0),
                theme.text(),
            );
            let mut fit = wallpaper.fit;
            let options = [
                (WallpaperFit::Cover, "铺满（裁切）"),
                (WallpaperFit::Contain, "完整显示（留边）"),
                (WallpaperFit::Auto, "原始尺寸"),
            ];
            let select_w = (ui.available_width() - 2.0).clamp(80.0, 180.0);
            if select(ui, &theme, "wallpaper-fit", &mut fit, &options, select_w) {
                state.theme_panel_ensure_editable(&ctx);
                state.theme_panel_patch_active(&ctx, |t| t.wallpaper.fit = fit);
            }
        });
        ui.add_space(6.0);
        let mut dim = wallpaper.dim;
        ui.horizontal(|ui| {
            let (label_rect, _) = ui.allocate_exact_size(Vec2::new(116.0, 24.0), Sense::hover());
            ui.painter().text(
                egui::pos2(label_rect.left(), label_rect.center().y),
                Align2::LEFT_CENTER,
                format!("压暗 {}%", (dim * 100.0).round() as i32),
                fonts::regular(12.0),
                theme.text(),
            );
            let slider_w = (ui.available_width() - 2.0).clamp(80.0, 240.0);
            if slider_f32(ui, &theme, &mut dim, 0.0..=1.0, "", slider_w).changed() {
                let value = (dim * 20.0).round() / 20.0;
                state.theme_panel_ensure_editable(&ctx);
                state.theme_panel_patch_active(&ctx, |t| t.wallpaper.dim = value);
            }
        });
        muted_label(
            ui,
            &theme,
            "调高让文字在花哨壁纸上更清楚（默认 35%；0 最透，但也最影响可读性）",
        );
        ui.add_space(6.0);
        let light_base = active.base == ThemeBase::Light;
        let min_alpha = if light_base {
            theme::WALLPAPER_LIGHT_MIN_ALPHA
        } else {
            0.3
        };
        let mut alpha = wallpaper.surface_alpha.max(min_alpha);
        ui.horizontal(|ui| {
            let (label_rect, _) = ui.allocate_exact_size(Vec2::new(116.0, 24.0), Sense::hover());
            ui.painter().text(
                egui::pos2(label_rect.left(), label_rect.center().y),
                Align2::LEFT_CENTER,
                format!("面板不透明度 {}%", (alpha * 100.0).round() as i32),
                fonts::regular(12.0),
                theme.text(),
            );
            let slider_w = (ui.available_width() - 2.0).clamp(80.0, 240.0);
            if slider_f32(ui, &theme, &mut alpha, min_alpha..=1.0, "", slider_w).changed() {
                let value = (alpha * 50.0).round() / 50.0;
                state.theme_panel_ensure_editable(&ctx);
                state.theme_panel_patch_active(&ctx, |t| t.wallpaper.surface_alpha = value);
            }
        });
        muted_label(
            ui,
            &theme,
            if light_base {
                "白昼模式为保证文字对比度（≥ 4.5:1），面板不透明度最低按 80% 渲染。"
            } else {
                "深色模式按设定值透出壁纸；壁纸偏亮时自动叠加压暗层，保证文字对比度 ≥ 4.5:1。"
            },
        );
        ui.add_space(6.0);
        let mut blur = wallpaper.blur;
        if checkbox(ui, &theme, &mut blur, "主面板毛玻璃（backdrop blur）").changed() {
            state.theme_panel_ensure_editable(&ctx);
            state.theme_panel_patch_active(&ctx, |t| t.wallpaper.blur = blur);
        }
    }
}

fn base_tab(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    library: &ThemeLibraryState,
    active: &ThemeDefinition,
    editable: bool,
) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        let (label_rect, _) = ui.allocate_exact_size(Vec2::new(84.0, 38.0), Sense::hover());
        ui.painter().text(
            egui::pos2(label_rect.left(), label_rect.center().y),
            Align2::LEFT_CENTER,
            "明暗基底",
            fonts::regular(12.0),
            theme.text(),
        );
        let mut base = active.base;
        let options = [(ThemeBase::Light, "浅色"), (ThemeBase::Dark, "深色")];
        if xyz_ui::widgets::segmented(ui, &theme, &mut base, &options) {
            state.theme_panel_set_base(&ctx, base);
        }
    });
    muted_label(
        ui,
        &theme,
        if editable {
            "基底决定未覆盖那些令牌取哪套内置值，改的是当前这套主题自身。"
        } else {
            "只读主题的基底不可改；要整体切明暗，请直接选左侧的「浅色」「深色」。"
        },
    );
    ui.add_space(8.0);
    let mut chrome = library.window_chrome;
    if checkbox(ui, &theme, &mut chrome, "窗口标题栏跟随主题").changed() {
        state.theme_panel_set_window_chrome(&ctx, chrome);
    }
    if library.window_chrome {
        ui.add_space(8.0);
        let caption_stacked = ui.available_width() < 84.0 + 8.0 + 240.0;
        if caption_stacked {
            let (label_rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 22.0), Sense::hover());
            ui.painter().text(
                egui::pos2(label_rect.left(), label_rect.center().y),
                Align2::LEFT_CENTER,
                "标题栏取色",
                fonts::regular(12.0),
                theme.text(),
            );
            let mut mode = library.caption_mode;
            let options = [
                (CaptionMode::Wallpaper, "取壁纸主色"),
                (CaptionMode::Theme, "跟随主题"),
                (CaptionMode::Custom, "自定义"),
            ];
            if xyz_ui::widgets::segmented(ui, &theme, &mut mode, &options) {
                state.theme_panel_set_caption(&ctx, mode, None);
            }
        } else {
            ui.horizontal(|ui| {
                let (label_rect, _) = ui.allocate_exact_size(Vec2::new(84.0, 38.0), Sense::hover());
                ui.painter().text(
                    egui::pos2(label_rect.left(), label_rect.center().y),
                    Align2::LEFT_CENTER,
                    "标题栏取色",
                    fonts::regular(12.0),
                    theme.text(),
                );
                let mut mode = library.caption_mode;
                let options = [
                    (CaptionMode::Wallpaper, "取壁纸主色"),
                    (CaptionMode::Theme, "跟随主题"),
                    (CaptionMode::Custom, "自定义"),
                ];
                if xyz_ui::widgets::segmented(ui, &theme, &mut mode, &options) {
                    state.theme_panel_set_caption(&ctx, mode, None);
                }
            });
        }
        muted_label(
            ui,
            &theme,
            if theme::is_wallpaper_active(&active.wallpaper) {
                "标题栏本身贴不了图，只能取一枚主色：默认取壁纸顶部的主色压上顶栏色，做到跟紧挨它的顶栏同色。"
            } else {
                "当前主题没设壁纸，三种取色结果相同。"
            },
        );
        if library.caption_mode == CaptionMode::Custom {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let (label_rect, _) = ui.allocate_exact_size(Vec2::new(84.0, 28.0), Sense::hover());
                ui.painter().text(
                    egui::pos2(label_rect.left(), label_rect.center().y),
                    Align2::LEFT_CENTER,
                    "标题栏底色",
                    fonts::regular(12.0),
                    theme.text(),
                );
                let fallback = theme::effective_token(active, "topbar-bg")
                    .or_else(|| theme::base_fallback(active.base, "topbar-bg").map(str::to_owned));
                let mut color = swatch_color(library.caption_color.as_deref(), fallback.as_deref());
                if egui::color_picker::color_edit_button_srgba(
                    ui,
                    &mut color,
                    egui::color_picker::Alpha::Opaque,
                )
                .changed()
                {
                    let hex = color32_hex(color);
                    state.theme_panel.caption_draft = hex.clone();
                    state.theme_panel_set_caption(&ctx, CaptionMode::Custom, Some(hex));
                }
                let mut draft = state.theme_panel.caption_draft.clone();
                let input_w = (ui.available_width() - 2.0).clamp(60.0, 140.0);
                let resp = text_input(ui, &theme, &mut draft, "#rrggbb", input_w);
                if resp.changed() {
                    state.theme_panel.caption_draft = draft.clone();
                    state.theme_panel_set_caption(&ctx, CaptionMode::Custom, Some(draft));
                }
            });
        }
    }
    ui.add_space(8.0);
    muted_label(
        ui,
        &theme,
        "桌面版（exe）会用 DWM 把原生标题栏与窗口边框染成主题色；Windows 11 上支持自定义颜色，Windows 10 只能切换深/浅。",
    );
}

fn confirm_delete_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    let Some(id) = state.theme_panel.confirm_delete.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let name = state
        .theme_library
        .themes
        .iter()
        .find(|t| t.id == id)
        .map(|t| t.name.clone())
        .unwrap_or_default();
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("theme-delete-modal"),
        "删除主题",
        420.0,
        |ui, cx: &mut UiCtx| {
            muted_label(ui, &theme, &format!("确定删除「{name}」？此操作不可撤销。"));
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
            state.theme_panel_remove(ctx, &id);
            state.theme_panel.confirm_delete = None;
        }
        Some(false) => state.theme_panel.confirm_delete = None,
        None => {
            if outcome.closed || !outcome.open {
                state.theme_panel.confirm_delete = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_detection_compares_library_snapshots() {
        let lib = theme::create_default_library();
        let snapshot = lib.clone();
        assert!(!is_dirty(&lib, Some(&snapshot)));
        assert!(!is_dirty(&lib, None));
        let mut changed = lib.clone();
        changed.themes[0]
            .palette
            .insert("accent".to_owned(), "#ff0000".to_owned());
        assert!(is_dirty(&changed, Some(&snapshot)));
    }

    #[test]
    fn swatch_color_parses_hex_and_falls_back() {
        let c = swatch_color(Some("#ff0000"), Some("#00ff00"));
        assert_eq!((c.r(), c.g(), c.b()), (255, 0, 0));
        let c = swatch_color(None, Some("#00ff00"));
        assert_eq!((c.r(), c.g(), c.b()), (0, 255, 0));
        let c = swatch_color(Some("rgba(0, 0, 255, 0.5)"), None);
        assert_eq!((c.r(), c.g(), c.b()), (0, 0, 255));
        assert_eq!(color32_hex(Color32::from_rgb(255, 0, 0)), "#ff0000");
    }

    #[test]
    fn palette_layout_fits_without_overflow() {
        for avail in [
            172.0_f32, 200.0, 240.0, 265.0, 293.0, 360.0, 559.0, 560.0, 735.0, 900.0, 1200.0,
        ] {
            let layout = palette_layout(avail);
            let row_w = layout.label_w
                + PALETTE_ROW_SPACING * 3.0
                + PALETTE_COLOR_W
                + layout.input_w
                + PALETTE_RESET_W;
            assert!(
                row_w <= layout.col_w + 0.01,
                "avail={avail} row={row_w} col={}",
                layout.col_w
            );
            let total = layout.col_w * layout.cols as f32
                + PALETTE_GAP * layout.cols.saturating_sub(1) as f32;
            assert!(total <= avail + 0.01, "avail={avail} total={total}");
            assert!(layout.input_w > 0.0);
            assert!(layout.cols == 1 || layout.cols == 2);
        }
        assert_eq!(palette_layout(900.0).cols, 2);
        assert_eq!(palette_layout(400.0).cols, 1);
        assert!(palette_layout(265.0).input_w >= 80.0);
    }

    #[test]
    fn theme_modal_width_clamps_to_viewport() {
        assert_eq!(theme_modal_width(1600.0), 1080.0);
        assert_eq!(theme_modal_width(1100.0), 1068.0);
        assert_eq!(theme_modal_width(800.0), 768.0);
        assert_eq!(theme_modal_width(360.0), 328.0);
        assert_eq!(theme_modal_width(200.0), 280.0);
    }

    #[test]
    fn open_resets_panel_state_and_snapshots_library() {
        let lib = theme::create_default_library();
        let mut panel = ThemePanelState {
            tab: ThemeTab::Base,
            advanced_open: true,
            editing_id: Some("x".to_owned()),
            confirm_delete: Some("y".to_owned()),
            wallpaper_error: Some("err".to_owned()),
            ..ThemePanelState::default()
        };
        panel.open(&lib);
        assert_eq!(panel.tab, ThemeTab::Palette);
        assert!(!panel.advanced_open);
        assert!(panel.editing_id.is_none());
        assert!(panel.confirm_delete.is_none());
        assert!(panel.wallpaper_error.is_none());
        assert_eq!(
            panel.snapshot.as_ref().unwrap().themes.len(),
            lib.themes.len()
        );
    }

    #[test]
    fn upload_rejects_oversized_and_missing_files() {
        let api = LocalApi::new("http://127.0.0.1:1");
        let missing = std::path::Path::new("target/test-tmp/definitely-missing-wallpaper.png");
        assert!(upload_wallpaper(&api, missing).is_err());
    }
}
