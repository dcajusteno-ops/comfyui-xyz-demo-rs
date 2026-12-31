//! MOSS 素材快速拼装 + 独立姿势深度控制（方案 A）。
//!
//! 取代原「五页面板」大弹窗：
//! - 提示词草稿：在 Moss 主页通过「风格 / 格式 / 角色 / 服装 / 场景」槽位点选，一键调
//!   `/comfy/mossed/build` 把提示词直接填入 Moss 正向输入框（或追加 / 复制 / 存入提示词仓库）；
//!   填入时自动关闭 TIPO 扩写，避免重复词或乱码干扰。
//! - 姿势深度控制：独立开关与提示词彻底解耦，启用后仅借用插件 `depth_map` 与 `strength` 输出，
//!   提示词仍 100% 使用 Moss 主页面正向输入框文本。
//! - 所有数据仍经本地 `/comfy/mossed/*` 运行时读取，不复制插件代码/词库/深度图
//!   （插件作者：灵冻不冻、辞雪沐春、Gia；许可：PolyForm Strict 1.0.0）。

use egui::{Align, Context, Id, Layout, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use xyz_core::moss::MossGenerationParams;
use xyz_core::moss_editorial::{
    moss_aspect_for_base, MossBuildResponse, MossCharacter, MossCharsResponse, MossEditorialParams,
    MossManifest, MossMotif, MossOutfitsResponse, MossPose, MossPoseFacets, MossPosesResponse,
    MossWork, MOSS_DEPTH_LORA_KEY, MOSS_EDITORIAL_AUTO_COSTUME, MOSS_EDITORIAL_KEEP_CHARACTER,
    MOSS_EDITORIAL_KEEP_COSTUME, MOSS_EDITORIAL_OUTPUT_MODES, MOSS_EDITORIAL_POSE_MODES,
};
use xyz_core::workflow::LoraSelection;
use xyz_ui::fonts;
use xyz_ui::widgets::{
    button, button_sized, checkbox_field, modal, modal_actions, muted_label, rounded_image,
    rounded_rect, text_input, ButtonKind, ButtonSize, ToastKind, UiCtx,
};

use crate::api::{spawn_task, LocalApi};
use crate::screens::anima::f64_slider;
use crate::screens::notes::now_ms;
use crate::screens::prompt::PromptTemplate;
use crate::state::{AppEvent, AppState};
use crate::tabs::TabId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MossPicker {
    Chars,
    Outfits,
    Motifs,
    Pose,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptFillAction {
    Replace,
    Append,
    Copy,
    SaveTemplate,
}

#[derive(Debug, Clone, Default)]
pub struct MossCharsCache {
    pub items: Vec<MossCharacter>,
    pub total: i64,
    pub all_total: i64,
    pub offset: usize,
    pub works: Vec<MossWork>,
    pub query: String,
    pub work: String,
    pub loaded_key: String,
    pub loading_key: String,
    pub loading: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct MossOutfitsCache {
    pub data: Option<MossOutfitsResponse>,
    pub loaded_char: String,
    pub loading_key: String,
    pub loading: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct MossPosesCache {
    pub items: Vec<MossPose>,
    pub total: i64,
    pub offset: usize,
    pub facets: MossPoseFacets,
    pub query: String,
    pub series: String,
    pub angle: String,
    pub cat: String,
    pub loaded_key: String,
    pub loading_key: String,
    pub loading: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct MossPosePreviewCache {
    pub key: String,
    pub loading_key: String,
    pub loading: bool,
    pub error: Option<String>,
    pub texture_key: String,
    pub has_image: bool,
}

#[derive(Debug, Clone, Default)]
pub struct MossEditorialState {
    pub manifest: Option<MossManifest>,
    pub manifest_loading: bool,
    pub manifest_loaded: bool,
    pub manifest_error: Option<String>,
    pub char_detail: Option<MossCharacter>,
    pub char_detail_id: String,
    pub char_loading: bool,
    pub char_error: Option<String>,
    pub chars: MossCharsCache,
    pub outfits: MossOutfitsCache,
    pub poses: MossPosesCache,
    pub pose_detail: Option<MossPose>,
    pub pose_preview: MossPosePreviewCache,
    pub depth_lora_lookup: bool,
    pub depth_lora_attempted: bool,
    pub depth_lora_error: Option<String>,
    pub active_picker: Option<MossPicker>,
    pub preview_due_key: String,
    pub preview_due_at: f64,
    pub fill_loading: bool,
    pub outfit_cat: String,
    pub outfit_query: String,
    pub motif_query: String,
    pub motif_series: String,
    pub motif_aspect: String,
    pub motif_branch: String,
    pub status: String,
}

#[derive(Debug, Clone)]
pub enum MossEditorialEvent {
    Manifest(Result<MossManifest, String>),
    Chars {
        key: String,
        result: Result<MossCharsResponse, String>,
    },
    Char {
        id: String,
        result: Result<MossCharacter, String>,
    },
    Outfits {
        char_id: String,
        result: Result<MossOutfitsResponse, String>,
    },
    Poses {
        key: String,
        result: Result<MossPosesResponse, String>,
    },
    Build {
        action: PromptFillAction,
        result: Result<MossBuildResponse, String>,
    },
    PosePreview {
        key: String,
        result: Result<egui::ColorImage, String>,
    },
    DepthLora(Result<Option<String>, String>),
}

fn parse_json<T: DeserializeOwned>(result: Result<Value, String>) -> Result<T, String> {
    result.and_then(|value| serde_json::from_value(value).map_err(|err| err.to_string()))
}

fn spawn_moss_get<F>(
    ctx: &Context,
    tx: &std::sync::mpsc::Sender<AppEvent>,
    api: LocalApi,
    path: String,
    map: F,
) where
    F: FnOnce(Result<Value, String>) -> MossEditorialEvent + Send + 'static,
{
    spawn_task(ctx, tx, move || {
        AppEvent::MossEditorial(map(api.get_json(&path)))
    });
}

fn spawn_moss_post<F>(
    ctx: &Context,
    tx: &std::sync::mpsc::Sender<AppEvent>,
    api: LocalApi,
    path: String,
    body: Value,
    map: F,
) where
    F: FnOnce(Result<Value, String>) -> MossEditorialEvent + Send + 'static,
{
    spawn_task(ctx, tx, move || {
        AppEvent::MossEditorial(map(api.post_json(&path, &body)))
    });
}

fn spawn_moss_post_bytes<F>(
    ctx: &Context,
    tx: &std::sync::mpsc::Sender<AppEvent>,
    api: LocalApi,
    path: String,
    body: Value,
    map: F,
) where
    F: FnOnce(Result<Vec<u8>, String>) -> MossEditorialEvent + Send + 'static,
{
    spawn_task(ctx, tx, move || {
        let result = api.post_bytes(&path, &body);
        AppEvent::MossEditorial(map(result))
    });
}

fn chars_key(query: &str, work: &str) -> String {
    format!("{}|{}", query.trim(), work.trim())
}

fn poses_key(query: &str, series: &str, angle: &str, cat: &str) -> String {
    format!(
        "{}|{}|{}|{}",
        query.trim(),
        series.trim(),
        angle.trim(),
        cat.trim()
    )
}

fn pose_preview_body(params: &MossGenerationParams, aspect: &str) -> Option<Value> {
    let ed = &params.editorial;
    let pose_id = ed.pose_id.trim();
    if pose_id.is_empty() {
        return None;
    }
    let (w, h) = params.base.resolved_size();
    Some(json!({
        "pose_id": pose_id,
        "aspect": aspect,
        "width": w.max(64),
        "height": h.max(64),
        "align_box": ed.pose_align_box,
        "motif": ed.motif,
        "char": ed.character,
        "costume": ed.costume,
        "item": ed.item,
        "pose_mode": ed.pose_mode,
    }))
}

fn depth_lora_from_listing(value: &Value) -> Option<String> {
    let items = value
        .get("loras")
        .or_else(|| value.get("items"))
        .and_then(Value::as_array)?;
    for item in items {
        let file = item
            .get("file_name")
            .or_else(|| item.get("fileName"))
            .or_else(|| item.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let folder = item
            .get("folder")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .trim_matches('/');
        if file.is_empty() {
            continue;
        }
        let name = if folder.is_empty() || file.contains('/') || file.contains('\\') {
            file.to_owned()
        } else {
            format!("{folder}/{file}")
        };
        if !name.to_ascii_lowercase().contains(MOSS_DEPTH_LORA_KEY) {
            continue;
        }
        return Some(if name.contains('.') {
            name
        } else {
            format!("{name}.safetensors")
        });
    }
    None
}

fn path_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn moss_thumb_url(thumb: &str) -> Option<String> {
    let trimmed = thumb.trim().trim_start_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let encoded: Vec<String> = trimmed.split('/').map(path_escape).collect();
    Some(format!("/comfy/mossed/thumb/{}", encoded.join("/")))
}

fn pose_thumb_url(id: &str) -> String {
    format!("/comfy/mossed/pose/img/thumb/{}", path_escape(id))
}

fn aspect_zh(aspect: &str) -> &'static str {
    match aspect {
        "portrait" => "竖屏",
        "landscape" => "横屏",
        "square" => "方屏",
        "both" => "通用",
        _ => "横屏",
    }
}

fn motif_branch_kind(branch: &str) -> &str {
    match branch.trim() {
        "poster" => "poster",
        "short" => "short",
        _ => "editorial",
    }
}

fn append_prompt_text(existing: &str, addition: &str) -> String {
    let add = addition.trim();
    if add.is_empty() {
        return existing.to_owned();
    }
    let cur = existing.trim();
    if cur.is_empty() {
        return add.to_owned();
    }
    format!("{cur}\n\n{add}")
}

fn card_frame(theme: &xyz_ui::tokens::Theme) -> egui::Frame {
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(14, 10))
}

fn chip_button(ui: &mut Ui, cx: &mut UiCtx, label: &str, active: bool) -> bool {
    button_sized(
        ui,
        cx,
        if active {
            ButtonKind::Primary
        } else {
            ButtonKind::Secondary
        },
        ButtonSize::Sm,
        label,
        None,
        true,
    )
    .clicked()
}

fn combo_labeled(
    ui: &mut Ui,
    theme: &xyz_ui::tokens::Theme,
    id: impl std::hash::Hash + std::fmt::Debug,
    selected: &mut String,
    options: &[(String, String)],
    width: f32,
) -> bool {
    let mut changed = false;
    let current = options
        .iter()
        .find(|(value, _)| value == selected)
        .map(|(_, label)| label.as_str())
        .unwrap_or_else(|| {
            if selected.is_empty() {
                "全部"
            } else {
                selected.as_str()
            }
        });
    egui::ComboBox::from_id_salt(id)
        .selected_text(RichText::new(current).color(theme.text()))
        .width(width)
        .show_ui(ui, |ui| {
            for (value, label) in options {
                if ui
                    .selectable_value(selected, value.clone(), label.as_str())
                    .changed()
                {
                    changed = true;
                }
            }
        });
    changed
}

/* ------------------------------------------------------------------ *
 * AppState 数据加载与事件处理
 * ------------------------------------------------------------------ */

impl AppState {
    fn moss_desired_char(&self) -> String {
        let ed = &self.moss_tab.params.editorial;
        if ed.character_is_keep() {
            String::new()
        } else {
            ed.character.trim().to_owned()
        }
    }

    pub fn tick_moss_editorial(&mut self, ctx: &Context, now: f64) {
        let active =
            self.active_tab == TabId::Moss || self.moss_tab.editorial.active_picker.is_some();
        if !active {
            return;
        }
        self.ensure_moss_editorial(ctx);
        self.ensure_moss_char_detail(ctx);
        match self.moss_tab.editorial.active_picker {
            Some(MossPicker::Chars) => self.ensure_moss_chars(ctx),
            Some(MossPicker::Outfits) => self.ensure_moss_outfits(ctx),
            Some(MossPicker::Pose) => self.ensure_moss_poses(ctx),
            Some(MossPicker::Motifs) | None => {}
        }
        let pose_id = self.moss_tab.params.editorial.pose_id.trim().to_owned();
        let pose_detail_missing = !pose_id.is_empty()
            && self
                .moss_tab
                .editorial
                .pose_detail
                .as_ref()
                .is_none_or(|p| p.id != pose_id);
        if pose_detail_missing {
            self.ensure_moss_poses(ctx);
        }
        if self.moss_tab.params.editorial.enabled && !pose_id.is_empty() {
            self.tick_moss_pose_preview(ctx, now);
        }
        let needs_depth = self.moss_tab.params.editorial.enabled
            && self.moss_tab.params.editorial.uses_pose_control()
            && !MossEditorialParams::has_depth_lora(&self.moss_tab.params.base.loras);
        if needs_depth {
            self.ensure_moss_depth_lora(ctx, false);
        }
    }

    pub fn ensure_moss_editorial(&mut self, ctx: &Context) {
        let (loaded, loading) = {
            let ed = &self.moss_tab.editorial;
            (ed.manifest_loaded, ed.manifest_loading)
        };
        if !loaded && !loading {
            self.moss_tab.editorial.manifest_loading = true;
            let api = self.api.clone();
            spawn_moss_get(
                ctx,
                &self.tx,
                api,
                "/comfy/mossed/manifest".to_owned(),
                |result| MossEditorialEvent::Manifest(parse_json(result)),
            );
        }
    }

    pub fn refresh_moss_editorial(&mut self, ctx: &Context) {
        {
            let ed = &mut self.moss_tab.editorial;
            ed.manifest = None;
            ed.manifest_loaded = false;
            ed.manifest_loading = false;
            ed.manifest_error = None;
            ed.char_detail = None;
            ed.char_detail_id.clear();
            ed.char_loading = false;
            ed.char_error = None;
            ed.chars.loaded_key.clear();
            ed.chars.loading_key.clear();
            ed.outfits.loaded_char.clear();
            ed.outfits.loading_key.clear();
            ed.poses.loaded_key.clear();
            ed.poses.loading_key.clear();
            ed.pose_preview.key.clear();
            ed.pose_preview.loading_key.clear();
        }
        self.ensure_moss_editorial(ctx);
    }

    fn ensure_moss_char_detail(&mut self, ctx: &Context) {
        let (manifest_loaded, char_loading, char_detail_id) = {
            let ed = &self.moss_tab.editorial;
            (
                ed.manifest_loaded,
                ed.char_loading,
                ed.char_detail_id.clone(),
            )
        };
        if !manifest_loaded || char_loading {
            return;
        }
        let character = self.moss_tab.params.editorial.character.trim().to_owned();
        if character.is_empty() || character == "keep" || character == MOSS_EDITORIAL_KEEP_CHARACTER
        {
            return;
        }
        if char_detail_id == character {
            return;
        }
        self.moss_tab.editorial.char_loading = true;
        self.moss_tab.editorial.char_error = None;
        let id2 = character.clone();
        let path = format!(
            "/comfy/mossed/char?id={}",
            xyz_core::exampleimages::query_escape(&character)
        );
        let api = self.api.clone();
        spawn_moss_get(ctx, &self.tx, api, path, move |result| {
            MossEditorialEvent::Char {
                id: id2,
                result: parse_json(result),
            }
        });
    }

    pub fn ensure_moss_chars(&mut self, ctx: &Context) {
        let (query, work, loading, loading_key, loaded_key) = {
            let c = &self.moss_tab.editorial.chars;
            (
                c.query.clone(),
                c.work.clone(),
                c.loading,
                c.loading_key.clone(),
                c.loaded_key.clone(),
            )
        };
        let key = chars_key(&query, &work);
        if loaded_key == key || (loading && loading_key == key) {
            return;
        }
        self.load_moss_chars_page(ctx, 0);
    }

    pub fn load_moss_chars_page(&mut self, ctx: &Context, offset: usize) {
        let (query, work) = {
            let c = &self.moss_tab.editorial.chars;
            (c.query.clone(), c.work.clone())
        };
        let key = chars_key(&query, &work);
        self.moss_tab.editorial.chars.loading = true;
        self.moss_tab.editorial.chars.loading_key = key.clone();
        self.moss_tab.editorial.chars.error = None;
        let path = format!(
            "/comfy/mossed/chars?q={}&work={}&offset={offset}&limit=72",
            xyz_core::exampleimages::query_escape(query.trim()),
            xyz_core::exampleimages::query_escape(work.trim()),
        );
        let api = self.api.clone();
        spawn_moss_get(ctx, &self.tx, api, path, move |result| {
            MossEditorialEvent::Chars {
                key,
                result: parse_json(result),
            }
        });
    }

    pub fn ensure_moss_outfits(&mut self, ctx: &Context) {
        let desired = self.moss_desired_char();
        let (loading, loading_key, loaded_char) = {
            let o = &self.moss_tab.editorial.outfits;
            (o.loading, o.loading_key.clone(), o.loaded_char.clone())
        };
        if loaded_char == desired || (loading && loading_key == desired) {
            return;
        }
        self.moss_tab.editorial.outfits.loading = true;
        self.moss_tab.editorial.outfits.loading_key = desired.clone();
        self.moss_tab.editorial.outfits.error = None;
        let path = format!(
            "/comfy/mossed/outfits?char={}",
            xyz_core::exampleimages::query_escape(&desired)
        );
        let api = self.api.clone();
        spawn_moss_get(ctx, &self.tx, api, path, move |result| {
            MossEditorialEvent::Outfits {
                char_id: desired,
                result: parse_json(result),
            }
        });
    }

    pub fn ensure_moss_poses(&mut self, ctx: &Context) {
        let (query, series, angle, cat, loading, loading_key, loaded_key) = {
            let p = &self.moss_tab.editorial.poses;
            (
                p.query.clone(),
                p.series.clone(),
                p.angle.clone(),
                p.cat.clone(),
                p.loading,
                p.loading_key.clone(),
                p.loaded_key.clone(),
            )
        };
        let key = poses_key(&query, &series, &angle, &cat);
        if loaded_key == key || (loading && loading_key == key) {
            return;
        }
        self.load_moss_poses_page(ctx, 0);
    }

    pub fn load_moss_poses_page(&mut self, ctx: &Context, offset: usize) {
        let (query, series, angle, cat) = {
            let p = &self.moss_tab.editorial.poses;
            (
                p.query.clone(),
                p.series.clone(),
                p.angle.clone(),
                p.cat.clone(),
            )
        };
        let key = poses_key(&query, &series, &angle, &cat);
        self.moss_tab.editorial.poses.loading = true;
        self.moss_tab.editorial.poses.loading_key = key.clone();
        self.moss_tab.editorial.poses.error = None;
        let path = format!(
            "/comfy/mossed/poses?q={}&series={}&angle={}&cat={}&offset={offset}&limit=48",
            xyz_core::exampleimages::query_escape(query.trim()),
            xyz_core::exampleimages::query_escape(series.trim()),
            xyz_core::exampleimages::query_escape(angle.trim()),
            xyz_core::exampleimages::query_escape(cat.trim()),
        );
        let api = self.api.clone();
        spawn_moss_get(ctx, &self.tx, api, path, move |result| {
            MossEditorialEvent::Poses {
                key,
                result: parse_json(result),
            }
        });
    }

    fn tick_moss_pose_preview(&mut self, ctx: &Context, now: f64) {
        let aspect = moss_aspect_for_base(&self.moss_tab.params.base);
        let Some(body) = pose_preview_body(&self.moss_tab.params, aspect) else {
            return;
        };
        let key = serde_json::to_string(&body).unwrap_or_default();
        let preview = &mut self.moss_tab.editorial.pose_preview;
        if preview.key == key || (preview.loading && preview.loading_key == key) {
            return;
        }
        if self.moss_tab.editorial.preview_due_key != key {
            self.moss_tab.editorial.preview_due_key = key;
            self.moss_tab.editorial.preview_due_at = now + 0.25;
            ctx.request_repaint_after(std::time::Duration::from_millis(260));
            return;
        }
        if now < self.moss_tab.editorial.preview_due_at {
            return;
        }
        preview.loading = true;
        preview.loading_key = key.clone();
        preview.error = None;
        let api = self.api.clone();
        spawn_moss_post_bytes(
            ctx,
            &self.tx,
            api,
            "/comfy/mossed/pose/preview".to_owned(),
            body,
            move |result| MossEditorialEvent::PosePreview {
                key,
                result: result.and_then(|bytes| xyz_media::decode_image(&bytes)),
            },
        );
    }

    pub fn ensure_moss_depth_lora(&mut self, ctx: &Context, force: bool) {
        if MossEditorialParams::has_depth_lora(&self.moss_tab.params.base.loras) {
            self.moss_tab.editorial.depth_lora_error = None;
            return;
        }
        if self.moss_tab.editorial.depth_lora_lookup
            || (!force && self.moss_tab.editorial.depth_lora_attempted)
        {
            return;
        }
        self.moss_tab.editorial.depth_lora_lookup = true;
        self.moss_tab.editorial.depth_lora_attempted = true;
        self.moss_tab.editorial.depth_lora_error = None;
        let path = format!("/comfy/api/lm/loras/list?search={MOSS_DEPTH_LORA_KEY}");
        let api = self.api.clone();
        spawn_moss_get(ctx, &self.tx, api, path, |result| {
            MossEditorialEvent::DepthLora(result.map(|value| depth_lora_from_listing(&value)))
        });
    }

    /// 调用 `/comfy/mossed/build` 生成提示词草稿，完成后按 `action` 写入主输入框 / 复制 / 存仓库。
    pub fn moss_editorial_fill_prompt(&mut self, ctx: &Context, action: PromptFillAction) {
        if self.moss_tab.editorial.fill_loading {
            return;
        }
        let ed = &self.moss_tab.params.editorial;
        let aspect = moss_aspect_for_base(&self.moss_tab.params.base);
        let (w, h) = self.moss_tab.params.base.resolved_size();
        let body = json!({
            "char": ed.character,
            "motif": ed.motif,
            "aspect": aspect,
            "costume": ed.costume,
            "item": ed.item,
            "override": "",
            "seed": xyz_core::workflow::resolve_seed(
                self.moss_tab.params.base.seed,
                self.moss_tab.params.base.randomize_seed,
            ),
            "reroll": false,
            "character_pool": "关闭",
            "character_work": "",
            "scene_pool": "关闭",
            "lora": false,
            "output_mode": ed.output_mode,
            "layout_data": "",
            "width": w.max(64),
            "height": h.max(64),
            "pose_id": ed.pose_id,
            "pose_mode": ed.pose_mode,
            "pose_align_box": ed.pose_align_box,
            "pose_strength": ed.pose_strength,
            "art_style": ed.art_style,
            "trigger_input": "",
        });
        self.moss_tab.editorial.fill_loading = true;
        self.moss_tab.editorial.status = "正在生成提示词草稿…".to_owned();
        let api = self.api.clone();
        spawn_moss_post(
            ctx,
            &self.tx,
            api,
            "/comfy/mossed/build".to_owned(),
            body,
            move |result| MossEditorialEvent::Build {
                action,
                result: parse_json(result),
            },
        );
    }

    pub fn apply_moss_generated_prompt(
        &mut self,
        ctx: &Context,
        action: PromptFillAction,
        text: String,
        now: f64,
    ) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            self.moss_tab.editorial.status = "插件返回的提示词为空".to_owned();
            return;
        }
        match action {
            PromptFillAction::Replace => {
                self.moss_tab
                    .params
                    .base
                    .set_positive_edit_text(trimmed.to_owned());
                let disabled_tipo = if let Some(tipo) = self.moss_tab.params.base.tipo.as_mut() {
                    if tipo.enabled {
                        tipo.enabled = false;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };
                self.persist_moss_params();
                let msg = if disabled_tipo {
                    "已填入正向提示词，并自动关闭 TIPO 避免重复扩写"
                } else {
                    "已填入正向提示词，可直接在输入框里自由修改"
                };
                self.moss_tab.editorial.status = msg.to_owned();
                self.push_toast(ToastKind::Success, "提示词已填入", msg.to_owned(), now);
            }
            PromptFillAction::Append => {
                let current = self.moss_tab.params.base.positive_edit_text();
                let next = append_prompt_text(&current, trimmed);
                self.moss_tab.params.base.set_positive_edit_text(next);
                self.persist_moss_params();
                self.moss_tab.editorial.status = "已追加到正向提示词".to_owned();
                self.push_toast(
                    ToastKind::Success,
                    "已追加提示词",
                    "已追加到 Moss 正向提示词末尾，可继续编辑".to_owned(),
                    now,
                );
            }
            PromptFillAction::Copy => {
                ctx.copy_text(trimmed.to_owned());
                self.moss_tab.editorial.status = "已复制生成的提示词".to_owned();
                self.push_toast(
                    ToastKind::Success,
                    "已复制",
                    "提示词已复制到剪贴板".to_owned(),
                    now,
                );
            }
            PromptFillAction::SaveTemplate => {
                let char_name = self
                    .moss_tab
                    .editorial
                    .char_detail
                    .as_ref()
                    .filter(|c| c.id == self.moss_tab.params.editorial.character)
                    .map(|c| {
                        if c.zh.is_empty() {
                            c.id.clone()
                        } else {
                            c.zh.clone()
                        }
                    })
                    .unwrap_or_else(|| self.moss_tab.params.editorial.character.clone());
                let motif_name = self
                    .moss_tab
                    .editorial
                    .manifest
                    .as_ref()
                    .and_then(|m| m.motif(&self.moss_tab.params.editorial.motif))
                    .map(|m| {
                        if m.zh.is_empty() {
                            m.id.clone()
                        } else {
                            m.zh.clone()
                        }
                    })
                    .unwrap_or_else(|| self.moss_tab.params.editorial.motif.clone());
                let name = format!("MOSS · {char_name} · {motif_name}");
                let template = PromptTemplate {
                    id: format!("moss-tpl-{}", now_ms()),
                    name: name.clone(),
                    category: "MOSS 素材".to_owned(),
                    positive: trimmed.to_owned(),
                    negative: String::new(),
                };
                self.prompt.prompts.templates.insert(0, template);
                self.persist_prompts(ctx);
                self.moss_tab.editorial.status = format!("已存入提示词仓库：{name}");
                self.push_toast(ToastKind::Success, "已存入提示词仓库", name, now);
            }
        }
    }

    /// 方案 A：仅当「启用姿势深度控制」且确实需要 `MOSSImageControl` 深度约束时才拦截生成。
    pub fn moss_editorial_block_reason(&self, params: &MossGenerationParams) -> Option<String> {
        if !params.editorial.enabled || !params.editorial.uses_pose_control() {
            return None;
        }
        if !self.default_tab.options.moss_editorial_available {
            return Some(
                "姿势深度控制需要 MOSSEditorialBuilder 节点：请安装 Comfyui-MOSS-Editorial 插件并重启 ComfyUI"
                    .to_owned(),
            );
        }
        if !self.default_tab.options.moss_image_control_available {
            return Some(
                "姿势深度控制需要 MOSSImageControl 节点（ComfyUI 0.50+ 内置），当前不可用"
                    .to_owned(),
            );
        }
        if !MossEditorialParams::has_depth_lora(&params.base.loras) {
            return Some(
                "姿势深度控制需要深度 LoRA（moss_image_color_depth_control），请点击「自动查找并添加」"
                    .to_owned(),
            );
        }
        None
    }

    pub fn handle_moss_editorial_event(
        &mut self,
        ctx: &Context,
        event: MossEditorialEvent,
        now: f64,
    ) {
        match event {
            MossEditorialEvent::Manifest(result) => {
                self.moss_tab.editorial.manifest_loading = false;
                self.moss_tab.editorial.manifest_loaded = true;
                match result {
                    Ok(manifest) => {
                        self.moss_tab.editorial.manifest_error = None;
                        if self
                            .moss_tab
                            .params
                            .editorial
                            .validate_against_manifest(&manifest)
                        {
                            self.persist_moss_params();
                        }
                        self.moss_tab.editorial.manifest = Some(manifest);
                    }
                    Err(err) => {
                        self.moss_tab.editorial.manifest_error = Some(err);
                    }
                }
            }
            MossEditorialEvent::Chars { key, result } => {
                let c = &mut self.moss_tab.editorial.chars;
                if c.loading_key != key {
                    return;
                }
                c.loading = false;
                match result {
                    Ok(data) => {
                        c.loaded_key = key;
                        c.items = data.items;
                        c.total = data.total;
                        c.offset = data.offset.max(0) as usize;
                        if !data.works.is_empty() {
                            c.works = data.works;
                        }
                        if c.query.trim().is_empty() && c.work.trim().is_empty() {
                            c.all_total = data.total;
                        }
                        c.error = None;
                    }
                    Err(err) => c.error = Some(err),
                }
            }
            MossEditorialEvent::Char { id, result } => {
                self.moss_tab.editorial.char_loading = false;
                self.moss_tab.editorial.char_detail_id = id.clone();
                match result {
                    Ok(detail) => {
                        self.moss_tab.editorial.char_error = None;
                        self.moss_tab.editorial.char_detail = Some(detail);
                    }
                    Err(err) => {
                        self.moss_tab.editorial.char_error = Some(err);
                    }
                }
            }
            MossEditorialEvent::Outfits { char_id, result } => {
                let o = &mut self.moss_tab.editorial.outfits;
                if o.loading_key != char_id {
                    return;
                }
                o.loading = false;
                match result {
                    Ok(data) => {
                        o.loaded_char = char_id;
                        o.data = Some(data);
                        o.error = None;
                    }
                    Err(err) => o.error = Some(err),
                }
            }
            MossEditorialEvent::Poses { key, result } => {
                let p = &mut self.moss_tab.editorial.poses;
                if p.loading_key != key {
                    return;
                }
                p.loading = false;
                match result {
                    Ok(data) => {
                        p.loaded_key = key;
                        p.items = data.items;
                        p.total = data.total;
                        p.offset = data.offset.max(0) as usize;
                        if !data.facets.series.is_empty()
                            || !data.facets.angles.is_empty()
                            || !data.facets.cats.is_empty()
                        {
                            p.facets = data.facets;
                        }
                        p.error = None;
                        let pose_id = self.moss_tab.params.editorial.pose_id.trim().to_owned();
                        if !pose_id.is_empty() {
                            if let Some(found) = self
                                .moss_tab
                                .editorial
                                .poses
                                .items
                                .iter()
                                .find(|p| p.id == pose_id)
                            {
                                self.moss_tab.editorial.pose_detail = Some(found.clone());
                            }
                        }
                    }
                    Err(err) => p.error = Some(err),
                }
            }
            MossEditorialEvent::Build { action, result } => {
                self.moss_tab.editorial.fill_loading = false;
                match result {
                    Ok(build) => {
                        self.apply_moss_generated_prompt(ctx, action, build.text, now);
                    }
                    Err(err) => {
                        self.moss_tab.editorial.status = format!("生成提示词失败：{err}");
                        self.push_toast(ToastKind::Error, "生成提示词失败", err, now);
                    }
                }
            }
            MossEditorialEvent::PosePreview { key, result } => {
                let preview = &mut self.moss_tab.editorial.pose_preview;
                if preview.loading_key != key {
                    return;
                }
                preview.loading = false;
                match result {
                    Ok(image) => {
                        let tex_key = "mossed-pose-preview".to_owned();
                        self.textures.insert(ctx, &tex_key, image);
                        preview.key = key;
                        preview.texture_key = tex_key;
                        preview.has_image = true;
                        preview.error = None;
                    }
                    Err(err) => {
                        preview.has_image = false;
                        preview.error = Some(err);
                    }
                }
            }
            MossEditorialEvent::DepthLora(result) => {
                self.moss_tab.editorial.depth_lora_lookup = false;
                match result {
                    Ok(Some(name)) => {
                        if !MossEditorialParams::has_depth_lora(&self.moss_tab.params.base.loras) {
                            let mut lora = LoraSelection::new(name.clone(), 1.0);
                            lora.clip_strength = 1.0;
                            self.moss_tab.params.base.loras.push(lora);
                            self.persist_moss_params();
                            self.push_toast(
                                ToastKind::Success,
                                "已添加深度控制 LoRA",
                                format!("{name}（权重 1.0）"),
                                now,
                            );
                        }
                        self.moss_tab.editorial.depth_lora_error = None;
                    }
                    Ok(None) => {
                        let msg = format!(
                            "未找到深度控制 LoRA（{MOSS_DEPTH_LORA_KEY}），请在 LoRA 管理中下载后重试"
                        );
                        self.moss_tab.editorial.depth_lora_error = Some(msg.clone());
                        self.push_toast(ToastKind::Error, "缺少深度控制 LoRA", msg, now);
                    }
                    Err(err) => {
                        self.moss_tab.editorial.depth_lora_error = Some(err.clone());
                        self.push_toast(ToastKind::Error, "查找深度 LoRA 失败", err, now);
                    }
                }
            }
        }
    }
}

/* ------------------------------------------------------------------ *
 * Moss 主页面两张极简卡片
 * ------------------------------------------------------------------ */

/// 卡片 A：MOSS 素材拼装（点选角色 / 服装 / 场景 / 风格，一键填入正向提示词输入框自由编辑）。
pub fn builder_card(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, changed: &mut bool) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let mut ed = state.moss_tab.params.editorial.clone();
    let mut local_changed = false;
    let manifest = state.moss_tab.editorial.manifest.clone();
    let char_detail = state.moss_tab.editorial.char_detail.clone();
    let outfits_data = state.moss_tab.editorial.outfits.data.clone();
    let manifest_loading = state.moss_tab.editorial.manifest_loading;
    let manifest_error = state.moss_tab.editorial.manifest_error.clone();
    let fill_loading = state.moss_tab.editorial.fill_loading;
    let status = state.moss_tab.editorial.status.clone();
    let tipo_on = state.moss_tab.params.base.tipo_enabled();

    let char_short = if ed.character_is_keep() {
        "保持原样".to_owned()
    } else if let Some(detail) = &char_detail {
        if detail.id == ed.character.trim() && !detail.zh.is_empty() {
            detail.zh.clone()
        } else {
            ed.character.clone()
        }
    } else {
        ed.character.clone()
    };
    let motif_short = manifest
        .as_ref()
        .and_then(|m| m.motif(&ed.motif))
        .map(|m| {
            if !m.zh.is_empty() {
                m.zh.clone()
            } else if !m.title.is_empty() {
                m.title.clone()
            } else {
                m.id.clone()
            }
        })
        .unwrap_or_else(|| ed.motif.clone());
    let costume_short = if !ed.item.is_empty() {
        outfits_data
            .as_ref()
            .and_then(|d| {
                if let Some(id) = ed.item.strip_prefix("char:") {
                    d.character.iter().find(|o| o.id == id)
                } else if let Some(id) = ed.item.strip_prefix("lib:") {
                    d.library.iter().find(|o| o.id == id)
                } else {
                    None
                }
            })
            .map(|o| {
                if o.zh.is_empty() {
                    o.id.clone()
                } else {
                    o.zh.clone()
                }
            })
            .unwrap_or_else(|| ed.item.clone())
    } else if ed.costume == MOSS_EDITORIAL_AUTO_COSTUME || ed.costume == MOSS_EDITORIAL_KEEP_COSTUME
    {
        ed.costume.clone()
    } else if let Some(m) = &manifest {
        m.costume_zh(&ed.costume)
    } else {
        ed.costume.clone()
    };

    let mut fill_action: Option<PromptFillAction> = None;
    let mut open_picker: Option<MossPicker> = None;
    let mut refresh = false;

    card_frame(&theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("MOSS 素材拼装")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            ui.label(
                RichText::new("点选素材 → 一键填入下方正向提示词，自由编辑修改")
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "刷新数据",
                    None,
                    true,
                )
                .clicked()
                {
                    refresh = true;
                }
            });
        });
        if manifest_loading && manifest.is_none() {
            muted_label(ui, &theme, "正在读取插件素材列表（/mossed/manifest）…");
        }
        if let Some(err) = &manifest_error {
            ui.label(
                RichText::new(format!("插件数据读取失败：{err}"))
                    .font(fonts::regular(11.0))
                    .color(theme.warning()),
            );
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
            let styles: Vec<String> = manifest
                .as_ref()
                .map(|m| m.art_styles.clone())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| {
                    vec![
                        "跟随母题（默认）".to_owned(),
                        "真人 Cosplay · 写实摄影".to_owned(),
                    ]
                });
            let mut cur_style = ed.art_style.clone();
            if !styles.contains(&cur_style) {
                cur_style = styles[0].clone();
                ed.art_style = cur_style.clone();
                local_changed = true;
            }
            if crate::screens::anima::select_list(
                ui,
                &theme,
                "mossed-quick-style",
                &mut cur_style,
                &styles,
                168.0,
            ) {
                ed.art_style = cur_style;
                local_changed = true;
            }
            let mode_opts: Vec<(String, String)> = MOSS_EDITORIAL_OUTPUT_MODES
                .iter()
                .map(|s| ((*s).to_owned(), (*s).to_owned()))
                .collect();
            if combo_labeled(
                ui,
                &theme,
                "mossed-quick-mode",
                &mut ed.output_mode,
                &mode_opts,
                122.0,
            ) {
                local_changed = true;
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                &format!("角色：{char_short}"),
                Some("UserRound"),
                true,
            )
            .clicked()
            {
                open_picker = Some(MossPicker::Chars);
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                &format!("服装：{costume_short}"),
                Some("Shirt"),
                true,
            )
            .clicked()
            {
                open_picker = Some(MossPicker::Outfits);
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                &format!("场景：{motif_short}"),
                Some("Image"),
                true,
            )
            .clicked()
            {
                open_picker = Some(MossPicker::Motifs);
            }
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            if button_sized(
                ui,
                cx,
                ButtonKind::Primary,
                ButtonSize::Sm,
                if fill_loading {
                    "正在生成…"
                } else {
                    "生成并填入提示词"
                },
                Some("Sparkles"),
                !fill_loading,
            )
            .on_hover_text(if tipo_on {
                "用当前选中的角色/服装/场景/风格生成草稿并填入 Moss 正向输入框，同时自动关闭 TIPO 避免乱码"
            } else {
                "用当前选中的角色/服装/场景/风格生成草稿并填入 Moss 正向输入框"
            })
            .clicked()
            {
                fill_action = Some(PromptFillAction::Replace);
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "追加到提示词",
                None,
                !fill_loading,
            )
            .clicked()
            {
                fill_action = Some(PromptFillAction::Append);
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "复制",
                None,
                !fill_loading,
            )
            .clicked()
            {
                fill_action = Some(PromptFillAction::Copy);
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "存入提示词仓库",
                None,
                !fill_loading,
            )
            .clicked()
            {
                fill_action = Some(PromptFillAction::SaveTemplate);
            }
            if !status.is_empty() {
                ui.label(
                    RichText::new(status)
                        .font(fonts::regular(11.0))
                        .color(theme.muted()),
                );
            }
        });
    });

    if local_changed {
        state.moss_tab.params.editorial = ed;
        *changed = true;
    }
    if refresh {
        state.refresh_moss_editorial(&ctx);
    }
    if let Some(picker) = open_picker {
        state.moss_tab.editorial.active_picker = Some(picker);
        state.ensure_moss_editorial(&ctx);
    }
    if let Some(action) = fill_action {
        state.moss_editorial_fill_prompt(&ctx, action);
    }
}

