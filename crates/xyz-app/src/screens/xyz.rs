//! S2.10 XYZ 控制器页签（对齐 `XyzController.tsx` + `XyzPreview.tsx` + `XyzReviewOverlay.tsx` + `XyzHelpModal.tsx`）。
//!
//! 轴与目标模板存 `comfyui_xyz_target` / `comfyui_xyz_axes`；组合执行由 `AppState` 的队列状态机驱动。

use std::collections::{HashMap, HashSet};

use egui::{Align, Align2, Color32, Context, Id, Layout, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{Map, Value};
use xyz_core::xyz::{
    axis_value_placeholder, build_xyz_combinations, default_xyz_axes, field_label, xyz_fields,
    xyz_presets, XyzAxis, XyzCombination, XyzLoraRef, XYZ_TARGETS,
};
use xyz_core::xyz_review::{
    aggregate_insights, compute_metrics, normalize_batch, ImageMetrics, XyzAxisInsight,
    DEFAULT_SCORE_WEIGHTS,
};
use xyz_ui::color::with_alpha_factor;
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, checkbox, ellipsize, field, modal, modal_actions, muted_label, pill,
    rounded_rect, section_title, select, text_input, text_width, ButtonKind, ButtonSize, UiCtx,
};

use crate::api::LocalApi;
use crate::generation::{JobMeta, JobResult};
use crate::state::{AppEvent, AppState};

pub const XYZ_TARGET_KEY: &str = "comfyui_xyz_target";
pub const XYZ_AXES_KEY: &str = "comfyui_xyz_axes";

const MAX_REVIEW_SIDE: usize = 160;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XyzStatus {
    Queued,
    Running,
    Success,
    Failed,
    Cancelled,
}

impl XyzStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            XyzStatus::Queued => "queued",
            XyzStatus::Running => "running",
            XyzStatus::Success => "success",
            XyzStatus::Failed => "failed",
            XyzStatus::Cancelled => "cancelled",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            XyzStatus::Queued => "等待",
            XyzStatus::Running => "运行中",
            XyzStatus::Success => "完成",
            XyzStatus::Failed => "失败",
            XyzStatus::Cancelled => "已中断",
        }
    }
}

#[derive(Debug, Clone)]
pub struct XyzRunItem {
    pub id: String,
    pub label: String,
    pub patch: Map<String, Value>,
    pub status: XyzStatus,
    pub result: Option<JobResult>,
    pub error: Option<String>,
    pub combo_index: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct XyzCellSample {
    pub url: String,
    pub label: String,
    pub score: f64,
    pub patch: Map<String, Value>,
}

#[derive(Debug, Clone, Default)]
pub struct XyzReviewOutcome {
    pub scores_by_url: HashMap<String, f64>,
    pub best_urls: Vec<String>,
    pub insights: Vec<XyzAxisInsight>,
    pub samples: Vec<XyzCellSample>,
}

#[derive(Debug, Clone)]
pub struct XyzReviewState {
    pub reviewing: bool,
    pub progress: Option<(usize, usize)>,
    pub scores_by_url: HashMap<String, f64>,
    pub best_urls: Vec<String>,
    pub insights: Vec<XyzAxisInsight>,
    pub overlay_on: bool,
    pub reviewed_at: u64,
    pub samples: Vec<XyzCellSample>,
}

impl Default for XyzReviewState {
    fn default() -> Self {
        Self {
            reviewing: false,
            progress: None,
            scores_by_url: HashMap::new(),
            best_urls: Vec::new(),
            insights: Vec::new(),
            overlay_on: true,
            reviewed_at: 0,
            samples: Vec::new(),
        }
    }
}

impl XyzReviewState {
    pub fn clear(&mut self) {
        let overlay = self.overlay_on;
        *self = Self {
            overlay_on: overlay,
            ..Default::default()
        };
    }
}

#[derive(Debug, Clone, Default)]
pub struct XyzQueueState {
    pub active: bool,
    pub target: String,
    pub pending: std::collections::VecDeque<String>,
    pub current_id: Option<String>,
    pub total: usize,
    pub done: usize,
    pub cancel_requested: bool,
}

pub struct XyzTabState {
    pub target: String,
    pub axes: Vec<XyzAxis>,
    pub excluded: HashSet<usize>,
    pub show_help: bool,
    pub results: Vec<XyzRunItem>,
    pub review: XyzReviewState,
    pub library_names: Vec<String>,
    pub library_loaded: bool,
    pub library_loading: bool,
    pub status: String,
    pub status_until: f64,
}

impl Default for XyzTabState {
    fn default() -> Self {
        Self {
            target: "default".to_owned(),
            axes: default_xyz_axes(),
            excluded: HashSet::new(),
            show_help: false,
            results: Vec::new(),
            review: XyzReviewState::default(),
            library_names: Vec::new(),
            library_loaded: false,
            library_loading: false,
            status: String::new(),
            status_until: 0.0,
        }
    }
}

pub fn xyz_job_meta(
    target: &str,
    combo: &XyzCombination,
    default_params: &xyz_core::workflow::BaseGenerationParams,
    multi_params: &xyz_core::multi::MultiGenerationParams,
    highres_params: &xyz_core::workflow::HighresParams,
    anima_params: &xyz_core::anima::AnimaGenerationParams,
) -> JobMeta {
    let mut meta = if target == "anima" {
        let patched = xyz_core::xyz::apply_special_xyz_patch(anima_params, combo);
        crate::screens::anima::anima_job_meta(&patched)
    } else if target == "multi" {
        let mut patched = xyz_core::xyz::apply_special_xyz_patch(multi_params, combo);
        patched.sync_resolution_canvas();
        crate::screens::multi::multi_job_meta(&patched)
    } else if target == "highres" {
        let patched = xyz_core::xyz::apply_special_xyz_patch(highres_params, combo);
        crate::screens::highres::highres_job_meta(&patched)
    } else {
        let patched = xyz_core::xyz::apply_special_xyz_patch(default_params, combo);
        crate::screens::default::default_job_meta(&patched)
    };
    meta.label = combo.label.clone();
    meta
}

fn fetch_xyz_library(api: &LocalApi) -> Result<Vec<String>, String> {
    let value = api.get_json("/comfy/api/lm/loras/list?page=1&page_size=100&sort_by=name")?;
    let items = value
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    Ok(items
        .into_iter()
        .filter_map(|item| {
            item.get("file_name")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .collect())
}

pub fn spawn_load_xyz_library(ctx: &Context, state: &AppState) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = fetch_xyz_library(&api);
        let _ = tx.send(AppEvent::XyzLibrary(result));
        ctx.request_repaint();
    });
}

