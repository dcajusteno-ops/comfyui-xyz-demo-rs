//! NoobAI 浮层：词库字典抽屉 / 生图设置弹窗 / LoRA 选择器 / 结果灯箱。

use egui::{
    Align, Align2, Color32, Context, CornerRadius, Id, Layout, Order, Rect, Sense, Stroke, Ui, Vec2,
};
use serde_json::{json, Value};
use xyz_core::noobai::state::normalize_noobai_resolution;
use xyz_core::resolution::ResolutionParams;
use xyz_core::workflow::BaseGenerationParams;
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, button_sized_w, checkbox, ellipsize, field, modal, modal_actions,
    rounded_image, rounded_rect, select, text_input, text_width, ButtonKind, ButtonSize, ToastKind,
    UiCtx,
};

use crate::screens::resolution_selector;

use super::{
    level_label, option_level, option_tags, option_zh, spawn_gen_loras, spawn_post, AppState,
    LEVELS,
};

pub fn cover_uv(image: Vec2, rect: Vec2) -> (f32, f32, f32, f32) {
    if image.x <= 0.0 || image.y <= 0.0 || rect.x <= 0.0 || rect.y <= 0.0 {
        return (0.0, 0.0, 1.0, 1.0);
    }
    let img_aspect = image.x / image.y;
    let rect_aspect = rect.x / rect.y;
    if img_aspect > rect_aspect {
        let frac = (rect_aspect / img_aspect).clamp(0.0, 1.0);
        let u0 = (1.0 - frac) / 2.0;
        (u0, 0.0, u0 + frac, 1.0)
    } else {
        let frac = (img_aspect / rect_aspect).clamp(0.0, 1.0);
        (0.0, 0.0, 1.0, frac)
    }
}

/// 取 NoobAI 服务图片（生成结果 / 画师缩略图）的纹理；首次调用触发后台加载。
pub fn gen_image_texture(
    ctx: &Context,
    state: &mut AppState,
    url: &str,
) -> Option<(egui::TextureId, Vec2)> {
    if url.is_empty() {
        return None;
    }
    let full = if url.starts_with("http://") || url.starts_with("https://") {
        url.to_owned()
    } else {
        format!(
            "{}{}",
            state.noobai.service_url().trim_end_matches('/'),
            url
        )
    };
    state.ensure_image(ctx, &full);
    state
        .textures
        .get(&full)
        .map(|texture| (texture.id(), texture.resolution_vec2()))
}

// ── 生图设置 / 启动 ─────────────────────────────────────────────────

pub fn open_gen_settings(state: &mut AppState) {
    let settings = state
        .noobai
        .gen_settings
        .clone()
        .unwrap_or_else(|| json!({}));
    state.noobai.gen_draft = Some(settings);
    state.noobai.gen_settings_open = true;
    state.noobai.gen_picker_open = false;
}

pub fn start_generation(ctx: &Context, state: &mut AppState, repeat: i64) {
    let running = state
        .noobai
        .gen_job
        .as_ref()
        .and_then(|j| j.get("status"))
        .and_then(Value::as_str)
        == Some("running");
    if running {
        let now = ctx.input(|i| i.time);
        state.push_toast(ToastKind::Error, "正在生成，请先停止", "", now);
        return;
    }
    if state.noobai.gen_busy {
        return;
    }
    state.noobai.gen_busy = true;
    let count = if repeat > 0 {
        repeat
    } else {
        state
            .noobai
            .gen_settings
            .as_ref()
            .and_then(|s| s.get("repeat"))
            .and_then(Value::as_i64)
            .unwrap_or(1)
            .max(1)
    };
    let manual = state.noobai.manual_negative.trim().to_owned();
    // 先保存当前设置，再启动
    let settings = state
        .noobai
        .gen_settings
        .clone()
        .unwrap_or_else(|| json!({}));
    let api = state.api.clone();
    let tx = state.tx.clone();
    let base = state.noobai.service_url();
    let base = base.trim_end_matches('/').to_owned();
    let ctx_clone = ctx.clone();
    std::thread::spawn(move || {
        let _ = api.post_json_url(&format!("{base}/api/gen/settings"), &settings, 20);
        let mut body = json!({"repeat": count});
        if !manual.is_empty() {
            body["negative"] = Value::String(manual);
        }
        let result = api.post_json_url(&format!("{base}/api/gen/start"), &body, 30);
        let _ = tx.send(crate::state::AppEvent::Noobai {
            key: "gen_start".to_owned(),
            result,
        });
        ctx_clone.request_repaint();
    });
}

fn d_i64(draft: &Value, key: &str, default: i64) -> i64 {
    draft.get(key).and_then(Value::as_i64).unwrap_or(default)
}

fn d_f64(draft: &Value, key: &str, default: f64) -> f64 {
    draft.get(key).and_then(Value::as_f64).unwrap_or(default)
}

fn d_str(draft: &Value, key: &str, default: &str) -> String {
    draft
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or(default)
        .to_owned()
}

fn d_bool(draft: &Value, key: &str, default: bool) -> bool {
    draft.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn set_draft(draft: &mut Value, key: &str, value: Value) {
    if let Some(map) = draft.as_object_mut() {
        map.insert(key.to_owned(), value);
    }
}

fn draft_resolution_base(draft: &Value) -> BaseGenerationParams {
    let resolution = draft
        .get("resolution")
        .and_then(|value| serde_json::from_value::<ResolutionParams>(value.clone()).ok());
    let width = d_i64(draft, "width", 832);
    let height = d_i64(draft, "height", 1216);
    let mut base = BaseGenerationParams {
        width,
        height,
        resolution,
        ..BaseGenerationParams::default()
    };
    base.ensure_resolution();
    if let Some(resolution) = base.resolution.clone() {
        base.resolution = Some(normalize_noobai_resolution(&resolution));
        base.sync_resolution_size();
    }
    base
}

fn draft_loras(draft: &Value) -> Vec<Value> {
    draft
        .get("loras")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn set_draft_loras(draft: &mut Value, loras: Vec<Value>) {
    set_draft(draft, "loras", Value::Array(loras));
}

fn lora_meta<'a>(state: &'a AppState, name: &str) -> Option<&'a Value> {
    state
        .noobai
        .gen_loras
        .as_ref()?
        .iter()
        .find(|item| item.get("name").and_then(Value::as_str) == Some(name))
}

fn base_name(name: &str) -> String {
    name.rsplit(['/', '\\']).next().unwrap_or(name).to_owned()
}

fn folder_of(name: &str) -> String {
    let normalized = name.replace('\\', "/");
    match normalized.rsplit_once('/') {
        Some((folder, _)) => folder.to_owned(),
        None => String::new(),
    }
}

fn trigger_words_of(state: &mut AppState, ctx: &Context, name: &str) -> Vec<String> {
    if let Some(meta) = lora_meta(state, name) {
        if let Some(words) = meta.get("trigger_words").and_then(Value::as_array) {
            if !words.is_empty() {
                return words
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect();
            }
        }
    }
    if let Some(words) = state.noobai.gen_lora_words.get(name) {
        return words.clone();
    }
    super::spawn_gen_lora_words(ctx, state, name);
    Vec::new()
}

// ── 词库字典抽屉 ────────────────────────────────────────────────────

