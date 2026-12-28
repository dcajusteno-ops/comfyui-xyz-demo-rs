//! S2.8 三视图页签（对齐 `SheetGenerationPanel.tsx` + `lib/characterSheet.ts` + `hooks/useSheetLora.ts`）。
//!
//! 参数存 `comfyui_sheet_params`（与前端 `SheetParams` 同 JSON）；生成走既有 Anima / SDXL builder。

use egui::{Context, Stroke, Ui};
use serde_json::Value;
use xyz_core::anima::{
    anima_preset_labels, anima_preview, anima_stage_preset, match_anima_preset,
    AnimaGenerationParams, ANIMA_STAGE_META,
};
use xyz_core::sheet::{
    self as core, compose_sheet_prompt_from_params, resolve_sheet_lora, sheet_lora_candidates,
    sheet_lora_spec, sheet_prompt_input, split_prompt_tags, SheetLoraItem, SheetParams,
    SheetReference,
};
use xyz_core::workflow::{resolve_seed, BaseGenerationParams, HighresParams, LoraSelection};
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button_sized, button_sized_w, checkbox, divider, field, muted_label, number_input, pill,
    section_title, segmented_fill_cols, select, slider_f32, text_area, text_input, text_width,
    toggle_grid, ButtonKind, ButtonSize, ToastKind, UiCtx,
};

use crate::api::LocalApi;
use crate::generation::{JobMeta, Options};
use crate::screens::anima::{detailer_panel, f64_slider, grid_row, select_list, select_or_input};
use crate::state::{AppEvent, AppState};

pub const SHEET_PARAMS_KEY: &str = "comfyui_sheet_params";

const SHEET_LORA_FOLDER_QUERY: &str = "folder=AnimaLora%2F%E4%B8%89%E8%A7%86%E5%9B%BE";

pub struct SheetTabState {
    pub params: SheetParams,
    pub lora_items: Vec<SheetLoraItem>,
    pub lora_loading: bool,
    pub lora_loaded: bool,
    pub lora_error: Option<String>,
    pub upload_busy: bool,
    pub upload_error: String,
    pub status: String,
    pub status_until: f64,
}

impl Default for SheetTabState {
    fn default() -> Self {
        Self {
            params: SheetParams::default(),
            lora_items: Vec::new(),
            lora_loading: false,
            lora_loaded: false,
            lora_error: None,
            upload_busy: false,
            upload_error: String::new(),
            status: String::new(),
            status_until: 0.0,
        }
    }
}

impl SheetTabState {
    pub fn flash(&mut self, text: impl Into<String>, now: f64) {
        self.status = text.into();
        self.status_until = now + 3.2;
    }
}

pub fn sheet_job_meta(params: &SheetParams) -> JobMeta {
    if params.mode == "anima" {
        let anima = core::to_sheet_anima_params(params, None, None);
        let preview = anima_preview(&anima);
        JobMeta {
            label: "三视图".to_owned(),
            width: preview.width as i64,
            height: preview.height as i64,
            steps: anima.base.steps,
            seed: resolve_seed(anima.base.seed, anima.base.randomize_seed),
        }
    } else {
        let sdxl = &params.sdxl;
        let fix = core::sheet_sdxl_fix_enabled(sdxl);
        let (width, height) = if fix && sdxl.enable_upscale {
            (
                (sdxl.base.width as f64 * sdxl.scale_by).round() as i64,
                (sdxl.base.height as f64 * sdxl.scale_by).round() as i64,
            )
        } else {
            (sdxl.base.width, sdxl.base.height)
        };
        let seed = if fix && !sdxl.sync_highres_seed {
            resolve_seed(sdxl.highres_seed, sdxl.randomize_highres_seed)
        } else {
            resolve_seed(sdxl.base.seed, sdxl.base.randomize_seed)
        };
        JobMeta {
            label: "三视图".to_owned(),
            width,
            height,
            steps: if fix {
                sdxl.highres_steps
            } else {
                sdxl.base.steps
            },
            seed,
        }
    }
}

fn mode_label(mode: &str) -> &'static str {
    if mode == "sdxl" {
        "SDXL · Illustrious / NoobAI"
    } else {
        "Anima"
    }
}

fn fetch_sheet_loras(api: &LocalApi, extra: &str) -> Result<Vec<SheetLoraItem>, String> {
    let path = format!("/comfy/api/lm/loras/list?page=1&page_size=100&sort_by=name&{extra}");
    let value = api.get_json(&path)?;
    let items = value
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(items
        .into_iter()
        .filter_map(|item| serde_json::from_value::<SheetLoraItem>(item).ok())
        .collect())
}

pub fn spawn_load_sheet_loras(ctx: &Context, state: &AppState) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = (|| -> Result<Vec<SheetLoraItem>, String> {
            let mut items = fetch_sheet_loras(&api, "search=sheet&fuzzy_search=true&fuzzy=true")?;
            if items.is_empty() {
                items = fetch_sheet_loras(&api, SHEET_LORA_FOLDER_QUERY)?;
            }
            Ok(items)
        })();
        let _ = tx.send(AppEvent::SheetLoras(result));
        ctx.request_repaint();
    });
}