/// 卡片 B：姿势深度控制（独立开关，仅借用深度图与强度，提示词仍 100% 使用 Moss 正向输入框）。
pub fn pose_control_card(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, changed: &mut bool) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let options = state.default_tab.options.clone();
    let mut ed = state.moss_tab.params.editorial.clone();
    let mut local = false;
    let has_depth_lora = MossEditorialParams::has_depth_lora(&state.moss_tab.params.base.loras);
    let depth_lora_name = state
        .moss_tab
        .params
        .base
        .loras
        .iter()
        .find(|l| l.active && l.name.to_ascii_lowercase().contains(MOSS_DEPTH_LORA_KEY))
        .map(|l| l.name.clone());
    let pose_detail = state.moss_tab.editorial.pose_detail.clone();
    let preview = state.moss_tab.editorial.pose_preview.clone();
    let depth_error = state.moss_tab.editorial.depth_lora_error.clone();
    let depth_lookup = state.moss_tab.editorial.depth_lora_lookup;
    let preview_tex = if preview.has_image {
        state
            .textures
            .get(&preview.texture_key)
            .map(|handle| handle.id())
    } else {
        None
    };

    card_frame(&theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("姿势深度控制")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            let badge = if !ed.enabled {
                "未启用"
            } else if ed.pose_id.is_empty() {
                "未选姿势"
            } else if ed.pose_mode == "仅转画框" {
                "仅转画框（深度旁路）"
            } else {
                "已启用"
            };
            ui.label(
                RichText::new(badge)
                    .font(fonts::regular(11.0))
                    .color(if ed.enabled && ed.uses_pose_control() {
                        theme.accent()
                    } else {
                        theme.muted()
                    }),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if checkbox_field(ui, &theme, &mut ed.enabled, "启用姿势控制", 118.0) {
                    local = true;
                }
            });
        });
        if !ed.enabled {
            ui.label(
                RichText::new("开启后仅借用插件深度图控制动作，提示词仍完全使用下方正向提示词输入框。")
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
            return;
        }
        ui.add_space(4.0);
        let pose_label = if ed.pose_id.is_empty() {
            "未选择姿势（点击「选择姿势」打开缩略图库）".to_owned()
        } else if let Some(pose) = &pose_detail {
            if pose.id == ed.pose_id {
                format!(
                    "{} {}（{}）",
                    pose.code,
                    pose.name_zh,
                    if pose.series_zh.is_empty() {
                        pose.series.as_str()
                    } else {
                        pose.series_zh.as_str()
                    }
                )
            } else {
                ed.pose_id.clone()
            }
        } else {
            ed.pose_id.clone()
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new(format!("当前姿势：{pose_label}"))
                    .font(fonts::regular(12.0))
                    .color(theme.text()),
            );
            if button_sized(
                ui,
                cx,
                ButtonKind::Primary,
                ButtonSize::Sm,
                "选择姿势",
                Some("Layers"),
                true,
            )
            .clicked()
            {
                state.moss_tab.editorial.active_picker = Some(MossPicker::Pose);
                state.ensure_moss_poses(&ctx);
            }
            if !ed.pose_id.is_empty()
                && button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "清除姿势",
                    Some("X"),
                    true,
                )
                .clicked()
            {
                ed.pose_id.clear();
                state.moss_tab.editorial.pose_detail = None;
                state.moss_tab.editorial.depth_lora_attempted = false;
                state.moss_tab.editorial.depth_lora_error = None;
                state.moss_tab.editorial.pose_preview.has_image = false;
                state.moss_tab.editorial.pose_preview.key.clear();
                local = true;
            }
        });
        if ed.pose_id.is_empty() {
            return;
        }
        ui.add_space(6.0);
        ui.with_layout(Layout::left_to_right(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            let controls_w = (ui.available_width() - 124.0).max(240.0);
            ui.allocate_ui_with_layout(
                Vec2::new(controls_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(
                            RichText::new("模式")
                                .font(fonts::regular(11.5))
                                .color(theme.muted()),
                        );
                        for mode in MOSS_EDITORIAL_POSE_MODES {
                            if chip_button(ui, cx, mode, ed.pose_mode == mode) {
                                ed.pose_mode = mode.to_owned();
                                local = true;
                                if ed.uses_pose_control() {
                                    state.ensure_moss_depth_lora(&ctx, false);
                                }
                            }
                        }
                        if checkbox_field(ui, &theme, &mut ed.pose_align_box, "对齐人物框", 108.0) {
                            local = true;
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("姿势控制强度：{:.2}", ed.pose_strength))
                            .font(fonts::regular(11.0))
                            .color(theme.text()),
                    );
                    let mut strength = ed.pose_strength;
                    if f64_slider(ui, &theme, &mut strength, 0.0..=2.0, controls_w.min(300.0)) {
                        ed.pose_strength = ((strength / 0.05).round() * 0.05).clamp(0.0, 2.0);
                        local = true;
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(
                            RichText::new(format!("结束步占比：{:.2}", ed.pose_end_percent))
                                .font(fonts::regular(11.0))
                                .color(theme.text()),
                        );
                        if ed.pose_mode == "宽松深度"
                            && button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "设为 0.30",
                                None,
                                true,
                            )
                            .clicked()
                        {
                            ed.pose_end_percent = 0.30;
                            local = true;
                        }
                    });
                    let mut end_percent = ed.pose_end_percent;
                    if f64_slider(ui, &theme, &mut end_percent, 0.0..=1.0, controls_w.min(300.0)) {
                        ed.pose_end_percent = (end_percent.clamp(0.0, 1.0) * 1000.0).round() / 1000.0;
                        local = true;
                    }
                    ui.add_space(4.0);
                    if ed.uses_pose_control() {
                        if !options.moss_editorial_available || !options.moss_image_control_available
                        {
                            ui.label(
                                RichText::new(
                                    "缺少必需节点：请确保已安装 Comfyui-MOSS-Editorial 且 ComfyUI ≥ 0.50",
                                )
                                .font(fonts::regular(11.0))
                                .color(theme.warning()),
                            );
                        }
                        if has_depth_lora {
                            ui.label(
                                RichText::new(format!(
                                    "深度 LoRA 已就绪：{}",
                                    depth_lora_name.as_deref().unwrap_or(MOSS_DEPTH_LORA_KEY)
                                ))
                                .font(fonts::regular(11.0))
                                .color(theme.accent()),
                            );
                        } else {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(
                                    RichText::new(if depth_lookup {
                                        "正在查找深度控制 LoRA…"
                                    } else {
                                        "未添加深度控制 LoRA"
                                    })
                                    .font(fonts::regular(11.0))
                                    .color(theme.warning()),
                                );
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    "自动查找并添加",
                                    None,
                                    !depth_lookup,
                                )
                                .clicked()
                                {
                                    state.ensure_moss_depth_lora(&ctx, true);
                                }
                            });
                        }
                        if let Some(err) = &depth_error {
                            ui.label(
                                RichText::new(err)
                                    .font(fonts::regular(10.5))
                                    .color(theme.warning()),
                            );
                        }
                    }
                },
            );
            let (rect, _) = ui.allocate_exact_size(Vec2::new(108.0, 144.0), Sense::hover());
            rounded_rect(
                ui.painter(),
                rect,
                6,
                theme.surface(),
                Some(Stroke::new(1.0, theme.border())),
            );
            if let Some(tex_id) = preview_tex {
                rounded_image(
                    ui.painter(),
                    tex_id,
                    rect.shrink(1.0),
                    egui::CornerRadius::same(5),
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            } else {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    if preview.loading {
                        "预览生成中…"
                    } else if preview.error.is_some() {
                        "预览失败"
                    } else {
                        "深度预览"
                    },
                    fonts::regular(11.0),
                    theme.muted(),
                );
            }
        });
        ui.add_space(2.0);
        muted_label(
            ui,
            &theme,
            "提示：姿势控制只借用插件深度图与强度，出图提示词仍 100% 使用下方正向提示词输入框。",
        );
    });

    if local {
        state.moss_tab.params.editorial = ed;
        *changed = true;
    }
}