pub fn dict_drawer(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    if !state.noobai.dict_open {
        return;
    }
    let theme = cx.theme.clone();
    let screen = ctx.content_rect();
    let width = (screen.width() * 0.46).clamp(420.0, 640.0);
    let panel = Rect::from_min_max(egui::pos2(screen.right() - width, screen.top()), screen.max);
    let mut close = false;
    egui::Area::new(Id::unique("noobai-dict-scrim"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(140));
            if resp.clicked() {
                close = true;
            }
        });
    egui::Area::new(Id::unique("noobai-dict-drawer"))
        .order(Order::Foreground)
        .fixed_pos(panel.min)
        .show(ctx, |ui| {
            let painter = ui.painter().clone();
            rounded_rect(
                &painter,
                panel,
                0,
                theme.surface_solid(),
                Some(Stroke::new(1.0, theme.border())),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(panel.shrink2(Vec2::new(14.0, 12.0)))
                    .layout(Layout::top_down(Align::LEFT)),
            );
            let child = &mut child;
            child.spacing_mut().item_spacing.y = 8.0;
            child.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                cx.icon(ui, "Bookmark", icon_rect, theme.accent());
                ui.label(
                    egui::RichText::new("词库字典")
                        .font(fonts::bold(15.0))
                        .color(theme.text()),
                );
                let lock_count = state.noobai.lock_fields().len();
                if lock_count > 0 {
                    ui.label(
                        egui::RichText::new(format!("已锁定 {lock_count} 个字段"))
                            .font(fonts::regular(11.0))
                            .color(theme.muted()),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Ghost,
                        ButtonSize::Sm,
                        "",
                        Some("X"),
                        true,
                    )
                    .clicked()
                    {
                        close = true;
                    }
                });
            });
            let items = all_options(state);
            let total = items.len();
            child.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                let mut query = state.noobai.dict_query.clone();
                if text_input(
                    ui,
                    &theme,
                    &mut query,
                    &format!("搜索 {total} 个标签（中文 / 英文 / 拼音）"),
                    220.0,
                )
                .changed()
                {
                    state.noobai.dict_query = query.clone();
                    state.noobai.dict_shown = 60;
                    state
                        .noobai
                        .pref_set("dict.query", Value::String(query), now);
                }
                let sections = state
                    .noobai
                    .pools
                    .get("sections")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut sec_opts: Vec<(String, String)> =
                    vec![(String::new(), format!("全部大类（{total}）"))];
                for sec in &sections {
                    let id = sec
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let title = sec
                        .get("title")
                        .or_else(|| sec.get("name"))
                        .and_then(Value::as_str)
                        .unwrap_or(&id)
                        .to_owned();
                    let count: usize = sec
                        .get("fields")
                        .and_then(Value::as_array)
                        .map(|fields| {
                            fields
                                .iter()
                                .map(|f| {
                                    f.get("opts")
                                        .and_then(Value::as_array)
                                        .map(Vec::len)
                                        .unwrap_or(0)
                                })
                                .sum()
                        })
                        .unwrap_or(0);
                    sec_opts.push((id, format!("{title}（{count}）")));
                }
                let mut sec = state.noobai.dict_sec.clone();
                let opts_ref: Vec<(String, &str)> = sec_opts
                    .iter()
                    .map(|(v, l)| (v.clone(), l.as_str()))
                    .collect();
                if select(ui, &theme, "noobai-dict-sec", &mut sec, &opts_ref, 180.0) {
                    state.noobai.dict_sec = sec.clone();
                    state.noobai.dict_shown = 60;
                    state.noobai.pref_set("dict.sec", Value::String(sec), now);
                }
                let mut level_opts: Vec<(String, String)> =
                    vec![("all".to_owned(), "全部档位".to_owned())];
                for (index, lv) in LEVELS.iter().enumerate() {
                    if *lv == "any" {
                        continue;
                    }
                    level_opts.push((index.to_string(), level_label(lv).to_owned()));
                }
                let mut level = state.noobai.dict_level.clone();
                let level_ref: Vec<(String, &str)> = level_opts
                    .iter()
                    .map(|(v, l)| (v.clone(), l.as_str()))
                    .collect();
                if select(
                    ui,
                    &theme,
                    "noobai-dict-level",
                    &mut level,
                    &level_ref,
                    120.0,
                ) {
                    state.noobai.dict_level = level.clone();
                    state.noobai.dict_shown = 60;
                    state
                        .noobai
                        .pref_set("dict.level", Value::String(level), now);
                }
            });
            let q = state.noobai.dict_query.trim().to_lowercase();
            let sec = state.noobai.dict_sec.clone();
            let level = state.noobai.dict_level.clone();
            let filtered: Vec<&Value> = items
                .iter()
                .filter(|item| {
                    let item_sec = item.get("secId").and_then(Value::as_str).unwrap_or("");
                    if !sec.is_empty() && item_sec != sec {
                        return false;
                    }
                    if level != "all" {
                        let lv = item.get("level").and_then(Value::as_i64).unwrap_or(0);
                        if lv.to_string() != level {
                            return false;
                        }
                    }
                    if q.is_empty() {
                        return true;
                    }
                    let zh = item.get("zh").and_then(Value::as_str).unwrap_or("");
                    let tag = item.get("tag").and_then(Value::as_str).unwrap_or("");
                    let field_lab = item.get("fieldLab").and_then(Value::as_str).unwrap_or("");
                    let sec_name = item.get("secName").and_then(Value::as_str).unwrap_or("");
                    zh.to_lowercase().contains(&q)
                        || tag.to_lowercase().contains(&q)
                        || field_lab.to_lowercase().contains(&q)
                        || sec_name.to_lowercase().contains(&q)
                })
                .collect();
            child.label(
                egui::RichText::new(format!("共 {} 个标签", filtered.len()))
                    .font(fonts::bold(12.0))
                    .color(theme.muted()),
            );
            let shown = state.noobai.dict_shown.max(60);
            let page: Vec<Value> = filtered.iter().take(shown).map(|v| (*v).clone()).collect();
            let mut load_more = false;
            egui::ScrollArea::vertical()
                .id_salt("noobai-dict-scroll")
                .auto_shrink([false, false])
                .show(child, |ui| {
                    if page.is_empty() {
                        ui.label(
                            egui::RichText::new(
                                "没有匹配的标签，换个关键词，或把大类/档位切回「全部」",
                            )
                            .font(fonts::regular(12.0))
                            .color(theme.muted()),
                        );
                        return;
                    }
                    let gap = 8.0;
                    let avail = ui.available_width();
                    let cols = (((avail + gap) / (240.0 + gap)).floor() as usize).max(1);
                    let card_w = ((avail - gap * (cols - 1) as f32) / cols as f32).max(180.0);
                    let mut index = 0usize;
                    while index < page.len() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for _ in 0..cols {
                                if index >= page.len() {
                                    break;
                                }
                                let item = &page[index];
                                index += 1;
                                dict_card(ui, cx, state, &theme, item, card_w, now);
                            }
                        });
                    }
                    if filtered.len() > page.len() {
                        ui.add_space(6.0);
                        ui.vertical_centered(|ui| {
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                &format!("加载更多（已显示 {} / {}）", page.len(), filtered.len()),
                                None,
                                true,
                            )
                            .clicked()
                            {
                                load_more = true;
                            }
                        });
                    }
                });
            if load_more {
                state.noobai.dict_shown = shown + 60;
            }
        });
    if close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        state.noobai.dict_open = false;
    }
}

fn all_options(state: &AppState) -> Vec<Value> {
    let mut list = Vec::new();
    let sections = state
        .noobai
        .pools
        .get("sections")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    for sec in &sections {
        let sec_id = sec.get("id").and_then(Value::as_str).unwrap_or("");
        let sec_name = sec
            .get("title")
            .or_else(|| sec.get("name"))
            .and_then(Value::as_str)
            .unwrap_or(sec_id);
        let fields = sec
            .get("fields")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for field in &fields {
            let field_key = field.get("key").and_then(Value::as_str).unwrap_or("");
            let field_lab = field
                .get("lab")
                .and_then(Value::as_str)
                .unwrap_or(field_key);
            let opts = field
                .get("opts")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            for opt in &opts {
                list.push(json!({
                    "zh": option_zh(opt),
                    "tag": option_tags(opt),
                    "level": option_level(opt),
                    "secId": sec_id,
                    "secName": sec_name,
                    "fieldKey": field_key,
                    "fieldLab": field_lab,
                }));
            }
        }
    }
    list
}

