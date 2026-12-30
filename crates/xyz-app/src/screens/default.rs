//! S2.4 默认生图页签（对齐 `DefaultGenerationPanel.tsx` + `PresetBar.tsx` + `Img2ImgControls.tsx` + `LoraChips.tsx`）。

use egui::{Align, Align2, Context, Id, Layout, Rect, Sense, Stroke, Ui, Vec2};
use serde_json::{json, Value};
use xyz_core::workflow::{resolve_seed, BaseGenerationParams, Img2ImgParams};
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, button_sized_w, checkbox_field, field, modal, modal_actions, muted_label,
    number_input, rounded_rect, select, slider_f32, text_input, toggle_button, ButtonKind,
    ButtonSize, UiCtx,
};

use crate::generation::{JobMeta, Options};
use crate::state::{AppEvent, AppState};

pub const PRESETS_KEY: &str = "comfyui_presets";

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub target: String,
    pub snapshot: Value,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PresetModal {
    Save,
    Rename(String),
}

pub struct DefaultTabState {
    pub params: BaseGenerationParams,
    pub options: Options,
    pub options_loaded: bool,
    pub presets: Vec<Preset>,
    pub presets_loaded: bool,
    pub selected_preset: String,
    pub preset_modal: Option<PresetModal>,
    pub preset_draft: String,
    pub status: String,
    pub status_until: f64,
    pub tipo_panel_open: bool,
}

impl Default for DefaultTabState {
    fn default() -> Self {
        Self {
            params: BaseGenerationParams::default(),
            options: Options::default(),
            options_loaded: false,
            presets: Vec::new(),
            presets_loaded: false,
            selected_preset: String::new(),
            preset_modal: None,
            preset_draft: String::new(),
            status: String::new(),
            status_until: 0.0,
            tipo_panel_open: false,
        }
    }
}

impl DefaultTabState {
    pub fn flash(&mut self, text: impl Into<String>, now: f64) {
        self.status = text.into();
        self.status_until = now + 3.2;
    }

    pub fn load_presets(&mut self, value: &Value) {
        let list = value
            .get("presets")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.presets = list
            .into_iter()
            .filter_map(|item| {
                let id = item.get("id")?.as_str()?.to_owned();
                let name = item.get("name")?.as_str()?.trim().to_owned();
                let target = item.get("target")?.as_str()?.to_owned();
                let snapshot = item.get("snapshot")?.clone();
                if name.is_empty() || !snapshot.is_object() {
                    return None;
                }
                Some(Preset {
                    id,
                    name,
                    target,
                    snapshot,
                    created_at: item.get("createdAt").and_then(Value::as_i64).unwrap_or(0),
                    updated_at: item.get("updatedAt").and_then(Value::as_i64).unwrap_or(0),
                })
            })
            .collect();
        self.presets_loaded = true;
    }

    pub fn presets_json(&self) -> Value {
        json!({
            "presets": self.presets.iter().map(|p| json!({
                "id": p.id,
                "name": p.name,
                "target": p.target,
                "snapshot": p.snapshot,
                "createdAt": p.created_at,
                "updatedAt": p.updated_at,
            })).collect::<Vec<_>>()
        })
    }

    pub fn presets_for_default(&self) -> Vec<&Preset> {
        self.presets
            .iter()
            .filter(|p| p.target == "default")
            .collect()
    }
}

