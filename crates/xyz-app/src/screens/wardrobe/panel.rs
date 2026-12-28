//! 造型台主面板（`WardrobePanel.tsx`）：标题栏 / 工具条 / 左参数树 / 右视图 / 结果区。

use egui::{Align, Context, Layout, Sense, Stroke, Ui, Vec2};
use xyz_core::wardrobe::characters::hair_pick_options;
use xyz_core::wardrobe::outfit_style::style_choices;
use xyz_core::wardrobe::scenes::scene_list;
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, checkbox, muted_label, pill, rounded_rect, select, text_area, text_input,
    ButtonKind, ButtonSize, UiCtx,
};

use crate::screens::wardrobe::persist::{
    WARDROBE_BREAST_SIZES, WARDROBE_HAIR_PICKS, WARDROBE_LEVELS, WARDROBE_TAG_CAPS,
};
use crate::screens::wardrobe::{self, level_label_of, level_num_of, WardrobeState};
use crate::state::AppState;

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    if state.wardrobe.data_error.is_some() || state.wardrobe.data.is_none() {
        return;
    }
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    header(ui, cx, state, &theme, &ctx, now);
    ui.add_space(6.0);
    toolbar(ui, cx, state, &theme, &ctx);
    if state.wardrobe.show_dry {
        ui.add_space(6.0);
        wardrobe::result::dry_skin_bar(ui, cx, state);
    }
    ui.add_space(8.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);

    if let Some(err) = state.wardrobe.data_error.clone() {
        let frame = egui::Frame::new()
            .fill(theme.surface_alt())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(18, 24));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new(format!("造型台数据加载失败：{err}"))
                        .font(fonts::regular(13.0))
                        .color(theme.danger()),
                );
                ui.add_space(8.0);
                if button(
                    ui,
                    cx,
                    ButtonKind::Primary,
                    "重新加载",
                    Some("RefreshCw"),
                    true,
                )
                .clicked()
                {
                    state.wardrobe.data_error = None;
                    state.wardrobe.data_loading = false;
                    state.wardrobe.data = None;
                }
            });
        });
        return;
    }
    if state.wardrobe.data.is_none() {
        let frame = egui::Frame::new()
            .fill(theme.surface_alt())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(12)
            .inner_margin(egui::Margin::symmetric(18, 24));
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.add(egui::Spinner::new().size(18.0));
                ui.add_space(6.0);
                muted_label(ui, &theme, "正在加载词库 / 角色库 / 场景库…");
            });
        });
        return;
    }

    body(ui, cx, state, &theme, &ctx);

    wardrobe::result::generation_settings_modal(&ctx, cx, state);
    wardrobe::result::lora_manager_modal(&ctx, cx, state, now);
    wardrobe::result::lora_picker_modal(&ctx, cx, state, now);
    wardrobe::result::gallery_modal(&ctx, cx, state);
    wardrobe::chars::outfit_dialog(&ctx, cx, state, now);
    wardrobe::result::confirm_modal(&ctx, cx, state, now);
}