pub fn spawn_upload_sheet_reference(ctx: &Context, state: &AppState, path: std::path::PathBuf) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = (|| -> Result<String, String> {
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "ref.png".to_owned());
            let part = reqwest::blocking::multipart::Part::bytes(bytes).file_name(name);
            let form = reqwest::blocking::multipart::Form::new()
                .part("image", part)
                .text("type", "input")
                .text("overwrite", "true");
            let value = api.post_multipart("/comfy/api/upload/image", form)?;
            value
                .get("name")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| "上传响应缺少 name".to_owned())
        })();
        let event = match result {
            Ok(name) => AppEvent::SheetReferenceUploaded(Ok(name)),
            Err(err) => AppEvent::SheetReferenceUploaded(Err(err)),
        };
        let _ = tx.send(event);
        ctx.request_repaint();
    });
}

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ui.input(|i| i.time);
    if state.sheet_tab.status_until > 0.0 && now > state.sheet_tab.status_until {
        state.sheet_tab.status.clear();
        state.sheet_tab.status_until = 0.0;
    }
    if !state.sheet_tab.lora_loaded && !state.sheet_tab.lora_loading {
        state.load_sheet_loras(&ctx);
    }

    header(ui, cx, &theme);
    ui.add_space(4.0);
    divider(ui, &theme);
    ui.add_space(8.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ui.input(|i| i.time);

    let options = state.default_tab.options.clone();
    let mut changed = false;

    // 模式：只切换 mode，两套参数各自保留
    let mut mode = state.sheet_tab.params.mode.clone();
    let mode_opts = [
        ("anima".to_owned(), "Anima"),
        ("sdxl".to_owned(), "SDXL · Illustrious / NoobAI"),
    ];
    if segmented_fill_cols(ui, &theme, &mut mode, &mode_opts, 2, 240.0) {
        state.sheet_tab.params.mode = mode.clone();
        changed = true;
    }
    ui.add_space(10.0);

    let mode = state.sheet_tab.params.mode.clone();
    let spec = sheet_lora_spec(&mode);

    // 模型悬空提示
    let model_name = if mode == "anima" {
        state.sheet_tab.params.anima.model_stack.unet_name.clone()
    } else {
        state.sheet_tab.params.sdxl.base.checkpoint.clone()
    };
    let model_pool = if mode == "anima" {
        &options.unets
    } else {
        &options.checkpoints
    };
    let model_missing = model_name.is_empty();
    let model_stale =
        !model_name.is_empty() && !model_pool.is_empty() && !model_pool.contains(&model_name);
    if model_missing || model_stale {
        egui::Frame::new()
            .fill(theme.warning_soft())
            .stroke(Stroke::new(1.0, theme.warning()))
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    egui::RichText::new("模型未就绪")
                        .font(fonts::bold(13.0))
                        .color(theme.warning()),
                );
                ui.add_space(4.0);
                let msg = if model_missing {
                    format!(
                        "尚未选择{}，请在下拉中选择后再生成。",
                        if mode == "anima" { " UNet 模型" } else { "大模型" }
                    )
                } else {
                    format!("当前模型「{model_name}」不在 ComfyUI 的可用列表中（可能已改名或移动），请重新选择。")
                };
                ui.label(
                    egui::RichText::new(msg)
                        .font(fonts::regular(13.0))
                        .color(theme.text()),
                );
            });
        ui.add_space(10.0);
    }

    if lora_card(ui, cx, state, &ctx, &theme, &mode, &spec, now) {
        changed = true;
    }
    ui.add_space(10.0);

    // 主体 + 固定视角
    let subject_opts: [(String, &str); 4] = [
        ("1girl".to_owned(), "1girl（单人女性）"),
        ("1boy".to_owned(), "1boy（单人男性）"),
        ("1other".to_owned(), "1other（无性别/其它）"),
        (String::new(), "不指定"),
    ];
    let mut subject = state.sheet_tab.params.subject.clone();
    ui.horizontal(|ui| {
        field(ui, &theme, "主体", |ui| {
            if select(
                ui,
                &theme,
                "sheet-subject",
                &mut subject,
                &subject_opts,
                220.0,
            ) {
                changed = true;
            }
        });
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.label(
                egui::RichText::new("固定视角（正 / 侧 / 背）")
                    .font(fonts::regular(12.0))
                    .color(theme.muted()),
            );
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                for tag in spec.views.iter().chain(spec.body.iter()) {
                    let _ = pill(ui, &theme, tag, false);
                }
            });
        });
    });
    if subject != state.sheet_tab.params.subject {
        state.sheet_tab.params.subject = subject;
        changed = true;
    }
    ui.add_space(8.0);

    // 角色描述 + 画风附加词
    let prompt_w = ((ui.available_width() - 14.0) / 2.0).max(160.0);
    let mut character = state.sheet_tab.params.character_prompt.clone();
    let mut style = state
        .sheet_tab
        .params
        .style
        .get(&mode)
        .cloned()
        .unwrap_or_default();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 14.0;
        field(ui, &theme, "角色描述（提示词）", |ui| {
            if text_area(
                ui,
                &theme,
                &mut character,
                "silver hair, blue eyes, school uniform, ...",
                4,
                prompt_w,
            )
            .changed()
            {
                changed = true;
            }
        });
        field(
            ui,
            &theme,
            &format!("画风附加词（{}）", mode_label(&mode)),
            |ui| {
                if text_area(
                    ui,
                    &theme,
                    &mut style,
                    "masterpiece, best quality, ...",
                    4,
                    prompt_w,
                )
                .changed()
                {
                    changed = true;
                }
            },
        );
    });
    if character != state.sheet_tab.params.character_prompt {
        state.sheet_tab.params.character_prompt = character;
        changed = true;
    }
    if state.sheet_tab.params.style.get(&mode) != Some(&style) {
        state.sheet_tab.params.style.insert(mode.clone(), style);
        changed = true;
    }
    let character = state.sheet_tab.params.character_prompt.clone();
    if let Some(next) = crate::screens::prompt::prompt_tag_blocks(
        ui,
        cx,
        state,
        crate::screens::prompt::TagBlockTarget::SheetCharacter,
        crate::screens::prompt::EditorSide::Positive,
        &character,
    ) {
        state.sheet_tab.params.character_prompt = next;
        changed = true;
    }
    ui.add_space(10.0);

    // 最终正向提示词预览
    let preview = compose_sheet_prompt_from_params(&state.sheet_tab.params);
    let input = sheet_prompt_input(&state.sheet_tab.params);
    let total_tags = split_prompt_tags(&preview).len();
    let fixed_tags = total_tags.saturating_sub(
        split_prompt_tags(&input.character).len() + split_prompt_tags(&input.style).len(),
    );
    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                section_title(
                    ui,
                    &theme,
                    &format!("最终正向提示词（预览 / 可复制）· {total_tags} 个词条"),
                );
                ui.add_space(8.0);
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "复制",
                    Some("Copy"),
                    true,
                )
                .clicked()
                {
                    ui.ctx().copy_text(preview.clone());
                    state.sheet_tab.flash("已复制正向提示词", now);
                }
            });
            ui.add_space(4.0);
            muted_label(
                ui,
                &theme,
                &format!("固定词 {fixed_tags} 个（主体 / 触发词 / 视角 / 体型 / 背景），其余来自角色描述与画风"),
            );
            ui.add_space(4.0);
            let mut ro: &str = preview.as_str();
            ui.add(
                egui::TextEdit::multiline(&mut ro)
                    .desired_rows(3)
                    .desired_width(ui.available_width())
                    .font(fonts::regular(12.0))
                    .text_color(theme.text()),
            );
        });
    ui.add_space(10.0);

    if reference_card(ui, cx, state, &ctx, &theme, &mode, now) {
        changed = true;
    }
    ui.add_space(10.0);

    if base_form(ui, cx, state, &options, &theme, &mode) {
        changed = true;
    }
    ui.add_space(10.0);

    if mode == "anima" {
        if anima_advanced_card(ui, &theme, &mut state.sheet_tab.params.anima, &options) {
            changed = true;
        }
    } else if sdxl_fix_card(ui, &theme, &mut state.sheet_tab.params.sdxl, &options) {
        changed = true;
    }

    if changed {
        state.persist_sheet_params();
    }
}