fn downsample_rgba(image: &egui::ColorImage, max_side: usize) -> (Vec<u8>, usize, usize) {
    let (width, height) = (image.resolution()[0], image.resolution()[1]);
    if width == 0 || height == 0 {
        return (Vec::new(), 0, 0);
    }
    let scale = (max_side as f64 / width.max(height) as f64).min(1.0);
    let target_w = ((width as f64 * scale).round() as usize).max(1);
    let target_h = ((height as f64 * scale).round() as usize).max(1);
    let pixels = image.pixels();
    let mut out = Vec::with_capacity(target_w * target_h * 4);
    for y in 0..target_h {
        let sy = ((y as f64 + 0.5) * height as f64 / target_h as f64 - 0.5)
            .clamp(0.0, (height - 1) as f64);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(height - 1);
        let fy = sy - y0 as f64;
        for x in 0..target_w {
            let sx = ((x as f64 + 0.5) * width as f64 / target_w as f64 - 0.5)
                .clamp(0.0, (width - 1) as f64);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(width - 1);
            let fx = sx - x0 as f64;
            let p00 = pixels[y0 * width + x0].to_srgba_unmultiplied();
            let p10 = pixels[y0 * width + x1].to_srgba_unmultiplied();
            let p01 = pixels[y1 * width + x0].to_srgba_unmultiplied();
            let p11 = pixels[y1 * width + x1].to_srgba_unmultiplied();
            for channel in 0..4 {
                let top = p00[channel] as f64 * (1.0 - fx) + p10[channel] as f64 * fx;
                let bottom = p01[channel] as f64 * (1.0 - fx) + p11[channel] as f64 * fx;
                let value = top * (1.0 - fy) + bottom * fy;
                out.push(value.round().clamp(0.0, 255.0) as u8);
            }
        }
    }
    (out, target_w, target_h)
}

