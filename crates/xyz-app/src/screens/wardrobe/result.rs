//! 结果区 + 干爽过滤抽屉 + 画廊 / LoRA / 生图设置 / 确认弹窗
//! （`WardrobeResultPanel.tsx` / `WardrobeDrySkinBar.tsx` / `WardrobeGenerationGallery.tsx` /
//! `WardrobeLoraSection.tsx` / `WardrobeGenerationSettings.tsx`）。

use egui::{Align, Context, Id, Layout, Rect, Sense, Stroke, Ui, Vec2};
use xyz_core::anima::{
    anima_preset_labels, anima_stage_preset, match_anima_preset, AnimaStageToggles,
    ANIMA_STAGE_META,
};
use xyz_core::wardrobe::skin_moisture::{
    skin_moisture_all_tags, skin_moisture_ban_set, skin_moisture_group_options,
    skin_moisture_items, skin_moisture_only_tags_from_set,
};
use xyz_core::workflow::LoraSelection;
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, checkbox, divider, field, modal, modal_actions, muted_label,
    number_input, pill, rounded_rect, select, slider_f32, text_area, text_input, ButtonKind,
    ButtonSize, UiCtx,
};

use crate::screens::wardrobe::persist::{
    build_wardrobe_prompt, count_tags, parse_triggers, to_apply_text, wardrobe_trigger_words,
    WARDROBE_CONTINUOUS_MAX, WARDROBE_DRY_SKIN_GROUPS,
};
use crate::screens::wardrobe::{WardrobeConfirm, WardrobeState};
use crate::state::AppState;
use crate::tabs::TabId;

type DryPatch = Box<dyn FnOnce(&mut crate::screens::wardrobe::persist::WardrobeDrySkinState)>;

const FRAME_RATIOS: [(&str, i64, i64); 5] = [
    ("9:16", 720, 1280),
    ("3:4", 864, 1152),
    ("1:1", 1024, 1024),
    ("16:9", 1280, 720),
    ("4:3", 1152, 864),
];

const RESOLUTION_PRESETS: [(&str, i64, i64); 14] = [
    ("512x768", 512, 768),
    ("768x1024", 768, 1024),
    ("832x1216", 832, 1216),
    ("1024x1024", 1024, 1024),
    ("1024x1344 (最推荐)", 1024, 1344),
    ("1344x1024 (最推荐-翻转)", 1344, 1024),
    ("1024x1280 (很好)", 1024, 1280),
    ("1280x1024 (很好-翻转)", 1280, 1024),
    ("960x1280 (推荐)", 960, 1280),
    ("1280x960 (推荐-翻转)", 1280, 960),
    ("1024x1216 (安全)", 1024, 1216),
    ("1216x1024 (安全-翻转)", 1216, 1024),
    ("1024x1536", 1024, 1536),
    ("1536x1024", 1536, 1024),
];

fn find_resolution_preset(width: i64, height: i64) -> String {
    RESOLUTION_PRESETS
        .iter()
        .find(|(_, w, h)| *w == width && *h == height)
        .map(|(label, _, _)| (*label).to_owned())
        .unwrap_or_else(|| "custom".to_owned())
}