fn header(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        cx.icon(ui, "Shirt", rect, theme.accent());
        ui.label(
            egui::RichText::new("Anima 造型台")
                .font(fonts::bold(17.0))
                .color(theme.text()),
        );
        // 档位条（`.wd-level-bar`：外框 + 内部按钮）
        let level_frame = egui::Frame::new()
            .fill(theme.surface_alt())
            .stroke(Stroke::new(1.0, theme.border()))
            .corner_radius(9)
            .inner_margin(egui::Margin::symmetric(3, 3));
        level_frame.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for level in WARDROBE_LEVELS {
                    let num = level_num_of(level);
                    let label = level_label_of(level);
                    let active = state.wardrobe.ui.level == level && !state.wardrobe.ui.random_level;
                    if level_button(ui, theme, &format!("L{num} {label}"), active, false)
                        .on_hover_text(format!("L{num} · {label}"))
                        .clicked()
                    {
                        state.wardrobe.ui.level = level.to_owned();
                        state.wardrobe.ui.random_level = false;
                        state.wardrobe_persist_state();
                    }
                }
                let random_on = state.wardrobe.ui.random_level;
                if level_button(ui, theme, "随机", random_on, true)
                    .on_hover_text("随机档位：每次抽取从 L0-L4 中随机，连续生图时每轮都可能不同")
                    .clicked()
                {
                    state.wardrobe.ui.random_level = !random_on;
                    state.wardrobe_persist_state();
                }
                let auto_on = state.wardrobe.ui.ui.auto_level;
                if level_button(
                    ui,
                    theme,
                    if auto_on { "开 自动" } else { "关 自动" },
                    auto_on,
                    false,
                )
                .on_hover_text(if auto_on {
                    "等级自动同步：套用场景 / 服装时把档位抬到该条目档位（只升不降，随机抽中不动）· 点按关闭"
                } else {
                    "等级自动同步已关闭：套用场景 / 服装不再改动档位 · 点按开启"
                })
                .clicked()
                {
                    state.wardrobe.ui.ui.auto_level = !auto_on;
                    state.wardrobe_persist_state();
                }
            });
        });
        // seed
        muted_label(ui, theme, "seed");
        let mut seed = state.wardrobe.ui.seed;
        let seed_resp = ui.add_sized(
            [104.0, 30.0],
            egui::DragValue::new(&mut seed)
                .range(-1..=2_147_483_647)
                .speed(1.0)
                .update_while_editing(false),
        );
        if seed_resp
            .on_hover_text("-1 = 每次重抽；固定数字 = 可复现")
            .changed()
        {
            state.wardrobe.ui.seed = seed;
            state.wardrobe_persist_state();
        }
        if button_sized(ui, cx, ButtonKind::Ghost, ButtonSize::Sm, "", Some("Dice5"), true)
            .on_hover_text("随机一个 seed")
            .clicked()
        {
            state.wardrobe.ui.seed = xyz_core::anima_library::random_seed();
            state.wardrobe_persist_state();
        }
        // 抽一次
        let busy = state.wardrobe.generating || state.wardrobe.loop_running;
        if button_sized(
            ui,
            cx,
            ButtonKind::Primary,
            ButtonSize::Md,
            "抽一次",
            Some("Play"),
            !busy,
        )
        .clicked()
        {
            state.wardrobe_run(ctx, None, now);
        }
        // 一键生图
        let draft_empty = state.wardrobe.draft.trim().is_empty();
        let generating = state.wardrobe.generating && !state.wardrobe.loop_running;
        if button_sized(
            ui,
            cx,
            ButtonKind::Primary,
            ButtonSize::Md,
            if generating { "生成中…" } else { "一键生图" },
            Some(if generating { "Loader2" } else { "Sparkles" }),
            !draft_empty && !busy,
        )
        .on_hover_text("用当前抽取结果直接生成（沿用造型台自己的模型 / 尺寸 / 采样参数与 LoRA）")
        .clicked()
        {
            state.wardrobe_generate(ctx, now);
        }
        // 连抽
        let loop_running = state.wardrobe.loop_running;
        let count = state.wardrobe.generation.continuous_count;
        let label = if loop_running {
            format!("停止 {}/{}", state.wardrobe.loop_done, state.wardrobe.loop_total)
        } else {
            format!("连抽 {count} 次")
        };
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Md,
            &label,
            Some(if loop_running { "Square" } else { "Repeat" }),
            loop_running || !state.wardrobe.generating,
        )
        .on_hover_text(if loop_running {
            "停止连续生图（会中断当前这一张）"
        } else {
            "连续 N 次：每轮重新抽词并生成一张"
        })
        .clicked()
        {
            state.wardrobe_run_continuous(ctx, now);
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Ghost,
            ButtonSize::Md,
            "",
            Some("Settings2"),
            true,
        )
        .on_hover_text("造型台生图设置（模型 / 尺寸 / 采样 / LoRA）")
        .clicked()
        {
            state.wardrobe.show_settings = true;
        }
    });
}

