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
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;
use std::time::SystemTime;
use xyz_core::moss::MossGenerationParams;
use xyz_core::moss_editorial::{
    compile_layout_json, compile_layout_plain_text, default_blank_layout, moss_aspect_for_base,
    parse_layout_json, MossBuildResponse, MossCharacter, MossCharsResponse, MossEditorialParams,
    MossLayout, MossLayoutItem, MossLayoutResponse, MossManifest, MossMotif, MossOutfitsResponse,
    MossPose, MossPoseFacets, MossPosesResponse, MossWork, MOSS_DEPTH_LORA_KEY,
    MOSS_EDITORIAL_AUTO_COSTUME, MOSS_EDITORIAL_KEEP_CHARACTER, MOSS_EDITORIAL_KEEP_COSTUME,
    MOSS_EDITORIAL_NO_MOTIF, MOSS_EDITORIAL_OUTPUT_MODES, MOSS_EDITORIAL_POSE_MODES,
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
    Layout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutDragKind {
    Move,
    ResizeN,
    ResizeS,
    ResizeW,
    ResizeE,
    ResizeNW,
    ResizeNE,
    ResizeSW,
    ResizeSE,
}

#[derive(Debug, Clone, Copy)]
pub struct MossLayoutDrag {
    pub index: usize,
    pub kind: LayoutDragKind,
    pub start_pos: egui::Pos2,
    pub orig_bbox: [f64; 4],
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

#[derive(Debug, Clone)]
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
    pub layout: MossLayout,
    pub layout_selected: usize,
    pub layout_drag: Option<MossLayoutDrag>,
    pub layout_loading: bool,
    pub layout_error: Option<String>,
    pub layout_status: String,
    pub layout_show_bg: bool,
    pub layout_text_tab: usize,
    pub layout_text_query: String,
    pub layout_aspect_override: String,
    pub selected_chars: Vec<MossCharacter>,
    pub char_picker_multi: bool,
    pub layout_presets: Vec<LayoutPreset>,
    pub layout_presets_mtime: Option<(SystemTime, u64)>,
    pub layout_presets_loaded: bool,
    pub layout_preset_cat: String,
    pub layout_climax_mode: bool,
}

impl Default for MossEditorialState {
    fn default() -> Self {
        Self {
            manifest: None,
            manifest_loading: false,
            manifest_loaded: false,
            manifest_error: None,
            char_detail: None,
            char_detail_id: String::new(),
            char_loading: false,
            char_error: None,
            chars: MossCharsCache::default(),
            outfits: MossOutfitsCache::default(),
            poses: MossPosesCache::default(),
            pose_detail: None,
            pose_preview: MossPosePreviewCache::default(),
            depth_lora_lookup: false,
            depth_lora_attempted: false,
            depth_lora_error: None,
            active_picker: None,
            preview_due_key: String::new(),
            preview_due_at: 0.0,
            fill_loading: false,
            outfit_cat: String::new(),
            outfit_query: String::new(),
            motif_query: String::new(),
            motif_series: String::new(),
            motif_aspect: String::new(),
            motif_branch: String::new(),
            status: String::new(),
            layout: MossLayout::default(),
            layout_selected: 0,
            layout_drag: None,
            layout_loading: false,
            layout_error: None,
            layout_status: String::new(),
            layout_show_bg: true,
            layout_text_tab: 0,
            layout_text_query: String::new(),
            layout_aspect_override: String::new(),
            selected_chars: Vec::new(),
            char_picker_multi: false,
            layout_presets: Vec::new(),
            layout_presets_mtime: None,
            layout_presets_loaded: false,
            layout_preset_cat: String::new(),
            layout_climax_mode: false,
        }
    }
}

impl MossEditorialState {
    /// 从 data/moss_layout_presets.json 加载画框构图模板；文件新增/修改后自动重载，
    /// 缺失或解析失败时回退到编译期内置默认模板。
    pub fn refresh_layout_presets(&mut self, data_dir: &Path) {
        let path = data_dir.join(LAYOUT_PRESETS_FILE);
        let mtime = std::fs::metadata(&path)
            .ok()
            .and_then(|m| m.modified().ok().map(|t| (t, m.len())));
        if self.layout_presets_loaded
            && self.layout_presets_mtime == mtime
            && !self.layout_presets.is_empty()
        {
            return;
        }
        self.layout_presets = load_layout_presets(&path);
        self.layout_presets_mtime = mtime;
        self.layout_presets_loaded = true;
    }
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
    Layout(Result<MossLayoutResponse, String>),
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
        _ => "scene",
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
            Some(MossPicker::Motifs) | Some(MossPicker::Layout) | None => {}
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
        if self.moss_tab.params.editorial.enabled
            && self.moss_tab.params.editorial.uses_pose_control()
        {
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

    /// 打开独立画框布局编辑器：若当前无画框，优先解析主输入框中的画框 JSON，否则生成空白默认框。
    pub fn open_moss_layout_editor(&mut self, ctx: &Context) {
        self.ensure_moss_editorial(ctx);
        let aspect = moss_aspect_for_base(&self.moss_tab.params.base);
        let (w, h) = self.moss_tab.params.base.resolved_size();
        if self.moss_tab.editorial.layout.items.is_empty() {
            let current = self.moss_tab.params.base.positive_edit_text();
            if let Some(parsed) = parse_layout_json(&current, w.max(64), h.max(64)) {
                self.moss_tab.editorial.layout = parsed;
                self.moss_tab.editorial.layout_status = "已从正向提示词解析现有画框".to_owned();
            } else {
                self.moss_tab.editorial.layout = default_blank_layout(aspect);
                self.moss_tab.editorial.layout_status =
                    "已初始化空白画布，可拖拽框体或点「从当前素材融合」".to_owned();
            }
            self.moss_tab.editorial.layout_selected = 0;
        }
        self.moss_tab.editorial.layout_error = None;
        self.moss_tab.editorial.active_picker = Some(MossPicker::Layout);
    }

    /// 返回当前生效的角色列表（支持多选；未启用多选列表时兼容单角色 `ed.character`）。
    fn effective_chars(&self) -> Vec<MossCharacter> {
        if !self.moss_tab.editorial.selected_chars.is_empty() {
            return self.moss_tab.editorial.selected_chars.clone();
        }
        let ed = &self.moss_tab.params.editorial;
        if ed.character_is_keep() {
            return Vec::new();
        }
        if let Some(detail) = self
            .moss_tab
            .editorial
            .char_detail
            .as_ref()
            .filter(|c| c.id == ed.character.trim())
        {
            vec![detail.clone()]
        } else {
            vec![MossCharacter {
                id: ed.character.trim().to_owned(),
                ..Default::default()
            }]
        }
    }

    fn sync_primary_char_from_selected(&mut self) {
        if let Some(first) = self.moss_tab.editorial.selected_chars.first().cloned() {
            self.moss_tab.params.editorial.character = first.id.clone();
            self.moss_tab.editorial.char_detail = Some(first.clone());
            self.moss_tab.editorial.char_detail_id = first.id;
        } else {
            self.moss_tab.params.editorial.character = MOSS_EDITORIAL_KEEP_CHARACTER.to_owned();
            self.moss_tab.editorial.char_detail = None;
            self.moss_tab.editorial.char_detail_id.clear();
        }
        self.persist_moss_params();
    }

    /// 把当前画框布局直接保存为提示词仓库模板（右上角「仓库 → 模板」，分类：MOSS 画框布局）。
    pub fn save_moss_layout_template(
        &mut self,
        ctx: &Context,
        canvas_w_px: i64,
        canvas_h_px: i64,
        now: f64,
    ) {
        let layout = &self.moss_tab.editorial.layout;
        if layout.items.is_empty() {
            self.moss_tab.editorial.layout_error = Some("画布为空，无法存入仓库".to_owned());
            return;
        }
        let compiled = compile_layout_json(layout, canvas_w_px, canvas_h_px);
        let chars = self.effective_chars();
        let char_part = if chars.is_empty() {
            "自由画框".to_owned()
        } else {
            chars
                .iter()
                .map(|c| {
                    if c.zh.is_empty() {
                        c.id.as_str()
                    } else {
                        c.zh.as_str()
                    }
                })
                .collect::<Vec<_>>()
                .join(" + ")
        };
        let summary_short: String = layout.summary.trim().chars().take(16).collect();
        let name = if summary_short.is_empty() {
            format!("MOSS 画框 · {char_part} · {canvas_w_px}×{canvas_h_px}")
        } else {
            format!("MOSS 画框 · {char_part} · {summary_short}")
        };
        let template = PromptTemplate {
            id: format!("moss-layout-{}", now_ms()),
            name: name.clone(),
            category: "MOSS 画框布局".to_owned(),
            positive: compiled,
            negative: String::new(),
        };
        self.prompt.prompts.templates.insert(0, template);
        self.persist_prompts(ctx);
        let msg = format!("已存入右上角「仓库 → 模板」（分类：MOSS 画框布局）：{name}");
        self.moss_tab.editorial.layout_error = None;
        self.moss_tab.editorial.layout_status = msg.clone();
        self.moss_tab.editorial.status = msg.clone();
        self.push_toast(ToastKind::Success, "画框模板已存入仓库", msg, now);
    }

    /// 无场景母题或多角色（≥2 人）时，直接在 Rust 本地按「风格 + 多角色独立画框 + 服装 + 姿势」拼装布局。
    fn build_standalone_layout(&self, aspect: &str) -> MossLayout {
        let ed = &self.moss_tab.params.editorial;
        let chars = self.effective_chars();
        let style_desc = if ed.art_style.trim().is_empty()
            || ed.art_style == xyz_core::moss_editorial::MOSS_EDITORIAL_DEFAULT_ART_STYLE
        {
            String::new()
        } else {
            ed.art_style.trim().to_owned()
        };
        let motif_title = if ed.motif_is_empty() {
            None
        } else {
            self.moss_tab
                .editorial
                .manifest
                .as_ref()
                .and_then(|m| m.motif(&ed.motif))
                .map(|m| {
                    if m.zh.is_empty() {
                        m.id.clone()
                    } else {
                        m.zh.clone()
                    }
                })
        };
        let outfit_desc = if !ed.item.is_empty() {
            self.moss_tab
                .editorial
                .outfits
                .data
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
                    let tags = if o.tags_zh.is_empty() {
                        o.tags.join("、")
                    } else {
                        o.tags_zh.join("、")
                    };
                    if tags.is_empty() {
                        format!("身穿{}", o.zh)
                    } else {
                        format!("身穿{}（{tags}）", o.zh)
                    }
                })
                .unwrap_or_else(|| format!("服装：{}", ed.item))
        } else if ed.costume == MOSS_EDITORIAL_AUTO_COSTUME
            || ed.costume == MOSS_EDITORIAL_KEEP_COSTUME
        {
            String::new()
        } else if let Some(m) = &self.moss_tab.editorial.manifest {
            m.costume_templates
                .iter()
                .find(|t| t.id == ed.costume)
                .map(|t| {
                    if t.desc.is_empty() {
                        format!("服装版型：{}", t.zh)
                    } else {
                        format!("服装版型：{}（{}）", t.zh, t.desc)
                    }
                })
                .unwrap_or_else(|| format!("服装版型：{}", ed.costume))
        } else {
            format!("服装版型：{}", ed.costume)
        };
        let pose_desc = if ed.pose_id.trim().is_empty() {
            String::new()
        } else if let Some(p) = self
            .moss_tab
            .editorial
            .pose_detail
            .as_ref()
            .filter(|p| p.id == ed.pose_id.trim())
        {
            let name = if p.name_zh.is_empty() {
                &p.name
            } else {
                &p.name_zh
            };
            format!("动作姿势：{name}，视角：{}", p.angle_zh)
        } else {
            format!("动作姿势：{}", ed.pose_id.trim())
        };

        let mut summary_parts = Vec::new();
        if chars.len() >= 2 {
            summary_parts.push(format!(
                "单张完整插画，非分镜、非多宫格、非拼图；画面包含 {} 个独立角色，外貌与服装区分清晰不串色",
                chars.len()
            ));
        }
        if !style_desc.is_empty() {
            summary_parts.push(style_desc);
        }
        if let Some(mt) = &motif_title {
            summary_parts.push(format!("场景氛围：{mt}"));
        }
        summary_parts.push(format!("{aspect} 构图"));

        let bg_caption = match &motif_title {
            Some(mt) => format!("{mt} 场景背景环境与光影氛围（可自由补充细节）"),
            None => "简洁和谐的背景环境与光影氛围（可自由修改）".to_owned(),
        };
        let mut items = vec![MossLayoutItem {
            id: "bg_1".to_owned(),
            label: "object".to_owned(),
            caption: bg_caption,
            text: String::new(),
            bbox: [0.0, 0.0, 1.0, 1.0],
        }];

        let total = chars.len();
        for (idx, c) in chars.iter().enumerate() {
            let name = if c.zh.is_empty() { &c.id } else { &c.zh };
            let work = if c.work_zh.is_empty() {
                &c.work
            } else {
                &c.work_zh
            };
            let pos_hint = match (total, idx) {
                (1, _) => "画面主体",
                (2, 0) => "画面左侧角色",
                (2, _) => "画面右侧角色",
                (3, 0) => "画面左侧角色",
                (3, 1) => "画面中央角色",
                (3, _) => "画面右侧角色",
                _ => "画面角色",
            };
            let mut parts = Vec::new();
            if work.is_empty() {
                parts.push(format!("{pos_hint}（#{}）：{name} ({})", idx + 1, c.id));
            } else {
                parts.push(format!(
                    "{pos_hint}（#{}）：来自《{work}》的 {name} ({})",
                    idx + 1,
                    c.id
                ));
            }
            if idx == 0 && !outfit_desc.is_empty() {
                parts.push(outfit_desc.clone());
            }
            if !pose_desc.is_empty() && (total == 1 || idx == 0) {
                parts.push(pose_desc.clone());
            }
            items.push(MossLayoutItem {
                id: format!("char_{}", idx + 1),
                label: "character".to_owned(),
                caption: parts.join("，"),
                text: String::new(),
                bbox: multi_char_bbox(idx, total),
            });
        }
        if total == 0 && (!outfit_desc.is_empty() || !pose_desc.is_empty()) {
            let mut parts = Vec::new();
            if !outfit_desc.is_empty() {
                parts.push(outfit_desc);
            }
            if !pose_desc.is_empty() {
                parts.push(pose_desc);
            }
            items.push(MossLayoutItem {
                id: "char_1".to_owned(),
                label: "character".to_owned(),
                caption: parts.join("，"),
                text: String::new(),
                bbox: multi_char_bbox(0, 1),
            });
        }

        MossLayout {
            aspect: aspect.to_owned(),
            canvas: "single".to_owned(),
            summary: summary_parts.join("，"),
            items,
            ..Default::default()
        }
    }

    /// 一次性调用 `/comfy/mossed/layout` 读取当前素材的初始画框作为模板（未选场景或多角色时本地适配生成）。
    pub fn fetch_moss_layout(&mut self, ctx: &Context) {
        if self.moss_tab.editorial.layout_loading {
            return;
        }
        let aspect = moss_aspect_for_base(&self.moss_tab.params.base);
        let char_count = self.effective_chars().len();
        if self.moss_tab.params.editorial.motif_is_empty() || char_count >= 2 {
            let layout = self.build_standalone_layout(aspect);
            let count = layout.items.len();
            self.moss_tab.editorial.layout = layout;
            self.moss_tab.editorial.layout_selected = usize::from(count > 1);
            self.moss_tab.editorial.layout_error = None;
            self.moss_tab.editorial.layout_status = if char_count >= 2 {
                format!("已为 {char_count} 个角色自动生成独立画框（共 {count} 个），可拖拽微调")
            } else {
                format!("当前未选场景，已按角色/服装/风格/姿势生成 {count} 个可编辑画框")
            };
            return;
        }
        let ed = &self.moss_tab.params.editorial;
        let (w, h) = self.moss_tab.params.base.resolved_size();
        let path = format!(
            "/comfy/mossed/layout?motif={}&char={}&aspect={}&costume={}&item={}&width={}&height={}&pose_id={}&pose_mode={}&art_style={}&lora=0",
            xyz_core::exampleimages::query_escape(&ed.motif),
            xyz_core::exampleimages::query_escape(&ed.character),
            xyz_core::exampleimages::query_escape(aspect),
            xyz_core::exampleimages::query_escape(&ed.costume),
            xyz_core::exampleimages::query_escape(&ed.item),
            w.max(64),
            h.max(64),
            xyz_core::exampleimages::query_escape(&ed.pose_id),
            xyz_core::exampleimages::query_escape(&ed.pose_mode),
            xyz_core::exampleimages::query_escape(&ed.art_style),
        );
        self.moss_tab.editorial.layout_loading = true;
        self.moss_tab.editorial.layout_error = None;
        self.moss_tab.editorial.layout_status = "正在从当前素材融合画框…".to_owned();
        let api = self.api.clone();
        spawn_moss_get(ctx, &self.tx, api, path, |result| {
            MossEditorialEvent::Layout(parse_json(result))
        });
    }

    /// 调用 `/comfy/mossed/build` 生成提示词草稿（未选场景或多角色时改为本地纯 Rust 拼装，支持 JSON 与中文自然语言）。
    pub fn moss_editorial_fill_prompt(&mut self, ctx: &Context, action: PromptFillAction) {
        if self.moss_tab.editorial.fill_loading {
            return;
        }
        let aspect = moss_aspect_for_base(&self.moss_tab.params.base);
        let (w, h) = self.moss_tab.params.base.resolved_size();
        let char_count = self.effective_chars().len();
        if self.moss_tab.params.editorial.motif_is_empty() || char_count >= 2 {
            let layout = self.build_standalone_layout(aspect);
            let text = if self.moss_tab.params.editorial.output_mode == "MOSS画框JSON" {
                compile_layout_json(&layout, w.max(64), h.max(64))
            } else {
                compile_layout_plain_text(&layout)
            };
            let now = ctx.input(|i| i.time);
            self.apply_moss_generated_prompt(ctx, action, text, now);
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
        self.apply_moss_generated_prompt_with_aspect(ctx, action, text, None, now);
    }

    /// 写入提示词；若指定 `sync_aspect`（如 `"16:9"`），同时把主页面 MOSS 宽高比同步为对应档位。
    pub fn apply_moss_generated_prompt_with_aspect(
        &mut self,
        ctx: &Context,
        action: PromptFillAction,
        text: String,
        sync_aspect: Option<&str>,
        now: f64,
    ) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            self.moss_tab.editorial.status = "插件返回的提示词为空".to_owned();
            return;
        }
        let synced_info = sync_aspect.and_then(|aspect| {
            let aspect = aspect.trim();
            if aspect.is_empty() {
                return None;
            }
            let ratio = xyz_core::resolution::ratio_for_moss_aspect(aspect);
            self.moss_tab.params.base.ensure_resolution();
            if let Some(res) = self.moss_tab.params.base.resolution.as_mut() {
                res.aspect_ratio = ratio.to_owned();
                res.normalize();
            }
            self.moss_tab.params.base.sync_resolution_size();
            let (w, h) = self.moss_tab.params.base.resolved_size();
            Some((aspect.to_owned(), w, h))
        });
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
                let mut parts: Vec<String> = vec!["已替换正向提示词".to_owned()];
                if let Some((asp, w, h)) = &synced_info {
                    parts.push(format!("同步画幅 {asp}（{w}×{h}）"));
                }
                if disabled_tipo {
                    parts.push("自动关闭 TIPO 避免重复扩写".to_owned());
                } else if synced_info.is_none() {
                    parts.push("可直接在输入框里自由修改".to_owned());
                }
                let msg = parts.join("，");
                self.moss_tab.editorial.status = msg.clone();
                self.push_toast(ToastKind::Success, "提示词已替换", msg, now);
            }
            PromptFillAction::Append => {
                let current = self.moss_tab.params.base.positive_edit_text();
                let next = append_prompt_text(&current, trimmed);
                self.moss_tab.params.base.set_positive_edit_text(next);
                self.persist_moss_params();
                let msg = if let Some((asp, w, h)) = &synced_info {
                    format!("已追加到正向提示词，并同步画幅 {asp}（{w}×{h}）")
                } else {
                    "已追加到正向提示词".to_owned()
                };
                self.moss_tab.editorial.status = msg.clone();
                self.push_toast(ToastKind::Success, "已追加提示词", msg, now);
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
                self.moss_tab.editorial.status =
                    format!("已存入右上角「仓库 → 模板」（分类：MOSS 素材）：{name}");
                self.push_toast(
                    ToastKind::Success,
                    "已存入提示词仓库",
                    format!("位置：右上角「仓库 → 模板」（分类：MOSS 素材）· {name}"),
                    now,
                );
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
            MossEditorialEvent::Layout(result) => {
                self.moss_tab.editorial.layout_loading = false;
                match result {
                    Ok(resp) => {
                        if let Some(layout) = resp.layout {
                            let count = layout.items.len();
                            self.moss_tab.editorial.layout = layout;
                            self.moss_tab.editorial.layout_selected = 0;
                            self.moss_tab.editorial.layout_error = None;
                            self.moss_tab.editorial.layout_status =
                                format!("已融合 {count} 个画框，之后可自由拖拽修改并独立编译");
                        } else {
                            let err = resp
                                .error
                                .unwrap_or_else(|| "插件未返回有效的画框数据".to_owned());
                            self.moss_tab.editorial.layout_error = Some(err);
                        }
                    }
                    Err(err) => {
                        self.moss_tab.editorial.layout_error = Some(err);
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
        "未选（保持原样）".to_owned()
    } else if let Some(detail) = &char_detail {
        if detail.id == ed.character.trim() && !detail.zh.is_empty() {
            detail.zh.clone()
        } else {
            ed.character.clone()
        }
    } else {
        ed.character.clone()
    };
    let motif_short = if ed.motif_is_empty() {
        "未选".to_owned()
    } else {
        manifest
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
            .unwrap_or_else(|| ed.motif.clone())
    };
    let has_custom_costume = ed.costume != MOSS_EDITORIAL_AUTO_COSTUME || !ed.item.is_empty();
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
    let mut open_layout = false;
    let mut open_repo = false;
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
                RichText::new("点选素材 → 一键生成到下方正向提示词，自由编辑修改")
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
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "画框布局",
                    Some("Layout"),
                    true,
                )
                .on_hover_text("独立可视化拖拽画框，直接编译 MOSS 原生 abs_centralized JSON")
                .clicked()
                {
                    open_layout = true;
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
            let eff_chars = state.effective_chars();
            let mut remove_char_idx: Option<usize> = None;
            let mut open_char_add = false;
            if eff_chars.is_empty() {
                let (open_char, _) = slot_with_clear(ui, cx, "角色：未选（保持原样）", "UserRound", false);
                if open_char {
                    state.moss_tab.editorial.char_picker_multi = false;
                    open_picker = Some(MossPicker::Chars);
                }
            } else if eff_chars.len() == 1 {
                let (open_char, clear_char) = slot_with_clear(
                    ui,
                    cx,
                    &format!("角色：{char_short}"),
                    "UserRound",
                    true,
                );
                if open_char {
                    state.moss_tab.editorial.char_picker_multi = false;
                    open_picker = Some(MossPicker::Chars);
                }
                if clear_char {
                    remove_char_idx = Some(0);
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "+ 角色",
                    None,
                    true,
                )
                .on_hover_text("追加第 2 个或更多角色（画框布局自动拆分成多人物框）")
                .clicked()
                {
                    open_char_add = true;
                }
            } else {
                for (idx, c) in eff_chars.iter().enumerate() {
                    let cname = if c.zh.is_empty() { &c.id } else { &c.zh };
                    let (open_char, clear_char) = slot_with_clear(
                        ui,
                        cx,
                        &format!("#{} {cname}", idx + 1),
                        "UserRound",
                        true,
                    );
                    if open_char {
                        open_char_add = true;
                    }
                    if clear_char {
                        remove_char_idx = Some(idx);
                    }
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "+ 角色",
                    None,
                    true,
                )
                .on_hover_text("继续添加或调整多角色列表")
                .clicked()
                {
                    open_char_add = true;
                }
            }
            if let Some(rm) = remove_char_idx {
                let mut next = eff_chars;
                if rm < next.len() {
                    next.remove(rm);
                }
                state.moss_tab.editorial.selected_chars = next;
                state.sync_primary_char_from_selected();
                ed = state.moss_tab.params.editorial.clone();
                local_changed = true;
            }
            if open_char_add {
                if state.moss_tab.editorial.selected_chars.is_empty() {
                    state.moss_tab.editorial.selected_chars = state.effective_chars();
                }
                state.moss_tab.editorial.char_picker_multi = true;
                open_picker = Some(MossPicker::Chars);
            }
            let (open_outfit, clear_outfit) = slot_with_clear(
                ui,
                cx,
                &format!("服装：{costume_short}"),
                "Shirt",
                has_custom_costume,
            );
            if open_outfit {
                open_picker = Some(MossPicker::Outfits);
            }
            if clear_outfit {
                ed.costume = MOSS_EDITORIAL_AUTO_COSTUME.to_owned();
                ed.item.clear();
                local_changed = true;
            }
            let (open_motif, clear_motif) = slot_with_clear(
                ui,
                cx,
                &format!("场景：{motif_short}"),
                "Image",
                !ed.motif_is_empty(),
            );
            if open_motif {
                open_picker = Some(MossPicker::Motifs);
            }
            if clear_motif {
                ed.motif = MOSS_EDITORIAL_NO_MOTIF.to_owned();
                local_changed = true;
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
                    "替换提示词"
                },
                Some("Sparkles"),
                !fill_loading,
            )
            .on_hover_text(if tipo_on {
                "用当前选中的素材生成草稿，直接替换下方 Moss 正向输入框（并自动关闭 TIPO 避免重复扩写）"
            } else {
                "用当前选中的素材生成草稿，直接替换下方 Moss 正向输入框"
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
                "追加提示词",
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
                "存入仓库",
                None,
                !fill_loading,
            )
            .on_hover_text("保存到右上角「仓库 → 模板」（分类：MOSS 素材）")
            .clicked()
            {
                fill_action = Some(PromptFillAction::SaveTemplate);
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "查看仓库",
                None,
                true,
            )
            .on_hover_text("打开右上角「仓库 → 模板」，查看已保存的 MOSS 素材模板")
            .clicked()
            {
                open_repo = true;
            }
        });
        if !status.is_empty() {
            ui.add_space(3.0);
            ui.label(
                RichText::new(status)
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
        }
    });

    if local_changed {
        state.moss_tab.params.editorial = ed;
        *changed = true;
    }
    if refresh {
        state.refresh_moss_editorial(&ctx);
    }
    if open_layout {
        state.open_moss_layout_editor(&ctx);
    }
    if open_repo {
        state.open_prompt_templates_sidebar(&ctx);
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
                    } else if ed.enabled && ed.pose_mode == "仅转画框" {
                        theme.warning()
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
                                "推荐参数 (1.15 / 0.80)",
                                None,
                                true,
                            )
                            .on_hover_text("宽松深度图为模糊柔化图，6–8 步模型下建议适当提高强度与结束步占比")
                            .clicked()
                        {
                            ed.pose_strength = 1.15;
                            ed.pose_end_percent = 0.80;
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
                        if ed.pose_mode == "宽松深度" {
                            muted_label(
                                ui,
                                &theme,
                                "提示：「宽松深度」发送的是柔化模糊深度图，6–8 步快速模型下约束会明显弱于「精准深度」，若动作偏离请改用「精准深度」。",
                            );
                        }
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
                    } else {
                        egui::Frame::new()
                            .fill(theme.warning_soft())
                            .stroke(Stroke::new(1.0, theme.warning()))
                            .corner_radius(6)
                            .inner_margin(egui::Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(
                                        "「仅转画框」会完全旁路 MOSSImageControl 深度控制，不会注入姿势深度图；如需约束人物动作，请切换为「精准深度」或「宽松深度」。",
                                    )
                                    .font(fonts::regular(11.0))
                                    .color(theme.warning()),
                                );
                            });
                    }
                },
            );
            let (rect, _) = ui.allocate_exact_size(Vec2::new(108.0, 144.0), Sense::hover());
            rounded_rect(
                ui.painter(),
                rect,
                6,
                if ed.uses_pose_control() {
                    theme.surface()
                } else {
                    theme.warning_soft()
                },
                Some(Stroke::new(
                    1.0,
                    if ed.uses_pose_control() {
                        theme.border()
                    } else {
                        theme.warning()
                    },
                )),
            );
            if !ed.uses_pose_control() {
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "已旁路\n深度控制",
                    fonts::bold(11.0),
                    theme.warning(),
                );
            } else if let Some(tex_id) = preview_tex {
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
        Some(MossPicker::Layout) => layout_picker_modal(ctx, cx, state, now),
        None => {}
    }
}