pub fn result_panel(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    let text = state.wardrobe.shown_text();
    if text.is_empty() {
        let frame = egui::Frame::new()
            .fill(theme.surface_alt())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(9)
            .inner_margin(egui::Margin::symmetric(12, 8));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                cx.icon(ui, "Sparkles", rect, theme.accent());
                ui.label(
                    egui::RichText::new("抽取结果")
                        .font(fonts::bold(13.0))
                        .color(theme.text()),
                );
                muted_label(
                    ui,
                    &theme,
                    "点右上「抽一次」生成正文；也可以先选角色 / 套场景",
                );
            });
        });
        return;
    }

    let level_num = state.wardrobe.level_num();
    let tag_count = state.wardrobe.tag_count();
    let cap = state.wardrobe.cap();
    let seed = state.wardrobe.shown_seed();
    let notes = state.wardrobe.notes();
    let dropped = state.wardrobe.dropped();
    let repaired = state.wardrobe.repaired();
    let draft = state.wardrobe.draft.clone();
    let dirty = draft != text;
    let active_loras = state.wardrobe.active_loras();
    let total_loras = state.wardrobe.generation.params.base.loras.len();
    let generated = state.wardrobe.generated_images.clone();
    let generating = state.wardrobe.generating || state.wardrobe.loop_running;
    let collapsed = state.wardrobe.result_collapsed;
    let quality_prefix = state.wardrobe.ui.quality_prefix;

    let frame = egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(9)
        .inner_margin(egui::Margin::symmetric(12, 10));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        // 头行
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
            cx.icon(ui, "Sparkles", rect, theme.accent());
            ui.label(
                egui::RichText::new("抽取结果")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            for chip in [
                format!("L{level_num}"),
                format!("{tag_count} 标签"),
                if cap > 0 {
                    format!("cap {cap}")
                } else {
                    "cap 自动".to_owned()
                },
                format!("seed {seed}"),
            ] {
                chip_label(ui, &theme, &chip, false);
            }
            if dirty {
                chip_label(ui, &theme, "已手改", true);
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Ghost,
                ButtonSize::Sm,
                &format!("LoRA {active_loras}/{total_loras}"),
                None,
                true,
            )
            .on_hover_text("管理造型台 LoRA 与触发词")
            .clicked()
            {
                state.wardrobe.show_lora_manager = true;
            }
            if !generated.is_empty()
                && button_sized(
                    ui,
                    cx,
                    ButtonKind::Ghost,
                    ButtonSize::Sm,
                    &format!("结果 {}", generated.len()),
                    None,
                    true,
                )
                .on_hover_text("查看全部生成结果")
                .clicked()
            {
                state.wardrobe.show_gallery = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Ghost,
                    ButtonSize::Sm,
                    "",
                    Some(if collapsed {
                        "ChevronRight"
                    } else {
                        "ChevronDown"
                    }),
                    true,
                )
                .on_hover_text(if collapsed {
                    "展开（给上面的列表腾地方）"
                } else {
                    "收起（只看列表）"
                })
                .clicked()
                {
                    state.wardrobe.result_collapsed = !collapsed;
                }
            });
        });
        if collapsed {
            return;
        }
        ui.add_space(4.0);
        // 正文编辑
        let mut draft_edit = draft.clone();
        let resp = text_area(
            ui,
            &theme,
            &mut draft_edit,
            "点「抽一次」生成正文；也可以直接在这里微调",
            4,
            ui.available_width(),
        );
        if resp.changed() {
            state.wardrobe.draft = draft_edit;
        }
        if generating || !generated.is_empty() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                muted_label(
                    ui,
                    &theme,
                    if generating {
                        "正在生成…"
                    } else {
                        "最近生成"
                    },
                );
                if generating {
                    ui.add(egui::Spinner::new().size(12.0));
                }
                if let Some(first) = generated.first() {
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(56.0, 56.0), Sense::click());
                    state.ensure_image(&ctx, &first.path);
                    if let Some(tex) = state.textures.get(&first.path) {
                        let size = tex.resolution_vec2();
                        let (u0, v0, u1, v1) = cover_uv(size, rect.size());
                        ui.painter().image(
                            tex.id(),
                            rect,
                            Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1)),
                            egui::Color32::WHITE,
                        );
                    } else {
                        rounded_rect(ui.painter(), rect, 6, theme.surface_hover(), None);
                    }
                    if resp.on_hover_text("点击看大图").clicked() {
                        state.lightbox = Some(first.path.clone());
                    }
                }
            });
        }
        ui.add_space(4.0);
        // 动作行
        let output = to_apply_text(&draft, quality_prefix);
        let disabled = output.is_empty();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            let mut qp = quality_prefix;
            if checkbox(ui, &theme, &mut qp, "加画质前缀").changed() {
                state.wardrobe.ui.quality_prefix = qp;
                state.wardrobe_persist_state();
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "复制",
                Some("Copy"),
                !disabled,
            )
            .clicked()
            {
                ui.ctx().copy_text(output.clone());
                state.push_toast(
                    xyz_ui::widgets::ToastKind::Success,
                    "已复制",
                    format!("{} 个标签", count_tags(&output)),
                    now,
                );
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "追加",
                Some("Plus"),
                !disabled,
            )
            .clicked()
            {
                state.wardrobe_apply(&output, false, now);
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "替换",
                Some("Replace"),
                !disabled,
            )
            .clicked()
            {
                state.wardrobe_apply_confirm(&output, true, now);
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "工作台",
                Some("LayoutList"),
                !disabled,
            )
            .on_hover_text("拆进公共工作台（与 Anima 词库共用），可在那里补画师后再写入")
            .clicked()
            {
                state.wardrobe_to_workbench(&ctx, now);
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "图片管理",
                Some("FolderOpen"),
                true,
            )
            .on_hover_text("在浏览器打开造型台图片管理（造型台/日期）")
            .clicked()
            {
                state.wardrobe_open_image_manager(&ctx);
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "去 Anima 生图",
                Some("ArrowRight"),
                true,
            )
            .clicked()
            {
                state.switch_tab(&ctx, TabId::Anima);
            }
        });
        if !(notes.is_empty() && dropped.is_empty() && repaired.is_empty()) {
            ui.add_space(4.0);
            let mut summary = format!("报告 · {} 条说明", notes.len());
            if !dropped.is_empty() {
                summary.push_str(&format!(" · 削 {}", dropped.len()));
            }
            if !repaired.is_empty() {
                summary.push_str(&format!(" · 修 {}", repaired.len()));
            }
            egui::CollapsingHeader::new(
                egui::RichText::new(summary)
                    .font(fonts::regular(12.0))
                    .color(theme.muted()),
            )
            .id_salt("wd-result-notes")
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    for tag in &dropped {
                        chip_label(ui, &theme, &format!("削 {tag}"), false);
                    }
                    for tag in &repaired {
                        chip_label(ui, &theme, &format!("修 {tag}"), true);
                    }
                });
                for note in &notes {
                    ui.label(
                        egui::RichText::new(format!("· {note}"))
                            .font(fonts::regular(11.5))
                            .color(theme.muted()),
                    );
                }
            });
        }
    });
}

fn chip_label(ui: &mut Ui, theme: &Theme, label: &str, accent: bool) {
    let font = fonts::regular(11.0);
    let w = xyz_ui::widgets::text_width(ui, label, font.clone()) + 14.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 20.0), Sense::hover());
    rounded_rect(
        ui.painter(),
        rect,
        10,
        if accent {
            theme.accent_soft()
        } else {
            theme.surface_hover()
        },
        None,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        if accent {
            theme.accent()
        } else {
            theme.muted()
        },
    );
}