fn toolbar(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, theme: &Theme, ctx: &Context) {
    let frame = egui::Frame::new()
        .fill(theme.surface_alt())
        .inner_margin(egui::Margin::symmetric(10, 8));
    let out = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            muted_label(ui, theme, "标签上限");
            let mut tag_cap = state.wardrobe.ui.tag_cap.clone();
            let cap_opts: Vec<(String, &str)> = WARDROBE_TAG_CAPS
                .iter()
                .map(|c| ((*c).to_owned(), *c))
                .collect();
            if select(ui, theme, "wd-tag-cap", &mut tag_cap, &cap_opts, 90.0) {
                state.wardrobe.ui.tag_cap = tag_cap;
                state.wardrobe_persist_state();
            }
            muted_label(ui, theme, "基础概率");
            let mut prob = state.wardrobe.ui.base_prob;
            let resp = ui.add_sized(
                [72.0, 30.0],
                egui::DragValue::new(&mut prob)
                    .range(0.05..=1.0)
                    .speed(0.05)
                    .max_decimals(2)
                    .update_while_editing(false),
            );
            if resp.changed() {
                state.wardrobe.ui.base_prob = prob;
                state.wardrobe_persist_state();
            }
            ui.separator();
            muted_label(ui, theme, "服装风格");
            let mut style = state.wardrobe.ui.outfit_style.clone();
            let style_opts: Vec<(String, String)> = state
                .wardrobe
                .data
                .as_ref()
                .map(|d| {
                    style_choices(d)
                        .iter()
                        .map(|c| (c.clone(), c.clone()))
                        .collect()
                })
                .unwrap_or_default();
            let pairs: Vec<(String, &str)> = style_opts
                .iter()
                .map(|(v, l)| (v.clone(), l.as_str()))
                .collect();
            if select(ui, theme, "wd-outfit-style", &mut style, &pairs, 100.0) {
                state.wardrobe.ui.outfit_style = style;
                state.wardrobe_persist_state();
            }
            muted_label(ui, theme, "胸部");
            let mut breast = state.wardrobe.ui.breast_size.clone();
            let breast_opts: Vec<(String, &str)> = WARDROBE_BREAST_SIZES
                .iter()
                .map(|b| ((*b).to_owned(), *b))
                .collect();
            if select(ui, theme, "wd-breast", &mut breast, &breast_opts, 90.0) {
                state.wardrobe.ui.breast_size = breast;
                state.wardrobe_persist_state();
            }
            ui.separator();
            let mut appearance = state.wardrobe.ui.appearance_follow;
            if checkbox(ui, theme, &mut appearance, "外貌对齐").changed() {
                state.wardrobe.ui.appearance_follow = appearance;
                state.wardrobe_persist_state();
            }
            let mut hair = state.wardrobe.ui.hair_follow;
            if checkbox(ui, theme, &mut hair, "发型对齐").changed() {
                state.wardrobe.ui.hair_follow = hair;
                state.wardrobe_persist_state();
            }
            let mut fav_only = state.wardrobe.ui.role_fav_only;
            if checkbox(ui, theme, &mut fav_only, "角色仅收藏").changed() {
                state.wardrobe.ui.role_fav_only = fav_only;
                state.wardrobe_persist_state();
            }
            let mut no_role = !state.wardrobe.ui.role_pick;
            if checkbox(ui, theme, &mut no_role, "不指定角色")
                .on_hover_text("勾上 = 这一抽完全不抽角色（手填/已选也一并让路）")
                .changed()
            {
                state.wardrobe.ui.role_pick = !no_role;
                state.wardrobe_persist_state();
            }
            let mut duo = state.wardrobe.ui.duo_role_fill;
            if checkbox(ui, theme, &mut duo, "双女补位")
                .on_hover_text(
                    "只选 1 位角色又赶上双女人数时，同作品优先自动补一位（插件 V6 默认开）",
                )
                .changed()
            {
                state.wardrobe_set_duo_role_fill(duo);
            }
            let dry_on = state.wardrobe.ui.dry_skin.enabled;
            let dry_label = if dry_on {
                "干爽过滤 · 开"
            } else {
                "干爽过滤"
            };
            if button_sized(
                ui,
                cx,
                if state.wardrobe.show_dry || dry_on {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                },
                ButtonSize::Sm,
                dry_label,
                Some("Sparkles"),
                true,
            )
            .on_hover_text("成品层剔除会加皮肤水珠的词条（默认关，关闭时零影响）")
            .clicked()
            {
                state.wardrobe.show_dry = !state.wardrobe.show_dry;
            }
        });
    });
    let rect = out.response.rect;
    ui.painter().line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, theme.border()),
    );
    let _ = ctx;
}