pub(crate) const RESOLUTION_PRESETS: &[(&str, i64, i64)] = &[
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

pub(crate) const PATH_PRESETS: &[(&str, &str)] = &[
    ("日期 / ComfyUI", "%date:yyyy-MM-dd%/ComfyUI"),
    ("ComfyUI / 日期", "ComfyUI/%date:yyyy-MM-dd%"),
    (
        "默认生图 / 日期 / ComfyUI",
        "默认生图/%date:yyyy-MM-dd%/ComfyUI",
    ),
    ("双人 / 日期 / ComfyUI", "双人/%date:yyyy-MM-dd%/ComfyUI"),
    ("多人 / 日期 / ComfyUI", "多人/%date:yyyy-MM-dd%/ComfyUI"),
    (
        "高清修复 / 日期 / ComfyUI",
        "高清修复/%date:yyyy-MM-dd%/ComfyUI",
    ),
    ("Anima / 日期 / ComfyUI", "Anima/%date:yyyy-MM-dd%/ComfyUI"),
    (
        "三视图 / 日期 / ComfyUI",
        "三视图/%date:yyyy-MM-dd%/ComfyUI",
    ),
    ("XYZ / 日期 / ComfyUI", "XYZ/%date:yyyy-MM-dd%/ComfyUI"),
];

fn grid_row(ui: &mut Ui, gap: f32, col_w: f32, mut add: impl FnMut(&mut Ui, usize, f32)) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for col in 0..3 {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(col_w, 62.0), Sense::hover());
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(Layout::top_down(Align::LEFT)),
            );
            add(&mut child, col, col_w);
        }
    });
}

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let now = ui.input(|i| i.time);
    if state.default_tab.status_until > 0.0 && now > state.default_tab.status_until {
        state.default_tab.status.clear();
        state.default_tab.status_until = 0.0;
    }
    header(ui, cx, state);
    ui.add_space(4.0);
    xyz_ui::widgets::divider(ui, &theme);
    ui.add_space(8.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();

    img2img_controls(ui, cx, state);
    ui.add_space(8.0);

    let gap = 14.0;
    let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(160.0);
    let options = state.default_tab.options.clone();
    let mut changed = false;

    // 行 1：大模型 / 宽高预设 / 宽
    let mut checkpoint = state.default_tab.params.checkpoint.clone();
    let mut resolution_label = RESOLUTION_PRESETS
        .iter()
        .find(|(_, w, h)| {
            *w == state.default_tab.params.width && *h == state.default_tab.params.height
        })
        .map(|(label, _, _)| (*label).to_owned())
        .unwrap_or_else(|| "custom".to_owned());
    let mut width = state.default_tab.params.width;
    let mut pending_height: Option<i64> = None;
    let checkpoints = options.checkpoints.clone();
    grid_row(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "大模型", |ui| {
                let opts: Vec<(String, &str)> = checkpoints
                    .iter()
                    .map(|c| (c.clone(), c.as_str()))
                    .collect();
                if select(ui, &theme, "default-ckpt", &mut checkpoint, &opts, w) {
                    changed = true;
                }
            });
        }
        1 => {
            field(ui, &theme, "宽高预设", |ui| {
                let mut opts: Vec<(String, &str)> = RESOLUTION_PRESETS
                    .iter()
                    .map(|(label, _, _)| ((*label).to_owned(), *label))
                    .collect();
                opts.push(("custom".to_owned(), "custom"));
                if select(ui, &theme, "default-res", &mut resolution_label, &opts, w) {
                    if let Some((_, pw, ph)) = RESOLUTION_PRESETS
                        .iter()
                        .find(|(l, _, _)| *l == resolution_label)
                    {
                        width = *pw;
                        pending_height = Some(*ph);
                        changed = true;
                    }
                }
            });
        }
        _ => {
            field(ui, &theme, "宽", |ui| {
                if number_input(ui, &theme, &mut width, 64..=8192, w).changed() {
                    changed = true;
                }
            });
        }
    });
    if changed {
        state.default_tab.params.checkpoint = checkpoint;
        state.default_tab.params.width = width;
        if let Some(h) = pending_height {
            state.default_tab.params.height = h;
        }
    }

    // 行 2：高 / 翻转宽高 / 批量
    let mut height = state.default_tab.params.height;
    let mut batch = state.default_tab.params.batch_size;
    let mut flip = false;
    grid_row(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "高", |ui| {
                if number_input(ui, &theme, &mut height, 64..=8192, w).changed() {
                    changed = true;
                }
            });
        }
        1 => {
            field(ui, &theme, "宽高", |ui| {
                if button_sized_w(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Md,
                    "翻转宽高",
                    Some("RefreshCw"),
                    true,
                    w,
                )
                .clicked()
                {
                    flip = true;
                }
            });
        }
        _ => {
            field(ui, &theme, "批量", |ui| {
                if number_input(ui, &theme, &mut batch, 1..=64, w).changed() {
                    changed = true;
                }
            });
        }
    });
    if flip {
        std::mem::swap(&mut width, &mut height);
        changed = true;
    }
    if changed {
        state.default_tab.params.width = width;
        state.default_tab.params.height = height;
        state.default_tab.params.batch_size = batch;
    }

    // 行 3：Seed / 随机 seed / Steps
    let mut seed = state.default_tab.params.seed;
    let mut randomize = state.default_tab.params.randomize_seed;
    let mut steps = state.default_tab.params.steps;
    grid_row(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "Seed（随机生成）", |ui| {
                let mut seed_i = seed as i64;
                if number_input(ui, &theme, &mut seed_i, 0..=9_007_199_254_740_991, w).changed() {
                    seed = seed_i as f64;
                    changed = true;
                }
            });
        }
        1 => {
            if checkbox_field(ui, &theme, &mut randomize, "随机 seed", w) {
                changed = true;
            }
        }
        _ => {
            field(ui, &theme, "Steps", |ui| {
                if number_input(ui, &theme, &mut steps, 1..=200, w).changed() {
                    changed = true;
                }
            });
        }
    });
    if changed {
        state.default_tab.params.seed = seed;
        state.default_tab.params.randomize_seed = randomize;
        state.default_tab.params.steps = steps;
    }

    // 行 4：CFG / 采样器 / 调度器
    let mut cfg = state.default_tab.params.cfg as f32;
    let mut sampler = state.default_tab.params.sampler_name.clone();
    let mut scheduler = state.default_tab.params.scheduler.clone();
    let samplers = options.samplers.clone();
    let schedulers = options.schedulers.clone();
    grid_row(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "CFG", |ui| {
                if slider_f32(ui, &theme, &mut cfg, 1.0..=30.0, "", w).changed() {
                    changed = true;
                }
            });
        }
        1 => {
            field(ui, &theme, "采样器", |ui| {
                let opts: Vec<(String, &str)> =
                    samplers.iter().map(|s| (s.clone(), s.as_str())).collect();
                if select(ui, &theme, "default-sampler", &mut sampler, &opts, w) {
                    changed = true;
                }
            });
        }
        _ => {
            field(ui, &theme, "调度器", |ui| {
                let opts: Vec<(String, &str)> =
                    schedulers.iter().map(|s| (s.clone(), s.as_str())).collect();
                if select(ui, &theme, "default-scheduler", &mut scheduler, &opts, w) {
                    changed = true;
                }
            });
        }
    });
    if changed {
        state.default_tab.params.cfg = (cfg as f64 * 10.0).round() / 10.0;
        state.default_tab.params.sampler_name = sampler;
        state.default_tab.params.scheduler = scheduler;
    }

    // 行 5：降噪 / 输出路径预设 / 输出前缀
    let mut denoise = state.default_tab.params.denoise as f32;
    let mut prefix = state.default_tab.params.filename_prefix.clone();
    let mut path_label = PATH_PRESETS
        .iter()
        .find(|(_, v)| *v == state.default_tab.params.filename_prefix)
        .map(|(l, _)| (*l).to_owned())
        .unwrap_or_else(|| "custom".to_owned());
    grid_row(ui, gap, col_w, |ui, col, w| match col {
        0 => {
            field(ui, &theme, "降噪", |ui| {
                if slider_f32(ui, &theme, &mut denoise, 0.0..=1.0, "", w).changed() {
                    changed = true;
                }
            });
        }
        1 => {
            field(ui, &theme, "输出路径预设", |ui| {
                let mut opts: Vec<(String, &str)> = PATH_PRESETS
                    .iter()
                    .map(|(label, _)| ((*label).to_owned(), *label))
                    .collect();
                opts.push(("custom".to_owned(), "custom"));
                if select(ui, &theme, "default-path", &mut path_label, &opts, w) {
                    if let Some((_, value)) = PATH_PRESETS.iter().find(|(l, _)| *l == path_label) {
                        prefix = (*value).to_owned();
                        changed = true;
                    }
                }
            });
        }
        _ => {
            field(ui, &theme, "输出前缀", |ui| {
                if text_input(
                    ui,
                    &theme,
                    &mut prefix,
                    "默认生图/%date:yyyy-MM-dd%/ComfyUI",
                    w,
                )
                .changed()
                {
                    changed = true;
                }
            });
        }
    });
    if changed {
        state.default_tab.params.denoise = (denoise as f64 * 100.0).round() / 100.0;
        state.default_tab.params.filename_prefix = prefix;
    }

    ui.add_space(6.0);
    // 提示词分块 / TIPO 开关行
    let toggle_theme = cx.theme.clone();
    let mut blocks_toggled = false;
    let mut tipo_toggled = false;
    ui.horizontal_wrapped(|ui| {
        let before = state.default_tab.params.blocks_enabled();
        if crate::screens::prompt_blocks::blocks_toggle(
            ui,
            &toggle_theme,
            &mut state.default_tab.params,
            "分块输入",
        ) {
            blocks_toggled = before != state.default_tab.params.blocks_enabled();
        }
        ui.add_space(10.0);
        let before_tipo = state.default_tab.params.tipo_enabled();
        if crate::screens::tipo_panel::tipo_toggle_row(
            ui,
            &toggle_theme,
            &mut state.default_tab.params.tipo,
            "TIPO 提示词优化",
        ) {
            tipo_toggled = true;
            if !before_tipo && state.default_tab.params.tipo_enabled() {
                state.default_tab.tipo_panel_open = true;
                state.default_tab.params.ensure_prompt_blocks();
            }
        }
        if let Some(tipo) = state.default_tab.params.tipo.as_ref().filter(|t| t.enabled) {
            ui.add_space(6.0);
            muted_label(
                ui,
                &toggle_theme,
                &crate::screens::tipo_panel::tipo_summary(tipo),
            );
        }
    });
    if blocks_toggled || tipo_toggled {
        state.persist_default_params();
    }

    // 提示词（分块模式：5 个块 + 合成预览；单框模式：对齐 TS TextAreaField）
    let lint_ctx =
        crate::screens::prompt::lint_context(&state.default_tab.params.loras, &state.wildcards);
    let neg_collapsed = state
        .prompt
        .prompt_collapsed(crate::screens::prompt::PromptFieldKey::DefaultNegative);
    if state.default_tab.params.blocks_enabled() {
        let loras = state.default_tab.params.loras.clone();
        let wildcards = state.wildcards.clone();
        let mut blocks = state
            .default_tab
            .params
            .prompt_blocks
            .clone()
            .unwrap_or_default();
        let mut positive = state.default_tab.params.positive_prompt.clone();
        let mut negative = state.default_tab.params.negative_prompt.clone();
        let mut prompt_changed = false;
        ui.columns(2, |cols| {
            let w0 = cols[0].available_width();
            if crate::screens::prompt_blocks::prompt_blocks_editor(
                &mut cols[0],
                cx,
                state,
                &mut blocks,
                &mut positive,
                crate::screens::prompt::PromptFieldKey::DefaultBlock,
                crate::screens::prompt::TagBlockTarget::DefaultPromptBlock,
                &loras,
                &wildcards,
                w0,
                true,
            ) {
                prompt_changed = true;
            }
            let w1 = cols[1].available_width();
            if crate::screens::prompt::prompt_field(
                &mut cols[1],
                cx,
                state,
                crate::screens::prompt::PromptFieldKey::DefaultNegative,
                &mut negative,
                "输入反向提示词",
                4,
                w1,
            ) {
                prompt_changed = true;
            }
        });
        if prompt_changed {
            state.default_tab.params.prompt_blocks = Some(blocks);
            state.default_tab.params.positive_prompt = positive;
            state.default_tab.params.negative_prompt = negative;
            state.persist_default_params();
        }
        if !neg_collapsed {
            let mut prompt_changed = false;
            ui.columns(2, |cols| {
                let mut negative = state.default_tab.params.negative_prompt.clone();
                if let Some(next) = crate::screens::prompt::prompt_tag_blocks(
                    &mut cols[1],
                    cx,
                    state,
                    crate::screens::prompt::TagBlockTarget::Default,
                    crate::screens::prompt::EditorSide::Negative,
                    &negative,
                ) {
                    negative = next;
                    state.default_tab.params.negative_prompt = negative.clone();
                    prompt_changed = true;
                }
                let mut expanded = state
                    .prompt
                    .lint_expanded(crate::screens::prompt::TagBlockTarget::Default);
                if let Some(next) = crate::screens::prompt::prompt_lint_badge(
                    &mut cols[1],
                    cx,
                    &negative,
                    &lint_ctx,
                    &mut expanded,
                    None,
                ) {
                    state.default_tab.params.negative_prompt = next;
                    prompt_changed = true;
                }
                state
                    .prompt
                    .set_lint_expanded(crate::screens::prompt::TagBlockTarget::Default, expanded);
            });
            if prompt_changed {
                state.persist_default_params();
            }
        }
    } else {
        let mut positive = state.default_tab.params.positive_prompt.clone();
        let mut negative = state.default_tab.params.negative_prompt.clone();
        let mut prompt_changed = false;
        ui.columns(2, |cols| {
            let w0 = cols[0].available_width();
            if crate::screens::prompt::prompt_field(
                &mut cols[0],
                cx,
                state,
                crate::screens::prompt::PromptFieldKey::DefaultPositive,
                &mut positive,
                "输入正向提示词（支持 {a|b} 与 __通配符__）",
                4,
                w0,
            ) {
                prompt_changed = true;
            }
            let w1 = cols[1].available_width();
            if crate::screens::prompt::prompt_field(
                &mut cols[1],
                cx,
                state,
                crate::screens::prompt::PromptFieldKey::DefaultNegative,
                &mut negative,
                "输入反向提示词",
                4,
                w1,
            ) {
                prompt_changed = true;
            }
        });
        if prompt_changed {
            state.default_tab.params.positive_prompt = positive;
            state.default_tab.params.negative_prompt = negative;
            changed = true;
        }
        if changed {
            state.persist_default_params();
        }

        // 标签块（胶囊）与 lint 徽标：与提示词编辑器共用同一套解析 / 修复逻辑
        let mut prompt_changed = false;
        let pos_collapsed = state
            .prompt
            .prompt_collapsed(crate::screens::prompt::PromptFieldKey::DefaultPositive);
        ui.columns(2, |cols| {
            if !pos_collapsed {
                let mut positive = state.default_tab.params.positive_prompt.clone();
                if let Some(next) = crate::screens::prompt::prompt_tag_blocks(
                    &mut cols[0],
                    cx,
                    state,
                    crate::screens::prompt::TagBlockTarget::Default,
                    crate::screens::prompt::EditorSide::Positive,
                    &positive,
                ) {
                    positive = next;
                    state.default_tab.params.positive_prompt = positive.clone();
                    prompt_changed = true;
                }
                let mut expanded = state
                    .prompt
                    .lint_expanded(crate::screens::prompt::TagBlockTarget::Default);
                if let Some(next) = crate::screens::prompt::prompt_lint_badge(
                    &mut cols[0],
                    cx,
                    &positive,
                    &lint_ctx,
                    &mut expanded,
                    None,
                ) {
                    state.default_tab.params.positive_prompt = next;
                    prompt_changed = true;
                }
                state
                    .prompt
                    .set_lint_expanded(crate::screens::prompt::TagBlockTarget::Default, expanded);
            }
            if !neg_collapsed {
                let mut negative = state.default_tab.params.negative_prompt.clone();
                if let Some(next) = crate::screens::prompt::prompt_tag_blocks(
                    &mut cols[1],
                    cx,
                    state,
                    crate::screens::prompt::TagBlockTarget::Default,
                    crate::screens::prompt::EditorSide::Negative,
                    &negative,
                ) {
                    negative = next;
                    state.default_tab.params.negative_prompt = negative.clone();
                    prompt_changed = true;
                }
                let mut expanded = state
                    .prompt
                    .lint_expanded(crate::screens::prompt::TagBlockTarget::Default);
                if let Some(next) = crate::screens::prompt::prompt_lint_badge(
                    &mut cols[1],
                    cx,
                    &negative,
                    &lint_ctx,
                    &mut expanded,
                    None,
                ) {
                    state.default_tab.params.negative_prompt = next;
                    prompt_changed = true;
                }
                state
                    .prompt
                    .set_lint_expanded(crate::screens::prompt::TagBlockTarget::Default, expanded);
            }
        });
        if prompt_changed {
            state.persist_default_params();
        }
    }

    // TIPO 提示词优化
    ui.add_space(8.0);
    let mut tipo = state.default_tab.params.tipo.clone();
    let mut open = state.default_tab.tipo_panel_open;
    let action = crate::screens::tipo_panel::tipo_section(ui, cx, &options, &mut tipo, &mut open);
    state.default_tab.tipo_panel_open = open;
    match action {
        crate::screens::tipo_panel::TipoAction::None => {}
        crate::screens::tipo_panel::TipoAction::Changed => {
            state.default_tab.params.tipo = tipo;
            state.persist_default_params();
        }
        crate::screens::tipo_panel::TipoAction::Reset => {
            state.default_tab.params.tipo = Some(xyz_core::tipo::TipoParams::default());
            state.persist_default_params();
        }
        crate::screens::tipo_panel::TipoAction::CopyToOthers => {
            state.default_tab.params.tipo = tipo;
            state.copy_tipo_to_other_tabs(ui.ctx(), crate::tabs::TabId::Default);
            state.persist_default_params();
        }
    }

    ui.add_space(8.0);
    lora_list(ui, cx, state);
}