fn dict_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    item: &Value,
    width: f32,
    now: f64,
) {
    let zh = item.get("zh").and_then(Value::as_str).unwrap_or("");
    let tag = item.get("tag").and_then(Value::as_str).unwrap_or("");
    let sec_name = item.get("secName").and_then(Value::as_str).unwrap_or("");
    let field_lab = item.get("fieldLab").and_then(Value::as_str).unwrap_or("");
    let field_key = item.get("fieldKey").and_then(Value::as_str).unwrap_or("");
    let level = item.get("level").and_then(Value::as_i64).unwrap_or(0);
    let height = 112.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        8,
        theme.surface(),
        Some(Stroke::new(1.0, theme.border())),
    );
    let badge = ellipsize(
        ui,
        &format!("{sec_name} · {field_lab}"),
        fonts::regular(10.5),
        width - 70.0,
    );
    painter.text(
        egui::pos2(rect.left() + 10.0, rect.top() + 16.0),
        Align2::LEFT_CENTER,
        badge,
        fonts::regular(10.5),
        theme.muted(),
    );
    if level > 0 {
        let lv_label = format!("L{level}");
        let lv_w = text_width(ui, &lv_label, fonts::regular(10.0)) + 10.0;
        let lv_rect = Rect::from_min_size(
            egui::pos2(rect.right() - 10.0 - lv_w, rect.top() + 8.0),
            Vec2::new(lv_w, 16.0),
        );
        rounded_rect(&painter, lv_rect, 8, theme.warning_soft(), None);
        painter.text(
            lv_rect.center(),
            Align2::CENTER_CENTER,
            lv_label,
            fonts::regular(10.0),
            theme.warning(),
        );
    }
    painter.text(
        egui::pos2(rect.left() + 10.0, rect.top() + 40.0),
        Align2::LEFT_CENTER,
        ellipsize(ui, zh, fonts::bold(12.5), width - 20.0),
        fonts::bold(12.5),
        theme.text(),
    );
    painter.text(
        egui::pos2(rect.left() + 10.0, rect.top() + 60.0),
        Align2::LEFT_CENTER,
        ellipsize(ui, tag, fonts::mono(11.0), width - 20.0),
        fonts::mono(11.0),
        theme.muted(),
    );
    let actions = Rect::from_min_max(
        egui::pos2(rect.left() + 8.0, rect.bottom() - 34.0),
        egui::pos2(rect.right() - 8.0, rect.bottom() - 8.0),
    );
    let btn_w = (actions.width() - 8.0) / 3.0;
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(actions)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 4.0;
    if button_sized(
        &mut child,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "复制",
        None,
        true,
    )
    .clicked()
    {
        ui.ctx().copy_text(tag.to_owned());
        state.push_toast(ToastKind::Success, format!("已复制 {tag}"), "", now);
    }
    if button_sized(
        &mut child,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "+ 手写",
        None,
        true,
    )
    .clicked()
    {
        let cur = state.noobai.setting_str("extra_body", "");
        let cur = cur.trim().to_owned();
        let next = if cur.is_empty() {
            tag.to_owned()
        } else {
            format!("{cur}, {tag}")
        };
        state
            .noobai
            .set_setting("extra_body", Value::String(next), now);
        state.push_toast(
            ToastKind::Success,
            format!("已追加到手写补充：{tag}"),
            "",
            now,
        );
    }
    if button_sized(
        &mut child,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "锁定",
        None,
        true,
    )
    .clicked()
    {
        if let Some((field, _)) = state.noobai.field_by_key(field_key) {
            state.noobai.lock_field(field_key, tag, &field, now);
            state.push_toast(
                ToastKind::Success,
                format!("已锁定：{zh}（可在「细节 > 全部字段」查看）"),
                "",
                now,
            );
        }
    }
    let _ = btn_w;
}

// ── 生图设置弹窗 ────────────────────────────────────────────────────