/* ------------------------------------------------------------------ *
 * 4 个轻量单用途选择器弹窗
 * ------------------------------------------------------------------ */

pub fn show_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let _ = now;
    match state.moss_tab.editorial.active_picker {
        Some(MossPicker::Chars) => char_picker_modal(ctx, cx, state),
        Some(MossPicker::Outfits) => outfit_picker_modal(ctx, cx, state),
        Some(MossPicker::Motifs) => motif_picker_modal(ctx, cx, state),
        Some(MossPicker::Pose) => pose_picker_modal(ctx, cx, state),
        None => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn image_card(
    ui: &mut Ui,
    state: &mut AppState,
    ctx: &Context,
    theme: &xyz_ui::tokens::Theme,
    width: f32,
    image_h: f32,
    thumb_url: Option<&str>,
    title: &str,
    subtitle: &str,
    selected: bool,
) -> bool {
    let total_h = image_h + 42.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, total_h), Sense::click());
    let fill = if selected {
        theme.accent_soft()
    } else if resp.hovered() {
        theme.surface()
    } else {
        theme.surface_alt()
    };
    let stroke = if selected {
        Stroke::new(1.5, theme.accent())
    } else {
        Stroke::new(1.0, theme.border())
    };
    rounded_rect(ui.painter(), rect, 8, fill, Some(stroke));
    let img_rect = Rect::from_min_size(
        rect.min + Vec2::new(4.0, 4.0),
        Vec2::new(width - 8.0, image_h - 4.0),
    );
    if let Some(url) = thumb_url {
        if ui.clip_rect().expand(240.0).intersects(img_rect) {
            state.ensure_image(ctx, url);
        }
        if let Some(tex) = state.textures.get(url) {
            rounded_image(
                ui.painter(),
                tex.id(),
                img_rect,
                egui::CornerRadius::same(6),
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else {
            rounded_rect(ui.painter(), img_rect, 6, theme.surface(), None);
            ui.painter().text(
                img_rect.center(),
                egui::Align2::CENTER_CENTER,
                "加载中…",
                fonts::regular(10.5),
                theme.muted(),
            );
        }
    } else {
        rounded_rect(ui.painter(), img_rect, 6, theme.surface(), None);
    }
    let painter = ui.painter().with_clip_rect(rect);
    painter.text(
        egui::pos2(rect.left() + 7.0, img_rect.bottom() + 13.0),
        egui::Align2::LEFT_CENTER,
        title,
        fonts::bold(11.5),
        theme.text(),
    );
    painter.text(
        egui::pos2(rect.left() + 7.0, img_rect.bottom() + 30.0),
        egui::Align2::LEFT_CENTER,
        subtitle,
        fonts::regular(10.0),
        theme.muted(),
    );
    resp.clicked()
}

fn text_card(
    ui: &mut Ui,
    theme: &xyz_ui::tokens::Theme,
    width: f32,
    height: f32,
    title: &str,
    subtitle: &str,
    selected: bool,
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let fill = if selected {
        theme.accent_soft()
    } else if resp.hovered() {
        theme.surface()
    } else {
        theme.surface_alt()
    };
    let stroke = if selected {
        Stroke::new(1.5, theme.accent())
    } else {
        Stroke::new(1.0, theme.border())
    };
    rounded_rect(ui.painter(), rect, 8, fill, Some(stroke));
    let title_rect = Rect::from_min_max(
        egui::pos2(rect.left() + 10.0, rect.top() + 5.0),
        egui::pos2(rect.right() - 8.0, rect.top() + 26.0),
    );
    ui.painter().with_clip_rect(title_rect).text(
        egui::pos2(title_rect.left(), title_rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        fonts::bold(12.0),
        theme.text(),
    );
    let sub_rect = Rect::from_min_max(
        egui::pos2(rect.left() + 10.0, rect.top() + 28.0),
        egui::pos2(rect.right() - 10.0, rect.bottom() - 6.0),
    );
    let galley = ui.painter().layout(
        subtitle.to_owned(),
        fonts::regular(10.5),
        theme.muted(),
        sub_rect.width().max(24.0),
    );
    ui.painter()
        .with_clip_rect(sub_rect)
        .galley(sub_rect.left_top(), galley, theme.muted());
    resp.clicked()
}

fn char_picker_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let chars = state.moss_tab.editorial.chars.clone();
    let current = state.moss_tab.params.editorial.character.clone();
    let mut query = chars.query.clone();
    let mut work = chars.work.clone();
    let mut reload = false;
    let mut picked: Option<MossCharacter> = None;
    let mut keep_char = false;
    let mut page_offset: Option<usize> = None;
    let modal_w = (ctx.content_rect().width() - 64.0).clamp(680.0, 1020.0);
    let body_h = (ctx.content_rect().height() - 250.0).clamp(300.0, 560.0);

    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("mossed-picker-chars"),
        "选择角色",
        modal_w,
        |ui, cx| {
            ui.set_width(ui.available_width());
            let inner_w = ui.available_width();
            let left_w = 190.0_f32;
            let right_w = (inner_w - left_w - 12.0).max(240.0);
            ui.allocate_ui_with_layout(
                Vec2::new(inner_w, body_h),
                Layout::left_to_right(Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            card_frame(&theme)
                                .inner_margin(egui::Margin::same(6))
                                .show(ui, |ui| {
                                    let lw = left_w - 14.0;
                                    let lh = (body_h - 14.0).max(160.0);
                                    ScrollArea::vertical()
                                        .id_salt("mossed-picker-works")
                                        .max_height(lh)
                                        .min_scrolled_height(lh)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            ui.vertical(|ui| {
                                                ui.set_width(lw);
                                                let total_label = if chars.all_total > 0 {
                                                    chars.all_total
                                                } else {
                                                    chars.total
                                                };
                                                let (r, resp) = ui.allocate_exact_size(
                                                    Vec2::new(lw, 27.0),
                                                    Sense::click(),
                                                );
                                                if work.is_empty() {
                                                    rounded_rect(
                                                        ui.painter(),
                                                        r,
                                                        6,
                                                        theme.accent_soft(),
                                                        None,
                                                    );
                                                }
                                                ui.painter().text(
                                                    egui::pos2(r.left() + 8.0, r.center().y),
                                                    egui::Align2::LEFT_CENTER,
                                                    format!("全部作品  {total_label}"),
                                                    fonts::bold(11.5),
                                                    if work.is_empty() {
                                                        theme.accent()
                                                    } else {
                                                        theme.text()
                                                    },
                                                );
                                                if resp.clicked() {
                                                    work.clear();
                                                    reload = true;
                                                }
                                                ui.add_space(4.0);
                                                for item in &chars.works {
                                                    let sel = work == item.en;
                                                    let (r, resp) = ui.allocate_exact_size(
                                                        Vec2::new(lw, 25.0),
                                                        Sense::click(),
                                                    );
                                                    if sel {
                                                        rounded_rect(
                                                            ui.painter(),
                                                            r,
                                                            6,
                                                            theme.accent_soft(),
                                                            None,
                                                        );
                                                    } else if resp.hovered() {
                                                        rounded_rect(
                                                            ui.painter(),
                                                            r,
                                                            6,
                                                            theme.surface(),
                                                            None,
                                                        );
                                                    }
                                                    ui.painter().text(
                                                        egui::pos2(r.right() - 6.0, r.center().y),
                                                        egui::Align2::RIGHT_CENTER,
                                                        item.count.to_string(),
                                                        fonts::regular(10.5),
                                                        theme.muted(),
                                                    );
                                                    let label = if item.zh.is_empty() {
                                                        item.en.as_str()
                                                    } else {
                                                        item.zh.as_str()
                                                    };
                                                    let clip = Rect::from_min_max(
                                                        egui::pos2(r.left() + 6.0, r.top()),
                                                        egui::pos2(r.right() - 36.0, r.bottom()),
                                                    );
                                                    ui.painter().with_clip_rect(clip).text(
                                                        egui::pos2(r.left() + 8.0, r.center().y),
                                                        egui::Align2::LEFT_CENTER,
                                                        label,
                                                        fonts::regular(11.5),
                                                        if sel {
                                                            theme.accent()
                                                        } else {
                                                            theme.text()
                                                        },
                                                    );
                                                    if resp.clicked() {
                                                        work = if sel {
                                                            String::new()
                                                        } else {
                                                            item.en.clone()
                                                        };
                                                        reload = true;
                                                    }
                                                }
                                            });
                                        });
                                });
                        },
                    );
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            let top_y = ui.cursor().top();
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let sw = (right_w - 230.0).clamp(120.0, 260.0);
                                let resp =
                                    text_input(ui, &theme, &mut query, "搜索角色 / 作品…", sw);
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    "搜索",
                                    None,
                                    true,
                                )
                                .clicked()
                                    || (resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                {
                                    reload = true;
                                }
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    "保持母题原样",
                                    None,
                                    true,
                                )
                                .clicked()
                                {
                                    keep_char = true;
                                }
                                ui.label(
                                    RichText::new(format!("共 {} 个", chars.total))
                                        .font(fonts::regular(11.0))
                                        .color(theme.muted()),
                                );
                            });
                            if let Some(err) = &chars.error {
                                ui.label(
                                    RichText::new(format!("加载失败：{err}"))
                                        .font(fonts::regular(11.0))
                                        .color(theme.warning()),
                                );
                            }
                            ui.add_space(6.0);
                            let header_h = (ui.cursor().top() - top_y).max(36.0);
                            let grid_h = (body_h - header_h - 34.0).max(160.0);
                            let grid_w = (right_w - 6.0).max(200.0);
                            let gap = 8.0;
                            let cols =
                                (((grid_w + gap) / (112.0 + gap)).floor() as usize).clamp(2, 6);
                            let card_w =
                                ((grid_w - gap * (cols as f32 - 1.0)) / cols as f32).max(88.0);
                            ScrollArea::vertical()
                                .id_salt("mossed-picker-chars-grid")
                                .max_height(grid_h)
                                .min_scrolled_height(grid_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(grid_w);
                                    if chars.items.is_empty() && !chars.loading {
                                        muted_label(ui, &theme, "没有匹配的角色");
                                    }
                                    ui.scope(|ui| {
                                        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                                        ui.horizontal_wrapped(|ui| {
                                            for c in &chars.items {
                                                let url = moss_thumb_url(&c.thumb);
                                                let title = if c.zh.is_empty() {
                                                    c.id.as_str()
                                                } else {
                                                    c.zh.as_str()
                                                };
                                                let subtitle = if c.work_zh.is_empty() {
                                                    c.work.as_str()
                                                } else {
                                                    c.work_zh.as_str()
                                                };
                                                if image_card(
                                                    ui,
                                                    state,
                                                    ctx,
                                                    &theme,
                                                    card_w,
                                                    card_w,
                                                    url.as_deref(),
                                                    title,
                                                    subtitle,
                                                    current == c.id,
                                                ) {
                                                    picked = Some(c.clone());
                                                }
                                            }
                                        });
                                    });
                                });
                            ui.add_space(4.0);
                            let total = chars.total.max(0) as usize;
                            let pages = total.div_ceil(72).max(1);
                            let cur_page = chars.offset / 72 + 1;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    "上一页",
                                    None,
                                    !chars.loading && chars.offset > 0,
                                )
                                .clicked()
                                {
                                    page_offset = Some(chars.offset.saturating_sub(72));
                                }
                                ui.label(
                                    RichText::new(format!("第 {cur_page} / {pages} 页"))
                                        .font(fonts::regular(11.0))
                                        .color(theme.muted()),
                                );
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    "下一页",
                                    None,
                                    !chars.loading && chars.offset + 72 < total,
                                )
                                .clicked()
                                {
                                    page_offset = Some(chars.offset + 72);
                                }
                            });
                        },
                    );
                },
            );
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked() {
                    return true;
                }
                false
            })
        },
    );

    if reload {
        state.moss_tab.editorial.chars.query = query;
        state.moss_tab.editorial.chars.work = work;
        state.moss_tab.editorial.chars.loaded_key.clear();
        state.moss_tab.editorial.chars.loading_key.clear();
        state.moss_tab.editorial.chars.loading = false;
        state.load_moss_chars_page(ctx, 0);
    } else if let Some(offset) = page_offset {
        state.load_moss_chars_page(ctx, offset);
    }
    if keep_char {
        state.moss_tab.params.editorial.character = MOSS_EDITORIAL_KEEP_CHARACTER.to_owned();
        state.moss_tab.editorial.char_detail = None;
        state.moss_tab.editorial.char_detail_id.clear();
        state.moss_tab.editorial.active_picker = None;
        state.persist_moss_params();
    } else if let Some(c) = picked {
        state.moss_tab.params.editorial.character = c.id.clone();
        state.moss_tab.editorial.char_detail = Some(c.clone());
        state.moss_tab.editorial.char_detail_id = c.id.clone();
        state.moss_tab.editorial.char_error = None;
        state.moss_tab.editorial.active_picker = None;
        state.persist_moss_params();
    } else if outcome.closed {
        state.moss_tab.editorial.active_picker = None;
    }
}