pub fn show_footer(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    ui.add_space(10.0);
    // 底部操作栏
    let running = state.progress.running;
    let mut start = false;
    let mut add_lora = false;
    let mut to_highres = false;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 48.0), Sense::hover());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let main_w = (width - 230.0).max(240.0);
    let sense = if running {
        Sense::hover()
    } else {
        Sense::click()
    };
    let (btn_rect, resp) = child.allocate_exact_size(Vec2::new(main_w, 44.0), sense);
    let painter = child.painter().clone();
    let fill = if running {
        xyz_ui::color::with_alpha_factor(theme.accent(), 0.5)
    } else if resp.hovered() {
        theme.accent_hover()
    } else {
        theme.accent()
    };
    rounded_rect(&painter, btn_rect, 10, fill, None);
    cx.icon(
        &child,
        "Wand2",
        Rect::from_center_size(btn_rect.center() - Vec2::new(46.0, 0.0), Vec2::splat(18.0)),
        theme.white(),
    );
    painter.text(
        btn_rect.center() + Vec2::new(8.0, 0.0),
        Align2::CENTER_CENTER,
        if running {
            "生成中…"
        } else {
            "开始生成"
        },
        fonts::bold(15.0),
        theme.white(),
    );
    if resp.clicked() && !running {
        start = true;
    }
    child.add_space(10.0);
    if button(
        &mut child,
        cx,
        ButtonKind::Secondary,
        "添加 LoRA",
        Some("Plus"),
        true,
    )
    .clicked()
    {
        add_lora = true;
    }
    if button(
        &mut child,
        cx,
        ButtonKind::Secondary,
        "送到高修",
        Some("Send"),
        true,
    )
    .clicked()
    {
        to_highres = true;
    }

    if add_lora {
        state.simple_lora.target = Some("default".to_owned());
    }
    if to_highres {
        state.send_default_to_highres(ui.ctx());
    }
    if start {
        state.start_default_generation(ui.ctx());
    }

    preset_modal(ui.ctx(), cx, state);
}