fn slot_with_clear(
    ui: &mut Ui,
    cx: &mut UiCtx,
    label: &str,
    icon: &str,
    can_clear: bool,
) -> (bool, bool) {
    let mut open = false;
    let mut clear = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            label,
            Some(icon),
            true,
        )
        .clicked()
        {
            open = true;
        }
        if can_clear
            && button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "×",
                None,
                true,
            )
            .on_hover_text("取消选中")
            .clicked()
        {
            clear = true;
        }
    });
    (open, clear)
}

fn sidebar_row(
    ui: &mut Ui,
    theme: &xyz_ui::tokens::Theme,
    width: f32,
    label: &str,
    count_text: &str,
    selected: bool,
) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
    if selected {
        rounded_rect(ui.painter(), r, 6, theme.accent_soft(), None);
    } else if resp.hovered() {
        rounded_rect(ui.painter(), r, 6, theme.surface(), None);
    }
    let count_w = if count_text.is_empty() {
        0.0
    } else {
        ui.painter().text(
            egui::pos2(r.right() - 7.0, r.center().y),
            egui::Align2::RIGHT_CENTER,
            count_text,
            fonts::regular(10.5),
            theme.muted(),
        );
        34.0
    };
    let clip = Rect::from_min_max(
        egui::pos2(r.left() + 6.0, r.top()),
        egui::pos2(r.right() - 6.0 - count_w, r.bottom()),
    );
    ui.painter().with_clip_rect(clip).text(
        egui::pos2(r.left() + 8.0, r.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        if selected {
            fonts::bold(11.5)
        } else {
            fonts::regular(11.5)
        },
        if selected {
            theme.accent()
        } else {
            theme.text()
        },
    );
    resp.clicked()
}