pub fn show_footer(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let running = state.progress.running;
        let lora_w = text_width(ui, "添加 LoRA", fonts::regular(13.0)) + 28.0 + 16.0 + 6.0;
        let flex_w = (ui.available_width() - lora_w - 8.0).max(120.0);
        if button_sized_w(
            ui,
            cx,
            ButtonKind::Primary,
            ButtonSize::Md,
            if running {
                "生成中…"
            } else {
                "开始生成"
            },
            Some("Sparkles"),
            !running,
            flex_w,
        )
        .clicked()
        {
            state.start_sheet_generation(&ctx);
        }
        if button_sized_w(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Md,
            "添加 LoRA",
            Some("Plus"),
            true,
            lora_w,
        )
        .clicked()
        {
            let mode = state.sheet_tab.params.mode.clone();
            if mode == "anima" {
                state
                    .sheet_tab
                    .params
                    .anima
                    .base
                    .loras
                    .push(LoraSelection::new("", 1.0));
            } else {
                state
                    .sheet_tab
                    .params
                    .sdxl
                    .base
                    .loras
                    .push(LoraSelection::new("", 1.0));
            }
            state.persist_sheet_params();
        }
        if !state.sheet_tab.status.is_empty() {
            muted_label(ui, &theme, &state.sheet_tab.status);
        }
    });
}

fn header(ui: &mut Ui, cx: &mut UiCtx, theme: &Theme) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(20.0), egui::Sense::hover());
        cx.icon(ui, "Columns3", rect, theme.accent());
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("三视图")
                .font(fonts::bold(17.0))
                .color(theme.text()),
        );
    });
}