pub fn spawn_xyz_review(
    ctx: &Context,
    state: &AppState,
    candidates: Vec<(String, String, Map<String, Value>)>,
    axes: Vec<XyzAxis>,
    loras: Vec<XyzLoraRef>,
    library: Vec<String>,
) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let total = candidates.len();
        let mut entries: Vec<(String, String, Map<String, Value>, ImageMetrics)> = Vec::new();
        for (index, (url, label, patch)) in candidates.into_iter().enumerate() {
            if let Ok(bytes) = api.get_bytes(&url) {
                if let Ok(image) = xyz_media::decode_image(&bytes) {
                    let (rgba, width, height) = downsample_rgba(&image, MAX_REVIEW_SIDE);
                    if width > 0 && height > 0 {
                        let metrics = compute_metrics(&rgba, width, height);
                        entries.push((url, label, patch, metrics));
                    }
                }
            }
            let _ = tx.send(AppEvent::XyzReviewProgress {
                done: index + 1,
                total,
            });
            ctx.request_repaint();
        }
        let metrics: Vec<Option<ImageMetrics>> = entries
            .iter()
            .map(|(_, _, _, metrics)| Some(*metrics))
            .collect();
        let scores = normalize_batch(&metrics, DEFAULT_SCORE_WEIGHTS);
        let mut samples: Vec<XyzCellSample> = Vec::new();
        let mut scores_by_url: HashMap<String, f64> = HashMap::new();
        for ((url, label, patch, _), score) in entries.into_iter().zip(scores) {
            let score = score.unwrap_or(0.0);
            scores_by_url.insert(url.clone(), score);
            samples.push(XyzCellSample {
                url,
                label,
                score,
                patch,
            });
        }
        let mut sorted: Vec<&XyzCellSample> = samples.iter().collect();
        sorted.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let best_count = ((sorted.len() as f64 * 0.1).ceil() as usize).max(1);
        let best_urls: Vec<String> = sorted
            .iter()
            .take(best_count.min(sorted.len()))
            .map(|sample| sample.url.clone())
            .collect();
        let insight_samples: Vec<(String, f64)> = samples
            .iter()
            .map(|sample| (sample.label.clone(), sample.score))
            .collect();
        let insights = aggregate_insights(&insight_samples, &axes, &loras, &library);
        let outcome = XyzReviewOutcome {
            scores_by_url,
            best_urls,
            insights,
            samples,
        };
        let _ = tx.send(AppEvent::XyzReviewDone(Ok(outcome)));
        ctx.request_repaint();
    });
}

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ui.input(|i| i.time);
    if state.xyz_tab.status_until > 0.0 && now > state.xyz_tab.status_until {
        state.xyz_tab.status.clear();
        state.xyz_tab.status_until = 0.0;
    }
    if !state.xyz_tab.library_loaded && !state.xyz_tab.library_loading {
        state.load_xyz_library(&ctx);
    }

    header(ui, cx, &theme);
    ui.add_space(8.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();

    let loras = state.xyz_loras();
    let library = state.xyz_tab.library_names.clone();
    let options = state.default_tab.options.clone();

    // 目标模板 + 组合数 + 帮助/预设
    let mut target = state.xyz_tab.target.clone();
    let target_opts: Vec<(String, &str)> = XYZ_TARGETS
        .iter()
        .map(|(id, label)| ((*id).to_owned(), *label))
        .collect();
    let mut apply_preset: Option<Vec<XyzAxis>> = None;
    let mut open_help = false;
    let combo_count = build_xyz_combinations(
        &state.xyz_tab.axes,
        &loras,
        None,
        if library.is_empty() { &[] } else { &library },
    )
    .len();
    let presets = xyz_presets(
        &state.xyz_tab.target,
        loras.len(),
        &options.samplers,
        &options.schedulers,
    );
    let wide = ui.ctx().content_rect().width() > 1280.0;
    let avail = ui.available_width();
    let preset_font = fonts::regular(13.0);
    let preset_w = |label: &str, icon: bool| -> f32 {
        let tw = text_width(ui, label, preset_font.clone());
        28.0 + if icon { 16.0 + 6.0 } else { 0.0 } + tw
    };
    let presets_total: f32 = preset_w("怎么用", true)
        + presets
            .iter()
            .map(|p| preset_w(&p.label, false))
            .sum::<f32>()
        + 6.0 * presets.len() as f32;
    let draw_presets = |ui: &mut Ui,
                        cx: &mut UiCtx,
                        open_help: &mut bool,
                        apply_preset: &mut Option<Vec<XyzAxis>>| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Md,
            "怎么用",
            Some("CircleHelp"),
            true,
        )
        .clicked()
        {
            *open_help = true;
        }
        for preset in &presets {
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Md,
                &preset.label,
                None,
                true,
            )
            .clicked()
            {
                *apply_preset = Some(preset.axes.clone());
            }
        }
    };
    if wide {
        let col3 = presets_total
            .max(420.0)
            .min((avail - 220.0 - 86.0 - 16.0).max(0.0));
        let col1 = (avail - 86.0 - 16.0 - col3).max(220.0);
        let mut items: Vec<(&str, Option<&str>)> = vec![("怎么用", Some("CircleHelp"))];
        for preset in &presets {
            items.push((preset.label.as_str(), None));
        }
        let widths: Vec<f32> = items
            .iter()
            .map(|(label, icon)| preset_w(label, icon.is_some()))
            .collect();
        let mut lines: Vec<Vec<usize>> = Vec::new();
        let mut cur: Vec<usize> = Vec::new();
        let mut cur_w = 0.0_f32;
        for (i, w) in widths.iter().enumerate() {
            let add = if cur.is_empty() { *w } else { *w + 6.0 };
            if !cur.is_empty() && cur_w + add > col3 {
                lines.push(std::mem::take(&mut cur));
                cur_w = 0.0;
            }
            cur_w += if cur.is_empty() { *w } else { *w + 6.0 };
            cur.push(i);
        }
        if !cur.is_empty() {
            lines.push(cur);
        }
        let row_h =
            (lines.len() as f32 * 34.0 + (lines.len().saturating_sub(1)) as f32 * 6.0).max(52.0);
        ui.allocate_ui_with_layout(
            Vec2::new(avail, row_h),
            Layout::left_to_right(Align::Max),
            |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                field(ui, &theme, "目标模板", |ui| {
                    if select(ui, &theme, "xyz-target", &mut target, &target_opts, col1) {
                        state.xyz_tab.target = target.clone();
                        state.persist_xyz_target();
                    }
                });
                combo_card(ui, &theme, combo_count, 86.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for line in &lines {
                        ui.allocate_ui_with_layout(
                            Vec2::new(col3, 34.0),
                            Layout::right_to_left(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                for &i in line.iter().rev() {
                                    let (label, icon) = items[i];
                                    if button_sized(
                                        ui,
                                        cx,
                                        ButtonKind::Secondary,
                                        ButtonSize::Md,
                                        label,
                                        icon,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        if i == 0 {
                                            open_help = true;
                                        } else {
                                            apply_preset = Some(presets[i - 1].axes.clone());
                                        }
                                    }
                                }
                            },
                        );
                    }
                });
            },
        );
    } else {
        field(ui, &theme, "目标模板", |ui| {
            if select(ui, &theme, "xyz-target", &mut target, &target_opts, avail) {
                state.xyz_tab.target = target.clone();
                state.persist_xyz_target();
            }
        });
        ui.add_space(8.0);
        combo_card(ui, &theme, combo_count, avail);
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            draw_presets(ui, cx, &mut open_help, &mut apply_preset);
        });
    }
    if open_help {
        state.xyz_tab.show_help = true;
    }
    if let Some(axes) = apply_preset {
        state.xyz_tab.axes = axes;
        state.xyz_tab.excluded.clear();
        state.persist_xyz_axes();
    }
    ui.add_space(10.0);

    // 轴列表
    let fields = xyz_fields(&state.xyz_tab.target, loras.len());
    let field_labels: Vec<String> = fields
        .iter()
        .map(|field| field_label(field, &loras))
        .collect();
    let field_opts: Vec<(String, &str)> = fields
        .iter()
        .zip(field_labels.iter())
        .map(|(field, label)| (field.clone(), label.as_str()))
        .collect();
    let mut axes = state.xyz_tab.axes.clone();
    let mut axes_changed = false;
    let axis_names = ["X", "Y", "Z"];
    for (index, axis) in axes.iter_mut().enumerate() {
        let name = axis_names.get(index).copied().unwrap_or("?");
        ui.horizontal(|ui| {
            if checkbox(ui, &theme, &mut axis.enabled, name).changed() {
                axes_changed = true;
            }
            ui.add_space(8.0);
            let mut field_value = axis.field.clone();
            if select(
                ui,
                &theme,
                ("xyz-axis-field", index),
                &mut field_value,
                &field_opts,
                220.0,
            ) {
                axis.field = field_value;
                axes_changed = true;
            }
            ui.add_space(8.0);
            let hint = axis_value_placeholder(&axis.field).unwrap_or("");
            let width = (ui.available_width() - 4.0).max(160.0);
            if text_input(ui, &theme, &mut axis.values, hint, width).changed() {
                axes_changed = true;
            }
        });
        ui.add_space(6.0);
    }
    if axes_changed {
        state.xyz_tab.axes = axes.clone();
        state.persist_xyz_axes();
    }
    ui.add_space(6.0);

    // 组合预览
    let all_combos = build_xyz_combinations(
        &state.xyz_tab.axes,
        &loras,
        None,
        if library.is_empty() { &[] } else { &library },
    );
    let active_count = all_combos
        .len()
        .saturating_sub(state.xyz_tab.excluded.len());
    let est_minutes = (active_count * 15).div_ceil(60);
    let mut toggle_index: Option<usize> = None;
    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                section_title(ui, &theme, "组合预览");
                ui.add_space(8.0);
                let _ = pill(
                    ui,
                    &theme,
                    &format!("{active_count} / {} 活跃", all_combos.len()),
                    false,
                );
                if active_count > 0 {
                    ui.add_space(8.0);
                    muted_label(ui, &theme, &format!("预计 {est_minutes} 分钟"));
                }
            });
            ui.add_space(6.0);
            if all_combos.is_empty() {
                muted_label(ui, &theme, "启用轴并填写取值后会显示组合预览");
            } else {
                for (index, combo) in all_combos.iter().take(100).enumerate() {
                    let excluded = state.xyz_tab.excluded.contains(&index);
                    let (rect, response) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
                    if response.clicked() {
                        toggle_index = Some(index);
                    }
                    let painter = ui.painter().clone();
                    let fill = if response.hovered() {
                        theme.surface_hover()
                    } else {
                        theme.surface_alt()
                    };
                    rounded_rect(
                        &painter,
                        rect,
                        6,
                        fill,
                        Some(Stroke::new(1.0, theme.border())),
                    );
                    let box_rect = Rect::from_min_size(
                        egui::pos2(rect.left() + 10.0, rect.center().y - 8.0),
                        Vec2::splat(16.0),
                    );
                    rounded_rect(
                        &painter,
                        box_rect,
                        4,
                        if excluded {
                            theme.surface()
                        } else {
                            theme.accent()
                        },
                        Some(Stroke::new(1.0, theme.border())),
                    );
                    if !excluded {
                        painter.text(
                            box_rect.center(),
                            Align2::CENTER_CENTER,
                            "✓",
                            fonts::bold(11.0),
                            theme.white(),
                        );
                    }
                    let text_color = if excluded {
                        theme.muted()
                    } else {
                        theme.text()
                    };
                    painter.text(
                        egui::pos2(box_rect.right() + 8.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        format!("{}", index + 1),
                        fonts::regular(12.0),
                        theme.muted(),
                    );
                    let label_x = box_rect.right() + 40.0;
                    painter.text(
                        egui::pos2(label_x, rect.top() + 12.0),
                        Align2::LEFT_CENTER,
                        &combo.label,
                        fonts::bold(12.0),
                        text_color,
                    );
                    let patch_text = Value::Object(combo.patch.clone()).to_string();
                    let patch_text = xyz_ui::widgets::ellipsize(
                        ui,
                        &patch_text,
                        fonts::mono(11.0),
                        (rect.right() - label_x - 10.0).max(40.0),
                    );
                    painter.text(
                        egui::pos2(label_x, rect.top() + 28.0),
                        Align2::LEFT_CENTER,
                        patch_text,
                        fonts::mono(11.0),
                        theme.muted(),
                    );
                    ui.add_space(4.0);
                }
                if all_combos.len() > 100 {
                    muted_label(ui, &theme, "仅预览前 100 个组合");
                }
            }
        });
    if let Some(index) = toggle_index {
        if !state.xyz_tab.excluded.remove(&index) {
            state.xyz_tab.excluded.insert(index);
        }
    }
    ui.add_space(10.0);

    // 主操作 + 次操作
    let running = state.progress.running;
    let queue_active = state.xyz_queue.active;
    ui.horizontal_wrapped(|ui| {
        if button(
            ui,
            cx,
            ButtonKind::Primary,
            "顺序执行 XYZ",
            Some("SlidersHorizontal"),
            !running,
        )
        .clicked()
        {
            state.start_xyz_queue(&ctx);
        }
        ui.add_space(6.0);
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "中断队列",
            Some("PauseCircle"),
            queue_active,
        )
        .clicked()
        {
            state.stop_xyz_queue(&ctx);
        }
        let can_review = !state.xyz_tab.review.reviewing
            && state.xyz_tab.results.iter().any(|item| {
                item.status == XyzStatus::Success
                    && item.result.as_ref().is_some_and(|r| !r.images.is_empty())
            });
        let review_label = if state.xyz_tab.review.reviewing {
            match state.xyz_tab.review.progress {
                Some((done, total)) => format!("复盘中 {done}/{total}"),
                None => "复盘中".to_owned(),
            }
        } else {
            "智能复盘".to_owned()
        };
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            &review_label,
            Some(if state.xyz_tab.review.reviewing {
                "RotateCw"
            } else {
                "Gauge"
            }),
            can_review,
        )
        .clicked()
        {
            state.start_xyz_review(&ctx);
        }
        let has_failed = state
            .xyz_tab
            .results
            .iter()
            .any(|item| item.status == XyzStatus::Failed);
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "重试失败",
            Some("RefreshCw"),
            has_failed,
        )
        .clicked()
        {
            state.retry_failed_xyz(&ctx);
        }
        let has_results = !state.xyz_tab.results.is_empty();
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "导出结果",
            Some("FileText"),
            has_results,
        )
        .clicked()
        {
            state.export_xyz_results(&ctx);
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "导出网格",
            Some("Grid3X3"),
            has_results,
        )
        .clicked()
        {
            state.export_xyz_grid(&ctx);
        }
        if !state.xyz_tab.status.is_empty() {
            muted_label(ui, &theme, &state.xyz_tab.status);
        }
    });
    ui.add_space(8.0);

    // 复盘控制条
    if state.xyz_tab.review.reviewed_at > 0 {
        let best = state
            .xyz_tab
            .review
            .best_urls
            .iter()
            .find_map(|url| {
                state
                    .xyz_tab
                    .review
                    .samples
                    .iter()
                    .find(|sample| &sample.url == url)
            })
            .cloned();
        let mut toggle_overlay = false;
        let mut apply_best = false;
        ui.horizontal_wrapped(|ui| {
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "热度层",
                Some(if state.xyz_tab.review.overlay_on {
                    "Eye"
                } else {
                    "EyeOff"
                }),
                true,
            )
            .clicked()
            {
                toggle_overlay = true;
            }
            if let Some(best) = &best {
                ui.add_space(8.0);
                let _ = pill(
                    ui,
                    &theme,
                    &format!("最优 {} · {:.1} 分", best.label, best.score),
                    true,
                );
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "回填到面板",
                    Some("ClipboardPaste"),
                    true,
                )
                .clicked()
                {
                    apply_best = true;
                }
            }
        });
        if toggle_overlay {
            state.xyz_tab.review.overlay_on = !state.xyz_tab.review.overlay_on;
        }
        if apply_best {
            if let Some(best) = best {
                let combo = XyzCombination {
                    label: best.label.clone(),
                    patch: best.patch.clone(),
                    original_index: 0,
                };
                state.apply_xyz_combo(&ctx, &combo);
            }
        }
        if !state.xyz_tab.review.insights.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for insight in &state.xyz_tab.review.insights {
                    let _ = pill(
                        ui,
                        &theme,
                        &format!(
                            "{}={} 最优（均值 {:.1}）",
                            insight.field_label, insight.best_value, insight.best_average
                        ),
                        false,
                    );
                }
            });
        }
        ui.add_space(8.0);
    }

    // 结果网格
    if !state.xyz_tab.results.is_empty() {
        let gap = 14.0;
        let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(160.0);
        let mut rerun_index: Option<usize> = None;
        let mut open_lightbox: Option<String> = None;
        let results = state.xyz_tab.results.clone();
        let review = state.xyz_tab.review.clone();
        egui::Grid::new("xyz-results-grid")
            .num_columns(3)
            .spacing([gap, gap])
            .show(ui, |ui| {
                for (index, item) in results.iter().enumerate() {
                    result_card(
                        ui,
                        cx,
                        state,
                        &ctx,
                        &theme,
                        col_w,
                        index,
                        item,
                        &review,
                        &mut rerun_index,
                        &mut open_lightbox,
                    );
                    if (index + 1) % 3 == 0 {
                        ui.end_row();
                    }
                }
            });
        if let Some(index) = rerun_index {
            state.rerun_xyz_item(&ctx, index);
        }
        if let Some(path) = open_lightbox {
            state.lightbox = Some(path);
        }
    }

    help_modal(&ctx, cx, state);
}