fn cover_uv(size: Vec2, target: Vec2) -> (f32, f32, f32, f32) {
    if size.x <= 0.0 || size.y <= 0.0 || target.x <= 0.0 || target.y <= 0.0 {
        return (0.0, 0.0, 1.0, 1.0);
    }
    let src_ratio = size.x / size.y;
    let dst_ratio = target.x / target.y;
    if src_ratio > dst_ratio {
        let w = dst_ratio / src_ratio;
        let u0 = (1.0 - w) / 2.0;
        (u0, 0.0, u0 + w, 1.0)
    } else {
        let h = src_ratio / dst_ratio;
        let v0 = (1.0 - h) / 2.0;
        (0.0, v0, 1.0, v0 + h)
    }
}

/// 干爽过滤抽屉（`WardrobeDrySkinBar.tsx`）。
pub fn dry_skin_bar(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let frame = egui::Frame::new()
        .fill(theme.surface_alt())
        .inner_margin(egui::Margin::symmetric(12, 8));
    let mut patch: Option<DryPatch> = None;
    let mut close = false;
    let out = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let dry = state.wardrobe.ui.dry_skin.clone();
        let active = skin_moisture_ban_set(Some(&dry.groups.join(",")), Some(&dry.only_tags));
        let all_count = skin_moisture_all_tags().len();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
            let mut enabled = dry.enabled;
            if checkbox(
                ui,
                &theme,
                &mut enabled,
                "干爽过滤（成品层剔除「皮肤水珠」词条）",
            )
            .changed()
            {
                patch = Some(Box::new(move |d| d.enabled = enabled));
            }
            muted_label(
                ui,
                &theme,
                &format!(
                    "已选 {} / {all_count} 条 · 默认关，关闭时零影响",
                    active.len()
                ),
            );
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
                .on_hover_text("关闭干爽过滤面板")
                .clicked()
                {
                    close = true;
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
            for (_id, zh, tags) in skin_moisture_group_options() {
                let on = !tags.is_empty() && tags.iter().all(|t| active.contains(t));
                let mut checked = on;
                let resp = checkbox(ui, &theme, &mut checked, &format!("{zh}（{}）", tags.len()))
                    .on_hover_text(tags.join(" / "));
                if resp.changed() {
                    let mut next = active.clone();
                    for tag in &tags {
                        if on {
                            next.remove(tag);
                        } else {
                            next.insert(tag.clone());
                        }
                    }
                    let only = skin_moisture_only_tags_from_set(&next);
                    patch = Some(Box::new(move |d| d.only_tags = only.clone()));
                }
            }
            for (label, action) in [("全选", 0), ("清空", 1), ("按组（默认）", 2)] {
                if button_sized(ui, cx, ButtonKind::Ghost, ButtonSize::Sm, label, None, true)
                    .clicked()
                {
                    patch = Some(match action {
                        0 => {
                            let only = skin_moisture_only_tags_from_set(&skin_moisture_all_tags());
                            Box::new(move |d| d.only_tags = only.clone())
                        }
                        1 => Box::new(|d| d.only_tags = "none".to_owned()),
                        _ => Box::new(|d| d.only_tags = String::new()),
                    });
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            for gid in WARDROBE_DRY_SKIN_GROUPS {
                for (en, zh) in skin_moisture_items(gid) {
                    let on = active.contains(&en);
                    let resp = pill(ui, &theme, &zh, on).on_hover_text(format!(
                        "{en}{}",
                        if on {
                            " · 已加入剔除"
                        } else {
                            " · 点击加入剔除"
                        }
                    ));
                    if resp.clicked() {
                        let mut next = active.clone();
                        if on {
                            next.remove(&en);
                        } else {
                            next.insert(en.clone());
                        }
                        let only = skin_moisture_only_tags_from_set(&next);
                        patch = Some(Box::new(move |d| d.only_tags = only.clone()));
                    }
                }
            }
        });
        muted_label(
            ui,
            &theme,
            "流泪场景（泪光特写）例外：出现 tears / crying 等标记时仍保留 glistening skin。",
        );
    });
    let rect = out.response.rect;
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, theme.border()),
    );
    if let Some(patch) = patch {
        state.wardrobe_set_dry_skin(patch);
    }
    if close {
        state.wardrobe.show_dry = false;
    }
}