#[allow(clippy::too_many_arguments)]
fn lora_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    ctx: &Context,
    theme: &Theme,
    mode: &str,
    spec: &core::SheetLoraSpec,
    now: f64,
) -> bool {
    let mut changed = false;
    let mut reload = false;
    let resolution = resolve_sheet_lora(
        mode,
        &state.sheet_tab.lora_items,
        state
            .sheet_tab
            .params
            .lora
            .override_map
            .get(mode)
            .map(String::as_str),
    );
    let enabled = state.sheet_tab.params.lora.enabled;
    let loading = state.sheet_tab.lora_loading;
    let error = state.sheet_tab.lora_error.clone();
    let status = if !enabled {
        "已关闭：不挂 LoRA，也不补触发词".to_owned()
    } else if loading {
        "正在检索 LoRA 库…".to_owned()
    } else if resolution.matched {
        format!("已挂载 {}", resolution.reference.name)
    } else if let Some(err) = &error {
        format!("LoRA 库不可用，已按相对路径挂载（{err}）")
    } else {
        "未在 LoRA 库检索到，已按相对路径挂载（生成报 LoRA not found 时请检查文件位置）".to_owned()
    };
    let status_color = if resolution.matched || !enabled {
        theme.muted()
    } else {
        theme.warning()
    };

    let candidates = sheet_lora_candidates(mode, &state.sheet_tab.lora_items);
    let override_value = state
        .sheet_tab
        .params
        .lora
        .override_map
        .get(mode)
        .cloned()
        .unwrap_or_default();
    let default_name = spec
        .relative_path
        .rsplit('/')
        .next()
        .unwrap_or(spec.relative_path);
    let mut labels: Vec<String> = vec![format!("内置默认：{default_name}")];
    let mut values: Vec<String> = vec![String::new()];
    for item in &candidates {
        let value = match &item.folder {
            Some(folder) if !folder.is_empty() => format!("{folder}/{}", item.file_name),
            _ => item.file_name.clone(),
        };
        let label = match &item.base_model {
            Some(base) if !base.is_empty() => format!("{value} · {base}"),
            _ => value.clone(),
        };
        labels.push(label);
        values.push(value);
    }
    if !override_value.is_empty() && !values.contains(&override_value) {
        labels.push(override_value.clone());
        values.push(override_value.clone());
    }
    let override_opts: Vec<(String, &str)> = values
        .iter()
        .zip(labels.iter())
        .map(|(value, label)| (value.clone(), label.as_str()))
        .collect();

    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, theme, &format!("三视图 LoRA（{}）", spec.base_model));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if checkbox(
                    ui,
                    theme,
                    &mut state.sheet_tab.params.lora.enabled,
                    "自动挂载",
                )
                .changed()
                {
                    changed = true;
                }
                ui.add_space(10.0);
                if checkbox(
                    ui,
                    theme,
                    &mut state.sheet_tab.params.lora.include_trigger,
                    "补触发词",
                )
                .changed()
                {
                    changed = true;
                }
                ui.add_space(10.0);
                if checkbox(
                    ui,
                    theme,
                    &mut state.sheet_tab.params.lora.include_background,
                    "补背景词",
                )
                .changed()
                {
                    changed = true;
                }
                ui.add_space(10.0);
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "重新检索",
                    Some("RefreshCw"),
                    !state.sheet_tab.lora_loading,
                )
                .clicked()
                {
                    reload = true;
                }
            });
            ui.add_space(8.0);
            let weight = if mode == "sdxl" {
                &mut state.sheet_tab.params.lora.weight.sdxl
            } else {
                &mut state.sheet_tab.params.lora.weight.anima
            };
            field(
                ui,
                theme,
                &format!("LoRA 权重（{}）", spec.weight_hint),
                |ui| {
                    ui.horizontal(|ui| {
                        let mut value = *weight as f32;
                        if slider_f32(ui, theme, &mut value, 0.0..=2.0, "", 240.0).changed() {
                            *weight =
                                ((value as f64 / 0.05).round() * 0.05 * 100.0).round() / 100.0;
                            changed = true;
                        }
                    });
                },
            );
            ui.add_space(6.0);
            field(ui, theme, "改用其它三视图 LoRA", |ui| {
                let mut selected = override_value.clone();
                if select(
                    ui,
                    theme,
                    "sheet-lora-override",
                    &mut selected,
                    &override_opts,
                    380.0,
                ) {
                    if selected.is_empty() {
                        state.sheet_tab.params.lora.override_map.remove(mode);
                    } else {
                        state
                            .sheet_tab
                            .params
                            .lora
                            .override_map
                            .insert(mode.to_owned(), selected);
                    }
                    changed = true;
                }
            });
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(status)
                    .font(fonts::regular(12.0))
                    .color(status_color),
            );
        });

    if reload {
        state.load_sheet_loras(ctx);
        state.sheet_tab.flash("正在重新检索三视图 LoRA…", now);
    }
    changed
}