fn sidebar_section_label(ui: &mut Ui, theme: &xyz_ui::tokens::Theme, title: &str) {
    ui.add_space(6.0);
    ui.label(
        RichText::new(title)
            .font(fonts::bold(10.5))
            .color(theme.muted()),
    );
    ui.add_space(2.0);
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

/// 为多角色（1 / 2 / 3 / 4+）自动分配互不重合过度的独立画框 `[y1, x1, y2, x2]`。
fn multi_char_bbox(index: usize, total: usize) -> [f64; 4] {
    match total {
        0 | 1 => [0.10, 0.20, 0.94, 0.80],
        2 => {
            if index == 0 {
                [0.12, 0.06, 0.95, 0.56]
            } else {
                [0.12, 0.44, 0.95, 0.94]
            }
        }
        3 => match index {
            0 => [0.14, 0.03, 0.95, 0.39],
            1 => [0.10, 0.31, 0.95, 0.69],
            _ => [0.14, 0.61, 0.95, 0.97],
        },
        n => {
            let span = 0.94_f64;
            let step = span / n as f64;
            let overlap = (step * 0.16).min(0.05);
            let x1 = (0.03 + idx_to_f64(index) * step - overlap).clamp(0.0, 0.90);
            let x2 = (0.03 + idx_to_f64(index + 1) * step + overlap).clamp(x1 + 0.08, 1.0);
            [0.12, x1, 0.95, x2]
        }
    }
}

fn idx_to_f64(i: usize) -> f64 {
    i as f64
}

fn char_picker_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let chars = state.moss_tab.editorial.chars.clone();
    let current = state.moss_tab.params.editorial.character.clone();
    let mut selected_list = state.effective_chars();
    let mut multi_mode = state.moss_tab.editorial.char_picker_multi || selected_list.len() > 1;
    let mut query = chars.query.clone();
    let mut work = chars.work.clone();
    let mut reload = false;
    let mut picked: Option<MossCharacter> = None;
    let mut remove_multi_idx: Option<usize> = None;
    let mut keep_char = false;
    let mut page_offset: Option<usize> = None;
    let modal_w = (ctx.content_rect().width() - 64.0).clamp(680.0, 1020.0);
    let body_h = (ctx.content_rect().height() - 250.0).clamp(300.0, 560.0);
    let modal_title = if multi_mode {
        format!("选择角色（多选模式：已选 {} 个）", selected_list.len())
    } else {
        "选择角色".to_owned()
    };

    let (outcome, btn_close) = modal(
        ctx,
        cx,
        Id::unique("mossed-picker-chars"),
        &modal_title,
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
                                if chip_button(ui, cx, "多选追加", multi_mode) {
                                    multi_mode = !multi_mode;
                                }
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    "清除选择",
                                    Some("X"),
                                    true,
                                )
                                .on_hover_text("取消选中全部角色")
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
                            if multi_mode && !selected_list.is_empty() {
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
                                    ui.label(
                                        RichText::new("已选：")
                                            .font(fonts::regular(11.0))
                                            .color(theme.muted()),
                                    );
                                    for (idx, sc) in selected_list.iter().enumerate() {
                                        let label = if sc.zh.is_empty() {
                                            format!("#{} {} ×", idx + 1, sc.id)
                                        } else {
                                            format!("#{} {} ×", idx + 1, sc.zh)
                                        };
                                        if chip_button(ui, cx, &label, true) {
                                            remove_multi_idx = Some(idx);
                                        }
                                    }
                                });
                            }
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
                                                let sel_pos = if multi_mode {
                                                    selected_list.iter().position(|s| s.id == c.id)
                                                } else if current == c.id {
                                                    Some(0)
                                                } else {
                                                    None
                                                };
                                                let card_title = match sel_pos {
                                                    Some(idx) if multi_mode => {
                                                        format!("#{} {title}", idx + 1)
                                                    }
                                                    _ => title.to_owned(),
                                                };
                                                if image_card(
                                                    ui,
                                                    state,
                                                    ctx,
                                                    &theme,
                                                    card_w,
                                                    card_w,
                                                    url.as_deref(),
                                                    &card_title,
                                                    subtitle,
                                                    sel_pos.is_some(),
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

    state.moss_tab.editorial.char_picker_multi = multi_mode;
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
    if let Some(rm) = remove_multi_idx {
        if rm < selected_list.len() {
            selected_list.remove(rm);
            state.moss_tab.editorial.selected_chars = selected_list;
            state.sync_primary_char_from_selected();
        }
    } else if keep_char {
        state.moss_tab.editorial.selected_chars.clear();
        state.sync_primary_char_from_selected();
        state.moss_tab.editorial.active_picker = None;
    } else if let Some(c) = picked {
        if multi_mode {
            if let Some(pos) = selected_list.iter().position(|s| s.id == c.id) {
                selected_list.remove(pos);
            } else {
                selected_list.push(c);
            }
            state.moss_tab.editorial.selected_chars = selected_list;
            state.sync_primary_char_from_selected();
        } else if current == c.id {
            // 再次点击已选中的角色卡片 → 取消选中
            state.moss_tab.editorial.selected_chars.clear();
            state.sync_primary_char_from_selected();
        } else {
            state.moss_tab.editorial.selected_chars = vec![c];
            state.sync_primary_char_from_selected();
            state.moss_tab.editorial.active_picker = None;
        }
    } else if outcome.closed || btn_close == Some(true) {
        state.moss_tab.editorial.active_picker = None;
    }
}

const LAYOUT_PRESETS_FILE: &str = "moss_layout_presets.json";
const DEFAULT_LAYOUT_PRESETS_JSON: &str = include_str!("../../../../data/moss_layout_presets.json");

#[derive(Debug, Clone, Deserialize)]
struct LayoutPresetChar {
    caption: String,
    bbox: [f64; 4],
}

#[derive(Debug, Clone, Deserialize)]
struct LayoutPresetObject {
    caption: String,
    bbox: [f64; 4],
}