/// 生成结果画廊（`WardrobeGenerationGallery.tsx`）。
pub fn gallery_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    if !state.wardrobe.show_gallery {
        return;
    }
    let theme = cx.theme.clone();
    let images = state.wardrobe.generated_images.clone();
    let generating = state.wardrobe.generating || state.wardrobe.loop_running;
    let done = state.wardrobe.loop_done;
    let total = state.wardrobe.loop_total;
    let mut close = false;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("wardrobe-gallery-modal"),
        &format!("造型台生成结果 · {}", images.len()),
        980.0,
        |ui, cx| {
            let head = if generating {
                format!("连续生图中 {done}/{total} · 已完成 {} 张", images.len())
            } else {
                format!("共 {} 张", images.len())
            };
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(head)
                        .font(fonts::regular(12.0))
                        .color(theme.text()),
                );
                muted_label(ui, &theme, "最新在前 · 点击任意一张查看大图");
            });
            ui.add_space(6.0);
            if images.is_empty() {
                muted_label(ui, &theme, "还没有生成结果");
            } else {
                let gap = 8.0;
                let inner_w = ui.available_width();
                let cell = 150.0;
                let cols = (((inner_w + gap) / (cell + gap)).floor() as usize).max(1);
                egui::ScrollArea::vertical()
                    .id_salt("wd-gallery-scroll")
                    .max_height(420.0)
                    .show(ui, |ui| {
                        let mut index = 0;
                        while index < images.len() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for _ in 0..cols {
                                    if index >= images.len() {
                                        break;
                                    }
                                    let image = &images[index];
                                    let badge = format!("#{}", images.len() - index);
                                    index += 1;
                                    let (rect, resp) =
                                        ui.allocate_exact_size(Vec2::splat(cell), Sense::click());
                                    state.ensure_image(ctx, &image.path);
                                    if let Some(tex) = state.textures.get(&image.path) {
                                        let size = tex.resolution_vec2();
                                        let (u0, v0, u1, v1) = cover_uv(size, rect.size());
                                        ui.painter().image(
                                            tex.id(),
                                            rect,
                                            Rect::from_min_max(
                                                egui::pos2(u0, v0),
                                                egui::pos2(u1, v1),
                                            ),
                                            egui::Color32::WHITE,
                                        );
                                    } else {
                                        rounded_rect(
                                            ui.painter(),
                                            rect,
                                            8,
                                            theme.surface_hover(),
                                            None,
                                        );
                                    }
                                    let badge_rect = Rect::from_min_size(
                                        egui::pos2(rect.right() - 36.0, rect.bottom() - 20.0),
                                        Vec2::new(30.0, 16.0),
                                    );
                                    rounded_rect(
                                        ui.painter(),
                                        badge_rect,
                                        4,
                                        theme.overlay_dark(),
                                        None,
                                    );
                                    ui.painter().text(
                                        badge_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        badge,
                                        fonts::regular(10.5),
                                        theme.white(),
                                    );
                                    if resp.on_hover_text("查看大图").clicked() {
                                        state.lightbox = Some(image.path.clone());
                                    }
                                }
                            });
                        }
                    });
            }
            modal_actions(ui, |ui| {
                muted_label(ui, &theme, &format!("共 {} 张", images.len()));
                if button(ui, cx, ButtonKind::Primary, "关闭", None, true).clicked() {
                    close = true;
                }
            });
        },
    );
    if close || outcome.closed || !outcome.open {
        state.wardrobe.show_gallery = false;
    }
}