fn combo_card(ui: &mut Ui, theme: &Theme, count: usize, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 42.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        8,
        theme.surface_alt(),
        Some(Stroke::new(1.0, theme.border())),
    );
    painter.text(
        egui::pos2(rect.center().x, rect.center().y - 8.0),
        Align2::CENTER_CENTER,
        count.to_string(),
        fonts::bold(18.0),
        theme.accent(),
    );
    painter.text(
        egui::pos2(rect.center().x, rect.center().y + 10.0),
        Align2::CENTER_CENTER,
        "组合",
        fonts::regular(12.0),
        theme.muted(),
    );
}

fn header(ui: &mut Ui, cx: &mut UiCtx, theme: &Theme) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        cx.icon(ui, "SlidersHorizontal", rect, theme.accent());
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("XYZ 控制器")
                .font(fonts::bold(17.0))
                .color(theme.text()),
        );
    });
}

#[allow(clippy::too_many_arguments)]
fn result_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    ctx: &Context,
    theme: &Theme,
    col_w: f32,
    index: usize,
    item: &XyzRunItem,
    review: &XyzReviewState,
    rerun_index: &mut Option<usize>,
    open_lightbox: &mut Option<String>,
) {
    let inner_w = (col_w - 22.0).max(80.0);
    let (pill_bg, pill_fg, card_stroke) = match item.status {
        XyzStatus::Running => (
            theme.accent_soft(),
            theme.accent(),
            Stroke::new(1.5, theme.accent()),
        ),
        XyzStatus::Queued => (
            theme.surface_alt(),
            theme.muted(),
            Stroke::new(1.0, theme.border()),
        ),
        XyzStatus::Success => (
            with_alpha_factor(theme.success(), 0.16),
            theme.success(),
            Stroke::new(1.0, theme.border()),
        ),
        XyzStatus::Failed => (
            with_alpha_factor(theme.danger(), 0.16),
            theme.danger(),
            Stroke::new(1.5, theme.danger()),
        ),
        XyzStatus::Cancelled => (
            theme.surface_alt(),
            theme.muted(),
            Stroke::new(1.0, theme.border()),
        ),
    };
    egui::Frame::new()
        .fill(theme.surface())
        .stroke(card_stroke)
        .corner_radius(10)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            // egui::Grid 默认是 left_to_right 布局；Frame 会继承该布局，必须显式切回 vertical，
            // 否则卡片标题、图片和「重跑」按钮会横排溢出遮挡右侧卡片。
            ui.vertical(|ui| {
                ui.set_width(inner_w);
                ui.set_max_width(inner_w);
                ui.horizontal(|ui| {
                    ui.set_width(inner_w);
                    let status_text = item.status.label();
                    let status_font = fonts::bold(10.5);
                    let status_text_w = text_width(ui, status_text, status_font.clone());
                    let badge_w = status_text_w + 14.0;
                    let label_w = (inner_w - badge_w - 8.0).max(40.0);
                    let label = ellipsize(ui, &item.label, fonts::bold(12.0), label_w);
                    ui.label(egui::RichText::new(label).font(fonts::bold(12.0)).color(
                        if item.status == XyzStatus::Queued {
                            theme.muted()
                        } else {
                            theme.text()
                        },
                    ))
                    .on_hover_text(&item.label);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (badge_rect, _) =
                            ui.allocate_exact_size(Vec2::new(badge_w, 19.0), Sense::hover());
                        let p = ui.painter();
                        let badge_stroke = if item.status == XyzStatus::Running {
                            Some(Stroke::new(1.0, with_alpha_factor(theme.accent(), 0.45)))
                        } else if item.status == XyzStatus::Failed {
                            Some(Stroke::new(1.0, with_alpha_factor(theme.danger(), 0.45)))
                        } else {
                            None
                        };
                        rounded_rect(p, badge_rect, 5, pill_bg, badge_stroke);
                        p.text(
                            badge_rect.center(),
                            Align2::CENTER_CENTER,
                            status_text,
                            status_font,
                            pill_fg,
                        );
                    });
                });
                ui.add_space(6.0);
                let image = item.result.as_ref().and_then(|r| r.images.first());
                let image_url = image.map(|img| img.path.clone());
                let cell_score = image_url
                    .as_ref()
                    .and_then(|url| review.scores_by_url.get(url).copied());
                let is_best = image_url
                    .as_ref()
                    .is_some_and(|url| review.best_urls.contains(url));
                let media_w = inner_w;
                if let Some(image) = image {
                    state.ensure_image(ctx, &image.path);
                    let size = state
                        .textures
                        .get(&image.path)
                        .map(|tex| tex.resolution_vec2());
                    let media_h = match size {
                        Some(size) if size.x > 0.0 => {
                            (media_w * size.y / size.x).clamp(80.0, 420.0)
                        }
                        _ => 160.0,
                    };
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(media_w, media_h), Sense::click());
                    if let Some(tex) = state.textures.get(&image.path) {
                        ui.painter().image(
                            tex.id(),
                            rect,
                            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        rounded_rect(
                            ui.painter(),
                            rect,
                            8,
                            theme.surface_alt(),
                            Some(Stroke::new(1.0, theme.border())),
                        );
                        ui.painter().text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            "加载中…",
                            fonts::regular(12.0),
                            theme.muted(),
                        );
                    }
                    if is_best {
                        ui.painter().rect_stroke(
                            rect,
                            egui::CornerRadius::same(8),
                            Stroke::new(2.0, theme.accent()),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if response.clicked() {
                        *open_lightbox = Some(image.path.clone());
                    }
                    if review.overlay_on {
                        if let Some(score) = cell_score {
                            let badge = Rect::from_min_size(
                                egui::pos2(rect.right() - 44.0, rect.top() + 8.0),
                                Vec2::new(36.0, 22.0),
                            );
                            rounded_rect(
                                ui.painter(),
                                badge,
                                6,
                                if is_best {
                                    theme.accent()
                                } else {
                                    theme.surface_alt()
                                },
                                Some(Stroke::new(1.0, theme.border())),
                            );
                            ui.painter().text(
                                badge.center(),
                                Align2::CENTER_CENTER,
                                format!("{}", score.round() as i64),
                                fonts::bold(12.0),
                                if is_best { theme.white() } else { theme.text() },
                            );
                        }
                    }
                } else {
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(media_w, 156.0), Sense::hover());
                    match item.status {
                        XyzStatus::Running => {
                            let bg = with_alpha_factor(theme.accent(), 0.08);
                            let stroke = Stroke::new(1.0, with_alpha_factor(theme.accent(), 0.45));
                            rounded_rect(ui.painter(), rect, 8, bg, Some(stroke));
                            let now = ui.input(|i| i.time);
                            let center = rect.center() - Vec2::new(0.0, 12.0);
                            draw_spinner(ui.painter(), center, 13.0, now, theme.accent());
                            ui.painter().text(
                                rect.center() + Vec2::new(0.0, 18.0),
                                Align2::CENTER_CENTER,
                                "正在生成…",
                                fonts::bold(12.0),
                                theme.accent(),
                            );
                            ctx.request_repaint_after(std::time::Duration::from_millis(80));
                        }
                        XyzStatus::Queued => {
                            rounded_rect(
                                ui.painter(),
                                rect,
                                8,
                                theme.surface_alt(),
                                Some(Stroke::new(1.0, theme.border())),
                            );
                            let icon_rect = Rect::from_center_size(
                                rect.center() - Vec2::new(0.0, 12.0),
                                Vec2::splat(22.0),
                            );
                            cx.icon(
                                ui,
                                "Clock",
                                icon_rect,
                                with_alpha_factor(theme.muted(), 0.7),
                            );
                            ui.painter().text(
                                rect.center() + Vec2::new(0.0, 16.0),
                                Align2::CENTER_CENTER,
                                "等待中",
                                fonts::regular(12.0),
                                theme.muted(),
                            );
                        }
                        XyzStatus::Failed => {
                            rounded_rect(
                                ui.painter(),
                                rect,
                                8,
                                with_alpha_factor(theme.danger(), 0.08),
                                Some(Stroke::new(1.0, with_alpha_factor(theme.danger(), 0.45))),
                            );
                            let icon_rect = Rect::from_center_size(
                                rect.center() - Vec2::new(0.0, 12.0),
                                Vec2::splat(22.0),
                            );
                            cx.icon(ui, "CircleAlert", icon_rect, theme.danger());
                            ui.painter().text(
                                rect.center() + Vec2::new(0.0, 16.0),
                                Align2::CENTER_CENTER,
                                "生成失败",
                                fonts::bold(12.0),
                                theme.danger(),
                            );
                        }
                        XyzStatus::Cancelled => {
                            rounded_rect(
                                ui.painter(),
                                rect,
                                8,
                                theme.surface_alt(),
                                Some(Stroke::new(1.0, theme.border())),
                            );
                            let icon_rect = Rect::from_center_size(
                                rect.center() - Vec2::new(0.0, 12.0),
                                Vec2::splat(20.0),
                            );
                            cx.icon(ui, "Square", icon_rect, theme.muted());
                            ui.painter().text(
                                rect.center() + Vec2::new(0.0, 16.0),
                                Align2::CENTER_CENTER,
                                "已中断",
                                fonts::regular(12.0),
                                theme.muted(),
                            );
                        }
                        XyzStatus::Success => {
                            rounded_rect(
                                ui.painter(),
                                rect,
                                8,
                                theme.surface_alt(),
                                Some(Stroke::new(1.0, theme.border())),
                            );
                            let icon_rect = Rect::from_center_size(
                                rect.center() - Vec2::new(0.0, 12.0),
                                Vec2::splat(22.0),
                            );
                            cx.icon(ui, "ImageOff", icon_rect, theme.muted());
                            ui.painter().text(
                                rect.center() + Vec2::new(0.0, 16.0),
                                Align2::CENTER_CENTER,
                                "无图片",
                                fonts::regular(12.0),
                                theme.muted(),
                            );
                        }
                    }
                }
                if let Some(error) = &item.error {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(error)
                            .font(fonts::regular(11.0))
                            .color(theme.danger()),
                    );
                }
                if item.status != XyzStatus::Running && item.status != XyzStatus::Queued {
                    ui.add_space(6.0);
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "重跑",
                        Some("RefreshCw"),
                        true,
                    )
                    .clicked()
                    {
                        *rerun_index = Some(index);
                    }
                }
            });
        });
}