#[derive(Debug, Clone, Deserialize)]
struct LayoutPresetText {
    text: String,
    #[serde(default)]
    caption: String,
    bbox: [f64; 4],
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LayoutPreset {
    label: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    nsfw: bool,
    #[serde(default = "default_layout_aspect")]
    suggested_aspect: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    bg_caption: String,
    #[serde(default)]
    chars: Vec<LayoutPresetChar>,
    #[serde(default)]
    objects: Vec<LayoutPresetObject>,
    #[serde(default)]
    texts: Vec<LayoutPresetText>,
}

fn default_layout_aspect() -> String {
    "4:3".to_owned()
}

#[derive(Debug, Default, Deserialize)]
struct LayoutPresetFile {
    #[serde(default)]
    presets: Vec<LayoutPreset>,
}

fn parse_layout_presets(text: &str) -> Vec<LayoutPreset> {
    serde_json::from_str::<LayoutPresetFile>(text)
        .map(|file| {
            file.presets
                .into_iter()
                .filter(|p| !p.label.trim().is_empty() && !p.chars.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// 推导构图模板所属分类：优先使用 JSON 中显式指定的 `category`，否则按标签与 `nsfw` 标志自动归类。
fn layout_preset_category(p: &LayoutPreset) -> &str {
    let explicit = p.category.trim();
    if !explicit.is_empty() {
        return explicit;
    }
    if p.nsfw {
        if p.label.starts_with("男女") {
            "男女"
        } else if p.label.starts_with("女女") {
            "女女"
        } else if p.label.starts_with("男男") {
            "男男"
        } else {
            "成人向"
        }
    } else if p.label.starts_with("单人") || p.chars.len() == 1 {
        "单人"
    } else if p.label.starts_with("三人") || p.chars.len() >= 3 {
        "三人+"
    } else {
        "双人"
    }
}

/// 高潮/射精模式下把 NSFW 模板标签后缀替换为「高潮·射精」（男女）或「高潮」（女女）。
fn climax_layout_label(p: &LayoutPreset) -> String {
    let base = p.label.strip_suffix("（NSFW）").unwrap_or(&p.label);
    if p.label.starts_with("男女") {
        format!("{base}（高潮·射精）")
    } else {
        format!("{base}（高潮）")
    }
}

/// 高潮/射精模式：在模板 summary 与人物描述后追加高潮/射精描写，生成对应变体。
fn climax_layout_preset(p: &LayoutPreset) -> LayoutPreset {
    let mut out = p.clone();
    if !p.nsfw {
        return out;
    }
    let male_female = p.label.starts_with("男女");
    out.label = climax_layout_label(p);
    out.summary = format!(
        "{} 画面定格在两人达到高潮的瞬间：肌肤泛红发烫、薄汗淋漓、身体轻颤，表情失神而陶醉，气氛炙热浓烈。",
        p.summary
    );
    for (idx, ch) in out.chars.iter_mut().enumerate() {
        if male_female && idx == 0 {
            ch.caption.push_str(
                " 他腰胯紧贴深入、在她体内或体外达到高潮射精，小腹与肌肉紧绷，呼吸粗重。",
            );
        } else if male_female {
            ch.caption.push_str(
                " 她仰头弓腰在高潮中轻颤，双颊潮红，眼神失焦，双唇微张轻喘，肌肤泛着薄汗光泽。",
            );
        } else {
            ch.caption.push_str(
                " 她在高潮中弓起腰肢轻颤，双颊潮红，眼神失神迷离，双唇微张轻喘，肌肤泛着薄汗与水光。",
            );
        }
    }
    out
}

fn load_layout_presets(path: &Path) -> Vec<LayoutPreset> {
    if let Ok(text) = std::fs::read_to_string(path) {
        let parsed = parse_layout_presets(&text);
        if !parsed.is_empty() {
            return parsed;
        }
    }
    parse_layout_presets(DEFAULT_LAYOUT_PRESETS_JSON)
}

fn apply_layout_preset(preset: &LayoutPreset, chars: &[MossCharacter]) -> MossLayout {
    let slot_a = format_char_slot(chars, 0, "角色 A：请填写发色、瞳色、体型与衣着状态");
    let slot_b = format_char_slot(chars, 1, "角色 B：请填写发色、瞳色、体型与衣着状态");
    let slot_c = format_char_slot(chars, 2, "角色 C：请填写发色、瞳色、体型与衣着状态");
    let mut items = vec![MossLayoutItem {
        id: "bg_1".to_owned(),
        label: "object".to_owned(),
        caption: preset.bg_caption.clone(),
        text: String::new(),
        bbox: [0.0, 0.0, 1.0, 1.0],
    }];
    for (idx, ch) in preset.chars.iter().enumerate() {
        let caption = ch
            .caption
            .replace("{CHAR_A}", &slot_a)
            .replace("{CHAR_B}", &slot_b)
            .replace("{CHAR_C}", &slot_c);
        items.push(MossLayoutItem {
            id: format!("char_{}", idx + 1),
            label: "character".to_owned(),
            caption,
            text: String::new(),
            bbox: ch.bbox,
        });
    }
    for (idx, obj) in preset.objects.iter().enumerate() {
        items.push(MossLayoutItem {
            id: format!("fg_{}", idx + 1),
            label: "object".to_owned(),
            caption: obj.caption.clone(),
            text: String::new(),
            bbox: obj.bbox,
        });
    }
    for (idx, txt) in preset.texts.iter().enumerate() {
        items.push(MossLayoutItem {
            id: format!("txt_{}", idx + 1),
            label: "text".to_owned(),
            caption: txt.caption.clone(),
            text: txt.text.clone(),
            bbox: txt.bbox,
        });
    }
    MossLayout {
        aspect: preset.suggested_aspect.clone(),
        canvas: "single".to_owned(),
        summary: preset.summary.clone(),
        items,
        ..Default::default()
    }
}

fn format_char_slot(chars: &[MossCharacter], idx: usize, fallback: &str) -> String {
    if let Some(c) = chars.get(idx) {
        let name = if c.zh.is_empty() { &c.id } else { &c.zh };
        let work = if c.work_zh.is_empty() {
            &c.work
        } else {
            &c.work_zh
        };
        if work.is_empty() {
            format!("{name} ({})", c.id)
        } else {
            format!("来自《{work}》的 {name} ({})", c.id)
        }
    } else {
        fallback.to_owned()
    }
}

fn outfit_picker_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState) {
    const CAT_TEMPLATES: &str = "__templates__";
    const CAT_CHAR: &str = "__char__";

    let theme = cx.theme.clone();
    let manifest = state.moss_tab.editorial.manifest.clone();
    let outfits = state.moss_tab.editorial.outfits.data.clone();
    let outfits_loading = state.moss_tab.editorial.outfits.loading;
    let outfits_error = state.moss_tab.editorial.outfits.error.clone();
    let mut ed = state.moss_tab.params.editorial.clone();
    let mut q = state.moss_tab.editorial.outfit_query.clone();
    let mut cat = state.moss_tab.editorial.outfit_cat.clone();
    let mut changed = false;
    let mut close = false;
    let modal_w = (ctx.content_rect().width() - 64.0).clamp(680.0, 1020.0);
    let body_h = (ctx.content_rect().height() - 250.0).clamp(320.0, 580.0);
    let template_count = 2 + manifest
        .as_ref()
        .map(|m| m.costume_templates.len())
        .unwrap_or(0);
    let char_count = outfits.as_ref().map(|d| d.character.len()).unwrap_or(0);
    let lib_count = outfits.as_ref().map(|d| d.library.len()).unwrap_or(0);

    let (outcome, btn_close) = modal(
        ctx,
        cx,
        Id::unique("mossed-picker-outfits"),
        "选择服装（版型 / 官方服 / 单品）",
        modal_w,
        |ui, cx| {
            ui.set_width(ui.available_width());
            let inner_w = ui.available_width();
            let left_w = 188.0_f32;
            let right_w = (inner_w - left_w - 12.0).max(240.0);
            ui.allocate_ui_with_layout(
                Vec2::new(inner_w, body_h),
                Layout::left_to_right(Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    // 左侧分类侧边栏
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
                                        .id_salt("mossed-picker-outfits-sidebar")
                                        .max_height(lh)
                                        .min_scrolled_height(lh)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            ui.vertical(|ui| {
                                                ui.set_width(lw);
                                                if sidebar_row(
                                                    ui,
                                                    &theme,
                                                    lw,
                                                    "全部单品",
                                                    &lib_count.to_string(),
                                                    cat.is_empty(),
                                                ) {
                                                    cat.clear();
                                                }
                                                if sidebar_row(
                                                    ui,
                                                    &theme,
                                                    lw,
                                                    "版型模板",
                                                    &template_count.to_string(),
                                                    cat == CAT_TEMPLATES,
                                                ) {
                                                    cat = CAT_TEMPLATES.to_owned();
                                                }
                                                if char_count > 0
                                                    && sidebar_row(
                                                        ui,
                                                        &theme,
                                                        lw,
                                                        "角色官方服",
                                                        &char_count.to_string(),
                                                        cat == CAT_CHAR,
                                                    )
                                                {
                                                    cat = CAT_CHAR.to_owned();
                                                }
                                                if let Some(d) = &outfits {
                                                    if !d.categories.is_empty() {
                                                        sidebar_section_label(
                                                            ui,
                                                            &theme,
                                                            "单品分类",
                                                        );
                                                        for facet in &d.categories {
                                                            let count = d
                                                                .library
                                                                .iter()
                                                                .filter(|o| o.cat == facet.key)
                                                                .count();
                                                            let label = if facet.zh.is_empty() {
                                                                facet.key.as_str()
                                                            } else {
                                                                facet.zh.as_str()
                                                            };
                                                            if sidebar_row(
                                                                ui,
                                                                &theme,
                                                                lw,
                                                                label,
                                                                &count.to_string(),
                                                                cat == facet.key,
                                                            ) {
                                                                cat = if cat == facet.key {
                                                                    String::new()
                                                                } else {
                                                                    facet.key.clone()
                                                                };
                                                            }
                                                        }
                                                    }
                                                }
                                            });
                                        });
                                });
                        },
                    );
                    // 右侧搜索 + 卡片网格
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            let top_y = ui.cursor().top();
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let sw = (right_w - 220.0).clamp(130.0, 260.0);
                                text_input(ui, &theme, &mut q, "搜索中文 / id / 标签…", sw);
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    "清除选择",
                                    Some("X"),
                                    true,
                                )
                                .on_hover_text("重置服装为自动（跟随母题）")
                                .clicked()
                                {
                                    ed.costume = MOSS_EDITORIAL_AUTO_COSTUME.to_owned();
                                    ed.item.clear();
                                    changed = true;
                                    close = true;
                                }
                                ui.label(
                                    RichText::new("再次点击已选卡片可取消")
                                        .font(fonts::regular(11.0))
                                        .color(theme.muted()),
                                );
                            });
                            ui.add_space(6.0);
                            let header_h = (ui.cursor().top() - top_y).max(32.0);
                            let grid_h = (body_h - header_h).max(160.0);
                            let grid_w = (right_w - 6.0).max(200.0);
                            let gap = 8.0;
                            let cols =
                                (((grid_w + gap) / (200.0 + gap)).floor() as usize).clamp(1, 4);
                            let card_w =
                                ((grid_w - gap * (cols as f32 - 1.0)) / cols as f32).max(140.0);
                            let ql = q.trim().to_lowercase();
                            ScrollArea::vertical()
                                .id_salt("mossed-picker-outfits-grid")
                                .max_height(grid_h)
                                .min_scrolled_height(grid_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(grid_w);
                                    if cat == CAT_TEMPLATES {
                                        ui.scope(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                                            ui.horizontal_wrapped(|ui| {
                                                let auto_sel = ed.costume
                                                    == MOSS_EDITORIAL_AUTO_COSTUME
                                                    && ed.item.is_empty();
                                                if text_card(
                                                    ui,
                                                    &theme,
                                                    card_w,
                                                    74.0,
                                                    MOSS_EDITORIAL_AUTO_COSTUME,
                                                    "按角色推荐顺序随机挑一套。",
                                                    auto_sel,
                                                ) {
                                                    ed.costume =
                                                        MOSS_EDITORIAL_AUTO_COSTUME.to_owned();
                                                    ed.item.clear();
                                                    changed = true;
                                                    if !auto_sel {
                                                        close = true;
                                                    }
                                                }
                                                let keep_sel = ed.costume
                                                    == MOSS_EDITORIAL_KEEP_COSTUME
                                                    && ed.item.is_empty();
                                                if text_card(
                                                    ui,
                                                    &theme,
                                                    card_w,
                                                    74.0,
                                                    MOSS_EDITORIAL_KEEP_COSTUME,
                                                    "保持场景母题原本服装。",
                                                    keep_sel,
                                                ) {
                                                    if keep_sel {
                                                        ed.costume =
                                                            MOSS_EDITORIAL_AUTO_COSTUME.to_owned();
                                                    } else {
                                                        ed.costume =
                                                            MOSS_EDITORIAL_KEEP_COSTUME.to_owned();
                                                        close = true;
                                                    }
                                                    ed.item.clear();
                                                    changed = true;
                                                }
                                                if let Some(m) = &manifest {
                                                    for t in &m.costume_templates {
                                                        let title = if t.zh.is_empty() {
                                                            &t.id
                                                        } else {
                                                            &t.zh
                                                        };
                                                        if !ql.is_empty()
                                                            && !title.to_lowercase().contains(&ql)
                                                            && !t.id.to_lowercase().contains(&ql)
                                                            && !t.desc.to_lowercase().contains(&ql)
                                                        {
                                                            continue;
                                                        }
                                                        let sel = ed.costume == t.id
                                                            && ed.item.is_empty();
                                                        if text_card(
                                                            ui, &theme, card_w, 74.0, title,
                                                            &t.desc, sel,
                                                        ) {
                                                            if sel {
                                                                ed.costume =
                                                                    MOSS_EDITORIAL_AUTO_COSTUME
                                                                        .to_owned();
                                                            } else {
                                                                ed.costume = t.id.clone();
                                                                close = true;
                                                            }
                                                            ed.item.clear();
                                                            changed = true;
                                                        }
                                                    }
                                                }
                                            });
                                        });
                                    } else if cat == CAT_CHAR {
                                        if let Some(d) = &outfits {
                                            ui.scope(|ui| {
                                                ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                                                ui.horizontal_wrapped(|ui| {
                                                    for o in &d.character {
                                                        let id = format!("char:{}", o.id);
                                                        let title = if o.zh.is_empty() {
                                                            &o.id
                                                        } else {
                                                            &o.zh
                                                        };
                                                        let tags = if o.tags_zh.is_empty() {
                                                            o.tags.join(" · ")
                                                        } else {
                                                            o.tags_zh.join(" · ")
                                                        };
                                                        if !ql.is_empty()
                                                            && !title.to_lowercase().contains(&ql)
                                                            && !o.id.to_lowercase().contains(&ql)
                                                            && !tags.to_lowercase().contains(&ql)
                                                        {
                                                            continue;
                                                        }
                                                        let sel = ed.item == id;
                                                        if text_card(
                                                            ui, &theme, card_w, 74.0, title, &tags,
                                                            sel,
                                                        ) {
                                                            if sel {
                                                                ed.item.clear();
                                                            } else {
                                                                ed.item = id;
                                                                close = true;
                                                            }
                                                            changed = true;
                                                        }
                                                    }
                                                });
                                            });
                                        }
                                    } else if let Some(d) = &outfits {
                                        let filtered: Vec<_> = d
                                            .library
                                            .iter()
                                            .filter(|o| cat.is_empty() || o.cat == cat)
                                            .filter(|o| {
                                                ql.is_empty()
                                                    || o.zh.to_lowercase().contains(&ql)
                                                    || o.id.to_lowercase().contains(&ql)
                                                    || o.tags
                                                        .iter()
                                                        .any(|t| t.to_lowercase().contains(&ql))
                                                    || o.tags_zh
                                                        .iter()
                                                        .any(|t| t.to_lowercase().contains(&ql))
                                            })
                                            .collect();
                                        if filtered.is_empty() {
                                            muted_label(ui, &theme, "没有匹配的服装单品");
                                        }
                                        ui.scope(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                                            ui.horizontal_wrapped(|ui| {
                                                for o in filtered {
                                                    let id = format!("lib:{}", o.id);
                                                    let title =
                                                        if o.zh.is_empty() { &o.id } else { &o.zh };
                                                    let tags = if o.tags_zh.is_empty() {
                                                        o.tags.join(" · ")
                                                    } else {
                                                        o.tags_zh.join(" · ")
                                                    };
                                                    let sel = ed.item == id;
                                                    if text_card(
                                                        ui, &theme, card_w, 74.0, title, &tags, sel,
                                                    ) {
                                                        if sel {
                                                            ed.item.clear();
                                                        } else {
                                                            ed.item = id;
                                                            close = true;
                                                        }
                                                        changed = true;
                                                    }
                                                }
                                            });
                                        });
                                    } else if outfits_loading {
                                        muted_label(ui, &theme, "正在加载服装数据…");
                                    } else if let Some(err) = &outfits_error {
                                        ui.label(
                                            RichText::new(format!("加载失败：{err}"))
                                                .font(fonts::regular(11.5))
                                                .color(theme.warning()),
                                        );
                                    }
                                });
                        },
                    );
                },
            );
            ui.add_space(6.0);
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
    let mut clear_motif = false;
    let modal_w = (ctx.content_rect().width() - 64.0).clamp(720.0, 1120.0);
    let body_h = (ctx.content_rect().height() - 250.0).clamp(320.0, 580.0);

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
            let inner_w = ui.available_width();
            let left_w = 196.0_f32;
            let right_w = (inner_w - left_w - 12.0).max(240.0);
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

            ui.allocate_ui_with_layout(
                Vec2::new(inner_w, body_h),
                Layout::left_to_right(Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    // 左侧分类侧边栏（分类 / 画幅 / 系列）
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
                                        .id_salt("mossed-picker-motifs-sidebar")
                                        .max_height(lh)
                                        .min_scrolled_height(lh)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            ui.vertical(|ui| {
                                                ui.set_width(lw);
                                                let all_sel = branch.is_empty()
                                                    && aspect.is_empty()
                                                    && series.is_empty();
                                                if sidebar_row(
                                                    ui,
                                                    &theme,
                                                    lw,
                                                    "全部场景",
                                                    &manifest.motifs.len().to_string(),
                                                    all_sel,
                                                ) {
                                                    branch.clear();
                                                    aspect.clear();
                                                    series.clear();
                                                }
                                                let branch_counts: Vec<(&str, &str, usize)> = [
                                                    ("scene", "3D 场景"),
                                                    ("poster", "平面海报"),
                                                    ("short", "短提示词"),
                                                ]
                                                .into_iter()
                                                .map(|(k, l)| {
                                                    let cnt = manifest
                                                        .motifs
                                                        .iter()
                                                        .filter(|m| {
                                                            motif_branch_kind(&m.branch) == k
                                                        })
                                                        .count();
                                                    (k, l, cnt)
                                                })
                                                .collect();
                                                if branch_counts
                                                    .iter()
                                                    .filter(|(_, _, c)| *c > 0)
                                                    .count()
                                                    > 1
                                                {
                                                    sidebar_section_label(ui, &theme, "分类");
                                                    for (key, label, cnt) in branch_counts {
                                                        if cnt == 0 && branch != key {
                                                            continue;
                                                        }
                                                        if sidebar_row(
                                                            ui,
                                                            &theme,
                                                            lw,
                                                            label,
                                                            &cnt.to_string(),
                                                            branch == key,
                                                        ) {
                                                            branch = if branch == key {
                                                                String::new()
                                                            } else {
                                                                key.to_owned()
                                                            };
                                                        }
                                                    }
                                                }
                                                sidebar_section_label(ui, &theme, "画幅");
                                                for (key, label) in [
                                                    ("portrait", "竖屏"),
                                                    ("landscape", "横屏"),
                                                    ("square", "方屏"),
                                                ] {
                                                    let cnt = manifest
                                                        .motifs
                                                        .iter()
                                                        .filter(|m| {
                                                            (if m.aspect.trim().is_empty() {
                                                                "landscape"
                                                            } else {
                                                                m.aspect.trim()
                                                            }) == key
                                                        })
                                                        .count();
                                                    if sidebar_row(
                                                        ui,
                                                        &theme,
                                                        lw,
                                                        label,
                                                        &cnt.to_string(),
                                                        aspect == key,
                                                    ) {
                                                        aspect = if aspect == key {
                                                            String::new()
                                                        } else {
                                                            key.to_owned()
                                                        };
                                                    }
                                                }
                                                if !manifest.series.is_empty() {
                                                    sidebar_section_label(ui, &theme, "系列");
                                                    for facet in &manifest.series {
                                                        if sidebar_row(
                                                            ui,
                                                            &theme,
                                                            lw,
                                                            &facet.zh,
                                                            &facet.count.to_string(),
                                                            series == facet.key,
                                                        ) {
                                                            series = if series == facet.key {
                                                                String::new()
                                                            } else {
                                                                facet.key.clone()
                                                            };
                                                        }
                                                    }
                                                }
                                            });
                                        });
                                });
                        },
                    );
                    // 右侧搜索 + 缩略图网格
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            let top_y = ui.cursor().top();
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let sw = (right_w - 250.0).clamp(130.0, 260.0);
                                text_input(ui, &theme, &mut q, "搜索场景名 / id…", sw);
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    "清除选择",
                                    Some("X"),
                                    true,
                                )
                                .on_hover_text("取消选中当前场景")
                                .clicked()
                                {
                                    clear_motif = true;
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "共 {} 个 · 再次点击已选取消",
                                        filtered.len()
                                    ))
                                    .font(fonts::regular(11.0))
                                    .color(theme.muted()),
                                );
                            });
                            ui.add_space(6.0);
                            let header_h = (ui.cursor().top() - top_y).max(32.0);
                            let grid_h = (body_h - header_h).max(160.0);
                            let grid_w = (right_w - 6.0).max(200.0);
                            let gap = 8.0;
                            let cols =
                                (((grid_w + gap) / (144.0 + gap)).floor() as usize).clamp(2, 5);
                            let card_w =
                                ((grid_w - gap * (cols as f32 - 1.0)) / cols as f32).max(100.0);
                            ScrollArea::vertical()
                                .id_salt("mossed-picker-motifs-grid")
                                .max_height(grid_h)
                                .min_scrolled_height(grid_h)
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
                                                let subtitle =
                                                    format!("{} · {} 词", aspect_zh(asp), m.words);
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
                        },
                    );
                },
            );
            ui.add_space(6.0);
            modal_actions(ui, |ui| {
                button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked()
            })
        },
    );

    state.moss_tab.editorial.motif_query = q;
    state.moss_tab.editorial.motif_series = series;
    state.moss_tab.editorial.motif_aspect = aspect;
    state.moss_tab.editorial.motif_branch = branch;
    if clear_motif {
        state.moss_tab.params.editorial.motif = MOSS_EDITORIAL_NO_MOTIF.to_owned();
        state.moss_tab.editorial.active_picker = None;
        state.persist_moss_params();
    } else if let Some(m) = picked {
        if current == m.id {
            // 再次点击已选中的场景 → 取消选中
            state.moss_tab.params.editorial.motif = MOSS_EDITORIAL_NO_MOTIF.to_owned();
        } else {
            state.moss_tab.params.editorial.motif = m.id.clone();
            state.moss_tab.editorial.active_picker = None;
        }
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
        if current == pose.id {
            // 再次点击已选中的姿势 → 取消选中
            state.moss_tab.params.editorial.pose_id.clear();
            state.moss_tab.editorial.pose_detail = None;
            state.moss_tab.editorial.pose_preview.has_image = false;
            state.moss_tab.editorial.pose_preview.key.clear();
        } else {
            state.moss_tab.params.editorial.pose_id = pose.id.clone();
            state.moss_tab.params.editorial.enabled = true;
            state.moss_tab.editorial.pose_detail = Some(pose);
            state.moss_tab.editorial.depth_lora_attempted = false;
            state.moss_tab.editorial.depth_lora_error = None;
            state.moss_tab.editorial.pose_preview.key.clear();
            state.moss_tab.editorial.pose_preview.loading_key.clear();
            state.moss_tab.editorial.pose_preview.has_image = false;
            state.moss_tab.editorial.active_picker = None;
            if state.moss_tab.params.editorial.uses_pose_control() {
                state.ensure_moss_depth_lora(ctx, false);
            }
        }
        state.persist_moss_params();
    } else if outcome.closed || btn_close == Some(true) {
        state.moss_tab.editorial.active_picker = None;
    }
}

fn layout_role_color(theme: &xyz_ui::tokens::Theme, label: &str) -> egui::Color32 {
    match label {
        "character" => theme.accent(),
        "text" => egui::Color32::from_rgb(84, 194, 132),
        _ => egui::Color32::from_rgb(84, 160, 232),
    }
}

fn layout_role_zh(label: &str) -> &'static str {
    match label {
        "character" => "人物",
        "text" => "文字",
        _ => "物体",
    }
}