#[allow(clippy::too_many_arguments)]
fn reference_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    ctx: &Context,
    theme: &Theme,
    mode: &str,
    now: f64,
) -> bool {
    let mut changed = false;
    let mut pick = false;
    let mut clear = false;
    let image_name = state.sheet_tab.params.reference.image_name.clone();
    let enabled = state.sheet_tab.params.reference.enabled;
    let upload_busy = state.sheet_tab.upload_busy;
    let upload_error = state.sheet_tab.upload_error.clone();
    let denoise = if mode == "anima" {
        state.sheet_tab.params.anima.base.denoise
    } else {
        state.sheet_tab.params.sdxl.base.denoise
    };
    let reference_active = enabled && !image_name.is_empty();

    let mut hints: Vec<String> = Vec::new();
    if enabled && image_name.is_empty() {
        hints.push("未选参考图，本次按文生图出图".to_owned());
    }
    if reference_active && denoise > 0.95 {
        hints.push("重绘接近 1，参考图几乎不起作用，建议 0.4–0.7".to_owned());
    }
    if reference_active {
        hints.push(if mode == "anima" {
            "Anima 用 ImageResizeKJv2 对齐到目标尺寸（pad_edge，不裁切）".to_owned()
        } else {
            "SDXL 用 ImageScale 拉伸到目标尺寸".to_owned()
        });
    }
    if !upload_error.is_empty() {
        hints.push(format!("上传失败：{upload_error}"));
    }

    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, theme, "参考图（图生图）");
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let mut checked = enabled;
                if checkbox(ui, theme, &mut checked, "启用参考图").changed() {
                    let lower = checked && denoise > 0.95;
                    state.sheet_tab.params.reference.enabled = checked;
                    if lower {
                        if mode == "anima" {
                            state.sheet_tab.params.anima.base.denoise = 0.6;
                        } else {
                            state.sheet_tab.params.sdxl.base.denoise = 0.6;
                        }
                        state.push_toast(
                            ToastKind::Info,
                            "已下调重绘强度",
                            format!("重绘 {denoise} 时参考图几乎不起作用，已改为 0.6"),
                            now,
                        );
                    }
                    changed = true;
                }
                ui.add_space(12.0);
                field(ui, theme, "图片", |ui| {
                    let mut display = if image_name.is_empty() {
                        "未选择".to_owned()
                    } else {
                        image_name.clone()
                    };
                    ui.add_enabled(
                        false,
                        egui::TextEdit::singleline(&mut display)
                            .desired_width(260.0)
                            .font(fonts::regular(13.0)),
                    );
                });
                ui.add_space(8.0);
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    if upload_busy {
                        "上传中…"
                    } else {
                        "选择图片"
                    },
                    Some("Upload"),
                    !upload_busy,
                )
                .clicked()
                {
                    pick = true;
                }
                if !image_name.is_empty()
                    && button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "清除",
                        Some("X"),
                        true,
                    )
                    .clicked()
                {
                    clear = true;
                }
            });
            if !hints.is_empty() {
                ui.add_space(6.0);
                for hint in &hints {
                    muted_label(ui, theme, &format!("· {hint}"));
                }
            }
        });

    if pick {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("图片", &["png", "jpg", "jpeg", "webp", "bmp"])
            .pick_file()
        {
            state.upload_sheet_reference(ctx, path);
        }
    }
    if clear {
        state.sheet_tab.params.reference = SheetReference::default();
        changed = true;
    }
    changed
}

fn base_form(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    options: &Options,
    theme: &Theme,
    mode: &str,
) -> bool {
    let mut changed = false;
    let gap = 14.0;
    let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(160.0);
    if mode == "anima" {
        let unets = options.unets.clone();
        let clips = options.clips.clone();
        let clip_types = options.clip_types.clone();
        let vaes = options.vaes.clone();
        let mut local = false;
        let stack = &mut state.sheet_tab.params.anima.model_stack;
        grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
            0 => {
                field(ui, theme, "UNet 模型", |ui| {
                    if select_or_input(ui, theme, "sheet-unet", &mut stack.unet_name, &unets, w) {
                        local = true;
                    }
                });
            }
            1 => {
                field(ui, theme, "CLIP 模型", |ui| {
                    if select_or_input(ui, theme, "sheet-clip", &mut stack.clip_name, &clips, w) {
                        local = true;
                    }
                });
            }
            _ => {
                field(ui, theme, "CLIP 类型", |ui| {
                    if select_or_input(
                        ui,
                        theme,
                        "sheet-clip-type",
                        &mut stack.clip_type,
                        &clip_types,
                        w,
                    ) {
                        local = true;
                    }
                });
            }
        });
        grid_row(ui, gap, col_w, 62.0, |ui, col, w| {
            if col == 0 {
                field(ui, theme, "VAE", |ui| {
                    if select_or_input(ui, theme, "sheet-vae", &mut stack.vae_name, &vaes, w) {
                        local = true;
                    }
                });
            }
        });
        if local {
            changed = true;
        }
        if base_rows(ui, theme, &mut state.sheet_tab.params.anima.base, options) {
            changed = true;
        }
        ui.add_space(6.0);
        if negative_prompt(ui, cx, state, "anima") {
            changed = true;
        }
        ui.add_space(6.0);
        if lora_list(ui, cx, &mut state.sheet_tab.params.anima.base.loras) {
            changed = true;
        }
    } else {
        let checkpoints = options.checkpoints.clone();
        let mut local = false;
        let checkpoint = &mut state.sheet_tab.params.sdxl.base.checkpoint;
        grid_row(ui, gap, col_w, 62.0, |ui, col, w| {
            if col == 0 {
                field(ui, theme, "大模型", |ui| {
                    if select_list(ui, theme, "sheet-ckpt", checkpoint, &checkpoints, w) {
                        local = true;
                    }
                });
            }
        });
        if local {
            changed = true;
        }
        if base_rows(ui, theme, &mut state.sheet_tab.params.sdxl.base, options) {
            changed = true;
        }
        ui.add_space(6.0);
        if negative_prompt(ui, cx, state, "sdxl") {
            changed = true;
        }
        ui.add_space(6.0);
        if lora_list(ui, cx, &mut state.sheet_tab.params.sdxl.base.loras) {
            changed = true;
        }
    }
    changed
}