/// 档位条按钮（`.wd-level`：28px 高、圆角 6、激活白底橙字）。
fn level_button(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    active: bool,
    dashed: bool,
) -> egui::Response {
    let font = if active {
        fonts::bold(12.0)
    } else {
        fonts::regular(12.0)
    };
    let width = xyz_ui::widgets::text_width(ui, label, font.clone()) + 18.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click());
    let painter = ui.painter().clone();
    let fill = if active {
        theme.surface_solid()
    } else if response.hovered() {
        theme.surface_hover()
    } else {
        egui::Color32::TRANSPARENT
    };
    if active {
        rounded_rect(
            &painter,
            rect,
            6,
            fill,
            Some(Stroke::new(1.0, theme.accent())),
        );
    } else if response.hovered() {
        rounded_rect(&painter, rect, 6, fill, None);
    } else if dashed {
        rounded_rect(
            &painter,
            rect,
            6,
            fill,
            Some(Stroke::new(1.0, theme.border())),
        );
    }
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        if active {
            theme.accent()
        } else {
            theme.muted()
        },
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, theme: &Theme, ctx: &Context) {
    let width = ui.available_width();
    let left_w = if width < 1180.0 { 340.0 } else { 400.0 };
    let body_h = (ui.available_height() - 10.0).max(240.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, body_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(left_w);
                ui.set_min_height(body_h);
                advanced_box(ui, cx, state, theme);
                ui.add_space(8.0);
                tree_box(ui, cx, state, theme);
            },
        );
        let right_w = (width - left_w - 12.0).max(320.0);
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, body_h),
            Layout::top_down(Align::LEFT),
            |ui| {
                ui.set_width(right_w);
                ui.set_min_height(body_h);
                view_bar(ui, cx, state, theme);
                if state.wardrobe.ui.ui.view == "scenes" {
                    ui.add_space(4.0);
                    subtabs(ui, state, theme);
                }
                ui.add_space(6.0);
                let result_max = (body_h * 0.34).max(120.0);
                egui::Panel::bottom(("wd-result-panel",))
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(egui::Frame::NONE)
                    .default_size(result_max)
                    .max_size(result_max)
                    .show(ui, |ui| {
                        ui.add_space(6.0);
                        egui::ScrollArea::vertical()
                            .id_salt("wd-result-scroll")
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                wardrobe::result::result_panel(ui, cx, state);
                            });
                    });
                let view_h = ui.available_height().max(120.0);
                let frame = egui::Frame::new()
                    .fill(theme.surface())
                    .stroke(Stroke::new(1.0, theme.border()))
                    .corner_radius(9)
                    .inner_margin(egui::Margin::same(0));
                frame.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(view_h);
                    ui.set_max_height(view_h);
                    let changed = match state.wardrobe.ui.ui.view.as_str() {
                        "outfits" => {
                            egui::Frame::new()
                                .inner_margin(egui::Margin {
                                    left: 12,
                                    right: 12,
                                    top: 10,
                                    bottom: 8,
                                })
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    wardrobe::outfits::outfit_library(ui, cx, state)
                                })
                                .inner
                        }
                        "scenes" => wardrobe::scenes::scene_library(ui, cx, state),
                        "presets" => {
                            egui::Frame::new()
                                .inner_margin(egui::Margin::same(10))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    wardrobe::presets::preset_bar(ui, cx, state)
                                })
                                .inner
                        }
                        _ => wardrobe::chars::character_library(ui, cx, state),
                    };
                    if changed {
                        state.wardrobe_persist_state();
                    }
                });
            },
        );
    });
    let _ = ctx;
}