fn apply_style_combo(caption: &mut String, combo: &str) {
    let mut parts: Vec<String> = caption
        .split(['，', ',', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    for piece in combo
        .split(['，', ','])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !parts.iter().any(|p| p == piece) {
            parts.push(piece.to_owned());
        }
    }
    *caption = parts.join("，");
}

fn toggle_style_phrase(caption: &mut String, phrase: &str) {
    let mut parts: Vec<String> = caption
        .split(['，', ',', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if let Some(pos) = parts.iter().position(|p| p == phrase) {
        parts.remove(pos);
    } else {
        parts.push(phrase.to_owned());
    }
    *caption = parts.join("，");
}

fn hit_test_bbox_drag(rect: Rect, pos: egui::Pos2) -> Option<LayoutDragKind> {
    let tol = 9.0_f32;
    let expanded = rect.expand(tol);
    if !expanded.contains(pos) {
        return None;
    }
    let near_l = (pos.x - rect.left()).abs() <= tol;
    let near_r = (pos.x - rect.right()).abs() <= tol;
    let near_t = (pos.y - rect.top()).abs() <= tol;
    let near_b = (pos.y - rect.bottom()).abs() <= tol;
    match (near_l, near_r, near_t, near_b) {
        (true, _, true, _) => Some(LayoutDragKind::ResizeNW),
        (_, true, true, _) => Some(LayoutDragKind::ResizeNE),
        (true, _, _, true) => Some(LayoutDragKind::ResizeSW),
        (_, true, _, true) => Some(LayoutDragKind::ResizeSE),
        (_, _, true, _) => Some(LayoutDragKind::ResizeN),
        (_, _, _, true) => Some(LayoutDragKind::ResizeS),
        (true, _, _, _) => Some(LayoutDragKind::ResizeW),
        (_, true, _, _) => Some(LayoutDragKind::ResizeE),
        _ if rect.contains(pos) => Some(LayoutDragKind::Move),
        _ => None,
    }
}

fn layout_picker_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    state
        .moss_tab
        .editorial
        .refresh_layout_presets(&state.data_dir);
    let presets = state.moss_tab.editorial.layout_presets.clone();
    let theme = cx.theme.clone();
    let (res_w, res_h) = state.moss_tab.params.base.resolved_size();
    let base_aspect = moss_aspect_for_base(&state.moss_tab.params.base);
    let mut aspect_override = state.moss_tab.editorial.layout_aspect_override.clone();
    let (canvas_w_px, canvas_h_px, aspect) = if aspect_override.is_empty() {
        (res_w.max(64), res_h.max(64), base_aspect.to_owned())
    } else {
        let ratio = xyz_core::resolution::ratio_for_moss_aspect(&aspect_override);
        let (mp, mult) = state
            .moss_tab
            .params
            .base
            .resolution
            .as_ref()
            .map(|r| (r.megapixels, r.multiple))
            .unwrap_or((1.0, 16));
        let (w, h) = xyz_core::resolution::compute_size(ratio, mp, mult)
            .unwrap_or((res_w.max(64), res_h.max(64)));
        (w.max(64), h.max(64), aspect_override.clone())
    };
    let mut layout = state.moss_tab.editorial.layout.clone();
    let mut selected = state.moss_tab.editorial.layout_selected;
    if selected >= layout.items.len() {
        selected = layout.items.len().saturating_sub(1);
    }
    let mut drag = state.moss_tab.editorial.layout_drag;
    let mut show_bg = state.moss_tab.editorial.layout_show_bg;
    let mut text_tab = state
        .moss_tab
        .editorial
        .layout_text_tab
        .min(super::moss_text_presets::TEXT_PRESET_TABS.len() - 1);
    let mut text_query = state.moss_tab.editorial.layout_text_query.clone();
    let loading = state.moss_tab.editorial.layout_loading;
    let error = state.moss_tab.editorial.layout_error.clone();
    let mut status = state.moss_tab.editorial.layout_status.clone();
    let mut preset_cat = state.moss_tab.editorial.layout_preset_cat.clone();
    let mut climax_mode = state.moss_tab.editorial.layout_climax_mode;

    // 底图候选：优先深度预览（仅在非旁路模式），其次当前场景母题缩略图
    let bg_tex = if show_bg {
        if state.moss_tab.params.editorial.uses_pose_control()
            && state.moss_tab.editorial.pose_preview.has_image
        {
            state
                .textures
                .get(&state.moss_tab.editorial.pose_preview.texture_key)
                .map(|t| t.id())
        } else if !state.moss_tab.params.editorial.motif_is_empty() {
            state
                .moss_tab
                .editorial
                .manifest
                .as_ref()
                .and_then(|m| m.motif(&state.moss_tab.params.editorial.motif))
                .and_then(|m| moss_thumb_url(&m.thumb))
                .and_then(|url| {
                    state.ensure_image(ctx, &url);
                    state.textures.get(&url).map(|t| t.id())
                })
        } else {
            None
        }
    } else {
        None
    };

    let mut do_fetch = false;
    let mut do_import = false;
    let mut do_save_tpl = false;
    let mut do_apply_json = false;
    let mut do_apply_plain = false;
    let mut do_close = false;
    let mut preset_pick: Option<usize> = None;
    let modal_w = (ctx.content_rect().width() - 56.0).clamp(860.0, 1180.0);
    let body_h = (ctx.content_rect().height() - 230.0).clamp(380.0, 620.0);

    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("mossed-picker-layout"),
        "画框布局编辑器（独立编译 MOSS 原生 JSON）",
        modal_w,
        |ui, cx| {
            ui.set_width(ui.available_width());
            let inner_w = ui.available_width();
            let stage_col_w = (inner_w * 0.44).clamp(300.0, 480.0);
            let right_w = (inner_w - stage_col_w - 14.0).max(320.0);
            ui.allocate_ui_with_layout(
                Vec2::new(inner_w, body_h),
                Layout::left_to_right(Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    // 左列：可视化拖拽画布
                    ui.allocate_ui_with_layout(
                        Vec2::new(stage_col_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            let (outer_rect, _) = ui.allocate_exact_size(
                                Vec2::new(stage_col_w, body_h),
                                Sense::hover(),
                            );
                            rounded_rect(
                                ui.painter(),
                                outer_rect,
                                8,
                                theme.surface(),
                                Some(Stroke::new(1.0, theme.border())),
                            );
                            let avail = outer_rect.size() - Vec2::splat(20.0);
                            let ratio = (canvas_w_px as f32 / canvas_h_px as f32).clamp(0.3, 3.0);
                            let (sw, sh) = if avail.x / avail.y > ratio {
                                (avail.y * ratio, avail.y)
                            } else {
                                (avail.x, avail.x / ratio)
                            };
                            let stage_rect = Rect::from_center_size(
                                outer_rect.center(),
                                Vec2::new(sw.max(120.0), sh.max(120.0)),
                            );
                            rounded_rect(
                                ui.painter(),
                                stage_rect,
                                4,
                                egui::Color32::from_rgb(24, 24, 28),
                                Some(Stroke::new(1.2, theme.border())),
                            );
                            if let Some(tex_id) = bg_tex {
                                rounded_image(
                                    ui.painter(),
                                    tex_id,
                                    stage_rect,
                                    egui::CornerRadius::same(4),
                                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                    egui::Color32::from_rgba_unmultiplied(255, 255, 255, 92),
                                );
                            }
                            // 三分线辅助网
                            let grid_col = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 28);
                            for t in [1.0 / 3.0, 2.0 / 3.0] {
                                let x = egui::lerp(stage_rect.left()..=stage_rect.right(), t);
                                let y = egui::lerp(stage_rect.top()..=stage_rect.bottom(), t);
                                ui.painter().line_segment(
                                    [
                                        egui::pos2(x, stage_rect.top()),
                                        egui::pos2(x, stage_rect.bottom()),
                                    ],
                                    Stroke::new(1.0, grid_col),
                                );
                                ui.painter().line_segment(
                                    [
                                        egui::pos2(stage_rect.left(), y),
                                        egui::pos2(stage_rect.right(), y),
                                    ],
                                    Stroke::new(1.0, grid_col),
                                );
                            }

                            // 交互命中（点选、拖拽移动、8 向边角自由缩放）
                            let resp = ui.interact(
                                stage_rect,
                                Id::unique("mossed-layout-stage"),
                                Sense::click_and_drag(),
                            );
                            let bbox_rect = |bbox: [f64; 4]| {
                                Rect::from_min_max(
                                    egui::pos2(
                                        stage_rect.left() + bbox[1] as f32 * stage_rect.width(),
                                        stage_rect.top() + bbox[0] as f32 * stage_rect.height(),
                                    ),
                                    egui::pos2(
                                        stage_rect.left() + bbox[3] as f32 * stage_rect.width(),
                                        stage_rect.top() + bbox[2] as f32 * stage_rect.height(),
                                    ),
                                )
                            };
                            if let Some(pos) = resp.hover_pos().or_else(|| resp.interact_pointer_pos()) {
                                let hover_kind = drag.map(|d| d.kind).or_else(|| {
                                    layout
                                        .items
                                        .get(selected)
                                        .and_then(|item| hit_test_bbox_drag(bbox_rect(item.bbox), pos))
                                });
                                let cursor = match hover_kind {
                                    Some(LayoutDragKind::ResizeNW | LayoutDragKind::ResizeSE) => {
                                        Some(egui::CursorIcon::ResizeNwSe)
                                    }
                                    Some(LayoutDragKind::ResizeNE | LayoutDragKind::ResizeSW) => {
                                        Some(egui::CursorIcon::ResizeNeSw)
                                    }
                                    Some(LayoutDragKind::ResizeN | LayoutDragKind::ResizeS) => {
                                        Some(egui::CursorIcon::ResizeVertical)
                                    }
                                    Some(LayoutDragKind::ResizeW | LayoutDragKind::ResizeE) => {
                                        Some(egui::CursorIcon::ResizeHorizontal)
                                    }
                                    Some(LayoutDragKind::Move) if drag.is_some() => {
                                        Some(egui::CursorIcon::Grabbing)
                                    }
                                    Some(LayoutDragKind::Move) => Some(egui::CursorIcon::Grab),
                                    None => None,
                                };
                                if let Some(icon) = cursor {
                                    ctx.set_cursor_icon(icon);
                                }
                            }
                            if resp.clicked() || resp.drag_started() {
                                if let Some(pos) = resp.interact_pointer_pos() {
                                    // 优先命中当前选中框的 8 向边角手柄
                                    let mut hit_drag: Option<MossLayoutDrag> = None;
                                    if let Some(item) = layout.items.get(selected) {
                                        if let Some(kind) =
                                            hit_test_bbox_drag(bbox_rect(item.bbox), pos)
                                        {
                                            if kind != LayoutDragKind::Move {
                                                hit_drag = Some(MossLayoutDrag {
                                                    index: selected,
                                                    kind,
                                                    start_pos: pos,
                                                    orig_bbox: item.bbox,
                                                });
                                            }
                                        }
                                    }
                                    if hit_drag.is_none() {
                                        // 反向遍历优先选面积较小的上层框
                                        let mut candidates: Vec<(usize, f64)> = layout
                                            .items
                                            .iter()
                                            .enumerate()
                                            .filter(|(_, item)| bbox_rect(item.bbox).contains(pos))
                                            .map(|(i, item)| {
                                                let area = (item.bbox[2] - item.bbox[0]).abs()
                                                    * (item.bbox[3] - item.bbox[1]).abs();
                                                (i, area)
                                            })
                                            .collect();
                                        candidates.sort_by(|a, b| a.1.total_cmp(&b.1));
                                        if let Some((idx, _)) = candidates.first() {
                                            selected = *idx;
                                            hit_drag = Some(MossLayoutDrag {
                                                index: *idx,
                                                kind: LayoutDragKind::Move,
                                                start_pos: pos,
                                                orig_bbox: layout.items[*idx].bbox,
                                            });
                                        }
                                    }
                                    if resp.drag_started() {
                                        drag = hit_drag;
                                    }
                                }
                            }
                            if resp.dragged() {
                                if let (Some(d), Some(pos)) = (drag, resp.interact_pointer_pos()) {
                                    if let Some(item) = layout.items.get_mut(d.index) {
                                        let dx = ((pos.x - d.start_pos.x) / stage_rect.width())
                                            as f64;
                                        let dy = ((pos.y - d.start_pos.y) / stage_rect.height())
                                            as f64;
                                        let [y1, x1, y2, x2] = d.orig_bbox;
                                        let min_sz = 0.05;
                                        match d.kind {
                                            LayoutDragKind::Move => {
                                                let bh = (y2 - y1).clamp(min_sz, 1.0);
                                                let bw = (x2 - x1).clamp(min_sz, 1.0);
                                                let ny1 = (y1 + dy).clamp(0.0, 1.0 - bh);
                                                let nx1 = (x1 + dx).clamp(0.0, 1.0 - bw);
                                                item.bbox = [ny1, nx1, ny1 + bh, nx1 + bw];
                                            }
                                            LayoutDragKind::ResizeN => {
                                                item.bbox[0] = (y1 + dy).clamp(0.0, y2 - min_sz);
                                            }
                                            LayoutDragKind::ResizeS => {
                                                item.bbox[2] = (y2 + dy).clamp(y1 + min_sz, 1.0);
                                            }
                                            LayoutDragKind::ResizeW => {
                                                item.bbox[1] = (x1 + dx).clamp(0.0, x2 - min_sz);
                                            }
                                            LayoutDragKind::ResizeE => {
                                                item.bbox[3] = (x2 + dx).clamp(x1 + min_sz, 1.0);
                                            }
                                            LayoutDragKind::ResizeNW => {
                                                item.bbox[0] = (y1 + dy).clamp(0.0, y2 - min_sz);
                                                item.bbox[1] = (x1 + dx).clamp(0.0, x2 - min_sz);
                                            }
                                            LayoutDragKind::ResizeNE => {
                                                item.bbox[0] = (y1 + dy).clamp(0.0, y2 - min_sz);
                                                item.bbox[3] = (x2 + dx).clamp(x1 + min_sz, 1.0);
                                            }
                                            LayoutDragKind::ResizeSW => {
                                                item.bbox[2] = (y2 + dy).clamp(y1 + min_sz, 1.0);
                                                item.bbox[1] = (x1 + dx).clamp(0.0, x2 - min_sz);
                                            }
                                            LayoutDragKind::ResizeSE => {
                                                item.bbox[2] = (y2 + dy).clamp(y1 + min_sz, 1.0);
                                                item.bbox[3] = (x2 + dx).clamp(x1 + min_sz, 1.0);
                                            }
                                        }
                                    }
                                }
                            }
                            if resp.drag_stopped() {
                                drag = None;
                            }

                            // 绘制所有画框（未选中的先画，选中的最后画在最上层）
                            let mut draw_order: Vec<usize> = (0..layout.items.len()).collect();
                            draw_order.sort_by_key(|i| usize::from(*i == selected));
                            for i in draw_order {
                                let item = &layout.items[i];
                                let is_sel = i == selected;
                                let color = layout_role_color(&theme, &item.label);
                                let rect = Rect::from_min_max(
                                    egui::pos2(
                                        stage_rect.left()
                                            + item.bbox[1] as f32 * stage_rect.width(),
                                        stage_rect.top()
                                            + item.bbox[0] as f32 * stage_rect.height(),
                                    ),
                                    egui::pos2(
                                        stage_rect.left()
                                            + item.bbox[3] as f32 * stage_rect.width(),
                                        stage_rect.top()
                                            + item.bbox[2] as f32 * stage_rect.height(),
                                    ),
                                );
                                let fill = egui::Color32::from_rgba_unmultiplied(
                                    color.r(),
                                    color.g(),
                                    color.b(),
                                    if is_sel { 44 } else { 20 },
                                );
                                ui.painter().rect(
                                    rect,
                                    3.0,
                                    fill,
                                    Stroke::new(if is_sel { 2.2 } else { 1.2 }, color),
                                    egui::StrokeKind::Inside,
                                );
                                let badge_text = format!("#{} {}", i + 1, layout_role_zh(&item.label));
                                let badge_rect = Rect::from_min_size(
                                    rect.left_top() + Vec2::new(2.0, 2.0),
                                    Vec2::new(56.0, 18.0),
                                );
                                ui.painter().rect_filled(badge_rect, 3.0, color);
                                ui.painter().text(
                                    badge_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    badge_text,
                                    fonts::bold(10.0),
                                    egui::Color32::BLACK,
                                );
                                let preview_text = if item.label == "text"
                                    && !item.text.trim().is_empty()
                                {
                                    item.text.as_str()
                                } else {
                                    item.caption.as_str()
                                };
                                if !preview_text.trim().is_empty() && rect.height() > 36.0 {
                                    let text_rect = Rect::from_min_max(
                                        rect.left_top() + Vec2::new(5.0, 23.0),
                                        rect.right_bottom() - Vec2::new(5.0, 14.0),
                                    );
                                    if text_rect.width() > 20.0 && text_rect.height() > 14.0 {
                                        let galley = ui.painter().layout(
                                            preview_text.to_owned(),
                                            fonts::regular(10.5),
                                            egui::Color32::from_white_alpha(230),
                                            text_rect.width(),
                                        );
                                        ui.painter().with_clip_rect(text_rect).galley(
                                            text_rect.left_top(),
                                            galley,
                                            egui::Color32::WHITE,
                                        );
                                    }
                                }
                                if is_sel {
                                    for corner in [
                                        rect.left_top(),
                                        rect.right_top(),
                                        rect.left_bottom(),
                                        rect.right_bottom(),
                                    ] {
                                        let handle = Rect::from_center_size(corner, Vec2::splat(9.0));
                                        ui.painter().rect_filled(handle, 2.0, color);
                                    }
                                }
                            }
                            ui.painter().text(
                                egui::pos2(outer_rect.center().x, outer_rect.bottom() - 8.0),
                                egui::Align2::CENTER_BOTTOM,
                                format!("{canvas_w_px}×{canvas_h_px} ({aspect}) · 拖拽移动 / 右下角缩放"),
                                fonts::regular(10.0),
                                theme.muted(),
                            );
                        },
                    );

                    // 右列：属性编辑
                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ScrollArea::vertical()
                                .id_salt("mossed-layout-editor-scroll")
                                .max_height(body_h)
                                .min_scrolled_height(body_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width((right_w - 8.0).max(260.0));
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                            if button_sized(
                                                ui,
                                                cx,
                                                ButtonKind::Secondary,
                                                ButtonSize::Sm,
                                                if loading {
                                                    "融合中…"
                                                } else {
                                                    "从当前素材融合"
                                                },
                                                Some("Sparkles"),
                                                !loading,
                                            )
                                            .on_hover_text(
                                                "一次性从插件读取当前角色/服装/场景/姿势的初始框作为模板，之后完全独立编辑",
                                            )
                                            .clicked()
                                            {
                                                do_fetch = true;
                                            }
                                            if button_sized(
                                                ui,
                                                cx,
                                                ButtonKind::Secondary,
                                                ButtonSize::Sm,
                                                "从输入框导入 JSON",
                                                None,
                                                true,
                                            )
                                            .clicked()
                                            {
                                                do_import = true;
                                            }
                                            if button_sized(
                                                ui,
                                                cx,
                                                ButtonKind::Secondary,
                                                ButtonSize::Sm,
                                                "清空画布",
                                                None,
                                                !layout.items.is_empty(),
                                            )
                                            .clicked()
                                            {
                                                layout.items.clear();
                                                selected = 0;
                                                status = "已清空所有画框".to_owned();
                                            }
                                            checkbox_field(ui, &theme, &mut show_bg, "底图", 64.0);
                                            let aspect_opts: Vec<(String, String)> = vec![
                                                (
                                                    String::new(),
                                                    format!("跟随 Moss ({base_aspect})"),
                                                ),
                                                ("9:16".to_owned(), "画布 9:16".to_owned()),
                                                ("2:3".to_owned(), "画布 2:3".to_owned()),
                                                ("3:4".to_owned(), "画布 3:4".to_owned()),
                                                ("1:1".to_owned(), "画布 1:1".to_owned()),
                                                ("4:3".to_owned(), "画布 4:3".to_owned()),
                                                ("3:2".to_owned(), "画布 3:2".to_owned()),
                                                ("16:9".to_owned(), "画布 16:9".to_owned()),
                                                ("21:9".to_owned(), "画布 21:9".to_owned()),
                                            ];
                                            combo_labeled(
                                                ui,
                                                &theme,
                                                "mossed-layout-aspect",
                                                &mut aspect_override,
                                                &aspect_opts,
                                                124.0,
                                            );
                                        });
                                        if let Some(err) = &error {
                                            ui.label(
                                                RichText::new(err)
                                                    .font(fonts::regular(11.0))
                                                    .color(theme.warning()),
                                            );
                                        } else if !status.is_empty() {
                                            muted_label(ui, &theme, &status);
                                        }
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new("全局画面描述（summary）")
                                                .font(fonts::bold(11.5))
                                                .color(theme.text()),
                                        );
                                        ui.add(
                                            egui::TextEdit::multiline(&mut layout.summary)
                                                .desired_rows(3)
                                                .desired_width(ui.available_width())
                                                .hint_text("整体画风、光影、氛围描述…"),
                                        );
                                        ui.add_space(8.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                            if button_sized(
                                                ui,
                                                cx,
                                                ButtonKind::Secondary,
                                                ButtonSize::Sm,
                                                "+ 人物框",
                                                None,
                                                true,
                                            )
                                            .clicked()
                                            {
                                                let n = layout.items.len() + 1;
                                                layout.items.push(MossLayoutItem {
                                                    id: format!("char_{n}"),
                                                    label: "character".to_owned(),
                                                    caption: String::new(),
                                                    text: String::new(),
                                                    bbox: [0.15, 0.25, 0.90, 0.75],
                                                });
                                                selected = layout.items.len() - 1;
                                            }
                                            if button_sized(
                                                ui,
                                                cx,
                                                ButtonKind::Secondary,
                                                ButtonSize::Sm,
                                                "+ 物体框",
                                                None,
                                                true,
                                            )
                                            .clicked()
                                            {
                                                let n = layout.items.len() + 1;
                                                layout.items.push(MossLayoutItem {
                                                    id: format!("obj_{n}"),
                                                    label: "object".to_owned(),
                                                    caption: String::new(),
                                                    text: String::new(),
                                                    bbox: [0.25, 0.20, 0.75, 0.80],
                                                });
                                                selected = layout.items.len() - 1;
                                            }
                                            if button_sized(
                                                ui,
                                                cx,
                                                ButtonKind::Secondary,
                                                ButtonSize::Sm,
                                                "+ 文字框",
                                                None,
                                                true,
                                            )
                                            .clicked()
                                            {
                                                let n = layout.items.len() + 1;
                                                layout.items.push(MossLayoutItem {
                                                    id: format!("txt_{n}"),
                                                    label: "text".to_owned(),
                                                    caption: "画面标题文字".to_owned(),
                                                    text: String::new(),
                                                    bbox: [0.06, 0.15, 0.18, 0.85],
                                                });
                                                selected = layout.items.len() - 1;
                                            }
                                            if !layout.items.is_empty()
                                                && button_sized(
                                                    ui,
                                                    cx,
                                                    ButtonKind::Secondary,
                                                    ButtonSize::Sm,
                                                    "删除选中",
                                                    Some("Trash2"),
                                                    true,
                                                )
                                                .clicked()
                                            {
                                                layout.items.remove(selected);
                                                selected =
                                                    selected.min(layout.items.len().saturating_sub(1));
                                            }
                                        });
                                        ui.add_space(10.0);
                                        if !presets.is_empty() {
                                            // 按固定顺序收集出现过的分类 + 各分类数量（支持 JSON 自定义 category）
                                            let mut cats: Vec<(String, usize)> = Vec::new();
                                            for p in &presets {
                                                let cat = layout_preset_category(p);
                                                if let Some((_, cnt)) =
                                                    cats.iter_mut().find(|(k, _)| k == cat)
                                                {
                                                    *cnt += 1;
                                                } else {
                                                    cats.push((cat.to_owned(), 1));
                                                }
                                            }
                                            const ALL_KEY: &str = "__all__";
                                            const REGULAR_KEY: &str = "常规";
                                            let regular_cnt = presets
                                                .iter()
                                                .filter(|p| !p.nsfw && p.category.trim().is_empty())
                                                .count();
                                            // 默认选「常规」（若不存在常规项则选首个分类）
                                            let valid_cat = preset_cat == ALL_KEY
                                                || (preset_cat == REGULAR_KEY && regular_cnt > 0)
                                                || cats.iter().any(|(k, _)| k == &preset_cat);
                                            if !valid_cat {
                                                preset_cat = if regular_cnt > 0 {
                                                    REGULAR_KEY.to_owned()
                                                } else {
                                                    cats.first()
                                                        .map(|(k, _)| k.clone())
                                                        .unwrap_or_else(|| ALL_KEY.to_owned())
                                                };
                                            }
                                            card_frame(&theme)
                                                .inner_margin(egui::Margin::symmetric(10, 8))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new("构图模板")
                                                                .font(fonts::bold(11.5))
                                                                .color(theme.text()),
                                                        )
                                                        .on_hover_text(
                                                            "模板来自 data/moss_layout_presets.json，支持可选 \"category\" 字段自定义分类；「高潮 / 射精」开启后 NSFW 模板切换为高潮·射精版本（男女）或高潮版本（女女）",
                                                        );
                                                        ui.with_layout(
                                                            Layout::right_to_left(Align::Center),
                                                            |ui| {
                                                                if chip_button(
                                                                    ui,
                                                                    cx,
                                                                    "高潮 / 射精",
                                                                    climax_mode,
                                                                ) {
                                                                    climax_mode = !climax_mode;
                                                                }
                                                            },
                                                        );
                                                    });
                                                    ui.add_space(6.0);
                                                    ui.horizontal_wrapped(|ui| {
                                                        ui.spacing_mut().item_spacing =
                                                            Vec2::new(6.0, 5.0);
                                                        ui.label(
                                                            RichText::new("分类")
                                                                .font(fonts::bold(10.5))
                                                                .color(theme.muted()),
                                                        );
                                                        if regular_cnt > 0
                                                            && chip_button(
                                                                ui,
                                                                cx,
                                                                &format!("常规 ({regular_cnt})"),
                                                                preset_cat == REGULAR_KEY,
                                                            )
                                                        {
                                                            preset_cat = REGULAR_KEY.to_owned();
                                                        }
                                                        for (cat, cnt) in &cats {
                                                            if chip_button(
                                                                ui,
                                                                cx,
                                                                &format!("{cat} ({cnt})"),
                                                                preset_cat == *cat,
                                                            ) {
                                                                preset_cat = cat.clone();
                                                            }
                                                        }
                                                        if chip_button(
                                                            ui,
                                                            cx,
                                                            &format!("全部 ({})", presets.len()),
                                                            preset_cat == ALL_KEY,
                                                        ) {
                                                            preset_cat = ALL_KEY.to_owned();
                                                        }
                                                    });
                                                    ui.add_space(6.0);
                                                    ui.separator();
                                                    ui.add_space(6.0);
                                                    let visible: Vec<(usize, &LayoutPreset)> =
                                                        presets
                                                            .iter()
                                                            .enumerate()
                                                            .filter(|(_, p)| {
                                                                match preset_cat.as_str() {
                                                                    ALL_KEY => true,
                                                                    REGULAR_KEY => {
                                                                        !p.nsfw
                                                                            && p.category
                                                                                .trim()
                                                                                .is_empty()
                                                                    }
                                                                    other => {
                                                                        layout_preset_category(p)
                                                                            == other
                                                                    }
                                                                }
                                                            })
                                                            .collect();
                                                    ui.horizontal_wrapped(|ui| {
                                                        ui.spacing_mut().item_spacing =
                                                            Vec2::new(6.0, 6.0);
                                                        ui.label(
                                                            RichText::new("模板")
                                                                .font(fonts::bold(10.5))
                                                                .color(theme.muted()),
                                                        );
                                                        for (idx, p) in visible {
                                                            let climax = climax_mode && p.nsfw;
                                                            let display_label = if climax {
                                                                climax_layout_label(p)
                                                            } else {
                                                                p.label.clone()
                                                            };
                                                            let hover = if climax {
                                                                format!(
                                                                    "套用成人向「{}」高潮 / 射精版（推荐画幅 {}，自动填入已选角色；请确认角色均为成年人）",
                                                                    p.label, p.suggested_aspect
                                                                )
                                                            } else if p.nsfw {
                                                                format!(
                                                                    "套用成人向「{}」（推荐画幅 {}，自动填入已选角色；请确认角色均为成年人）",
                                                                    p.label, p.suggested_aspect
                                                                )
                                                            } else {
                                                                format!(
                                                                    "套用「{}」（推荐画幅 {}，自动填入已选角色）",
                                                                    p.label, p.suggested_aspect
                                                                )
                                                            };
                                                            if button_sized(
                                                                ui,
                                                                cx,
                                                                ButtonKind::Secondary,
                                                                ButtonSize::Sm,
                                                                &display_label,
                                                                None,
                                                                true,
                                                            )
                                                            .on_hover_text(hover)
                                                            .clicked()
                                                            {
                                                                preset_pick = Some(idx);
                                                            }
                                                        }
                                                    });
                                                });
                                        }
                                        ui.add_space(12.0);
                                        if !layout.items.is_empty() {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                                                ui.label(
                                                    RichText::new("当前画框")
                                                        .font(fonts::bold(11.0))
                                                        .color(theme.text()),
                                                );
                                                for i in 0..layout.items.len() {
                                                    let label = format!(
                                                        "#{} {}",
                                                        i + 1,
                                                        layout_role_zh(&layout.items[i].label)
                                                    );
                                                    if chip_button(ui, cx, &label, i == selected) {
                                                        selected = i;
                                                    }
                                                }
                                            });
                                        }
                                        ui.add_space(10.0);
                                        if let Some(item) = layout.items.get_mut(selected) {
                                            card_frame(&theme).show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "编辑画框 #{}",
                                                            selected + 1
                                                        ))
                                                        .font(fonts::bold(12.0))
                                                        .color(theme.text()),
                                                    );
                                                    for (key, zh) in [
                                                        ("character", "人物"),
                                                        ("object", "物体/背景"),
                                                        ("text", "文字"),
                                                    ] {
                                                        if chip_button(
                                                            ui,
                                                            cx,
                                                            zh,
                                                            item.label == key,
                                                        ) {
                                                            item.label = key.to_owned();
                                                        }
                                                    }
                                                    if button_sized(
                                                        ui,
                                                        cx,
                                                        ButtonKind::Secondary,
                                                        ButtonSize::Sm,
                                                        "铺满画布",
                                                        None,
                                                        true,
                                                    )
                                                    .on_hover_text("将当前选中框拉满整个画布 [0, 0, 100, 100]")
                                                    .clicked()
                                                    {
                                                        item.bbox = [0.0, 0.0, 1.0, 1.0];
                                                    }
                                                    if button_sized(
                                                        ui,
                                                        cx,
                                                        ButtonKind::Secondary,
                                                        ButtonSize::Sm,
                                                        "居中",
                                                        None,
                                                        true,
                                                    )
                                                    .on_hover_text("将当前选中框重置到画布中央")
                                                    .clicked()
                                                    {
                                                        item.bbox = [0.12, 0.22, 0.94, 0.78];
                                                    }
                                                });
                                                if item.label == "text" {
                                                    ui.add_space(4.0);
                                                    ui.label(
                                                        RichText::new("文字内容（text）")
                                                            .font(fonts::regular(11.0))
                                                            .color(theme.muted()),
                                                    );
                                                    text_input(
                                                        ui,
                                                        &theme,
                                                        &mut item.text,
                                                        "输入要渲染在图中的文字…",
                                                        ui.available_width(),
                                                    );
                                                    ui.add_space(5.0);
                                                    let tabs = &super::moss_text_presets::TEXT_PRESET_TABS;
                                                    let total_presets =
                                                        super::moss_text_presets::TOTAL_TEXT_PRESETS;
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = 4.0;
                                                        let sw =
                                                            (ui.available_width() - 36.0).max(120.0);
                                                        text_input(
                                                            ui,
                                                            &theme,
                                                            &mut text_query,
                                                            &format!(
                                                                "搜索全部 {total_presets} 项风格（金属/玻璃/敦煌/霓虹…）"
                                                            ),
                                                            sw,
                                                        );
                                                        if !text_query.is_empty()
                                                            && button_sized(
                                                                ui,
                                                                cx,
                                                                ButtonKind::Secondary,
                                                                ButtonSize::Sm,
                                                                "×",
                                                                None,
                                                                true,
                                                            )
                                                            .on_hover_text("清空搜索")
                                                            .clicked()
                                                        {
                                                            text_query.clear();
                                                        }
                                                    });
                                                    let tq = text_query.trim().to_lowercase();
                                                    if tq.is_empty() {
                                                        ui.add_space(4.0);
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.spacing_mut().item_spacing =
                                                                Vec2::new(4.0, 3.0);
                                                            for (idx, tab) in tabs.iter().enumerate()
                                                            {
                                                                let active_cnt = if !tab.is_combo {
                                                                    tab.items
                                                                        .iter()
                                                                        .filter(|(_, p)| {
                                                                            item.caption
                                                                                .split([
                                                                                    '，', ',', '\n',
                                                                                ])
                                                                                .any(|s| {
                                                                                    s.trim() == *p
                                                                                })
                                                                        })
                                                                        .count()
                                                                } else {
                                                                    0
                                                                };
                                                                let label = if active_cnt > 0 {
                                                                    format!(
                                                                        "{} ({active_cnt})",
                                                                        tab.title
                                                                    )
                                                                } else {
                                                                    tab.title.to_owned()
                                                                };
                                                                if chip_button(
                                                                    ui,
                                                                    cx,
                                                                    &label,
                                                                    text_tab == idx,
                                                                ) {
                                                                    text_tab = idx;
                                                                }
                                                            }
                                                        });
                                                        ui.add_space(3.0);
                                                        let cur_tab = &tabs[text_tab];
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.spacing_mut().item_spacing =
                                                                Vec2::new(4.0, 3.0);
                                                            for (short, phrase) in cur_tab.items {
                                                                let active = if cur_tab.is_combo {
                                                                    false
                                                                } else {
                                                                    item.caption
                                                                        .split(['，', ',', '\n'])
                                                                        .any(|p| p.trim() == *phrase)
                                                                };
                                                                let resp = button_sized(
                                                                    ui,
                                                                    cx,
                                                                    if active {
                                                                        ButtonKind::Primary
                                                                    } else {
                                                                        ButtonKind::Secondary
                                                                    },
                                                                    ButtonSize::Sm,
                                                                    short,
                                                                    None,
                                                                    true,
                                                                )
                                                                .on_hover_text(*phrase);
                                                                if resp.clicked() {
                                                                    if cur_tab.is_combo {
                                                                        apply_style_combo(
                                                                            &mut item.caption,
                                                                            phrase,
                                                                        );
                                                                    } else {
                                                                        toggle_style_phrase(
                                                                            &mut item.caption,
                                                                            phrase,
                                                                        );
                                                                    }
                                                                }
                                                            }
                                                        });
                                                    } else {
                                                        ui.add_space(4.0);
                                                        let mut hits = 0usize;
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.spacing_mut().item_spacing =
                                                                Vec2::new(4.0, 3.0);
                                                            for tab in tabs {
                                                                for (short, phrase) in tab.items {
                                                                    if !short
                                                                        .to_lowercase()
                                                                        .contains(&tq)
                                                                        && !phrase
                                                                            .to_lowercase()
                                                                            .contains(&tq)
                                                                        && !tab
                                                                            .title
                                                                            .to_lowercase()
                                                                            .contains(&tq)
                                                                    {
                                                                        continue;
                                                                    }
                                                                    hits += 1;
                                                                    let active = if tab.is_combo {
                                                                        false
                                                                    } else {
                                                                        item.caption
                                                                            .split([
                                                                                '，', ',', '\n',
                                                                            ])
                                                                            .any(|p| {
                                                                                p.trim() == *phrase
                                                                            })
                                                                    };
                                                                    let btn_label = if tab.is_combo {
                                                                        format!("组合·{short}")
                                                                    } else {
                                                                        (*short).to_owned()
                                                                    };
                                                                    let resp = button_sized(
                                                                        ui,
                                                                        cx,
                                                                        if active {
                                                                            ButtonKind::Primary
                                                                        } else {
                                                                            ButtonKind::Secondary
                                                                        },
                                                                        ButtonSize::Sm,
                                                                        &btn_label,
                                                                        None,
                                                                        true,
                                                                    )
                                                                    .on_hover_text(format!(
                                                                        "[{}] {phrase}",
                                                                        tab.title
                                                                    ));
                                                                    if resp.clicked() {
                                                                        if tab.is_combo {
                                                                            apply_style_combo(
                                                                                &mut item.caption,
                                                                                phrase,
                                                                            );
                                                                        } else {
                                                                            toggle_style_phrase(
                                                                                &mut item.caption,
                                                                                phrase,
                                                                            );
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        });
                                                        if hits == 0 {
                                                            muted_label(
                                                                ui,
                                                                &theme,
                                                                "没有匹配的预设词",
                                                            );
                                                        }
                                                    }
                                                    muted_label(
                                                        ui,
                                                        &theme,
                                                        &format!(
                                                            "共 {total_presets} 项预设（悬停看完整词，支持跨分类搜索）；MOSS JSON 无独立字体字段，精准 TTF 字体请用左侧「文字特效」。"
                                                        ),
                                                    );
                                                }
                                                ui.add_space(4.0);
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new("区域描述（caption）")
                                                            .font(fonts::regular(11.0))
                                                            .color(theme.muted()),
                                                    );
                                                    if !item.caption.is_empty()
                                                        && button_sized(
                                                            ui,
                                                            cx,
                                                            ButtonKind::Secondary,
                                                            ButtonSize::Sm,
                                                            "清空描述",
                                                            None,
                                                            true,
                                                        )
                                                        .clicked()
                                                    {
                                                        item.caption.clear();
                                                    }
                                                });
                                                ui.add(
                                                    egui::TextEdit::multiline(&mut item.caption)
                                                        .desired_rows(5)
                                                        .desired_width(ui.available_width())
                                                        .hint_text("描述该框内的角色/服装/动作或物体细节…"),
                                                );
                                                ui.add_space(6.0);
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.spacing_mut().item_spacing =
                                                        Vec2::new(8.0, 4.0);
                                                    let mut y1 = (item.bbox[0] * 100.0) as f32;
                                                    let mut x1 = (item.bbox[1] * 100.0) as f32;
                                                    let mut y2 = (item.bbox[2] * 100.0) as f32;
                                                    let mut x2 = (item.bbox[3] * 100.0) as f32;
                                                    ui.label(RichText::new("上%").size(11.0));
                                                    let c1 = ui
                                                        .add(
                                                            egui::DragValue::new(&mut y1)
                                                                .range(0.0..=100.0)
                                                                .speed(0.5),
                                                        )
                                                        .changed();
                                                    ui.label(RichText::new("左%").size(11.0));
                                                    let c2 = ui
                                                        .add(
                                                            egui::DragValue::new(&mut x1)
                                                                .range(0.0..=100.0)
                                                                .speed(0.5),
                                                        )
                                                        .changed();
                                                    ui.label(RichText::new("下%").size(11.0));
                                                    let c3 = ui
                                                        .add(
                                                            egui::DragValue::new(&mut y2)
                                                                .range(0.0..=100.0)
                                                                .speed(0.5),
                                                        )
                                                        .changed();
                                                    ui.label(RichText::new("右%").size(11.0));
                                                    let c4 = ui
                                                        .add(
                                                            egui::DragValue::new(&mut x2)
                                                                .range(0.0..=100.0)
                                                                .speed(0.5),
                                                        )
                                                        .changed();
                                                    if c1 || c2 || c3 || c4 {
                                                        item.bbox = [
                                                            (y1 / 100.0).clamp(0.0, 1.0) as f64,
                                                            (x1 / 100.0).clamp(0.0, 1.0) as f64,
                                                            (y2 / 100.0).clamp(0.0, 1.0) as f64,
                                                            (x2 / 100.0).clamp(0.0, 1.0) as f64,
                                                        ];
                                                        if item.bbox[0] > item.bbox[2] {
                                                            item.bbox.swap(0, 2);
                                                        }
                                                        if item.bbox[1] > item.bbox[3] {
                                                            item.bbox.swap(1, 3);
                                                        }
                                                    }
                                                });
                                                let abs_y1 = ((item.bbox[0] - 0.5)
                                                    * canvas_h_px as f64)
                                                    .round()
                                                    as i64;
                                                let abs_x1 = ((item.bbox[1] - 0.5)
                                                    * canvas_w_px as f64)
                                                    .round()
                                                    as i64;
                                                let abs_y2 = ((item.bbox[2] - 0.5)
                                                    * canvas_h_px as f64)
                                                    .round()
                                                    as i64;
                                                let abs_x2 = ((item.bbox[3] - 0.5)
                                                    * canvas_w_px as f64)
                                                    .round()
                                                    as i64;
                                                muted_label(
                                                    ui,
                                                    &theme,
                                                    &format!(
                                                        "MOSS 像素坐标 (yxyx)：[{abs_y1}, {abs_x1}, {abs_y2}, {abs_x2}]"
                                                    ),
                                                );
                                            });
                                        } else {
                                            muted_label(
                                                ui,
                                                &theme,
                                                "画布为空，点击上方「+ 人物框 / 物体框 / 文字框」或「从当前素材融合」添加画框。",
                                            );
                                        }
                                        ui.add_space(6.0);
                                        muted_label(
                                            ui,
                                            &theme,
                                            "独立编译：保存时直接生成标准 abs_centralized JSON 写入正向提示词，出图不绑定 MOSSEditorialBuilder。",
                                        );
                                    });
                                });
                        },
                    );
                },
            );
            ui.add_space(6.0);
            modal_actions(ui, |ui| {
                if button(
                    ui,
                    cx,
                    ButtonKind::Primary,
                    "生成画框 JSON 并替换",
                    Some("Sparkles"),
                    !layout.items.is_empty(),
                )
                .on_hover_text(
                    "编译为 MOSS 原生 abs_centralized JSON 并替换主输入框提示词（自动关闭 TIPO，并同步推荐画幅比例）",
                )
                .clicked()
                {
                    do_apply_json = true;
                }
                if button(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    "生成纯文本并替换",
                    None,
                    !layout.items.is_empty(),
                )
                .on_hover_text(
                    "按空间位置整理为中文自然语言纯文本并替换主输入框提示词（自动关闭 TIPO，并同步推荐画幅比例）",
                )
                .clicked()
                {
                    do_apply_plain = true;
                }
                if button(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    "存入仓库",
                    None,
                    !layout.items.is_empty(),
                )
                .on_hover_text("将当前画框 JSON 保存到右上角「仓库 → 模板」（分类：MOSS 画框布局）")
                .clicked()
                {
                    do_save_tpl = true;
                }
                if button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked() {
                    do_close = true;
                }
                false
            })
        },
    );

    state.moss_tab.editorial.layout = layout;
    state.moss_tab.editorial.layout_selected = selected;
    state.moss_tab.editorial.layout_drag = drag;
    state.moss_tab.editorial.layout_show_bg = show_bg;
    state.moss_tab.editorial.layout_text_tab = text_tab;
    state.moss_tab.editorial.layout_text_query = text_query;
    state.moss_tab.editorial.layout_aspect_override = aspect_override;
    state.moss_tab.editorial.layout_preset_cat = preset_cat;
    state.moss_tab.editorial.layout_climax_mode = climax_mode;
    state.moss_tab.editorial.layout_status = status;

    if let Some(pidx) = preset_pick {
        if let Some(preset) = presets.get(pidx) {
            let applied = if climax_mode && preset.nsfw {
                climax_layout_preset(preset)
            } else {
                preset.clone()
            };
            let eff_chars = state.effective_chars();
            state.moss_tab.editorial.layout = apply_layout_preset(&applied, &eff_chars);
            state.moss_tab.editorial.layout_selected = 1;
            state.moss_tab.editorial.layout_aspect_override = applied.suggested_aspect.to_owned();
            state.moss_tab.editorial.layout_error = None;
            state.moss_tab.editorial.layout_status = format!(
                "已载入「{}」（推荐画幅 {}），修改角色/细节后即可直接出图",
                applied.label, applied.suggested_aspect
            );
        }
    }
    if do_fetch {
        state.fetch_moss_layout(ctx);
    }
    if do_import {
        let cur = state.moss_tab.params.base.positive_edit_text();
        if let Some(parsed) = parse_layout_json(&cur, canvas_w_px, canvas_h_px) {
            let n = parsed.items.len();
            state.moss_tab.editorial.layout = parsed;
            state.moss_tab.editorial.layout_selected = 0;
            state.moss_tab.editorial.layout_error = None;
            state.moss_tab.editorial.layout_status = format!("已从主输入框导入 {n} 个画框");
        } else {
            state.moss_tab.editorial.layout_error =
                Some("主输入框当前不是有效的 MOSS 画框 JSON".to_owned());
        }
    }
    if do_save_tpl {
        state.save_moss_layout_template(ctx, canvas_w_px, canvas_h_px, now);
    }
    if do_apply_json {
        let sync_asp = (!state.moss_tab.editorial.layout_aspect_override.is_empty())
            .then(|| state.moss_tab.editorial.layout_aspect_override.clone());
        let compiled =
            compile_layout_json(&state.moss_tab.editorial.layout, canvas_w_px, canvas_h_px);
        state.apply_moss_generated_prompt_with_aspect(
            ctx,
            PromptFillAction::Replace,
            compiled,
            sync_asp.as_deref(),
            now,
        );
        state.moss_tab.editorial.active_picker = None;
    } else if do_apply_plain {
        let sync_asp = (!state.moss_tab.editorial.layout_aspect_override.is_empty())
            .then(|| state.moss_tab.editorial.layout_aspect_override.clone());
        let compiled = compile_layout_plain_text(&state.moss_tab.editorial.layout);
        state.apply_moss_generated_prompt_with_aspect(
            ctx,
            PromptFillAction::Replace,
            compiled,
            sync_asp.as_deref(),
            now,
        );
        state.moss_tab.editorial.active_picker = None;
    } else if do_close || outcome.closed {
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

    #[test]
    fn structured_json_and_long_prose_hide_duplicate_tag_blocks() {
        use crate::screens::prompt::is_structured_or_long_prompt;
        let sample_json = compile_layout_json(&default_blank_layout("3:4"), 880, 1184);
        assert!(is_structured_or_long_prompt(&sample_json));
        assert!(is_structured_or_long_prompt("第一行描述\n\n第二行描述"));
        assert!(is_structured_or_long_prompt(&"长".repeat(261)));
        assert!(!is_structured_or_long_prompt("1girl, blue sky, smile"));
    }

    #[test]
    fn save_template_reports_repository_location() {
        let (_rt, mut state) = test_state();
        let ctx = Context::default();
        state.apply_moss_generated_prompt(
            &ctx,
            PromptFillAction::SaveTemplate,
            "测试提示词".to_owned(),
            1.0,
        );
        assert!(state.moss_tab.editorial.status.contains("仓库 → 模板"));
        assert!(state.moss_tab.editorial.status.contains("MOSS 素材"));
        assert_eq!(state.prompt.prompts.templates[0].category, "MOSS 素材");
    }

    #[test]
    fn toggle_style_phrase_adds_and_removes_cleanly() {
        let mut cap = "画面标题文字".to_owned();
        toggle_style_phrase(&mut cap, "豪放苍劲毛笔书法字体");
        assert_eq!(cap, "画面标题文字，豪放苍劲毛笔书法字体");
        toggle_style_phrase(&mut cap, "纯净高对比白色字面");
        assert_eq!(
            cap,
            "画面标题文字，豪放苍劲毛笔书法字体，纯净高对比白色字面"
        );
        toggle_style_phrase(&mut cap, "豪放苍劲毛笔书法字体");
        assert_eq!(cap, "画面标题文字，纯净高对比白色字面");
        apply_style_combo(&mut cap, "纯净高对比白色字面，飞白墨迹与宣纸墨滴飞溅");
        assert_eq!(
            cap,
            "画面标题文字，纯净高对比白色字面，飞白墨迹与宣纸墨滴飞溅"
        );
    }

    #[test]
    fn fill_prompt_without_motif_works_locally_for_plain_and_json() {
        let (_rt, mut state) = test_state();
        state.moss_tab.params.editorial.motif = MOSS_EDITORIAL_NO_MOTIF.to_owned();
        state.moss_tab.params.editorial.character = "ronova".to_owned();
        state.moss_tab.editorial.char_detail = Some(MossCharacter {
            id: "ronova".to_owned(),
            zh: "若娜瓦".to_owned(),
            work_zh: "原神".to_owned(),
            ..Default::default()
        });
        state.moss_tab.params.editorial.output_mode = "中文自然语言".to_owned();
        let ctx = Context::default();
        state.moss_editorial_fill_prompt(&ctx, PromptFillAction::Replace);
        let plain = state.moss_tab.params.base.positive_edit_text();
        assert!(plain.contains("若娜瓦"));
        assert!(!plain.contains("cyborg"));

        state.moss_tab.params.editorial.output_mode = "MOSS画框JSON".to_owned();
        state.moss_editorial_fill_prompt(&ctx, PromptFillAction::Replace);
        let json_text = state.moss_tab.params.base.positive_edit_text();
        assert!(json_text.contains("\"abs_centralized\""));
        assert!(json_text.contains("若娜瓦"));
    }

    #[test]
    fn fetch_layout_without_motif_builds_standalone_layout() {
        let (_rt, mut state) = test_state();
        state.moss_tab.params.editorial.motif = MOSS_EDITORIAL_NO_MOTIF.to_owned();
        state.moss_tab.params.editorial.character = "miku".to_owned();
        let ctx = Context::default();
        state.fetch_moss_layout(&ctx);
        assert!(state.moss_tab.editorial.layout_error.is_none());
        assert_eq!(state.moss_tab.editorial.layout.items.len(), 2);
        assert!(state.moss_tab.editorial.layout_status.contains("未选场景"));
    }

    #[test]
    fn multi_char_layout_creates_distinct_boxes_and_saves_template() {
        let (_rt, mut state) = test_state();
        state.moss_tab.editorial.selected_chars = vec![
            MossCharacter {
                id: "ronova".to_owned(),
                zh: "若娜瓦".to_owned(),
                work_zh: "原神".to_owned(),
                ..Default::default()
            },
            MossCharacter {
                id: "miku".to_owned(),
                zh: "初音未来".to_owned(),
                work_zh: "VOCALOID".to_owned(),
                ..Default::default()
            },
        ];
        state.sync_primary_char_from_selected();
        let layout = state.build_standalone_layout("4:3");
        // #1 bg + #2 char1 + #3 char2
        assert_eq!(layout.items.len(), 3);
        assert_eq!(layout.items[1].label, "character");
        assert_eq!(layout.items[2].label, "character");
        assert!(layout.items[1].caption.contains("若娜瓦"));
        assert!(layout.items[2].caption.contains("初音未来"));
        assert!(layout.items[1].bbox[1] < layout.items[2].bbox[1]);
        assert!(layout.items[1].bbox[3] > layout.items[2].bbox[1]); // slight natural overlap

        state.moss_tab.editorial.layout = layout;
        let ctx = Context::default();
        state.save_moss_layout_template(&ctx, 1024, 768, 1.0);
        assert_eq!(state.prompt.prompts.templates[0].category, "MOSS 画框布局");
        assert!(state.prompt.prompts.templates[0]
            .name
            .contains("若娜瓦 + 初音未来"));
        assert!(state.prompt.prompts.templates[0]
            .positive
            .contains("abs_centralized"));
    }

    fn preset_test_chars() -> Vec<MossCharacter> {
        vec![
            MossCharacter {
                id: "furina".to_owned(),
                zh: "芙宁娜".to_owned(),
                work_zh: "原神".to_owned(),
                ..Default::default()
            },
            MossCharacter {
                id: "lumine".to_owned(),
                zh: "荧".to_owned(),
                work_zh: "原神".to_owned(),
                ..Default::default()
            },
        ]
    }

    #[test]
    fn layout_presets_load_from_data_file_and_autofill_selected_characters() {
        let chars = preset_test_chars();
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/moss_layout_presets.json");
        let presets = load_layout_presets(&path);
        assert!(presets.len() >= 142);
        let kiss = presets
            .iter()
            .find(|p| p.label == "双人亲吻近景")
            .expect("data file should contain 双人亲吻近景");
        let layout = apply_layout_preset(kiss, &chars);
        assert_eq!(layout.items.len(), 3);
        assert!(layout.items[1].caption.contains("芙宁娜"));
        assert!(layout.items[2].caption.contains("荧"));
        assert!(!layout.items[1].caption.contains("{CHAR_A}"));
        assert!(!layout.items[2].caption.contains("{CHAR_B}"));
        assert_eq!(layout.aspect, "4:3");
    }

    #[test]
    fn nsfw_layout_presets_cover_male_female_and_female_female() {
        let chars = preset_test_chars();
        let presets = parse_layout_presets(DEFAULT_LAYOUT_PRESETS_JSON);
        assert!(presets.len() >= 142);
        let nsfw: Vec<&LayoutPreset> = presets.iter().filter(|p| p.nsfw).collect();
        assert!(nsfw.len() >= 135);
        let male_female = nsfw
            .iter()
            .filter(|p| {
                p.chars.iter().any(|c| c.caption.contains("成年男性角色"))
                    && p.chars.iter().any(|c| c.caption.contains("成年女性角色"))
            })
            .count();
        let female_female = nsfw
            .iter()
            .filter(|p| {
                p.chars.len() >= 2 && p.chars.iter().all(|c| c.caption.contains("成年女性角色"))
            })
            .count();
        assert!(male_female >= 66);
        assert!(female_female >= 69);
        let toy_presets = nsfw
            .iter()
            .filter(|p| p.label.contains("假阳具") || p.label.contains("双头"))
            .count();
        assert!(toy_presets >= 16);
        for preset in &nsfw {
            assert!(preset.label.ends_with("（NSFW）"));
            let layout = apply_layout_preset(preset, &chars);
            assert_eq!(layout.items.len(), 3);
            assert_eq!(layout.items[0].label, "object");
            assert!(layout.items[1].caption.contains("芙宁娜"));
            assert!(layout.items[2].caption.contains("荧"));
            assert!(!layout.items[1].caption.contains("{CHAR_"));
            assert!(!layout.items[2].caption.contains("{CHAR_"));
            assert!(layout.summary.contains("成年"));
            assert_eq!(layout.canvas, "single");
        }
    }

    #[test]
    fn layout_presets_prefer_external_data_file_and_reload_on_change() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/test-tmp")
            .join(format!("moss-layout-presets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let default_count = parse_layout_presets(DEFAULT_LAYOUT_PRESETS_JSON).len();
        let mut editorial = MossEditorialState::default();
        editorial.refresh_layout_presets(&dir);
        assert_eq!(editorial.layout_presets.len(), default_count);

        let custom = r#"{"presets":[{"label":"自定义模板","suggested_aspect":"1:1","summary":"单张完整插画，成年角色。","bg_caption":"简洁背景","chars":[{"caption":"成年女性角色（{CHAR_A}）","bbox":[0.1,0.1,0.9,0.9]}]}]}"#;
        std::fs::write(dir.join(LAYOUT_PRESETS_FILE), custom).unwrap();
        editorial.refresh_layout_presets(&dir);
        assert_eq!(editorial.layout_presets.len(), 1);
        assert_eq!(editorial.layout_presets[0].label, "自定义模板");
        assert_eq!(
            editorial.layout_presets[0].chars[0].bbox,
            [0.1, 0.1, 0.9, 0.9]
        );

        std::fs::write(dir.join(LAYOUT_PRESETS_FILE), "{ broken json").unwrap();
        editorial.refresh_layout_presets(&dir);
        assert_eq!(editorial.layout_presets.len(), default_count);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn layout_preset_category_groups_by_explicit_or_prefix() {
        let presets = parse_layout_presets(DEFAULT_LAYOUT_PRESETS_JSON);
        let by_label = |label: &str| {
            presets
                .iter()
                .find(|p| p.label == label)
                .unwrap_or_else(|| panic!("missing preset {label}"))
        };
        assert_eq!(layout_preset_category(by_label("单人床边近景")), "单人");
        assert_eq!(layout_preset_category(by_label("双人亲吻近景")), "双人");
        assert_eq!(layout_preset_category(by_label("三人合影布局")), "三人+");
        assert_eq!(
            layout_preset_category(by_label("男女床边缠绵（NSFW）")),
            "男女"
        );
        assert_eq!(
            layout_preset_category(by_label("女女丝滑缠绵（NSFW）")),
            "女女"
        );

        let custom = parse_layout_presets(
            r#"{"presets":[{"label":"测试","category":"自建分组","chars":[{"caption":"x","bbox":[0,0,1,1]}]}]}"#,
        );
        assert_eq!(layout_preset_category(&custom[0]), "自建分组");
    }

    #[test]
    fn climax_mode_swaps_nsfw_label_and_appends_climax_text() {
        let presets = parse_layout_presets(DEFAULT_LAYOUT_PRESETS_JSON);
        let male = presets
            .iter()
            .find(|p| p.label == "男女传教士（NSFW）")
            .expect("missing 男女传教士");
        let male_climax = climax_layout_preset(male);
        assert_eq!(male_climax.label, "男女传教士（高潮·射精）");
        assert!(male_climax.summary.contains("高潮"));
        assert!(male_climax.chars[0].caption.contains("射精"));
        assert!(male_climax.chars[1].caption.contains("高潮"));

        let female = presets
            .iter()
            .find(|p| p.label == "女女假阳具传教士（NSFW）")
            .expect("missing 女女假阳具传教士");
        let female_climax = climax_layout_preset(female);
        assert_eq!(female_climax.label, "女女假阳具传教士（高潮）");
        assert!(female_climax.chars[0].caption.contains("高潮"));
        assert!(female_climax.chars[1].caption.contains("高潮"));

        let regular = presets
            .iter()
            .find(|p| p.label == "双人亲吻近景")
            .expect("missing 双人亲吻近景");
        let regular_same = climax_layout_preset(regular);
        assert_eq!(regular_same.label, regular.label);
        assert_eq!(regular_same.summary, regular.summary);
    }

    #[test]
    fn style_layout_presets_load_and_apply_with_optional_text_boxes() {
        let chars = preset_test_chars();
        let presets = parse_layout_presets(DEFAULT_LAYOUT_PRESETS_JSON);
        let styled: Vec<&LayoutPreset> = presets
            .iter()
            .filter(|p| !p.nsfw && !p.category.trim().is_empty())
            .collect();
        assert_eq!(styled.len(), 40);
        for cat in ["杂志大片", "电影光影", "国风幻想", "日系唯美", "绘画实验"]
        {
            assert_eq!(
                styled
                    .iter()
                    .filter(|p| layout_preset_category(p) == cat)
                    .count(),
                8,
                "category {cat} should have 8 presets"
            );
        }
        let cover = styled
            .iter()
            .find(|p| p.label == "高定杂志封面")
            .expect("missing 高定杂志封面");
        let cover_layout = apply_layout_preset(cover, &chars);
        assert!(cover_layout
            .items
            .iter()
            .any(|i| i.label == "text" && !i.text.is_empty()));
        assert!(cover_layout.items[1].caption.contains("芙宁娜"));
        assert!(!cover_layout.items[1].caption.contains("{CHAR_"));

        let duo = styled
            .iter()
            .find(|p| p.label == "上元灯会双人")
            .expect("missing 上元灯会双人");
        let duo_layout = apply_layout_preset(duo, &chars);
        assert!(
            duo_layout
                .items
                .iter()
                .filter(|i| i.label == "character")
                .count()
                == 2
        );
        assert!(duo_layout.items.iter().any(|i| i.id.starts_with("fg_")));
        assert!(duo_layout.items[1].caption.contains("芙宁娜"));
        assert!(duo_layout.items[2].caption.contains("荧"));
        assert!(!duo_layout.items[1].caption.contains("{CHAR_"));
        assert!(!duo_layout.items[2].caption.contains("{CHAR_"));

        // 防遮挡校验：前景 object 框不得覆盖全画幅或大面积遮挡角色，避免断层飘带与怪异构图
        for p in &styled {
            for obj in &p.objects {
                let [y0, x0, y1, x1] = obj.bbox;
                let area = (y1 - y0) * (x1 - x0);
                assert!(
                    area <= 0.36,
                    "style preset '{}' has oversized object bbox {:?} (area={area:.2})",
                    p.label,
                    obj.bbox
                );
                for ch in &p.chars {
                    let [cy0, cx0, cy1, cx1] = ch.bbox;
                    let iy = (y1.min(cy1) - y0.max(cy0)).max(0.0);
                    let ix = (x1.min(cx1) - x0.max(cx0)).max(0.0);
                    let carea = ((cy1 - cy0) * (cx1 - cx0)).max(1e-6);
                    let ov = (iy * ix) / carea;
                    assert!(
                        ov <= 0.25,
                        "style preset '{}' object {:?} overlaps char {:?} too much ({ov:.2})",
                        p.label,
                        obj.bbox,
                        ch.bbox
                    );
                }
            }
        }
    }

    #[test]
    fn apply_moss_prompt_syncs_recommended_aspect_ratio() {
        let (_rt, mut state) = test_state();
        let ctx = Context::default();
        state.moss_tab.params.base.ensure_resolution();
        state.apply_moss_generated_prompt_with_aspect(
            &ctx,
            PromptFillAction::Replace,
            "test prompt".to_owned(),
            Some("21:9"),
            0.0,
        );
        assert_eq!(
            state
                .moss_tab
                .params
                .base
                .resolution
                .as_ref()
                .unwrap()
                .aspect_ratio,
            xyz_core::resolution::RATIO_ULTRAWIDE_H
        );
        let (w, h) = state.moss_tab.params.base.resolved_size();
        assert!(w > h * 2);
    }
}