fn base_rows(
    ui: &mut Ui,
    theme: &Theme,
    base: &mut BaseGenerationParams,
    options: &Options,
) -> bool {
    let mut changed = false;
    let gap = 14.0;
    let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(160.0);
    let samplers = options.samplers.clone();
    let schedulers = options.schedulers.clone();
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, theme, "宽", |ui| {
                if number_input(ui, theme, &mut base.width, 64..=8192, w).changed() {
                    changed = true;
                }
            });
        }
        1 => {
            field(ui, theme, "高", |ui| {
                if number_input(ui, theme, &mut base.height, 64..=8192, w).changed() {
                    changed = true;
                }
            });
        }
        _ => {
            field(ui, theme, "批量", |ui| {
                if number_input(ui, theme, &mut base.batch_size, 1..=64, w).changed() {
                    changed = true;
                }
            });
        }
    });
    let mut seed = base.seed as i64;
    let mut randomize = base.randomize_seed;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(
                ui,
                theme,
                if randomize {
                    "Seed（随机生成）"
                } else {
                    "Seed"
                },
                |ui| {
                    if number_input(ui, theme, &mut seed, 0..=1_000_000_000, w).changed() {
                        changed = true;
                    }
                },
            );
        }
        1 => {
            field(ui, theme, "随机", |ui| {
                if checkbox(ui, theme, &mut randomize, "每次随机").changed() {
                    changed = true;
                }
            });
        }
        _ => {
            field(ui, theme, "Steps", |ui| {
                if number_input(ui, theme, &mut base.steps, 1..=200, w).changed() {
                    changed = true;
                }
            });
        }
    });
    base.seed = seed as f64;
    base.randomize_seed = randomize;
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, theme, "CFG", |ui| {
                if f64_slider(ui, theme, &mut base.cfg, 0.0..=30.0, w) {
                    changed = true;
                }
            });
        }
        1 => {
            field(ui, theme, "降噪", |ui| {
                if f64_slider(ui, theme, &mut base.denoise, 0.0..=1.0, w) {
                    changed = true;
                }
            });
        }
        _ => {
            field(ui, theme, "输出前缀", |ui| {
                if text_input(
                    ui,
                    theme,
                    &mut base.filename_prefix,
                    "三视图/%date:yyyy-MM-dd%/ComfyUI",
                    w,
                )
                .changed()
                {
                    changed = true;
                }
            });
        }
    });
    grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
        0 => {
            field(ui, theme, "采样器", |ui| {
                if select_list(
                    ui,
                    theme,
                    "sheet-sampler",
                    &mut base.sampler_name,
                    &samplers,
                    w,
                ) {
                    changed = true;
                }
            });
        }
        1 => {
            field(ui, theme, "调度器", |ui| {
                if select_list(
                    ui,
                    theme,
                    "sheet-scheduler",
                    &mut base.scheduler,
                    &schedulers,
                    w,
                ) {
                    changed = true;
                }
            });
        }
        _ => {}
    });
    changed
}

fn negative_prompt(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, mode: &str) -> bool {
    let theme = cx.theme.clone();
    let mut negative = match mode {
        "anima" => state.sheet_tab.params.anima.base.negative_prompt.clone(),
        _ => state.sheet_tab.params.sdxl.base.negative_prompt.clone(),
    };
    let mut changed = false;
    field(ui, &theme, "反向提示词", |ui| {
        if text_area(
            ui,
            &theme,
            &mut negative,
            "输入反向提示词",
            3,
            ui.available_width(),
        )
        .changed()
        {
            changed = true;
        }
    });
    let lint_ctx = crate::screens::prompt::lint_context(
        match mode {
            "anima" => &state.sheet_tab.params.anima.base.loras,
            _ => &state.sheet_tab.params.sdxl.base.loras,
        },
        &state.wildcards,
    );
    if let Some(next) = crate::screens::prompt::prompt_tag_blocks(
        ui,
        cx,
        state,
        crate::screens::prompt::TagBlockTarget::SheetNegative,
        crate::screens::prompt::EditorSide::Negative,
        &negative,
    ) {
        negative = next;
        changed = true;
    }
    let mut expanded = state
        .prompt
        .lint_expanded(crate::screens::prompt::TagBlockTarget::SheetNegative);
    if let Some(next) =
        crate::screens::prompt::prompt_lint_badge(ui, cx, &negative, &lint_ctx, &mut expanded, None)
    {
        negative = next;
        changed = true;
    }
    state.prompt.set_lint_expanded(
        crate::screens::prompt::TagBlockTarget::SheetNegative,
        expanded,
    );
    if changed {
        match mode {
            "anima" => state.sheet_tab.params.anima.base.negative_prompt = negative,
            _ => state.sheet_tab.params.sdxl.base.negative_prompt = negative,
        }
    }
    changed
}

fn lora_list(ui: &mut Ui, cx: &mut UiCtx, loras: &mut Vec<LoraSelection>) -> bool {
    let theme = cx.theme.clone();
    let mut changed = false;
    let mut remove: Option<usize> = None;
    if loras.is_empty() {
        muted_label(ui, &theme, "未添加 LoRA（点「添加 LoRA」）");
    }
    for (index, lora) in loras.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            if checkbox(ui, &theme, &mut lora.active, "").changed() {
                changed = true;
            }
            if text_input(ui, &theme, &mut lora.name, "LoRA 名称", 220.0).changed() {
                changed = true;
            }
            let mut strength = lora.strength as f32;
            if slider_f32(ui, &theme, &mut strength, -2.0..=2.0, "强度", 150.0).changed() {
                lora.strength = (strength as f64 * 100.0).round() / 100.0;
                changed = true;
            }
            let mut clip = lora.clip_strength as f32;
            if slider_f32(ui, &theme, &mut clip, -2.0..=2.0, "CLIP", 150.0).changed() {
                lora.clip_strength = (clip as f64 * 100.0).round() / 100.0;
                changed = true;
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "移除",
                Some("X"),
                true,
            )
            .clicked()
            {
                remove = Some(index);
            }
        });
    }
    if let Some(index) = remove {
        loras.remove(index);
        changed = true;
    }
    changed
}