fn outfit_picker_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let manifest = state.moss_tab.editorial.manifest.clone();
    let outfits = state.moss_tab.editorial.outfits.data.clone();
    let mut ed = state.moss_tab.params.editorial.clone();
    let mut q = state.moss_tab.editorial.outfit_query.clone();
    let mut cat = state.moss_tab.editorial.outfit_cat.clone();
    let mut changed = false;
    let mut close = false;
    let modal_w = (ctx.content_rect().width() - 64.0).clamp(640.0, 960.0);
    let body_h = (ctx.content_rect().height() - 250.0).clamp(300.0, 560.0);

    let (outcome, btn_close) = modal(
        ctx,
        cx,
        Id::unique("mossed-picker-outfits"),
        "选择服装（版型 / 官方服 / 单品）",
        modal_w,
        |ui, cx| {
            ui.set_width(ui.available_width());
            let inner_w = ui.available_width();
            ScrollArea::vertical()
                .id_salt("mossed-picker-outfits-scroll")
                .max_height(body_h)
                .min_scrolled_height(body_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width((inner_w - 8.0).max(240.0));
                    let gap = 8.0;
                    let cols = (((ui.available_width() + gap) / (210.0 + gap)).floor() as usize)
                        .clamp(1, 4);
                    let card_w = ((ui.available_width() - gap * (cols as f32 - 1.0)) / cols as f32)
                        .max(150.0);
                    ui.label(
                        RichText::new("版型（剪裁与材质统一）")
                            .font(fonts::bold(12.0))
                            .color(theme.text()),
                    );
                    ui.add_space(4.0);
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                        ui.horizontal_wrapped(|ui| {
                            if text_card(
                                ui,
                                &theme,
                                card_w,
                                74.0,
                                MOSS_EDITORIAL_AUTO_COSTUME,
                                "按角色推荐顺序随机挑一套。",
                                ed.costume == MOSS_EDITORIAL_AUTO_COSTUME && ed.item.is_empty(),
                            ) {
                                ed.costume = MOSS_EDITORIAL_AUTO_COSTUME.to_owned();
                                ed.item.clear();
                                changed = true;
                                close = true;
                            }
                            if text_card(
                                ui,
                                &theme,
                                card_w,
                                74.0,
                                MOSS_EDITORIAL_KEEP_COSTUME,
                                "保持场景母题原本服装。",
                                ed.costume == MOSS_EDITORIAL_KEEP_COSTUME && ed.item.is_empty(),
                            ) {
                                ed.costume = MOSS_EDITORIAL_KEEP_COSTUME.to_owned();
                                ed.item.clear();
                                changed = true;
                                close = true;
                            }
                            if let Some(m) = &manifest {
                                for t in &m.costume_templates {
                                    let title = if t.zh.is_empty() { &t.id } else { &t.zh };
                                    if text_card(
                                        ui,
                                        &theme,
                                        card_w,
                                        74.0,
                                        title,
                                        &t.desc,
                                        ed.costume == t.id && ed.item.is_empty(),
                                    ) {
                                        ed.costume = t.id.clone();
                                        ed.item.clear();
                                        changed = true;
                                        close = true;
                                    }
                                }
                            }
                        });
                    });
                    if let Some(outfits) = &outfits {
                        if !outfits.character.is_empty() {
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new("角色专属官方服装")
                                    .font(fonts::bold(12.0))
                                    .color(theme.text()),
                            );
                            ui.add_space(4.0);
                            ui.scope(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                                ui.horizontal_wrapped(|ui| {
                                    for o in &outfits.character {
                                        let id = format!("char:{}", o.id);
                                        let title = if o.zh.is_empty() { &o.id } else { &o.zh };
                                        let tags = if o.tags_zh.is_empty() {
                                            o.tags.join(" · ")
                                        } else {
                                            o.tags_zh.join(" · ")
                                        };
                                        if text_card(
                                            ui,
                                            &theme,
                                            card_w,
                                            74.0,
                                            title,
                                            &tags,
                                            ed.item == id,
                                        ) {
                                            ed.item = id;
                                            changed = true;
                                            close = true;
                                        }
                                    }
                                });
                            });
                        }
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(
                                RichText::new("单品库")
                                    .font(fonts::bold(12.0))
                                    .color(theme.text()),
                            );
                            text_input(ui, &theme, &mut q, "搜索中文 / id / 标签…", 220.0);
                            if chip_button(ui, cx, "全部", cat.is_empty()) {
                                cat.clear();
                            }
                            for facet in &outfits.categories {
                                let label = if facet.zh.is_empty() {
                                    &facet.key
                                } else {
                                    &facet.zh
                                };
                                if chip_button(ui, cx, label, cat == facet.key) {
                                    cat = if cat == facet.key {
                                        String::new()
                                    } else {
                                        facet.key.clone()
                                    };
                                }
                            }
                        });
                        ui.add_space(6.0);
                        let ql = q.trim().to_lowercase();
                        let filtered: Vec<_> = outfits
                            .library
                            .iter()
                            .filter(|o| cat.is_empty() || o.cat == cat)
                            .filter(|o| {
                                ql.is_empty()
                                    || o.zh.to_lowercase().contains(&ql)
                                    || o.id.to_lowercase().contains(&ql)
                                    || o.tags.iter().any(|t| t.to_lowercase().contains(&ql))
                                    || o.tags_zh.iter().any(|t| t.to_lowercase().contains(&ql))
                            })
                            .collect();
                        ui.scope(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                            ui.horizontal_wrapped(|ui| {
                                for o in filtered {
                                    let id = format!("lib:{}", o.id);
                                    let title = if o.zh.is_empty() { &o.id } else { &o.zh };
                                    let tags = if o.tags_zh.is_empty() {
                                        o.tags.join(" · ")
                                    } else {
                                        o.tags_zh.join(" · ")
                                    };
                                    if text_card(
                                        ui,
                                        &theme,
                                        card_w,
                                        74.0,
                                        title,
                                        &tags,
                                        ed.item == id,
                                    ) {
                                        ed.item = id;
                                        changed = true;
                                        close = true;
                                    }
                                }
                            });
                        });
                    } else if state.moss_tab.editorial.outfits.loading {
                        muted_label(ui, &theme, "正在加载服装数据…");
                    } else if let Some(err) = &state.moss_tab.editorial.outfits.error {
                        ui.label(
                            RichText::new(format!("加载失败：{err}"))
                                .font(fonts::regular(11.5))
                                .color(theme.warning()),
                        );
                    }
                });
            modal_actions(ui, |ui| {
                button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked()
            })
        },
    );

    state.moss_tab.editorial.outfit_query = q;
    state.moss_tab.editorial.outfit_cat = cat;
    if changed {
        state.moss_tab.params.editorial = ed;
        state.persist_moss_params();
    }
    if close || outcome.closed || btn_close == Some(true) {
        state.moss_tab.editorial.active_picker = None;
    }
}