/// 造型台 LoRA 与触发词弹窗（`WardrobeLoraSection.tsx`）。
pub fn lora_manager_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    if !state.wardrobe.show_lora_manager {
        return;
    }
    let theme = cx.theme.clone();
    let mut close = false;
    let mut open_picker = false;
    let mut changed = false;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("wardrobe-lora-modal"),
        "造型台 LoRA 与触发词",
        860.0,
        |ui, cx| {
            let loras = state.wardrobe.generation.params.base.loras.clone();
            let active_count = loras.iter().filter(|l| l.active).count();
            let triggers = wardrobe_trigger_words(&state.wardrobe.generation);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                ui.label(
                    egui::RichText::new(format!(
                        "造型台 LoRA · 启用 {active_count} / {}",
                        loras.len()
                    ))
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
                );
                muted_label(
                    ui,
                    &theme,
                    &format!("触发词当前会追加 {} 个", triggers.len()),
                );
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "添加 LoRA",
                    Some("Plus"),
                    true,
                )
                .clicked()
                {
                    open_picker = true;
                }
            });
            let mut auto_trigger = state.wardrobe.generation.auto_trigger;
            if checkbox(ui, &theme, &mut auto_trigger, "自动加入触发词")
                .on_hover_text("生成时把启用 LoRA 的触发词追加到正向提示词末尾")
                .changed()
            {
                state.wardrobe.generation.auto_trigger = auto_trigger;
                changed = true;
            }
            muted_label(
                ui,
                &theme,
                "LoRA 卡片与全局生图页一致；启停 / 强度 / 移除都只修改造型台自己的 LoRA 栈。",
            );
            ui.add_space(4.0);
            egui::ScrollArea::vertical()
                .id_salt("wd-lora-scroll")
                .max_height(300.0)
                .show(ui, |ui| {
                    if loras.is_empty() {
                        muted_label(ui, &theme, "还没有 LoRA，点「添加 LoRA」从 LoRA 库选一个。");
                    }
                    for lora in &loras {
                        let mut lora = lora.clone();
                        let mut row_changed = false;
                        let frame = egui::Frame::new()
                            .fill(theme.surface_alt())
                            .stroke(Stroke::new(1.0, theme.border()))
                            .corner_radius(8)
                            .inner_margin(egui::Margin::symmetric(10, 6));
                        frame.show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let mut active = lora.active;
                                if checkbox(ui, &theme, &mut active, "").changed() {
                                    lora.active = active;
                                    row_changed = true;
                                }
                                let label = lora
                                    .display_name
                                    .clone()
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or_else(|| lora.name.clone());
                                ui.label(
                                    egui::RichText::new(label)
                                        .font(fonts::regular(12.5))
                                        .color(theme.text()),
                                )
                                .on_hover_text(&lora.name);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if button_sized(
                                        ui,
                                        cx,
                                        ButtonKind::Ghost,
                                        ButtonSize::Sm,
                                        "",
                                        Some("Trash2"),
                                        true,
                                    )
                                    .on_hover_text("移除")
                                    .clicked()
                                    {
                                        state
                                            .wardrobe
                                            .generation
                                            .params
                                            .base
                                            .loras
                                            .retain(|l| l.name != lora.name);
                                        changed = true;
                                    }
                                    ui.label(
                                        egui::RichText::new(format!("{:.2}", lora.clip_strength))
                                            .font(fonts::regular(11.0))
                                            .color(theme.muted()),
                                    );
                                    let mut clip = lora.clip_strength as f32;
                                    if slider_f32(ui, &theme, &mut clip, -10.0..=10.0, "", 110.0)
                                        .changed()
                                    {
                                        lora.clip_strength =
                                            ((clip as f64) * 100.0).round() / 100.0;
                                        row_changed = true;
                                    }
                                    ui.label(
                                        egui::RichText::new(format!("{:.2}", lora.strength))
                                            .font(fonts::regular(11.0))
                                            .color(theme.muted()),
                                    );
                                    let mut strength = lora.strength as f32;
                                    if slider_f32(
                                        ui,
                                        &theme,
                                        &mut strength,
                                        -10.0..=10.0,
                                        "",
                                        110.0,
                                    )
                                    .changed()
                                    {
                                        lora.strength = ((strength as f64) * 100.0).round() / 100.0;
                                        row_changed = true;
                                    }
                                    muted_label(ui, &theme, "强度");
                                });
                            });
                        });
                        if row_changed {
                            if let Some(existing) = state
                                .wardrobe
                                .generation
                                .params
                                .base
                                .loras
                                .iter_mut()
                                .find(|l| l.name == lora.name)
                            {
                                existing.active = lora.active;
                                existing.strength = lora.strength;
                                existing.clip_strength = lora.clip_strength;
                            }
                            changed = true;
                        }
                    }
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("LoRA 触发词")
                            .font(fonts::bold(12.0))
                            .color(theme.text()),
                    );
                    muted_label(ui, &theme, "逗号分隔、失焦保存");
                    let names: Vec<String> = state
                        .wardrobe
                        .generation
                        .params
                        .base
                        .loras
                        .iter()
                        .map(|l| l.name.clone())
                        .collect();
                    for name in &names {
                        let current = state
                            .wardrobe
                            .generation
                            .params
                            .base
                            .loras
                            .iter()
                            .find(|l| &l.name == name)
                            .map(|l| l.trigger_words.join(", "))
                            .unwrap_or_default();
                        let draft = state
                            .wardrobe
                            .lora_trigger_drafts
                            .entry(name.clone())
                            .or_insert_with(|| current.clone())
                            .clone();
                        let mut edit = draft;
                        ui.horizontal(|ui| {
                            let label = state
                                .wardrobe
                                .generation
                                .params
                                .base
                                .loras
                                .iter()
                                .find(|l| &l.name == name)
                                .and_then(|l| l.display_name.clone())
                                .filter(|s| !s.is_empty())
                                .unwrap_or_else(|| name.clone());
                            let shown =
                                xyz_ui::widgets::ellipsize(ui, &label, fonts::regular(12.0), 200.0);
                            ui.label(
                                egui::RichText::new(shown)
                                    .font(fonts::regular(12.0))
                                    .color(theme.text()),
                            )
                            .on_hover_text(name);
                            let resp = text_input(
                                ui,
                                &theme,
                                &mut edit,
                                "触发词（逗号分隔）",
                                ui.available_width().max(120.0),
                            );
                            state
                                .wardrobe
                                .lora_trigger_drafts
                                .insert(name.clone(), edit.clone());
                            let enter =
                                resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if resp.lost_focus() || enter {
                                let words = parse_triggers(&edit);
                                if let Some(lora) = state
                                    .wardrobe
                                    .generation
                                    .params
                                    .base
                                    .loras
                                    .iter_mut()
                                    .find(|l| &l.name == name)
                                {
                                    if lora.trigger_words != words {
                                        lora.trigger_words = words;
                                        changed = true;
                                    }
                                }
                            }
                        });
                    }
                    let manual_current = state.wardrobe.generation.manual_triggers.join(", ");
                    let mut manual = state.wardrobe.manual_trigger_draft.clone();
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("手动触发词")
                                .font(fonts::regular(12.0))
                                .color(theme.text()),
                        );
                        let resp = text_input(
                            ui,
                            &theme,
                            &mut manual,
                            "不绑定 LoRA 的额外触发词",
                            ui.available_width().max(120.0),
                        );
                        state.wardrobe.manual_trigger_draft = manual.clone();
                        let enter =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if resp.lost_focus() || enter {
                            let words = parse_triggers(&manual);
                            if state.wardrobe.generation.manual_triggers != words {
                                state.wardrobe.generation.manual_triggers = words;
                                changed = true;
                            }
                        }
                    });
                    let _ = manual_current;
                });
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Primary, "完成", None, true).clicked() {
                    close = true;
                }
            });
        },
    );
    if changed {
        state.wardrobe_persist_generation();
    }
    if open_picker {
        state.wardrobe.lora_picker_open = true;
        if !state.lora_tab.loaded_once && !state.lora_tab.loading {
            crate::screens::lora::spawn_lora_list(
                ctx,
                state,
                "loras".to_owned(),
                xyz_core::lora_manager::LoraQueryState::default(),
                false,
                false,
            );
        }
    }
    if close || outcome.closed || !outcome.open {
        state.wardrobe.show_lora_manager = false;
    }
    let _ = now;
}