fn draw_spinner(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    time_secs: f64,
    color: Color32,
) {
    let track = with_alpha_factor(color, 0.22);
    painter.circle_stroke(center, radius, Stroke::new(2.5, track));
    let start = (time_secs * 5.0) as f32;
    let arc_len = std::f32::consts::PI * 0.85;
    let segments = 16usize;
    let points: Vec<egui::Pos2> = (0..=segments)
        .map(|i| {
            let t = i as f32 / segments as f32;
            let angle = start + arc_len * t;
            egui::pos2(
                center.x + radius * angle.cos(),
                center.y + radius * angle.sin(),
            )
        })
        .collect();
    painter.line(points, Stroke::new(2.5, color));
}

fn help_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    if !state.xyz_tab.show_help {
        return;
    }
    let theme = cx.theme.clone();
    let paragraphs = [
        "XYZ 会按 X、Y、Z 三个轴组合参数，然后顺序提交到 ComfyUI。X 轴变化最快，适合 seed；Y/Z 适合 CFG、Steps、尺寸或 LoRA 强度。",
        "取值支持两种写法：逗号或换行枚举，例如 `5,7,9`；数值范围，例如 `20..40..10` 表示 20、30、40（起..止..步进）。缺省步进：整数端点为 1（`1..5` = 1～5），小数端点为 0.1——`0.4..1.0` = 0.4、0.5、…、1.0，正是 LoRA 强度、重绘幅度的常用扫描粒度。范围可与枚举值混填（如 `0.2, 0.4..1.0`），对所有数值轴生效（强度、CFG、步数、seed 等）。",
        "“LoRA 模型”轴的批量写法：① 模型名 + 序号范围：`模型名{1..4}` 直接拼出 模型名1…4，支持步进 `模型名{1..6..2}`（= 1、3、5）——拼出的名字要与实际文件名完全一致（含空格）；② 通配匹配：`模型名*` 匹配库里所有以此开头的文件，`*关键词*` 包含匹配，`?` 单个字符；③ 库序号：`1..6` = 列表第 1～6 个，`{2..4}` 等效，`*` = 已加载的全部（最多 256 个）。写法之间可以和文件名混填（逗号分隔）。匹配/校验范围是 LoRA 管理器当前列表（往下滚动加载后更全）。",
        "“正向追加”会把轴值追加到正向提示词；多人模板中会追加到全局 prompt。“LoRA 强度”可以动态调节当前模板中已选择的对应 LoRA 权重。",
    ];
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("xyz-help-modal"),
        "XYZ 控制器怎么用",
        620.0,
        |ui, cx| {
            for paragraph in paragraphs {
                ui.label(
                    egui::RichText::new(paragraph)
                        .font(fonts::regular(13.0))
                        .color(theme.text()),
                );
                ui.add_space(8.0);
            }
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked() {
                    return Some(());
                }
                None
            })
        },
    );
    if outcome.closed {
        state.xyz_tab.show_help = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_matches_use_xyz() {
        let state = XyzTabState::default();
        assert_eq!(state.target, "default");
        assert_eq!(
            state.axes,
            vec![
                XyzAxis::new(true, "seed", "1,2"),
                XyzAxis::new(false, "cfg", "5,7"),
                XyzAxis::new(false, "steps", "20..30..10"),
            ]
        );
        assert!(state.excluded.is_empty());
        assert!(!state.show_help);
        assert!(state.review.overlay_on);
        assert_eq!(state.review.reviewed_at, 0);
    }

    #[test]
    fn status_labels_match_app_utils() {
        assert_eq!(XyzStatus::Queued.label(), "等待");
        assert_eq!(XyzStatus::Running.label(), "运行中");
        assert_eq!(XyzStatus::Success.label(), "完成");
        assert_eq!(XyzStatus::Failed.label(), "失败");
        assert_eq!(XyzStatus::Cancelled.label(), "已中断");
        assert_eq!(XyzStatus::Queued.as_str(), "queued");
    }

    #[test]
    fn review_clear_keeps_overlay_preference() {
        let mut review = XyzReviewState {
            overlay_on: false,
            reviewed_at: 123,
            best_urls: vec!["a".to_owned()],
            ..Default::default()
        };
        review.clear();
        assert!(!review.overlay_on);
        assert_eq!(review.reviewed_at, 0);
        assert!(review.best_urls.is_empty());
    }

    #[test]
    fn downsample_scales_to_max_side() {
        let mut pixels = Vec::new();
        for y in 0..40u32 {
            for x in 0..20u32 {
                pixels.push(Color32::from_rgba_unmultiplied(
                    (x * 6) as u8,
                    (y * 6) as u8,
                    0,
                    255,
                ));
            }
        }
        let image = egui::ColorImage::new([20, 40], pixels);
        let (rgba, w, h) = downsample_rgba(&image, 10);
        assert_eq!((w, h), (5, 10));
        assert_eq!(rgba.len(), 5 * 10 * 4);
        assert!(rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
    }

    #[test]
    fn job_meta_uses_combo_label() {
        let combo =
            build_xyz_combinations(&[XyzAxis::new(true, "cfg", "5")], &[], None, &[]).remove(0);
        let default_params = xyz_core::workflow::BaseGenerationParams {
            randomize_seed: false,
            seed: 7.0,
            ..Default::default()
        };
        let meta = xyz_job_meta(
            "default",
            &combo,
            &default_params,
            &xyz_core::multi::MultiGenerationParams::default(),
            &xyz_core::workflow::HighresParams::default(),
            &xyz_core::anima::AnimaGenerationParams::default(),
        );
        assert_eq!(meta.label, "CFG=5");
        assert_eq!(meta.seed, 7);
    }
}