fn motif_picker_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let manifest = state.moss_tab.editorial.manifest.clone();
    let current = state.moss_tab.params.editorial.motif.clone();
    let mut q = state.moss_tab.editorial.motif_query.clone();
    let mut series = state.moss_tab.editorial.motif_series.clone();
    let mut aspect = state.moss_tab.editorial.motif_aspect.clone();
    let mut branch = state.moss_tab.editorial.motif_branch.clone();
    let mut picked: Option<MossMotif> = None;
    let modal_w = (ctx.content_rect().width() - 64.0).clamp(680.0, 1080.0);
    let body_h = (ctx.content_rect().height() - 260.0).clamp(300.0, 580.0);

    let (outcome, btn_close) = modal(
        ctx,
        cx,
        Id::unique("mossed-picker-motifs"),
        "选择场景母题",
        modal_w,
        |ui, cx| {
            ui.set_width(ui.available_width());
            let Some(manifest) = &manifest else {
                muted_label(ui, &theme, "插件数据未加载，请先点「刷新数据」。");
                return modal_actions(ui, |ui| {
                    button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked()
                });
            };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                text_input(ui, &theme, &mut q, "搜索场景名 / id…", 220.0);
                for (key, label) in [
                    ("", "全部分类"),
                    ("editorial", "3D 场景"),
                    ("poster", "平面海报"),
                    ("short", "短提示词"),
                ] {
                    if chip_button(ui, cx, label, branch == key) {
                        branch = key.to_owned();
                    }
                }
                for (key, label) in [
                    ("", "全部画幅"),
                    ("portrait", "竖屏"),
                    ("landscape", "横屏"),
                    ("square", "方屏"),
                ] {
                    if chip_button(ui, cx, label, aspect == key) {
                        aspect = key.to_owned();
                    }
                }
            });
            if !manifest.series.is_empty() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    if chip_button(ui, cx, "全部系列", series.is_empty()) {
                        series.clear();
                    }
                    for facet in &manifest.series {
                        let label = format!("{} {}", facet.zh, facet.count);
                        if chip_button(ui, cx, &label, series == facet.key) {
                            series = if series == facet.key {
                                String::new()
                            } else {
                                facet.key.clone()
                            };
                        }
                    }
                });
            }
            ui.add_space(6.0);
            let ql = q.trim().to_lowercase();
            let filtered: Vec<&MossMotif> = manifest
                .motifs
                .iter()
                .filter(|m| branch.is_empty() || motif_branch_kind(&m.branch) == branch)
                .filter(|m| {
                    aspect.is_empty()
                        || (if m.aspect.trim().is_empty() {
                            "landscape"
                        } else {
                            m.aspect.trim()
                        }) == aspect
                })
                .filter(|m| series.is_empty() || m.series == series)
                .filter(|m| {
                    ql.is_empty()
                        || m.zh.to_lowercase().contains(&ql)
                        || m.title.to_lowercase().contains(&ql)
                        || m.id.to_lowercase().contains(&ql)
                })
                .collect();
            let grid_w = (ui.available_width() - 8.0).max(240.0);
            let gap = 8.0;
            let cols = (((grid_w + gap) / (148.0 + gap)).floor() as usize).clamp(2, 6);
            let card_w = ((grid_w - gap * (cols as f32 - 1.0)) / cols as f32).max(100.0);
            ScrollArea::vertical()
                .id_salt("mossed-picker-motifs-grid")
                .max_height((body_h - 60.0).max(200.0))
                .min_scrolled_height((body_h - 60.0).max(200.0))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(grid_w);
                    if filtered.is_empty() {
                        muted_label(ui, &theme, "没有匹配的场景");
                    }
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                        ui.horizontal_wrapped(|ui| {
                            for m in filtered {
                                let asp = if m.aspect.trim().is_empty() {
                                    "landscape"
                                } else {
                                    m.aspect.trim()
                                };
                                let img_h = match asp {
                                    "portrait" => card_w * 1.28,
                                    "square" => card_w,
                                    _ => card_w * 0.62,
                                };
                                let title = if !m.zh.is_empty() {
                                    m.zh.as_str()
                                } else if !m.title.is_empty() {
                                    m.title.as_str()
                                } else {
                                    m.id.as_str()
                                };
                                let subtitle = format!("{} · {} 词", aspect_zh(asp), m.words);
                                let url = moss_thumb_url(&m.thumb);
                                if image_card(
                                    ui,
                                    state,
                                    ctx,
                                    &theme,
                                    card_w,
                                    img_h,
                                    url.as_deref(),
                                    title,
                                    &subtitle,
                                    current == m.id,
                                ) {
                                    picked = Some(m.clone());
                                }
                            }
                        });
                    });
                });
            modal_actions(ui, |ui| {
                button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked()
            })
        },
    );

    state.moss_tab.editorial.motif_query = q;
    state.moss_tab.editorial.motif_series = series;
    state.moss_tab.editorial.motif_aspect = aspect;
    state.moss_tab.editorial.motif_branch = branch;
    if let Some(m) = picked {
        state.moss_tab.params.editorial.motif = m.id.clone();
        state.moss_tab.editorial.active_picker = None;
        state.persist_moss_params();
    } else if outcome.closed || btn_close == Some(true) {
        state.moss_tab.editorial.active_picker = None;
    }
}