/// 简易 LoRA 选择器（造型台专用插入目标）。
pub fn lora_picker_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    if !state.wardrobe.lora_picker_open {
        return;
    }
    let theme = cx.theme.clone();
    let mut close = false;
    let mut insert: Option<xyz_core::lora_manager::LoraItem> = None;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("wardrobe-lora-picker"),
        "简易 LoRA 管理器 · 添加到「造型台」",
        720.0,
        |ui, cx| {
            let mut query = state.wardrobe.lora_picker_query.clone();
            if text_input(ui, &theme, &mut query, "搜索 LoRA", ui.available_width()).changed() {
                state.wardrobe.lora_picker_query = query;
            }
            let q = state.wardrobe.lora_picker_query.trim().to_lowercase();
            ui.add_space(4.0);
            if state.lora_tab.loading && state.lora_tab.result.items.is_empty() {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(14.0));
                    muted_label(ui, &theme, "正在加载 LoRA 列表…");
                });
            }
            let items: Vec<xyz_core::lora_manager::LoraItem> = state
                .lora_tab
                .result
                .items
                .iter()
                .filter(|item| {
                    q.is_empty()
                        || item.model_name.to_lowercase().contains(&q)
                        || item.file_name.to_lowercase().contains(&q)
                })
                .cloned()
                .collect();
            if items.is_empty() && !state.lora_tab.loading {
                muted_label(ui, &theme, "没有匹配的 LoRA");
            }
            egui::ScrollArea::vertical()
                .id_salt("wd-lora-picker-scroll")
                .max_height(360.0)
                .show(ui, |ui| {
                    for item in &items {
                        ui.horizontal(|ui| {
                            let label = if item.model_name.is_empty() {
                                item.file_name.clone()
                            } else {
                                item.model_name.clone()
                            };
                            let shown =
                                xyz_ui::widgets::ellipsize(ui, &label, fonts::regular(12.5), 480.0);
                            ui.label(
                                egui::RichText::new(shown)
                                    .font(fonts::regular(12.5))
                                    .color(theme.text()),
                            )
                            .on_hover_text(&item.file_path);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Primary,
                                    ButtonSize::Sm,
                                    "添加",
                                    None,
                                    true,
                                )
                                .clicked()
                                {
                                    insert = Some(item.clone());
                                }
                            });
                        });
                    }
                });
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked() {
                    close = true;
                }
            });
        },
    );
    if let Some(item) = insert {
        state.lora_insert(ctx, &item, "wardrobe", 1.0);
        state.wardrobe_persist_generation();
        let _ = now;
    }
    if close || outcome.closed || !outcome.open {
        state.wardrobe.lora_picker_open = false;
    }
}