fn anima_advanced_card(
    ui: &mut Ui,
    theme: &Theme,
    anima: &mut AnimaGenerationParams,
    options: &Options,
) -> bool {
    let mut changed = false;
    let labels = anima_preset_labels();
    let preset_opts: Vec<(String, &str)> = labels
        .iter()
        .map(|(id, label, _)| ((*id).to_owned(), *label))
        .collect();
    let upscale_models = options.upscale_models.clone();
    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, theme, "Anima 高级（阶段 / 放大）");
            ui.add_space(8.0);
            let gap = 14.0;
            let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(140.0);
            let mut selected_preset = match_anima_preset(&anima.stages).to_owned();
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, theme, "档位预设", |ui| {
                        if select(
                            ui,
                            theme,
                            "sheet-anima-preset",
                            &mut selected_preset,
                            &preset_opts,
                            w,
                        ) && selected_preset != "custom"
                        {
                            anima.stages = anima_stage_preset(&selected_preset);
                            changed = true;
                        }
                    });
                }
                1 => {
                    field(ui, theme, "放大模型", |ui| {
                        if select_or_input(
                            ui,
                            theme,
                            "sheet-upscale-model",
                            &mut anima.hires.model_name,
                            &upscale_models,
                            w,
                        ) {
                            changed = true;
                        }
                    });
                }
                _ => {
                    field(ui, theme, "放大①百分比", |ui| {
                        let mut percent = anima.hires.pre_percent as i64;
                        if number_input(ui, theme, &mut percent, 1..=400, w).changed() {
                            anima.hires.pre_percent = percent as f64;
                            changed = true;
                        }
                    });
                }
            });
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| {
                if col == 0 {
                    field(ui, theme, "放大②百分比", |ui| {
                        let mut percent = anima.hires.post_percent as i64;
                        if number_input(ui, theme, &mut percent, 1..=400, w).changed() {
                            anima.hires.post_percent = percent as f64;
                            changed = true;
                        }
                    });
                }
            });
            ui.add_space(6.0);
            let mut items: Vec<(&str, bool)> = ANIMA_STAGE_META
                .iter()
                .filter(|(key, _)| !matches!(*key, "img2img" | "wildcardNode" | "saveImage"))
                .map(|(key, label)| (*label, anima.stages.get(key)))
                .collect();
            if toggle_grid(ui, theme, &mut items) {
                for (index, (key, _)) in ANIMA_STAGE_META
                    .iter()
                    .filter(|(key, _)| !matches!(*key, "img2img" | "wildcardNode" | "saveImage"))
                    .enumerate()
                {
                    anima.stages.set(key, items[index].1);
                }
                changed = true;
            }
            ui.add_space(6.0);
            muted_label(
                ui,
                theme,
                "三视图默认关闭两级放大：开启后输出尺寸会按放大模型倍率暴涨，先确认显存与耗时。",
            );
        });
    changed
}