/// 左栏参数树容器（`.wd-tree`：边框 + 圆角 + 内部滚动，头部粘顶）。
fn tree_box(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, theme: &Theme) {
    let h = ui.available_height().max(120.0);
    let frame = egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(9)
        .inner_margin(egui::Margin::same(0));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_min_height(h);
        ui.set_max_height(h);
        let head = egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                wardrobe::tree::tree_header(ui, cx, state)
            });
        if head.inner {
            state.wardrobe_persist_state();
        }
        let r = head.response.rect;
        ui.painter().line_segment(
            [r.left_bottom(), r.right_bottom()],
            Stroke::new(1.0, theme.border()),
        );
        let lv = level_num_of(&state.wardrobe.ui.level);
        egui::ScrollArea::vertical()
            .id_salt("wd-tree-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let changed = wardrobe::tree::tree_rows(ui, cx, state, lv);
                if changed {
                    state.wardrobe_persist_state();
                }
            });
    });
}

fn advanced_box(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, theme: &Theme) {
    let frame = egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(9)
        .inner_margin(egui::Margin::symmetric(10, 8));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        muted_label(ui, theme, "手填角色（force_role）");
        let mut force_role = state.wardrobe.ui.force_role.clone();
        if text_input(
            ui,
            theme,
            &mut force_role,
            "角色 trigger，如 hatsune miku, vocaloid",
            ui.available_width(),
        )
        .changed()
        {
            state.wardrobe.ui.force_role = force_role;
            state.wardrobe_persist_state();
        }
        ui.add_space(4.0);
        muted_label(ui, theme, "手写补充（拼在末尾）");
        let mut extra = state.wardrobe.ui.extra_body.clone();
        if text_area(
            ui,
            theme,
            &mut extra,
            "pointy ears, smile",
            2,
            ui.available_width(),
        )
        .changed()
        {
            state.wardrobe.ui.extra_body = extra;
            state.wardrobe_persist_state();
        }
        ui.add_space(4.0);
        egui::CollapsingHeader::new(
            egui::RichText::new("发型选择器（4 项）")
                .font(fonts::regular(12.0))
                .color(theme.muted()),
        )
        .id_salt("wd-hair-picks")
        .show(ui, |ui| {
            let options: Vec<Vec<String>> = state
                .wardrobe
                .data
                .as_ref()
                .map(|d| {
                    WARDROBE_HAIR_PICKS
                        .iter()
                        .map(|key| hair_pick_options(d, key))
                        .collect()
                })
                .unwrap_or_default();
            for (index, key) in WARDROBE_HAIR_PICKS.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 20.0), Sense::hover());
                    ui.painter().text(
                        rect.left_center(),
                        egui::Align2::LEFT_CENTER,
                        *key,
                        fonts::regular(11.0),
                        theme.muted(),
                    );
                    let mut value = state
                        .wardrobe
                        .ui
                        .hair_picks
                        .get(*key)
                        .cloned()
                        .unwrap_or_else(|| "角色标签发型".to_owned());
                    let list = options.get(index).cloned().unwrap_or_default();
                    let opts: Vec<(String, &str)> =
                        list.iter().map(|v| (v.clone(), v.as_str())).collect();
                    if select(
                        ui,
                        theme,
                        ("wd-hair-pick", *key),
                        &mut value,
                        &opts,
                        ui.available_width().max(120.0),
                    ) {
                        state
                            .wardrobe
                            .ui
                            .hair_picks
                            .insert((*key).to_owned(), value);
                        state.wardrobe_persist_state();
                    }
                });
            }
        });
    });
    let _ = cx;
}