/// 造型台生图设置弹窗（`WardrobeGenerationSettings.tsx`）。
pub fn generation_settings_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    if !state.wardrobe.show_settings {
        return;
    }
    let theme = cx.theme.clone();
    let options = state.default_tab.options.clone();
    let mut close = false;
    let mut changed = false;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("wardrobe-settings-modal"),
        "造型台生图设置",
        860.0,
        |ui, cx| {
            muted_label(
                ui,
                &theme,
                "只作用于造型台「一键生图 / 连续生图」 · 与 Anima 及其他模板互不影响",
            );
            ui.add_space(4.0);
            let body_h = (ctx.content_rect().height() * 0.86 - 170.0).clamp(240.0, 520.0);
            egui::ScrollArea::vertical()
                .id_salt("wd-settings-scroll")
                .max_height(body_h)
                .min_scrolled_height(body_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let params = &mut state.wardrobe.generation.params;
                    // 模型栈
                    section_head(ui, &theme, "模型栈", "UNet / CLIP / VAE");
                    let gap = 10.0;
                    let col_w = ((ui.available_width() - gap) / 2.0).max(140.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        field(ui, &theme, "UNet 模型", |ui| {
                            if select_or_input(
                                ui,
                                &theme,
                                "wd-unet",
                                &mut params.model_stack.unet_name,
                                &options.unets,
                                col_w,
                            ) {
                                changed = true;
                            }
                        });
                        field(ui, &theme, "CLIP 模型", |ui| {
                            if select_or_input(
                                ui,
                                &theme,
                                "wd-clip",
                                &mut params.model_stack.clip_name,
                                &options.clips,
                                col_w,
                            ) {
                                changed = true;
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        field(ui, &theme, "CLIP 类型", |ui| {
                            if select_or_input(
                                ui,
                                &theme,
                                "wd-clip-type",
                                &mut params.model_stack.clip_type,
                                &options.clip_types,
                                col_w,
                            ) {
                                changed = true;
                            }
                        });
                        field(ui, &theme, "VAE", |ui| {
                            if select_or_input(
                                ui,
                                &theme,
                                "wd-vae",
                                &mut params.model_stack.vae_name,
                                &options.vaes,
                                col_w,
                            ) {
                                changed = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    // 尺寸与采样
                    section_head(ui, &theme, "尺寸与采样", "画幅 / 分辨率 / 步数 / CFG / seed");
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                        muted_label(ui, &theme, "画幅");
                        for (label, w, h) in FRAME_RATIOS {
                            let on = params.base.width == w && params.base.height == h;
                            if pill(ui, &theme, label, on)
                                .on_hover_text(format!("{label} · {w}×{h}"))
                                .clicked()
                            {
                                params.base.width = w;
                                params.base.height = h;
                                changed = true;
                            }
                        }
                    });
                    let mut preset_label =
                        find_resolution_preset(params.base.width, params.base.height);
                    let mut preset_opts: Vec<(String, String)> = RESOLUTION_PRESETS
                        .iter()
                        .map(|(label, _, _)| ((*label).to_owned(), (*label).to_owned()))
                        .collect();
                    preset_opts.push(("custom".to_owned(), "自定义".to_owned()));
                    let pairs: Vec<(String, &str)> = preset_opts
                        .iter()
                        .map(|(v, l)| (v.clone(), l.as_str()))
                        .collect();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        field(ui, &theme, "宽高预设", |ui| {
                            if select(
                                ui,
                                &theme,
                                "wd-res-preset",
                                &mut preset_label,
                                &pairs,
                                col_w,
                            ) {
                                if let Some((_, w, h)) =
                                    RESOLUTION_PRESETS.iter().find(|(l, _, _)| *l == preset_label)
                                {
                                    params.base.width = *w;
                                    params.base.height = *h;
                                    changed = true;
                                }
                            }
                        });
                        field(ui, &theme, "宽", |ui| {
                            if number_input(ui, &theme, &mut params.base.width, 16..=4096, col_w)
                                .changed()
                            {
                                changed = true;
                            }
                        });
                        field(ui, &theme, "高", |ui| {
                            if number_input(ui, &theme, &mut params.base.height, 16..=4096, col_w)
                                .changed()
                            {
                                changed = true;
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        field(ui, &theme, "Steps", |ui| {
                            if number_input(ui, &theme, &mut params.base.steps, 1..=150, col_w)
                                .changed()
                            {
                                changed = true;
                            }
                        });
                        field(ui, &theme, "CFG", |ui| {
                            let mut cfg = params.base.cfg;
                            let resp = ui.add_sized(
                                [col_w, 34.0],
                                egui::DragValue::new(&mut cfg)
                                    .range(0.0..=30.0)
                                    .speed(0.1)
                                    .max_decimals(2)
                                    .update_while_editing(false),
                            );
                            if resp.changed() {
                                params.base.cfg = cfg;
                                changed = true;
                            }
                        });
                        field(ui, &theme, "采样器", |ui| {
                            if select_or_input(
                                ui,
                                &theme,
                                "wd-sampler",
                                &mut params.base.sampler_name,
                                &options.samplers,
                                col_w,
                            ) {
                                changed = true;
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        field(ui, &theme, "调度器", |ui| {
                            if select_or_input(
                                ui,
                                &theme,
                                "wd-scheduler",
                                &mut params.base.scheduler,
                                &options.schedulers,
                                col_w,
                            ) {
                                changed = true;
                            }
                        });
                        field(
                            ui,
                            &theme,
                            if params.base.randomize_seed {
                                "Seed（随机生成）"
                            } else {
                                "Seed"
                            },
                            |ui| {
                                let mut seed = params.base.seed as i64;
                                let resp = ui.add_enabled_ui(!params.base.randomize_seed, |ui| {
                                    number_input(ui, &theme, &mut seed, 0..=2_147_483_647, col_w)
                                });
                                if resp.inner.changed() {
                                    params.base.seed = seed as f64;
                                    changed = true;
                                }
                            },
                        );
                        let mut randomize = params.base.randomize_seed;
                        if checkbox(ui, &theme, &mut randomize, "每次随机 seed").changed() {
                            params.base.randomize_seed = randomize;
                            changed = true;
                        }
                    });
                    ui.add_space(6.0);
                    // 阶段
                    section_head(ui, &theme, "阶段", "预设只改阶段开关");
                    let current_preset = match_anima_preset(&params.stages).to_owned();
                    let labels = anima_preset_labels();
                    let preset_pairs: Vec<(String, &str)> = labels
                        .iter()
                        .map(|(id, label, _)| ((*id).to_owned(), *label))
                        .collect();
                    let mut selected = current_preset.clone();
                    ui.horizontal(|ui| {
                        field(ui, &theme, "阶段预设", |ui| {
                            if select(
                                ui,
                                &theme,
                                "wd-stage-preset",
                                &mut selected,
                                &preset_pairs,
                                200.0,
                            ) && selected != "custom"
                            {
                                params.stages = anima_stage_preset(&selected);
                                changed = true;
                            }
                        });
                    });
                    let mut toggle: Option<&'static str> = None;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                        for (key, label) in ANIMA_STAGE_META {
                            if key == "img2img" {
                                continue;
                            }
                            if pill(ui, &theme, label, params.stages.get(key)).clicked() {
                                toggle = Some(key);
                            }
                        }
                    });
                    if let Some(key) = toggle {
                        let next = !params.stages.get(key);
                        params.stages.set(key, next);
                        changed = true;
                    }
                    muted_label(ui, &theme, "图生图阶段在造型台固定关闭，避免误用 Anima 面板的参考图。");
                    ui.add_space(6.0);
                    // 反向提示词
                    section_head(ui, &theme, "反向提示词", "可选");
                    if text_area(
                        ui,
                        &theme,
                        &mut params.base.negative_prompt,
                        "",
                        3,
                        ui.available_width(),
                    )
                    .changed()
                    {
                        changed = true;
                    }
                    ui.add_space(6.0);
                    // 放大与精修
                    section_head(ui, &theme, "放大与精修", "按需开启");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        field(ui, &theme, "放大模型", |ui| {
                            if select_or_input(
                                ui,
                                &theme,
                                "wd-upscale-model",
                                &mut params.hires.model_name,
                                &options.upscale_models,
                                col_w,
                            ) {
                                changed = true;
                            }
                        });
                        field(ui, &theme, "放大①百分比", |ui| {
                            let mut v = params.hires.pre_percent;
                            let resp = ui.add_sized(
                                [col_w, 34.0],
                                egui::DragValue::new(&mut v)
                                    .range(1.0..=400.0)
                                    .speed(5.0)
                                    .max_decimals(1)
                                    .update_while_editing(false),
                            );
                            if resp.changed() {
                                params.hires.pre_percent = v;
                                changed = true;
                            }
                        });
                        field(ui, &theme, "放大②百分比", |ui| {
                            let mut v = params.hires.post_percent;
                            let resp = ui.add_sized(
                                [col_w, 34.0],
                                egui::DragValue::new(&mut v)
                                    .range(1.0..=400.0)
                                    .speed(5.0)
                                    .max_decimals(1)
                                    .update_while_editing(false),
                            );
                            if resp.changed() {
                                params.hires.post_percent = v;
                                changed = true;
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        field(ui, &theme, "精修步数", |ui| {
                            if number_input(ui, &theme, &mut params.refine.steps, 1..=150, col_w)
                                .changed()
                            {
                                changed = true;
                            }
                        });
                        field(ui, &theme, "精修 CFG", |ui| {
                            let mut v = params.refine.cfg;
                            let resp = ui.add_sized(
                                [col_w, 34.0],
                                egui::DragValue::new(&mut v)
                                    .range(0.0..=30.0)
                                    .speed(0.1)
                                    .max_decimals(2)
                                    .update_while_editing(false),
                            );
                            if resp.changed() {
                                params.refine.cfg = v;
                                changed = true;
                            }
                        });
                        field(ui, &theme, "精修重绘", |ui| {
                            let mut v = params.refine.denoise;
                            let resp = ui.add_sized(
                                [col_w, 34.0],
                                egui::DragValue::new(&mut v)
                                    .range(0.0..=1.0)
                                    .speed(0.01)
                                    .max_decimals(2)
                                    .update_while_editing(false),
                            );
                            if resp.changed() {
                                params.refine.denoise = v;
                                changed = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    // 连续生图
                    section_head(ui, &theme, "连续生图", "每轮重新抽词并生成");
                    ui.horizontal(|ui| {
                        field(ui, &theme, "连续次数", |ui| {
                            let mut count = state.wardrobe.generation.continuous_count;
                            if number_input(
                                ui,
                                &theme,
                                &mut count,
                                1..=WARDROBE_CONTINUOUS_MAX,
                                120.0,
                            )
                            .changed()
                            {
                                state.wardrobe.generation.continuous_count =
                                    count.clamp(1, WARDROBE_CONTINUOUS_MAX);
                                changed = true;
                            }
                        });
                        muted_label(
                            ui,
                            &theme,
                            "连续生图会每轮重新抽一次词条（临时随机种子，不改面板 seed），再按当前参数逐张生成。",
                        );
                    });
                });
            modal_actions(ui, |ui| {
                muted_label(ui, &theme, "修改会即时保存");
                if button(ui, cx, ButtonKind::Primary, "完成", None, true).clicked() {
                    close = true;
                }
            });
        },
    );
    if changed {
        state.wardrobe_persist_generation();
    }
    if close || outcome.closed || !outcome.open {
        state.wardrobe.show_settings = false;
    }
}

fn section_head(ui: &mut Ui, theme: &Theme, title: &str, hint: &str) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .font(fonts::bold(13.0))
                .color(theme.text()),
        );
        muted_label(ui, theme, hint);
    });
    divider(ui, theme);
    ui.add_space(4.0);
}

fn select_or_input(
    ui: &mut Ui,
    theme: &Theme,
    id: impl std::hash::Hash + std::fmt::Debug,
    value: &mut String,
    list: &[String],
    width: f32,
) -> bool {
    if list.is_empty() {
        return text_input(ui, theme, value, "模型文件名", width).changed();
    }
    let mut labels = list.to_vec();
    if !value.is_empty() && !list.contains(value) {
        labels.insert(0, value.clone());
    }
    let opts: Vec<(String, &str)> = labels.iter().map(|v| (v.clone(), v.as_str())).collect();
    let mut current = value.clone();
    if select(ui, theme, id, &mut current, &opts, width) {
        *value = current;
        true
    } else {
        false
    }
}

/// 确认弹窗（覆盖 Anima 提示词 / 更新公共工作台）。
pub fn confirm_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let Some(confirm) = state.wardrobe.confirm.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let (title, message, confirm_label) = match &confirm {
        WardrobeConfirm::OverwritePrompt { message, .. } => {
            ("覆盖 Anima 提示词", message.clone(), "覆盖")
        }
        WardrobeConfirm::SendToWorkbench { .. } => (
            "更新公共工作台",
            "造型台结果会替换工作台里的质量 / 角色 / 服装 / 背景 / 姿势分区，「额外」追加、画师与手改内容保留。继续吗？"
                .to_owned(),
            "继续",
        ),
    };
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("wardrobe-confirm-modal"),
        title,
        440.0,
        |ui, cx| {
            muted_label(ui, &theme, &message);
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Primary, confirm_label, None, true).clicked() {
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
            state.wardrobe.confirm = None;
            match confirm {
                WardrobeConfirm::OverwritePrompt { text, .. } => {
                    state.wardrobe_apply(&text, true, now);
                }
                WardrobeConfirm::SendToWorkbench { split } => {
                    state.wardrobe_send_to_workbench(ctx, &split, now);
                }
            }
        }
        Some(false) => state.wardrobe.confirm = None,
        None => {
            if outcome.closed || !outcome.open {
                state.wardrobe.confirm = None;
            }
        }
    }
}

#[allow(dead_code)]
fn _unused(_: &WardrobeState, _: &LoraSelection, _: &AnimaStageToggles, _: &str) {
    let _ = build_wardrobe_prompt;
}