fn sdxl_fix_card(ui: &mut Ui, theme: &Theme, sdxl: &mut HighresParams, options: &Options) -> bool {
    let mut changed = false;
    let fix_count = [
        sdxl.enable_upscale,
        sdxl.enable_segs_detailer,
        sdxl.enable_hand_detailer,
        sdxl.enable_face_detailer,
        sdxl.enable_eyes_detailer,
        sdxl.enable_nsfw_detailer,
    ]
    .iter()
    .filter(|value| **value)
    .count();
    let title = if fix_count > 0 {
        format!("SDXL 修复（放大 / 全图 / 手·脸·眼） · 已启用 {fix_count} 项")
    } else {
        "SDXL 修复（放大 / 全图 / 手·脸·眼） · 全关（纯文生图）".to_owned()
    };
    let upscale_methods = options.upscale_methods.clone();
    let samplers = options.samplers.clone();
    let schedulers = options.schedulers.clone();
    let detectors = options.detectors.clone();
    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_title(ui, theme, &title);
            ui.add_space(8.0);
            let toggles: [(&str, &str, bool); 6] = [
                ("放大", "LatentUpscaleBy 放大后再采样一遍（高修）", sdxl.enable_upscale),
                ("全图修复", "对整图做一次 SEGS 局部重绘", sdxl.enable_segs_detailer),
                ("脸部修复", "检测脸部并局部重绘", sdxl.enable_face_detailer),
                ("眼部修复", "检测眼部并局部重绘", sdxl.enable_eyes_detailer),
                ("NSFW修复", "对敏感区域局部重绘", sdxl.enable_nsfw_detailer),
                ("手部修复", "检测手部并局部重绘", sdxl.enable_hand_detailer),
            ];
            let mut items: Vec<(&str, bool)> = toggles
                .iter()
                .map(|(label, _, active)| (*label, *active))
                .collect();
            if toggle_grid(ui, theme, &mut items) {
                sdxl.enable_upscale = items[0].1;
                sdxl.enable_segs_detailer = items[1].1;
                sdxl.enable_face_detailer = items[2].1;
                sdxl.enable_eyes_detailer = items[3].1;
                sdxl.enable_nsfw_detailer = items[4].1;
                sdxl.enable_hand_detailer = items[5].1;
                changed = true;
            }
            ui.add_space(8.0);
            let gap = 14.0;
            let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(140.0);
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, theme, "放大方法", |ui| {
                        if select_list(
                            ui,
                            theme,
                            "sheet-upscale-method",
                            &mut sdxl.upscale_method,
                            &upscale_methods,
                            w,
                        ) {
                            changed = true;
                        }
                    });
                }
                1 => {
                    field(ui, theme, "放大倍率", |ui| {
                        if f64_slider(ui, theme, &mut sdxl.scale_by, 1.0..=8.0, w) {
                            changed = true;
                        }
                    });
                }
                _ => {
                    field(ui, theme, "高修步数", |ui| {
                        if number_input(ui, theme, &mut sdxl.highres_steps, 1..=200, w).changed() {
                            changed = true;
                        }
                    });
                }
            });
            let mut sync = sdxl.sync_highres_seed;
            grid_row(ui, gap, col_w, 62.0, |ui, col, w| match col {
                0 => {
                    field(ui, theme, "高修 CFG", |ui| {
                        if f64_slider(ui, theme, &mut sdxl.highres_cfg, 0.0..=30.0, w) {
                            changed = true;
                        }
                    });
                }
                1 => {
                    field(ui, theme, "高修重绘", |ui| {
                        if f64_slider(ui, theme, &mut sdxl.highres_denoise, 0.0..=1.0, w) {
                            changed = true;
                        }
                    });
                }
                _ => {
                    field(ui, theme, "高修 seed", |ui| {
                        if checkbox(ui, theme, &mut sync, "同步高修 seed").changed() {
                            changed = true;
                        }
                    });
                }
            });
            sdxl.sync_highres_seed = sync;
            ui.add_space(6.0);
            if sdxl.enable_segs_detailer
                && detailer_panel(
                    ui,
                    theme,
                    "sheet-segs",
                    "全图修复参数",
                    &mut sdxl.segs_detailer,
                    None,
                    &detectors,
                    &samplers,
                    &schedulers,
                )
            {
                changed = true;
            }
            if sdxl.enable_hand_detailer
                && detailer_panel(
                    ui,
                    theme,
                    "sheet-hand",
                    "手部修复参数",
                    &mut sdxl.hand_detailer,
                    Some(&mut sdxl.hand_detector),
                    &detectors,
                    &samplers,
                    &schedulers,
                )
            {
                changed = true;
            }
            if sdxl.enable_face_detailer
                && detailer_panel(
                    ui,
                    theme,
                    "sheet-face",
                    "脸部修复参数",
                    &mut sdxl.face_detailer,
                    Some(&mut sdxl.face_detector),
                    &detectors,
                    &samplers,
                    &schedulers,
                )
            {
                changed = true;
            }
            if sdxl.enable_eyes_detailer
                && detailer_panel(
                    ui,
                    theme,
                    "sheet-eyes",
                    "眼部修复参数",
                    &mut sdxl.eyes_detailer,
                    Some(&mut sdxl.eyes_detector),
                    &detectors,
                    &samplers,
                    &schedulers,
                )
            {
                changed = true;
            }
            if sdxl.enable_nsfw_detailer
                && detailer_panel(
                    ui,
                    theme,
                    "sheet-nsfw",
                    "NSFW修复参数",
                    &mut sdxl.nsfw_detailer,
                    Some(&mut sdxl.nsfw_detector),
                    &detectors,
                    &samplers,
                    &schedulers,
                )
            {
                changed = true;
            }
            muted_label(
                ui,
                theme,
                "开启任一项后本页改用「高清修复」工作流：基础采样 → 放大（可选）→ 全图 / 手 / 脸 / 眼修复 → 输出；全关时仍是纯文生图（与之前逐节点一致）。放大后尺寸 = 宽高 × 倍率，注意显存。",
            );
        });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_meta_follows_mode_params() {
        let mut params = SheetParams::default();
        params.anima.base.seed = 77.0;
        params.anima.base.randomize_seed = false;
        let meta = sheet_job_meta(&params);
        assert_eq!(meta.label, "三视图");
        assert_eq!(meta.width, 1344);
        assert_eq!(meta.height, 1024);
        assert_eq!(meta.steps, 8);
        assert_eq!(meta.seed, 77);

        params.mode = "sdxl".to_owned();
        params.sdxl.base.seed = 12.0;
        params.sdxl.base.randomize_seed = false;
        params.sdxl.base.steps = 24;
        let meta = sheet_job_meta(&params);
        assert_eq!(meta.label, "三视图");
        assert_eq!(meta.width, 1344);
        assert_eq!(meta.height, 1024);
        assert_eq!(meta.steps, 24);
        assert_eq!(meta.seed, 12);

        params.sdxl.enable_upscale = true;
        params.sdxl.scale_by = 2.0;
        params.sdxl.highres_steps = 18;
        let meta = sheet_job_meta(&params);
        assert_eq!(meta.width, 2688);
        assert_eq!(meta.height, 2048);
        assert_eq!(meta.steps, 18);
    }

    #[test]
    fn default_tab_state_is_ready_to_load_loras() {
        let state = SheetTabState::default();
        assert_eq!(state.params.mode, "anima");
        assert!(!state.lora_loaded);
        assert!(!state.lora_loading);
        assert!(state.lora_items.is_empty());
        assert!(state.lora_error.is_none());
        assert!(!state.upload_busy);
    }

    #[test]
    fn mode_label_matches_panel() {
        assert_eq!(mode_label("anima"), "Anima");
        assert_eq!(mode_label("sdxl"), "SDXL · Illustrious / NoobAI");
    }
}