fn header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let now = ui.input(|i| i.time);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
    let painter = ui.painter().clone();
    cx.icon(
        ui,
        "Wand2",
        Rect::from_center_size(rect.left_center() + Vec2::new(12.0, 0.0), Vec2::splat(20.0)),
        theme.accent(),
    );
    painter.text(
        rect.left_center() + Vec2::new(30.0, 0.0),
        Align2::LEFT_CENTER,
        "默认生图",
        fonts::bold(18.0),
        theme.text(),
    );

    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    let presets: Vec<(String, String)> = state
        .default_tab
        .presets_for_default()
        .iter()
        .map(|p| (p.id.clone(), p.name.clone()))
        .collect();
    let mut selected = state.default_tab.selected_preset.clone();
    let mut apply = false;
    let mut save = false;
    let mut rename = false;
    let mut remove = false;
    let mut export = false;
    let mut import = false;
    if button_sized(
        &mut child,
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
    if button_sized(
        &mut child,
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
        &mut child,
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
        &mut child,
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
        &mut child,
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
        &mut child,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "应用",
        Some("Play"),
        true,
    )
    .clicked()
    {
        apply = true;
    }
    let mut options: Vec<(String, &str)> = presets
        .iter()
        .map(|(id, name)| (id.clone(), name.as_str()))
        .collect();
    if options.is_empty() {
        options.push((String::new(), "暂无预设"));
    }
    select(
        &mut child,
        &theme,
        "default-preset",
        &mut selected,
        &options,
        130.0,
    );
    state.default_tab.selected_preset = selected.clone();

    if apply {
        if let Some(preset) = state
            .default_tab
            .presets
            .iter()
            .find(|p| p.id == selected)
            .cloned()
        {
            match serde_json::from_value::<BaseGenerationParams>(preset.snapshot.clone()) {
                Ok(next) => {
                    state.default_tab.params = next;
                    state.persist_default_params();
                    state
                        .default_tab
                        .flash(format!("已应用「{}」", preset.name), now);
                }
                Err(err) => state.default_tab.flash(format!("预设无法应用：{err}"), now),
            }
        } else {
            state.default_tab.flash("请先在下拉选择要应用的预设", now);
        }
    }
    if save {
        state.default_tab.preset_draft.clear();
        state.default_tab.preset_modal = Some(PresetModal::Save);
    }
    if rename {
        if let Some(preset) = state
            .default_tab
            .presets
            .iter()
            .find(|p| p.id == selected)
            .cloned()
        {
            state.default_tab.preset_draft = preset.name.clone();
            state.default_tab.preset_modal = Some(PresetModal::Rename(preset.id));
        } else {
            state.default_tab.flash("请先在下拉选择要改名的预设", now);
        }
    }
    if remove {
        if let Some(preset) = state
            .default_tab
            .presets
            .iter()
            .find(|p| p.id == selected)
            .cloned()
        {
            state.default_tab.presets.retain(|p| p.id != preset.id);
            state.default_tab.selected_preset.clear();
            state.persist_presets();
            state
                .default_tab
                .flash(format!("已删除「{}」", preset.name), now);
        } else {
            state.default_tab.flash("请先在下拉选择要删除的预设", now);
        }
    }
    if export {
        let text = serde_json::to_string_pretty(&json!({
            "version": 1,
            "exportedAt": "",
            "presets": state.default_tab.presets,
        }))
        .unwrap_or_default();
        ui.ctx().copy_text(text);
        state.default_tab.flash("已导出预设 JSON 到剪贴板", now);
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
            state
                .default_tab
                .flash("剪贴板为空：请先复制预设 JSON 再点导入", now);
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
                    state
                        .default_tab
                        .flash(format!("已导入 {added} 个预设"), now);
                }
                Err(_) => state.default_tab.flash("导入失败：不是合法 JSON", now),
            }
        }
    }
    if !state.default_tab.status.is_empty() {
        painter.text(
            rect.left_center() + Vec2::new(120.0, 0.0),
            Align2::LEFT_CENTER,
            &state.default_tab.status,
            fonts::regular(12.0),
            theme.muted(),
        );
    }
}