pub fn gen_settings_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    if !state.noobai.gen_settings_open {
        return;
    }
    let theme = cx.theme.clone();
    let Some(mut draft) = state.noobai.gen_draft.clone() else {
        state.noobai.gen_settings_open = false;
        return;
    };
    if !state.noobai.gen_meta_loaded && !state.noobai.gen_meta_loading {
        spawn_gen_loras(ctx, state, false);
    }
    let options = state
        .noobai
        .gen_options
        .clone()
        .unwrap_or_else(|| json!({}));
    let checkpoints: Vec<String> = options
        .get("checkpoints")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let samplers: Vec<String> = options
        .get("samplers")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let schedulers: Vec<String> = options
        .get("schedulers")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let comfy = options
        .get("comfy")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let resolution_available = state.default_tab.options.resolution_selector_available;
    let options_error = state.noobai.gen_options_error.clone();
    let mut save = false;
    let mut cancel = false;
    let mut refresh = false;
    let mut open_picker = false;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("noobai-gen-settings"),
        "生图设置",
        760.0,
        |ui, cx| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("NoobAI 生图管线")
                        .font(fonts::regular(11.5))
                        .color(theme.muted()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Ghost,
                        ButtonSize::Sm,
                        "",
                        Some("RefreshCw"),
                        !state.noobai.gen_loading,
                    )
                    .on_hover_text("刷新 ComfyUI 模型 / 采样器 / LoRA 列表")
                    .clicked()
                    {
                        refresh = true;
                    }
                });
            });
            egui::ScrollArea::vertical()
                .id_salt("noobai-gen-settings-scroll")
                .max_height((ctx.content_rect().height() - 220.0).max(240.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // 模型与尺寸
                    gen_card(ui, &theme, "模型与尺寸", |ui| {
                        let mut checkpoint = d_str(&draft, "checkpoint", "");
                        let mut opts: Vec<(String, String)> = Vec::new();
                        if !checkpoints.is_empty() {
                            opts.push((String::new(), "自动选择模型".to_owned()));
                            for c in &checkpoints {
                                opts.push((c.clone(), c.clone()));
                            }
                        } else {
                            opts.push((checkpoint.clone(), checkpoint.clone()));
                        }
                        let opts_ref: Vec<(String, &str)> =
                            opts.iter().map(|(v, l)| (v.clone(), l.as_str())).collect();
                        if select(
                            ui,
                            &theme,
                            "noobai-gen-ckpt",
                            &mut checkpoint,
                            &opts_ref,
                            320.0,
                        ) {
                            set_draft(&mut draft, "checkpoint", Value::String(checkpoint));
                        }
                        if !comfy && !options_error.is_empty() {
                            ui.label(
                                egui::RichText::new(format!(
                                    "ComfyUI 未连接或没有可用模型：{options_error}"
                                ))
                                .font(fonts::regular(11.0))
                                .color(theme.warning()),
                            );
                        }
                        let mut base = draft_resolution_base(&draft);
                        let initial_base = base.clone();
                        let gap = 10.0;
                        let col_w = ((ui.available_width() - gap) / 2.0).max(140.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            resolution_selector::aspect_ratio_field(
                                ui,
                                &theme,
                                &mut base,
                                "noobai-ratio",
                                col_w,
                            );
                            resolution_selector::megapixels_field(ui, &theme, &mut base, col_w);
                        });
                        let mut flip = false;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            resolution_selector::multiple_field(
                                ui,
                                &theme,
                                &mut base,
                                "noobai-multiple",
                                col_w,
                            );
                            field(ui, &theme, "宽高", |ui| {
                                if button_sized_w(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Md,
                                    "翻转宽高",
                                    Some("RefreshCw"),
                                    true,
                                    col_w,
                                )
                                .clicked()
                                {
                                    flip = true;
                                }
                            });
                        });
                        if flip {
                            resolution_selector::flip_resolution(&mut base);
                        }
                        if let Some(resolution) = base.resolution.clone() {
                            let normalized = normalize_noobai_resolution(&resolution);
                            if normalized != resolution {
                                base.resolution = Some(normalized);
                                base.sync_resolution_size();
                            }
                        }
                        resolution_selector::resolution_hint(
                            ui,
                            &theme,
                            &base,
                            resolution_available,
                        );
                        if base.width != initial_base.width
                            || base.height != initial_base.height
                            || base.resolution != initial_base.resolution
                        {
                            set_draft(&mut draft, "width", json!(base.width));
                            set_draft(&mut draft, "height", json!(base.height));
                            if let Some(resolution) = base.resolution.as_ref() {
                                if let Ok(value) = serde_json::to_value(resolution) {
                                    set_draft(&mut draft, "resolution", value);
                                }
                            }
                        }
                    });
                    // 采样
                    gen_card(ui, &theme, "采样", |ui| {
                        ui.horizontal(|ui| {
                            let mut steps = d_i64(&draft, "steps", 28);
                            let mut cfg = d_f64(&draft, "cfg", 5.5);
                            let mut seed = d_i64(&draft, "seed", -1);
                            ui.label(
                                egui::RichText::new("步数")
                                    .font(fonts::regular(12.0))
                                    .color(theme.muted()),
                            );
                            if ui
                                .add(egui::DragValue::new(&mut steps).range(1..=80).speed(1.0))
                                .changed()
                            {
                                set_draft(&mut draft, "steps", json!(steps));
                            }
                            ui.label(
                                egui::RichText::new("CFG")
                                    .font(fonts::regular(12.0))
                                    .color(theme.muted()),
                            );
                            if ui
                                .add(
                                    egui::DragValue::new(&mut cfg)
                                        .range(0.0..=30.0)
                                        .speed(0.1)
                                        .fixed_decimals(1),
                                )
                                .changed()
                            {
                                set_draft(&mut draft, "cfg", json!(cfg));
                            }
                            ui.label(
                                egui::RichText::new("Seed")
                                    .font(fonts::regular(12.0))
                                    .color(theme.muted()),
                            );
                            if ui
                                .add(
                                    egui::DragValue::new(&mut seed)
                                        .range(-1..=2_147_483_000)
                                        .speed(1.0),
                                )
                                .changed()
                            {
                                set_draft(&mut draft, "seed", json!(seed));
                            }
                        });
                        ui.horizontal(|ui| {
                            let mut sampler = d_str(&draft, "sampler", "euler_ancestral");
                            let mut sched = d_str(&draft, "scheduler", "normal");
                            let sampler_fallback = sampler.clone();
                            let sampler_opts: Vec<(String, &str)> = if samplers.is_empty() {
                                vec![(sampler.clone(), sampler_fallback.as_str())]
                            } else {
                                samplers.iter().map(|s| (s.clone(), s.as_str())).collect()
                            };
                            ui.label(
                                egui::RichText::new("采样器")
                                    .font(fonts::regular(12.0))
                                    .color(theme.muted()),
                            );
                            if select(
                                ui,
                                &theme,
                                "noobai-gen-sampler",
                                &mut sampler,
                                &sampler_opts,
                                180.0,
                            ) {
                                set_draft(&mut draft, "sampler", Value::String(sampler));
                            }
                            let sched_fallback = sched.clone();
                            let sched_opts: Vec<(String, &str)> = if schedulers.is_empty() {
                                vec![(sched.clone(), sched_fallback.as_str())]
                            } else {
                                schedulers.iter().map(|s| (s.clone(), s.as_str())).collect()
                            };
                            ui.label(
                                egui::RichText::new("调度器")
                                    .font(fonts::regular(12.0))
                                    .color(theme.muted()),
                            );
                            if select(
                                ui,
                                &theme,
                                "noobai-gen-scheduler",
                                &mut sched,
                                &sched_opts,
                                180.0,
                            ) {
                                set_draft(&mut draft, "scheduler", Value::String(sched));
                            }
                        });
                    });
                    // 高清修复
                    gen_card(ui, &theme, "高清修复", |ui| {
                        let mut enabled = d_bool(&draft, "hires_enabled", false);
                        if checkbox(ui, &theme, &mut enabled, "启用高清修复").changed() {
                            set_draft(&mut draft, "hires_enabled", Value::Bool(enabled));
                        }
                        ui.add_enabled_ui(enabled, |ui| {
                            ui.horizontal(|ui| {
                                let mut scale = d_f64(&draft, "hires_scale", 1.5);
                                let mut steps = d_i64(&draft, "hires_steps", 12);
                                let mut denoise = d_f64(&draft, "hires_denoise", 0.5);
                                ui.label(
                                    egui::RichText::new("放大倍率")
                                        .font(fonts::regular(12.0))
                                        .color(theme.muted()),
                                );
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut scale)
                                            .range(1.0..=2.0)
                                            .speed(0.05)
                                            .fixed_decimals(2),
                                    )
                                    .changed()
                                {
                                    set_draft(&mut draft, "hires_scale", json!(scale));
                                }
                                ui.label(
                                    egui::RichText::new("二次步数")
                                        .font(fonts::regular(12.0))
                                        .color(theme.muted()),
                                );
                                if ui
                                    .add(egui::DragValue::new(&mut steps).range(1..=80).speed(1.0))
                                    .changed()
                                {
                                    set_draft(&mut draft, "hires_steps", json!(steps));
                                }
                                ui.label(
                                    egui::RichText::new("降噪")
                                        .font(fonts::regular(12.0))
                                        .color(theme.muted()),
                                );
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut denoise)
                                            .range(0.05..=1.0)
                                            .speed(0.05)
                                            .fixed_decimals(2),
                                    )
                                    .changed()
                                {
                                    set_draft(&mut draft, "hires_denoise", json!(denoise));
                                }
                            });
                            let mut hires_sampler = d_str(&draft, "hires_sampler", "");
                            let mut opts: Vec<(String, String)> =
                                vec![(String::new(), "跟随主采样器".to_owned())];
                            for s in &samplers {
                                opts.push((s.clone(), s.clone()));
                            }
                            if !hires_sampler.is_empty()
                                && !samplers.iter().any(|s| s == &hires_sampler)
                            {
                                opts.push((hires_sampler.clone(), hires_sampler.clone()));
                            }
                            let opts_ref: Vec<(String, &str)> =
                                opts.iter().map(|(v, l)| (v.clone(), l.as_str())).collect();
                            ui.label(
                                egui::RichText::new("二次采样器")
                                    .font(fonts::regular(12.0))
                                    .color(theme.muted()),
                            );
                            if select(
                                ui,
                                &theme,
                                "noobai-gen-hires-sampler",
                                &mut hires_sampler,
                                &opts_ref,
                                200.0,
                            ) {
                                set_draft(
                                    &mut draft,
                                    "hires_sampler",
                                    Value::String(hires_sampler),
                                );
                            }
                        });
                    });
                    // 输出
                    gen_card(ui, &theme, "输出", |ui| {
                        ui.horizontal(|ui| {
                            let mut repeat = d_i64(&draft, "repeat", 1);
                            ui.label(
                                egui::RichText::new("连抽次数")
                                    .font(fonts::regular(12.0))
                                    .color(theme.muted()),
                            );
                            if ui
                                .add(egui::DragValue::new(&mut repeat).range(1..=12).speed(1.0))
                                .changed()
                            {
                                set_draft(&mut draft, "repeat", json!(repeat));
                            }
                            ui.label(
                                egui::RichText::new("1–12")
                                    .font(fonts::regular(11.0))
                                    .color(theme.muted()),
                            );
                        });
                        let mut neg = d_str(&draft, "negative_extra", "");
                        if text_input(
                            ui,
                            &theme,
                            &mut neg,
                            "追加到自动负向词末尾，逗号分隔",
                            ui.available_width(),
                        )
                        .changed()
                        {
                            set_draft(&mut draft, "negative_extra", Value::String(neg));
                        }
                    });
                    // LoRA
                    let loras = draft_loras(&draft);
                    let enabled_count = loras
                        .iter()
                        .filter(|l| !l.get("disabled").and_then(Value::as_bool).unwrap_or(false))
                        .count();
                    gen_card(
                        ui,
                        &theme,
                        &format!("LoRA · 已启用 {enabled_count} / 8"),
                        |ui| {
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "添加 LoRA",
                                Some("Plus"),
                                loras.len() < 8,
                            )
                            .clicked()
                            {
                                open_picker = true;
                            }
                            let mut auto_all = loras.iter().any(|l| {
                                l.get("auto_trigger")
                                    .and_then(Value::as_bool)
                                    .unwrap_or(false)
                            });
                            if checkbox(ui, &theme, &mut auto_all, "自动加入触发词").changed()
                            {
                                let mut next = loras.clone();
                                let mut filled = 0;
                                for lora in &mut next {
                                    if let Some(map) = lora.as_object_mut() {
                                        map.insert(
                                            "auto_trigger".to_owned(),
                                            Value::Bool(auto_all),
                                        );
                                        let name = map
                                            .get("name")
                                            .and_then(Value::as_str)
                                            .unwrap_or("")
                                            .to_owned();
                                        let has_words = map
                                            .get("trigger_words")
                                            .and_then(Value::as_str)
                                            .is_some_and(|w| !w.trim().is_empty());
                                        if auto_all && !has_words {
                                            let words = trigger_words_of(state, ctx, &name);
                                            if !words.is_empty() {
                                                map.insert(
                                                    "trigger_words".to_owned(),
                                                    Value::String(words.join(", ")),
                                                );
                                                filled += 1;
                                            }
                                        }
                                    }
                                }
                                set_draft_loras(&mut draft, next);
                                if filled > 0 {
                                    state.push_toast(
                                        ToastKind::Success,
                                        format!("已填入 {filled} 个 LoRA 的自带触发词"),
                                        "",
                                        now,
                                    );
                                }
                            }
                            if loras.is_empty() {
                                ui.label(
                                    egui::RichText::new(
                                        "还没有 LoRA，点「添加 LoRA」从 LoRA 库挑选，最多 8 个",
                                    )
                                    .font(fonts::regular(11.5))
                                    .color(theme.muted()),
                                );
                            } else {
                                let mut next = loras.clone();
                                let mut changed = false;
                                let mut remove: Option<usize> = None;
                                for (index, lora) in next.iter_mut().enumerate() {
                                    let name = lora
                                        .get("name")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_owned();
                                    let meta = lora_meta(state, &name).cloned();
                                    let display = meta
                                        .as_ref()
                                        .and_then(|m| m.get("display_name"))
                                        .and_then(Value::as_str)
                                        .filter(|s| !s.is_empty())
                                        .map(str::to_owned)
                                        .unwrap_or_else(|| base_name(&name));
                                    let sub = {
                                        let base = meta
                                            .as_ref()
                                            .and_then(|m| m.get("base_model"))
                                            .and_then(Value::as_str)
                                            .unwrap_or("")
                                            .to_owned();
                                        let folder = meta
                                            .as_ref()
                                            .and_then(|m| m.get("folder"))
                                            .and_then(Value::as_str)
                                            .unwrap_or("")
                                            .to_owned();
                                        let folder = if folder.is_empty() {
                                            folder_of(&name)
                                        } else {
                                            folder
                                        };
                                        [base, folder]
                                            .into_iter()
                                            .filter(|s| !s.is_empty())
                                            .collect::<Vec<_>>()
                                            .join(" · ")
                                    };
                                    let preview = meta
                                        .as_ref()
                                        .and_then(|m| m.get("preview"))
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_owned();
                                    let disabled = lora
                                        .get("disabled")
                                        .and_then(Value::as_bool)
                                        .unwrap_or(false);
                                    let card_h = 100.0;
                                    let (rect, _) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), card_h),
                                        Sense::hover(),
                                    );
                                    let painter = ui.painter().clone();
                                    rounded_rect(
                                        &painter,
                                        rect,
                                        10,
                                        theme.surface_alt(),
                                        Some(Stroke::new(1.0, theme.border())),
                                    );
                                    let thumb = Rect::from_min_size(
                                        rect.min + Vec2::splat(1.0),
                                        Vec2::new(98.0, 98.0),
                                    );
                                    let left_round = CornerRadius {
                                        nw: 9,
                                        ne: 0,
                                        sw: 9,
                                        se: 0,
                                    };
                                    painter.rect_filled(thumb, left_round, theme.surface());
                                    if !preview.is_empty() {
                                        if let Some((tex_id, size)) =
                                            gen_image_texture(ctx, state, &preview)
                                        {
                                            let (u0, v0, u1, v1) = cover_uv(size, thumb.size());
                                            rounded_image(
                                                &painter,
                                                tex_id,
                                                thumb,
                                                left_round,
                                                Rect::from_min_max(
                                                    egui::pos2(u0, v0),
                                                    egui::pos2(u1, v1),
                                                ),
                                                if disabled {
                                                    Color32::from_white_alpha(128)
                                                } else {
                                                    Color32::WHITE
                                                },
                                            );
                                        }
                                    } else {
                                        cx.icon(
                                            ui,
                                            "ImageIcon",
                                            Rect::from_center_size(
                                                thumb.center(),
                                                Vec2::splat(24.0),
                                            ),
                                            theme.muted(),
                                        );
                                    }
                                    painter.line_segment(
                                        [thumb.right_top(), thumb.right_bottom()],
                                        Stroke::new(1.0, theme.border()),
                                    );
                                    let info_left = thumb.right() + 14.0;
                                    let info_right = rect.right() - 14.0;
                                    let remove_rect = Rect::from_min_size(
                                        egui::pos2(info_right - 24.0, rect.top() + 11.0),
                                        Vec2::splat(24.0),
                                    );
                                    let toggle_rect = Rect::from_min_size(
                                        egui::pos2(
                                            remove_rect.left() - 6.0 - 16.0,
                                            rect.top() + 15.0,
                                        ),
                                        Vec2::splat(16.0),
                                    );
                                    let name_w = (toggle_rect.left() - 8.0 - info_left).max(20.0);
                                    painter.text(
                                        egui::pos2(info_left, rect.top() + 23.0),
                                        Align2::LEFT_CENTER,
                                        ellipsize(ui, &display, fonts::bold(13.0), name_w),
                                        fonts::bold(13.0),
                                        if disabled {
                                            theme.muted()
                                        } else {
                                            theme.text()
                                        },
                                    );
                                    if !sub.is_empty() {
                                        painter.text(
                                            egui::pos2(info_left, rect.top() + 43.0),
                                            Align2::LEFT_CENTER,
                                            ellipsize(ui, &sub, fonts::regular(11.0), name_w),
                                            fonts::regular(11.0),
                                            theme.muted(),
                                        );
                                    }
                                    let toggle_resp = ui.interact(
                                        toggle_rect,
                                        Id::unique(("noobai-lora-toggle", index)),
                                        Sense::click(),
                                    );
                                    rounded_rect(
                                        &painter,
                                        toggle_rect,
                                        3,
                                        if disabled {
                                            theme.surface()
                                        } else {
                                            theme.accent()
                                        },
                                        Some(Stroke::new(
                                            1.2,
                                            if disabled {
                                                theme.border()
                                            } else {
                                                theme.accent()
                                            },
                                        )),
                                    );
                                    if !disabled {
                                        cx.icon(
                                            ui,
                                            "Check",
                                            toggle_rect.shrink(2.5),
                                            Color32::WHITE,
                                        );
                                    }
                                    let remove_resp = ui.interact(
                                        remove_rect,
                                        Id::unique(("noobai-lora-remove", index)),
                                        Sense::click(),
                                    );
                                    rounded_rect(
                                        &painter,
                                        remove_rect,
                                        6,
                                        if remove_resp.hovered() {
                                            theme.danger()
                                        } else {
                                            theme.surface_hover()
                                        },
                                        Some(Stroke::new(
                                            1.0,
                                            if remove_resp.hovered() {
                                                theme.danger()
                                            } else {
                                                theme.border()
                                            },
                                        )),
                                    );
                                    cx.icon(
                                        ui,
                                        "X",
                                        remove_rect.shrink(5.0),
                                        if remove_resp.hovered() {
                                            theme.white()
                                        } else {
                                            theme.muted()
                                        },
                                    );
                                    let num_rect = Rect::from_min_size(
                                        egui::pos2(info_right - 48.0, rect.bottom() - 32.0),
                                        Vec2::new(48.0, 22.0),
                                    );
                                    let slider_rect = Rect::from_min_max(
                                        egui::pos2(info_left, rect.bottom() - 32.0),
                                        egui::pos2(num_rect.left() - 10.0, rect.bottom() - 10.0),
                                    );
                                    let track = Rect::from_min_size(
                                        egui::pos2(
                                            slider_rect.left(),
                                            slider_rect.center().y - 2.0,
                                        ),
                                        Vec2::new(slider_rect.width(), 4.0),
                                    );
                                    let mut strength =
                                        lora.get("strength").and_then(Value::as_f64).unwrap_or(1.0);
                                    let slider_resp = ui.interact(
                                        slider_rect,
                                        Id::unique(("noobai-lora-slider", index)),
                                        Sense::click_and_drag(),
                                    );
                                    if (slider_resp.dragged() || slider_resp.clicked())
                                        && slider_resp.interact_pointer_pos().is_some()
                                    {
                                        if let Some(pos) = slider_resp.interact_pointer_pos() {
                                            let t = ((pos.x - track.left())
                                                / track.width().max(1.0))
                                            .clamp(0.0, 1.0);
                                            let v = (-2.0 + t * 4.0) as f64;
                                            let next_v =
                                                ((v * 20.0).round() / 20.0).clamp(-2.0, 2.0);
                                            if (next_v - strength).abs() > 1e-9 {
                                                strength = next_v;
                                                if let Some(map) = lora.as_object_mut() {
                                                    map.insert(
                                                        "strength".to_owned(),
                                                        json!(strength),
                                                    );
                                                    map.insert(
                                                        "clip_strength".to_owned(),
                                                        json!(strength),
                                                    );
                                                }
                                                changed = true;
                                            }
                                        }
                                    }
                                    rounded_rect(&painter, track, 2, theme.border_strong(), None);
                                    let t = ((strength + 2.0) / 4.0).clamp(0.0, 1.0) as f32;
                                    let fill_w = track.width() * t;
                                    if fill_w > 0.5 {
                                        let fill =
                                            Rect::from_min_size(track.min, Vec2::new(fill_w, 4.0));
                                        rounded_rect(
                                            &painter,
                                            fill,
                                            2,
                                            if strength >= 0.0 {
                                                theme.accent()
                                            } else {
                                                theme.danger()
                                            },
                                            None,
                                        );
                                    }
                                    let thumb_pos =
                                        egui::pos2(track.left() + fill_w, track.center().y);
                                    painter.circle_filled(thumb_pos, 5.0, theme.surface());
                                    painter.circle_stroke(
                                        thumb_pos,
                                        5.0,
                                        Stroke::new(1.0, theme.border_strong()),
                                    );
                                    rounded_rect(
                                        &painter,
                                        num_rect,
                                        4,
                                        theme.surface_alt(),
                                        Some(Stroke::new(1.0, theme.border())),
                                    );
                                    let mut num_child = ui.new_child(
                                        egui::UiBuilder::new()
                                            .max_rect(num_rect.shrink2(Vec2::new(2.0, 1.0)))
                                            .layout(Layout::centered_and_justified(
                                                egui::Direction::LeftToRight,
                                            )),
                                    );
                                    {
                                        let visuals = num_child.visuals_mut();
                                        visuals.override_text_color = Some(theme.accent());
                                        visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
                                        visuals.widgets.hovered.bg_fill = Color32::TRANSPARENT;
                                        visuals.widgets.active.bg_fill = Color32::TRANSPARENT;
                                        visuals.widgets.inactive.bg_stroke = Stroke::NONE;
                                        visuals.widgets.hovered.bg_stroke = Stroke::NONE;
                                        visuals.widgets.active.bg_stroke = Stroke::NONE;
                                        visuals.extreme_bg_color = theme.surface_alt();
                                        visuals.selection.bg_fill = theme.accent_soft();
                                    }
                                    let mut num = strength;
                                    let num_resp = num_child.add(
                                        egui::DragValue::new(&mut num)
                                            .range(-2.0..=2.0)
                                            .speed(0.05)
                                            .fixed_decimals(2)
                                            .update_while_editing(false),
                                    );
                                    if num_resp.changed() && (num - strength).abs() > 1e-9 {
                                        if let Some(map) = lora.as_object_mut() {
                                            map.insert("strength".to_owned(), json!(num));
                                            map.insert("clip_strength".to_owned(), json!(num));
                                        }
                                        changed = true;
                                    }
                                    if toggle_resp.clicked() {
                                        if let Some(map) = lora.as_object_mut() {
                                            map.insert(
                                                "disabled".to_owned(),
                                                Value::Bool(!disabled),
                                            );
                                        }
                                        changed = true;
                                    }
                                    if remove_resp.clicked() {
                                        remove = Some(index);
                                    }
                                    ui.add_space(6.0);
                                }
                                if let Some(index) = remove {
                                    next.remove(index);
                                    changed = true;
                                }
                                if changed {
                                    set_draft_loras(&mut draft, next);
                                }
                            }
                            // 触发词
                            let loras = draft_loras(&draft);
                            if !loras.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new("LoRA 触发词")
                                        .font(fonts::bold(12.0))
                                        .color(theme.text()),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "逗号分隔、失焦保存；勾选「自动加入触发词」后前置到正向词",
                                    )
                                    .font(fonts::regular(11.0))
                                    .color(theme.muted()),
                                );
                                let mut next = loras.clone();
                                let mut changed = false;
                                for (index, lora) in next.iter_mut().enumerate() {
                                    let name = lora
                                        .get("name")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_owned();
                                    let display = lora_meta(state, &name)
                                        .and_then(|m| m.get("display_name"))
                                        .and_then(Value::as_str)
                                        .filter(|s| !s.is_empty())
                                        .map(str::to_owned)
                                        .unwrap_or_else(|| base_name(&name));
                                    let words = trigger_words_of(state, ctx, &name);
                                    let saved = lora
                                        .get("trigger_words")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .trim()
                                        .to_owned();
                                    let key = format!("{index}:{name}");
                                    let draft_value = state
                                        .noobai
                                        .gen_trigger_drafts
                                        .get(&key)
                                        .cloned()
                                        .unwrap_or_else(|| {
                                            if saved.is_empty() {
                                                words.join(", ")
                                            } else {
                                                saved.clone()
                                            }
                                        });
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(ellipsize(
                                                ui,
                                                &display,
                                                fonts::regular(12.0),
                                                120.0,
                                            ))
                                            .font(fonts::regular(12.0))
                                            .color(theme.text()),
                                        );
                                        let mut edit = draft_value.clone();
                                        let resp = text_input(
                                            ui,
                                            &theme,
                                            &mut edit,
                                            if words.is_empty() {
                                                "触发词（逗号分隔）"
                                            } else {
                                                "自带触发词（失焦保存）"
                                            },
                                            (ui.available_width() - 70.0).max(120.0),
                                        );
                                        state
                                            .noobai
                                            .gen_trigger_drafts
                                            .insert(key.clone(), edit.clone());
                                        if resp.lost_focus() {
                                            let value = edit.trim().to_owned();
                                            if value != saved {
                                                if let Some(map) = lora.as_object_mut() {
                                                    map.insert(
                                                        "trigger_words".to_owned(),
                                                        Value::String(value),
                                                    );
                                                }
                                                changed = true;
                                            }
                                        }
                                        let tag = if !saved.is_empty() {
                                            "已保存".to_owned()
                                        } else if !words.is_empty() {
                                            format!("自带 {}", words.len())
                                        } else {
                                            String::new()
                                        };
                                        ui.label(
                                            egui::RichText::new(tag)
                                                .font(fonts::regular(10.5))
                                                .color(theme.muted()),
                                        );
                                    });
                                }
                                if changed {
                                    set_draft_loras(&mut draft, next);
                                }
                            }
                        },
                    );
                });
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Primary, "保存并关闭", None, true).clicked() {
                    save = true;
                }
                if button(ui, cx, ButtonKind::Secondary, "取消", None, true).clicked() {
                    cancel = true;
                }
            });
        },
    );
    state.noobai.gen_draft = Some(draft.clone());
    if refresh {
        spawn_gen_loras(ctx, state, true);
        super::spawn_gen_data(ctx, state, true);
    }
    if open_picker {
        state.noobai.gen_picker_open = true;
        state.noobai.gen_picker_selected.clear();
        state.noobai.gen_picker_shown = 60;
    }
    if save {
        let body = draft;
        spawn_post(ctx, state, "gen_save_settings", "/api/gen/settings", body);
    }
    if cancel || outcome.closed || !outcome.open {
        state.noobai.gen_settings_open = false;
        state.noobai.gen_draft = None;
        state.noobai.gen_picker_open = false;
    }
}