fn view_bar(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, theme: &Theme) {
    let frame = egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(9)
        .inner_margin(egui::Margin::symmetric(4, 4));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (view, label, icon) in [
                ("chars", "角色库", "Users"),
                ("outfits", "服装库", "Shirt"),
                ("scenes", "场景", "Film"),
                ("presets", "预设", "Bookmark"),
            ] {
                let active = state.wardrobe.ui.ui.view == view;
                let font = if active {
                    fonts::bold(12.0)
                } else {
                    fonts::regular(12.0)
                };
                let w = xyz_ui::widgets::text_width(ui, label, font.clone()) + 36.0;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
                let painter = ui.painter().clone();
                if active {
                    rounded_rect(&painter, rect, 6, theme.surface_solid(), None);
                } else if resp.hovered() {
                    rounded_rect(&painter, rect, 6, theme.surface_hover(), None);
                }
                let icon_rect = egui::Rect::from_center_size(
                    rect.left_center() + Vec2::new(16.0, 0.0),
                    Vec2::splat(13.0),
                );
                cx.icon(
                    ui,
                    icon,
                    icon_rect,
                    if active { theme.text() } else { theme.muted() },
                );
                painter.text(
                    egui::pos2(rect.left() + 28.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    font,
                    if active { theme.text() } else { theme.muted() },
                );
                if resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    state.wardrobe.ui.ui.view = view.to_owned();
                    state.wardrobe_persist_state();
                }
            }
            if ui.available_width() >= 1180.0 - 220.0 - 400.0 - 40.0 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let hint = if state.wardrobe.ui.last_result.is_some() {
                        "上一轮结果在下方"
                    } else {
                        "选角色 / 套场景后抽一次"
                    };
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(hint)
                            .font(fonts::regular(11.0))
                            .color(theme.muted()),
                    );
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                    cx.icon(ui, "Sparkles", rect, theme.muted());
                });
            }
        });
    });
}

fn subtabs(ui: &mut Ui, state: &mut AppState, theme: &Theme) {
    let counts = state
        .wardrobe
        .data
        .as_ref()
        .map(|data| {
            let mut counts = [0usize; 5];
            for scene in scene_list(data) {
                match scene.group.as_str() {
                    "sfw" | "nsfw" => counts[0] += 1,
                    "pose" => counts[1] += 1,
                    "art" => counts[2] += 1,
                    "weapon" => counts[3] += 1,
                    "near" => counts[4] += 1,
                    _ => {}
                }
            }
            counts
        })
        .unwrap_or([0; 5]);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
        for (index, (tab, label)) in [
            ("pair", "搭配"),
            ("pose", "姿势"),
            ("art", "艺术"),
            ("weapon", "武器"),
            ("near", "特写"),
        ]
        .iter()
        .enumerate()
        {
            let active = state.wardrobe.ui.ui.scene_tab == *tab;
            let text = format!("{label} {}", counts[index]);
            let resp = pill(ui, theme, &text, active).on_hover_text(if *tab == "pair" {
                "档位分组（sfw / nsfw）"
            } else {
                "勾选后随机 / 手动套用"
            });
            if resp.clicked() {
                state.wardrobe.ui.ui.scene_tab = (*tab).to_owned();
                state.wardrobe_persist_state();
            }
        }
    });
}

#[allow(dead_code)]
fn _unused(_: &WardrobeState, _: &mut Ui, _: Layout, _: Align, _: &mut Context) {
    let _ = rounded_rect;
}