fn pose_picker_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let poses = state.moss_tab.editorial.poses.clone();
    let current = state.moss_tab.params.editorial.pose_id.clone();
    let mut query = poses.query.clone();
    let mut series = poses.series.clone();
    let mut angle = poses.angle.clone();
    let mut cat = poses.cat.clone();
    let mut reload = false;
    let mut picked: Option<MossPose> = None;
    let mut page_offset: Option<usize> = None;
    let mut clear_pose = false;
    let modal_w = (ctx.content_rect().width() - 64.0).clamp(680.0, 960.0);

    let (outcome, btn_close) = modal(
        ctx,
        cx,
        Id::unique("mossed-picker-pose"),
        "选择姿势参考（深度图）",
        modal_w,
        |ui, cx| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let resp = text_input(ui, &theme, &mut query, "搜索姿势名称 / 编号", 200.0);
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "搜索",
                    None,
                    true,
                )
                .clicked()
                    || (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                {
                    reload = true;
                }
                let mut series_opts = vec![("".to_owned(), "全部系列".to_owned())];
                for facet in &poses.facets.series {
                    let label = if facet.zh.is_empty() {
                        facet.key.clone()
                    } else {
                        format!("{}（{}）", facet.zh, facet.count)
                    };
                    series_opts.push((facet.key.clone(), label));
                }
                if combo_labeled(
                    ui,
                    &theme,
                    "mossed-pose-series",
                    &mut series,
                    &series_opts,
                    160.0,
                ) {
                    reload = true;
                }
                let mut angle_opts = vec![("".to_owned(), "全部视角".to_owned())];
                for facet in &poses.facets.angles {
                    let label = if facet.zh.is_empty() {
                        facet.key.clone()
                    } else {
                        format!("{}（{}）", facet.zh, facet.count)
                    };
                    angle_opts.push((facet.key.clone(), label));
                }
                if combo_labeled(
                    ui,
                    &theme,
                    "mossed-pose-angle",
                    &mut angle,
                    &angle_opts,
                    130.0,
                ) {
                    reload = true;
                }
                let mut cat_opts = vec![("".to_owned(), "全部分类".to_owned())];
                for facet in &poses.facets.cats {
                    let label = if facet.zh.is_empty() {
                        facet.key.clone()
                    } else {
                        format!("{}（{}）", facet.zh, facet.count)
                    };
                    cat_opts.push((facet.key.clone(), label));
                }
                if combo_labeled(ui, &theme, "mossed-pose-cat", &mut cat, &cat_opts, 130.0) {
                    reload = true;
                }
            });
            if let Some(err) = &poses.error {
                ui.label(
                    RichText::new(format!("姿势加载失败：{err}"))
                        .font(fonts::regular(11.5))
                        .color(theme.warning()),
                );
            }
            ui.add_space(6.0);
            let cols = 6usize;
            let gap = 8.0;
            let grid_w = (ui.available_width() - 8.0).max(240.0);
            let cell_w = ((grid_w - gap * (cols as f32 - 1.0)) / cols as f32).max(90.0);
            ScrollArea::vertical()
                .id_salt("mossed-picker-pose-grid")
                .max_height(460.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(grid_w);
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                        ui.horizontal_wrapped(|ui| {
                            for pose in &poses.items {
                                let url = pose_thumb_url(&pose.id);
                                let title = if pose.name_zh.is_empty() {
                                    pose.name.as_str()
                                } else {
                                    pose.name_zh.as_str()
                                };
                                let subtitle = format!("{} · {}", pose.angle_zh, pose.cat_zh);
                                if image_card(
                                    ui,
                                    state,
                                    ctx,
                                    &theme,
                                    cell_w,
                                    cell_w * 1.3,
                                    Some(&url),
                                    title,
                                    &subtitle,
                                    current == pose.id,
                                ) {
                                    picked = Some(pose.clone());
                                }
                            }
                        });
                    });
                });
            ui.add_space(6.0);
            let total = poses.total.max(0) as usize;
            let pages = total.div_ceil(48).max(1);
            let cur_page = poses.offset / 48 + 1;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "上一页",
                    None,
                    !poses.loading && poses.offset > 0,
                )
                .clicked()
                {
                    page_offset = Some(poses.offset.saturating_sub(48));
                }
                ui.label(
                    RichText::new(format!("第 {cur_page} / {pages} 页 · 共 {total} 条"))
                        .font(fonts::regular(11.0))
                        .color(theme.muted()),
                );
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "下一页",
                    None,
                    !poses.loading && poses.offset + 48 < total,
                )
                .clicked()
                {
                    page_offset = Some(poses.offset + 48);
                }
            });
            modal_actions(ui, |ui| {
                let close_clicked =
                    button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked();
                if !current.is_empty()
                    && button(ui, cx, ButtonKind::Secondary, "清除姿势", None, true).clicked()
                {
                    clear_pose = true;
                }
                close_clicked
            })
        },
    );

    if reload {
        state.moss_tab.editorial.poses.query = query;
        state.moss_tab.editorial.poses.series = series;
        state.moss_tab.editorial.poses.angle = angle;
        state.moss_tab.editorial.poses.cat = cat;
        state.moss_tab.editorial.poses.loaded_key.clear();
        state.moss_tab.editorial.poses.loading_key.clear();
        state.moss_tab.editorial.poses.loading = false;
        state.load_moss_poses_page(ctx, 0);
    } else if let Some(offset) = page_offset {
        state.load_moss_poses_page(ctx, offset);
    }
    if clear_pose {
        state.moss_tab.params.editorial.pose_id.clear();
        state.moss_tab.editorial.pose_detail = None;
        state.moss_tab.editorial.pose_preview.has_image = false;
        state.moss_tab.editorial.pose_preview.key.clear();
        state.moss_tab.editorial.active_picker = None;
        state.persist_moss_params();
    } else if let Some(pose) = picked {
        state.moss_tab.params.editorial.pose_id = pose.id.clone();
        state.moss_tab.params.editorial.enabled = true;
        state.moss_tab.editorial.pose_detail = Some(pose);
        state.moss_tab.editorial.depth_lora_attempted = false;
        state.moss_tab.editorial.depth_lora_error = None;
        state.moss_tab.editorial.pose_preview.key.clear();
        state.moss_tab.editorial.pose_preview.loading_key.clear();
        state.moss_tab.editorial.pose_preview.has_image = false;
        state.moss_tab.editorial.active_picker = None;
        state.persist_moss_params();
        if state.moss_tab.params.editorial.uses_pose_control() {
            state.ensure_moss_depth_lora(ctx, false);
        }
    } else if outcome.closed || btn_close == Some(true) {
        state.moss_tab.editorial.active_picker = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_state() -> (tokio::runtime::Runtime, AppState) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let state = AppState::new(
            LocalApi::new("http://127.0.0.1:0".to_owned()),
            rt.handle().clone(),
            true,
        );
        (rt, state)
    }

    #[test]
    fn fill_prompt_replace_writes_prompt_and_disables_tipo() {
        let (_rt, mut state) = test_state();
        state.moss_tab.params.base.tipo = Some(xyz_core::tipo::TipoParams {
            enabled: true,
            ..Default::default()
        });
        state.moss_tab.params.base.ensure_prompt_blocks();
        let ctx = Context::default();
        state.apply_moss_generated_prompt(
            &ctx,
            PromptFillAction::Replace,
            "公园草坪上的少女".to_owned(),
            1.0,
        );
        assert_eq!(
            state.moss_tab.params.base.positive_edit_text(),
            "公园草坪上的少女"
        );
        assert!(!state.moss_tab.params.base.tipo_enabled());
    }

    #[test]
    fn fill_prompt_append_joins_existing_text() {
        let (_rt, mut state) = test_state();
        state
            .moss_tab
            .params
            .base
            .set_positive_edit_text("第一段".to_owned());
        let ctx = Context::default();
        state.apply_moss_generated_prompt(&ctx, PromptFillAction::Append, "第二段".to_owned(), 1.0);
        assert_eq!(
            state.moss_tab.params.base.positive_edit_text(),
            "第一段\n\n第二段"
        );
    }

    #[test]
    fn block_reason_only_triggers_when_pose_control_active() {
        let (_rt, mut state) = test_state();
        state.default_tab.options.moss_editorial_available = false;
        let mut params = MossGenerationParams::default();
        params.editorial.enabled = true;
        params.editorial.pose_id.clear();
        assert!(state.moss_editorial_block_reason(&params).is_none());

        params.editorial.pose_id = "p1".to_owned();
        params.editorial.pose_mode = "仅转画框".to_owned();
        assert!(state.moss_editorial_block_reason(&params).is_none());

        params.editorial.pose_mode = "精准深度".to_owned();
        assert!(state.moss_editorial_block_reason(&params).is_some());
    }

    #[test]
    fn depth_lora_lookup_finds_matching_entry() {
        let payload = json!({
            "loras": [
                {"folder": "MOSSLora/Style", "file_name": "other.safetensors"},
                {"folder": "MOSSLora/Style", "file_name": "moss_image_color_depth_control.safetensors"}
            ]
        });
        assert_eq!(
            depth_lora_from_listing(&payload).as_deref(),
            Some("MOSSLora/Style/moss_image_color_depth_control.safetensors")
        );
    }
}