fn gen_card(ui: &mut Ui, theme: &Theme, title: &str, add: impl FnOnce(&mut Ui)) {
    ui.add_space(8.0);
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new(title)
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            ui.add_space(4.0);
            add(ui);
        });
}

// ── LoRA 选择器 ─────────────────────────────────────────────────────

pub fn lora_picker_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    if !state.noobai.gen_picker_open {
        return;
    }
    let theme = cx.theme.clone();
    if !state.noobai.gen_meta_loaded && !state.noobai.gen_meta_loading {
        spawn_gen_loras(ctx, state, false);
    }
    let items = state.noobai.gen_loras.clone().unwrap_or_default();
    let mut close = false;
    let mut add_selected = false;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("noobai-lora-picker"),
        "添加 LoRA",
        720.0,
        |ui, cx| {
            let mut query = state.noobai.gen_picker_query.clone();
            if text_input(ui, &theme, &mut query, "搜索 LoRA", 240.0).changed() {
                state.noobai.gen_picker_query = query;
                state.noobai.gen_picker_shown = 60;
            }
            let mut base_model = state.noobai.gen_picker_base.clone();
            let mut folders: Vec<String> = items
                .iter()
                .filter_map(|item| item.get("folder").and_then(Value::as_str))
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
            folders.sort();
            folders.dedup();
            let mut base_models: Vec<String> = items
                .iter()
                .filter_map(|item| item.get("base_model").and_then(Value::as_str))
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect();
            base_models.sort();
            base_models.dedup();
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                let mut base_opts: Vec<(String, String)> =
                    vec![(String::new(), "全部基础模型".to_owned())];
                for b in &base_models {
                    base_opts.push((b.clone(), b.clone()));
                }
                let base_ref: Vec<(String, &str)> = base_opts
                    .iter()
                    .map(|(v, l)| (v.clone(), l.as_str()))
                    .collect();
                if select(
                    ui,
                    &theme,
                    "noobai-picker-base",
                    &mut base_model,
                    &base_ref,
                    160.0,
                ) {
                    state.noobai.gen_picker_base = base_model.clone();
                    state.noobai.gen_picker_shown = 60;
                }
                let mut folder = state.noobai.gen_picker_folder.clone();
                let mut folder_opts: Vec<(String, String)> =
                    vec![(String::new(), "全部文件夹".to_owned())];
                for f in &folders {
                    folder_opts.push((f.clone(), f.clone()));
                }
                let folder_ref: Vec<(String, &str)> = folder_opts
                    .iter()
                    .map(|(v, l)| (v.clone(), l.as_str()))
                    .collect();
                if select(
                    ui,
                    &theme,
                    "noobai-picker-folder",
                    &mut folder,
                    &folder_ref,
                    160.0,
                ) {
                    state.noobai.gen_picker_folder = folder.clone();
                    state.noobai.gen_picker_shown = 60;
                }
            });
            let q = state.noobai.gen_picker_query.trim().to_lowercase();
            let base = state.noobai.gen_picker_base.clone();
            let folder = state.noobai.gen_picker_folder.clone();
            let filtered: Vec<Value> = items
                .iter()
                .filter(|item| {
                    let name = item.get("name").and_then(Value::as_str).unwrap_or("");
                    let display = item
                        .get("display_name")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if !base.is_empty()
                        && item.get("base_model").and_then(Value::as_str) != Some(base.as_str())
                    {
                        return false;
                    }
                    if !folder.is_empty()
                        && item.get("folder").and_then(Value::as_str) != Some(folder.as_str())
                    {
                        return false;
                    }
                    q.is_empty()
                        || name.to_lowercase().contains(&q)
                        || display.to_lowercase().contains(&q)
                })
                .cloned()
                .collect();
            ui.label(
                egui::RichText::new(format!(
                    "共 {} 个 LoRA · 已选 {}",
                    filtered.len(),
                    state.noobai.gen_picker_selected.len()
                ))
                .font(fonts::regular(11.5))
                .color(theme.muted()),
            );
            let shown = state.noobai.gen_picker_shown.max(60);
            let mut load_more = false;
            egui::ScrollArea::vertical()
                .id_salt("noobai-lora-picker-scroll")
                .max_height((ctx.content_rect().height() - 260.0).max(200.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if filtered.is_empty() {
                        ui.label(
                            egui::RichText::new(if state.noobai.gen_meta_loading {
                                "正在读取 LoRA 列表…"
                            } else {
                                "没有匹配的 LoRA"
                            })
                            .font(fonts::regular(12.0))
                            .color(theme.muted()),
                        );
                        return;
                    }
                    for item in filtered.iter().take(shown) {
                        let name = item.get("name").and_then(Value::as_str).unwrap_or("");
                        let display = item
                            .get("display_name")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .unwrap_or(name);
                        let sub = {
                            let b = item.get("base_model").and_then(Value::as_str).unwrap_or("");
                            let f = item.get("folder").and_then(Value::as_str).unwrap_or("");
                            [b, f]
                                .into_iter()
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                                .join(" · ")
                        };
                        let selected = state.noobai.gen_picker_selected.iter().any(|s| s == name);
                        let (rect, resp) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 34.0),
                            Sense::click(),
                        );
                        let painter = ui.painter().clone();
                        if resp.hovered() || selected {
                            rounded_rect(
                                &painter,
                                rect,
                                6,
                                if selected {
                                    theme.accent_soft()
                                } else {
                                    theme.surface_hover()
                                },
                                None,
                            );
                        }
                        let check_rect = Rect::from_min_size(
                            egui::pos2(rect.left() + 8.0, rect.center().y - 8.0),
                            Vec2::splat(16.0),
                        );
                        rounded_rect(
                            &painter,
                            check_rect,
                            3,
                            if selected {
                                theme.accent()
                            } else {
                                theme.surface()
                            },
                            Some(Stroke::new(
                                1.2,
                                if selected {
                                    theme.accent()
                                } else {
                                    theme.border()
                                },
                            )),
                        );
                        if selected {
                            cx.icon(ui, "Check", check_rect.shrink(2.5), Color32::WHITE);
                        }
                        painter.text(
                            egui::pos2(rect.left() + 32.0, rect.center().y),
                            Align2::LEFT_CENTER,
                            ellipsize(ui, display, fonts::regular(12.5), rect.width() - 220.0),
                            fonts::regular(12.5),
                            theme.text(),
                        );
                        if !sub.is_empty() {
                            painter.text(
                                egui::pos2(rect.right() - 10.0, rect.center().y),
                                Align2::RIGHT_CENTER,
                                ellipsize(ui, &sub, fonts::regular(11.0), 170.0),
                                fonts::regular(11.0),
                                theme.muted(),
                            );
                        }
                        if resp.clicked() {
                            if let Some(pos) = state
                                .noobai
                                .gen_picker_selected
                                .iter()
                                .position(|s| s == name)
                            {
                                state.noobai.gen_picker_selected.remove(pos);
                            } else {
                                state.noobai.gen_picker_selected.push(name.to_owned());
                            }
                        }
                    }
                    if filtered.len() > shown {
                        ui.add_space(6.0);
                        ui.vertical_centered(|ui| {
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                &format!("加载更多（已显示 {} / {}）", shown, filtered.len()),
                                None,
                                true,
                            )
                            .clicked()
                            {
                                load_more = true;
                            }
                        });
                    }
                });
            if load_more {
                state.noobai.gen_picker_shown = shown + 60;
            }
            modal_actions(ui, |ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Primary,
                    ButtonSize::Md,
                    &format!("添加（{}）", state.noobai.gen_picker_selected.len()),
                    None,
                    !state.noobai.gen_picker_selected.is_empty(),
                )
                .clicked()
                {
                    add_selected = true;
                }
                if button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked() {
                    close = true;
                }
            });
        },
    );
    if add_selected {
        let selected = state.noobai.gen_picker_selected.clone();
        if let Some(draft) = state.noobai.gen_draft.as_mut() {
            let mut loras = draft_loras(draft);
            for name in selected {
                if loras.len() >= 8 {
                    break;
                }
                if loras
                    .iter()
                    .any(|l| l.get("name").and_then(Value::as_str) == Some(name.as_str()))
                {
                    continue;
                }
                loras.push(json!({
                    "name": name,
                    "strength": 1.0,
                    "clip_strength": 1.0,
                    "trigger_words": "",
                    "auto_trigger": false,
                    "disabled": false,
                }));
            }
            set_draft_loras(draft, loras);
        }
        state.noobai.gen_picker_selected.clear();
        state.noobai.gen_picker_open = false;
    }
    if close || outcome.closed || !outcome.open {
        state.noobai.gen_picker_open = false;
    }
    let _ = now;
}