pub struct Img2ImgOutcome {
    pub changed: bool,
    pub pick: bool,
}

/// 图生图开关 + 参数区（对齐 TS `Img2ImgControls.tsx`，默认生图 / 多人 / 高清修复共用）。
#[allow(clippy::too_many_arguments)]
pub fn img2img_panel(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    img2img: &mut Img2ImgParams,
    denoise: &mut f64,
    batch_size: i64,
    methods: &[String],
    id_prefix: &str,
) -> Img2ImgOutcome {
    let mut outcome = Img2ImgOutcome {
        changed: false,
        pick: false,
    };
    let mut enabled = img2img.enabled;
    ui.horizontal(|ui| {
        if toggle_button(ui, theme, &mut enabled, "图生图", 150.0)
            .on_hover_text("开启后按参考图重绘；关闭则按文生图生成")
            .clicked()
        {
            img2img.enabled = enabled;
            outcome.changed = true;
        }
    });
    if !img2img.enabled {
        return outcome;
    }
    ui.add_space(8.0);
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                egui::RichText::new("图生图参数")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            ui.add_space(6.0);
            let gap = 14.0;
            let col_w = ((ui.available_width() - gap * 2.0) / 3.0).max(150.0);
            grid_row(ui, gap, col_w, |ui, col, w| match col {
                0 => {
                    field(ui, theme, "参考图", |ui| {
                        ui.horizontal(|ui| {
                            if button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "选择图片",
                                Some("Upload"),
                                true,
                            )
                            .clicked()
                            {
                                outcome.pick = true;
                            }
                            if !img2img.image_name.is_empty()
                                && button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    "",
                                    Some("X"),
                                    true,
                                )
                                .on_hover_text("清除参考图")
                                .clicked()
                            {
                                img2img.image_name.clear();
                                img2img.mask_name = None;
                                outcome.changed = true;
                            }
                        });
                    });
                }
                1 => {
                    field(ui, theme, "缩放方式", |ui| {
                        let mut fit = img2img.fit.clone();
                        let opts = [
                            ("stretch".to_owned(), "拉伸填满"),
                            ("crop".to_owned(), "缩放裁剪"),
                        ];
                        if select(ui, theme, format!("{id_prefix}-fit"), &mut fit, &opts, w) {
                            img2img.fit = fit;
                            outcome.changed = true;
                        }
                    });
                }
                _ => {
                    field(ui, theme, "采样方法", |ui| {
                        let mut method = img2img.upscale_method.clone();
                        let list: Vec<String> = if methods.is_empty() {
                            vec!["lanczos".to_owned()]
                        } else {
                            methods.to_vec()
                        };
                        let opts: Vec<(String, &str)> =
                            list.iter().map(|m| (m.clone(), m.as_str())).collect();
                        if select(
                            ui,
                            theme,
                            format!("{id_prefix}-method"),
                            &mut method,
                            &opts,
                            w,
                        ) {
                            img2img.upscale_method = method;
                            outcome.changed = true;
                        }
                    });
                }
            });
            grid_row(ui, gap, col_w, |ui, col, w| match col {
                0 => {
                    field(ui, theme, "重绘强度", |ui| {
                        let resp = ui.add_sized(
                            [w, 34.0],
                            egui::DragValue::new(denoise)
                                .range(0.0..=1.0)
                                .speed(0.01)
                                .max_decimals(2)
                                .update_while_editing(false),
                        );
                        if resp.changed() {
                            *denoise = (*denoise * 100.0).round() / 100.0;
                            outcome.changed = true;
                        }
                    });
                }
                1 => {
                    field(ui, theme, "参考图状态", |ui| {
                        let text = if img2img.image_name.is_empty() {
                            "未选参考图".to_owned()
                        } else {
                            format!("已选：{}", img2img.image_name)
                        };
                        muted_label(ui, theme, &text);
                    });
                }
                _ => {
                    field(ui, theme, "局部重绘遮罩", |ui| {
                        let mask = img2img.mask_name.clone().unwrap_or_default();
                        if mask.is_empty() {
                            muted_label(ui, theme, "未设置（整图重绘）");
                        } else {
                            ui.horizontal(|ui| {
                                muted_label(ui, theme, &format!("遮罩：{mask}"));
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    "",
                                    Some("X"),
                                    true,
                                )
                                .on_hover_text("清除遮罩，回到整图重绘")
                                .clicked()
                                {
                                    img2img.mask_name = None;
                                    outcome.changed = true;
                                }
                            });
                        }
                    });
                }
            });
            let mut hints: Vec<String> = Vec::new();
            let active = img2img.enabled && !img2img.image_name.is_empty();
            if img2img.enabled && img2img.image_name.is_empty() {
                hints.push("未选参考图，本次将按文生图出图".to_owned());
            }
            if active && *denoise > 0.95 {
                hints.push("重绘强度接近 1，参考图几乎不起作用，建议 0.4–0.7".to_owned());
            }
            if active
                && *denoise <= 0.2
                && img2img
                    .mask_name
                    .as_deref()
                    .is_some_and(|mask| !mask.is_empty())
            {
                hints.push("遮罩重绘建议强度 ≥ 0.5，过低则几乎看不出改动".to_owned());
            }
            if active && batch_size > 64 {
                hints.push("参考图模式批量上限 64，已按 64 执行".to_owned());
            }
            if !hints.is_empty() {
                ui.add_space(6.0);
                muted_label(ui, theme, &hints.join("；"));
            }
        });
    outcome
}