// ── 结果灯箱 ────────────────────────────────────────────────────────

pub fn lightbox(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let Some(mut index) = state.noobai.gen_lightbox else {
        return;
    };
    let images = state
        .noobai
        .gen_job
        .as_ref()
        .and_then(|j| j.get("images"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if images.is_empty() {
        state.noobai.gen_lightbox = None;
        return;
    }
    index = index.min(images.len() - 1);
    let screen = ctx.content_rect();
    let mut close = false;
    let mut step: i32 = 0;
    let mut copy_prompt = false;
    let mut open_images = false;
    egui::Area::new(Id::unique("noobai-lightbox"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            let painter = ui.painter().clone();
            painter.rect_filled(rect, CornerRadius::ZERO, Color32::from_black_alpha(230));
            let _ = resp;
            let image = &images[index];
            let url = image.get("url").and_then(Value::as_str).unwrap_or("");
            let seed = image.get("seed").and_then(Value::as_i64).unwrap_or(0);
            let filename = image.get("filename").and_then(Value::as_str).unwrap_or("");
            let top = 48.0;
            let bottom = 64.0;
            let avail = Rect::from_min_max(
                egui::pos2(rect.left() + 40.0, rect.top() + top),
                egui::pos2(rect.right() - 40.0, rect.bottom() - bottom),
            );
            if let Some((tex_id, size)) = gen_image_texture(ctx, state, url) {
                let scale = (avail.width() / size.x.max(1.0))
                    .min(avail.height() / size.y.max(1.0))
                    .min(1.0);
                let dest = Rect::from_center_size(avail.center(), size * scale);
                rounded_image(
                    &painter,
                    tex_id,
                    dest,
                    CornerRadius::same(6),
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                painter.text(
                    avail.center(),
                    Align2::CENTER_CENTER,
                    "正在加载图片…",
                    fonts::regular(13.0),
                    Color32::from_gray(180),
                );
            }
            painter.text(
                egui::pos2(rect.center().x, rect.top() + 24.0),
                Align2::CENTER_CENTER,
                format!("seed {seed} · {filename}"),
                fonts::regular(12.0),
                Color32::from_gray(200),
            );
            // 关闭按钮
            let close_rect = Rect::from_min_size(
                egui::pos2(rect.right() - 44.0, rect.top() + 12.0),
                Vec2::splat(28.0),
            );
            let close_resp = ui.interact(
                close_rect,
                Id::unique("noobai-lightbox-close"),
                Sense::click(),
            );
            rounded_rect(
                &painter,
                close_rect,
                6,
                if close_resp.hovered() {
                    Color32::from_white_alpha(40)
                } else {
                    Color32::from_white_alpha(18)
                },
                None,
            );
            cx.icon(ui, "X", close_rect.shrink(6.0), Color32::WHITE);
            if close_resp.clicked() {
                close = true;
            }
            // 底部按钮
            let bar_y = rect.bottom() - 40.0;
            let mut x = rect.center().x - 190.0;
            let buttons: [(&str, &str); 5] = [
                ("上一张", "prev"),
                ("下一张", "next"),
                ("复制 Prompt", "copy"),
                ("图片管理", "images"),
                ("关闭", "close"),
            ];
            for (label, action) in buttons {
                let w = text_width(ui, label, fonts::regular(12.5)) + 24.0;
                let btn_rect = Rect::from_min_size(egui::pos2(x, bar_y), Vec2::new(w, 30.0));
                let resp = ui.interact(
                    btn_rect,
                    Id::unique(("noobai-lightbox-btn", action)),
                    Sense::click(),
                );
                rounded_rect(
                    &painter,
                    btn_rect,
                    6,
                    if resp.hovered() {
                        Color32::from_white_alpha(46)
                    } else {
                        Color32::from_white_alpha(22)
                    },
                    Some(Stroke::new(1.0, Color32::from_white_alpha(60))),
                );
                painter.text(
                    btn_rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    fonts::regular(12.5),
                    Color32::WHITE,
                );
                if resp.clicked() {
                    match action {
                        "prev" => step = -1,
                        "next" => step = 1,
                        "copy" => copy_prompt = true,
                        "images" => open_images = true,
                        _ => close = true,
                    }
                }
                x += w + 8.0;
            }
            painter.text(
                egui::pos2(rect.center().x, bar_y - 18.0),
                Align2::CENTER_CENTER,
                format!("{} / {}", index + 1, images.len()),
                fonts::mono(12.0),
                Color32::from_gray(190),
            );
        });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
        step = -1;
    }
    if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
        step = 1;
    }
    if step != 0 {
        let len = images.len() as i32;
        let next = (index as i32 + step).rem_euclid(len);
        state.noobai.gen_lightbox = Some(next as usize);
    }
    if copy_prompt {
        let prompt = images[index]
            .get("prompt")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        ctx.copy_text(prompt);
        state.push_toast(ToastKind::Success, "Prompt 已复制", "", now);
    }
    if open_images {
        spawn_post(
            ctx,
            state,
            "gen_open_images",
            "/api/gen/open-images",
            json!({}),
        );
    }
    if close {
        state.noobai.gen_lightbox = None;
    }
}