fn img2img_controls(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let mut img2img = state.default_tab.params.img2img.clone().unwrap_or_default();
    let mut denoise = state.default_tab.params.denoise;
    let batch_size = state.default_tab.params.batch_size;
    let methods = state.default_tab.options.image_scale_methods.clone();
    let outcome = img2img_panel(
        ui,
        cx,
        &theme,
        &mut img2img,
        &mut denoise,
        batch_size,
        &methods,
        "i2i",
    );
    if outcome.pick {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("图片", &["png", "jpg", "jpeg", "webp", "bmp"])
            .pick_file()
        {
            state.upload_reference_image(ui.ctx(), path);
        }
    }
    if outcome.changed {
        state.default_tab.params.img2img = Some(img2img);
        state.default_tab.params.denoise = denoise;
        state.persist_default_params();
    }
}

fn lora_list(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let mut loras = state.default_tab.params.loras.clone();
    let outcome = crate::screens::lora_chips::lora_chips(ui, cx, state, &mut loras);
    if outcome.changed {
        state.default_tab.params.loras = loras;
        state.persist_default_params();
    }
    if let Some(detail) = outcome.detail {
        crate::screens::lora_chips::open_selection_detail(state, ui.ctx(), &detail);
    }
}

fn preset_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    let Some(modal_kind) = state.default_tab.preset_modal.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let now = ctx.input(|i| i.time);
    let title = match &modal_kind {
        PresetModal::Save => "保存预设",
        PresetModal::Rename(_) => "预设改名",
    };
    let mut draft = state.default_tab.preset_draft.clone();
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("preset-modal"),
        title,
        380.0,
        |ui, cx| {
            field(ui, &theme, "预设名称", |ui| {
                text_input(ui, &theme, &mut draft, "输入预设名称", 320.0);
            });
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Secondary, "取消", None, true).clicked() {
                    return Some(false);
                }
                if button(ui, cx, ButtonKind::Primary, "确定", None, true).clicked() {
                    return Some(true);
                }
                None
            })
        },
    );
    state.default_tab.preset_draft = draft.clone();
    let confirmed = outcome.closed && result.flatten() == Some(true) && !draft.trim().is_empty();
    if outcome.closed {
        state.default_tab.preset_modal = None;
    }
    if confirmed {
        let name = draft.trim().to_owned();
        let stamp = (now * 1000.0) as i64;
        match modal_kind {
            PresetModal::Save => {
                let snapshot =
                    serde_json::to_value(&state.default_tab.params).unwrap_or(Value::Null);
                let id = format!("preset-{stamp}-{}", state.default_tab.presets.len());
                state.default_tab.presets.insert(
                    0,
                    Preset {
                        id: id.clone(),
                        name: name.clone(),
                        target: "default".to_owned(),
                        snapshot,
                        created_at: stamp,
                        updated_at: stamp,
                    },
                );
                state.default_tab.selected_preset = id;
                state
                    .default_tab
                    .flash(format!("已保存预设「{name}」"), now);
            }
            PresetModal::Rename(id) => {
                if let Some(preset) = state.default_tab.presets.iter_mut().find(|p| p.id == id) {
                    preset.name = name.clone();
                    preset.updated_at = stamp;
                }
                state.default_tab.flash(format!("已改名「{name}」"), now);
            }
        }
        state.persist_presets();
    }
}

/// 生成元信息（供输出面板标题与进度条使用）。
pub fn default_job_meta(params: &BaseGenerationParams) -> JobMeta {
    JobMeta {
        label: "默认生图".to_owned(),
        width: params.width,
        height: params.height,
        steps: params.steps,
        seed: resolve_seed(params.seed, params.randomize_seed),
    }
}

/// 上传参考图（multipart → `/comfy/api/upload/image`），完成后写回 `img2img.imageName`。
pub fn spawn_upload_reference(
    ctx: &Context,
    state: &AppState,
    path: std::path::PathBuf,
    target: &str,
) {
    let target = target.to_owned();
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
        let event = AppEvent::ReferenceUploaded { target, result };
        let _ = tx.send(event);
        ctx.request_repaint();
    });
}
