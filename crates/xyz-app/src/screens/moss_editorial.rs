//! S3.26 MOSS 场景换装（Comfyui-MOSS-Editorial 插件数据层 + 入口/动作控制卡片 + 基础面板）。
//!
//! 所有数据经本地服务 `/comfy/mossed/*` 读取（运行时通过本机插件接口，不复制插件代码/词库）。
//! 插件作者：灵冻不冻、辞雪沐春、Gia；许可：PolyForm Strict 1.0.0。

use std::collections::BTreeMap;

use egui::{Align, Context, Id, Layout, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use xyz_core::moss::MossGenerationParams;
use xyz_core::moss_editorial::{
    apply_preview_overrides, layout_context_key, moss_aspect_for_base, MossBuildResponse,
    MossCharacter, MossCharsResponse, MossEditorialParams, MossFavs, MossLocksResponse,
    MossManifest, MossMotifAspectResponse, MossOutfitsResponse, MossPickResponse, MossPose,
    MossPoseFacets, MossPosesResponse, MossWork, MOSS_DEPTH_LORA_KEY, MOSS_EDITORIAL_AUTO_COSTUME,
    MOSS_EDITORIAL_KEEP_CHARACTER, MOSS_EDITORIAL_KEEP_COSTUME, MOSS_EDITORIAL_OUTPUT_MODES,
    MOSS_EDITORIAL_POSE_MODES,
};
use xyz_core::workflow::LoraSelection;
use xyz_ui::fonts;
use xyz_ui::widgets::{
    button, button_sized, checkbox_field, field, modal, modal_actions, muted_label, rounded_image,
    rounded_rect, text_area, text_input, ButtonKind, ButtonSize, ToastKind, UiCtx,
};

use crate::api::{spawn_task, LocalApi};
use crate::screens::anima::f64_slider;
use crate::state::{AppEvent, AppState};
use crate::tabs::TabId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MossEditorialTab {
    Chars,
    Outfits,
    #[default]
    Motifs,
    Layout,
    Pose,
}

#[derive(Debug, Clone, Default)]
pub struct MossCharsCache {
    pub items: Vec<MossCharacter>,
    pub total: i64,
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
pub struct MossBuildCache {
    pub text: String,
    pub log: Vec<String>,
    pub words: i64,
    pub paras: i64,
    pub pct: Value,
    pub issues: Vec<String>,
    pub key: String,
    pub loading_key: String,
    pub loading: bool,
    pub error: Option<String>,
    pub ok: bool,
}

#[derive(Debug, Clone, Default)]
pub struct MossLayoutCache {
    pub layout: Option<xyz_core::moss_editorial::MossLayout>,
    pub width: i64,
    pub height: i64,
    pub log: Vec<String>,
    pub key: String,
    pub loading_key: String,
    pub loading: bool,
    pub error: Option<String>,
    pub selected: usize,
    pub dirty: bool,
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
    pub aux_loading: bool,
    pub favs: MossFavs,
    pub picks: Vec<String>,
    pub locks: BTreeMap<String, String>,
    pub motif_aspects: BTreeMap<String, String>,
    pub char_detail: Option<MossCharacter>,
    pub char_detail_id: String,
    pub char_loading: bool,
    pub char_error: Option<String>,
    pub chars: MossCharsCache,
    pub outfits: MossOutfitsCache,
    pub poses: MossPosesCache,
    pub pose_detail: Option<MossPose>,
    pub build: MossBuildCache,
    pub layout: MossLayoutCache,
    pub pose_preview: MossPosePreviewCache,
    pub depth_lora_lookup: bool,
    pub depth_lora_attempted: bool,
    pub depth_lora_error: Option<String>,
    pub modal_open: bool,
    pub modal_tab: MossEditorialTab,
    pub pose_picker_open: bool,
    pub build_due_key: String,
    pub build_due_at: f64,
    pub preview_due_key: String,
    pub preview_due_at: f64,
    pub layout_due_key: String,
    pub layout_due_at: f64,
    pub aux_error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum MossEditorialEvent {
    Manifest(Result<MossManifest, String>),
    Chars {
        key: String,
        offset: usize,
        append: bool,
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
        offset: usize,
        result: Result<MossPosesResponse, String>,
    },
    Build {
        key: String,
        result: Result<MossBuildResponse, String>,
    },
    Layout {
        key: String,
        result: Result<xyz_core::moss_editorial::MossLayoutResponse, String>,
    },
    PosePreview {
        key: String,
        result: Result<Vec<u8>, String>,
    },
    Favs {
        post: bool,
        result: Result<MossFavs, String>,
    },
    Pick {
        post: bool,
        result: Result<MossPickResponse, String>,
    },
    Locks {
        post: bool,
        result: Result<MossLocksResponse, String>,
    },
    MotifAspects {
        post: bool,
        result: Result<MossMotifAspectResponse, String>,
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
        AppEvent::MossEditorial(map(api.post_bytes(&path, &body)))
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

fn build_key(params: &MossGenerationParams, aspect: &str) -> String {
    let (width, height) = params.base.resolved_size();
    format!(
        "{}|{width}x{height}|{aspect}",
        serde_json::to_string(&params.editorial).unwrap_or_default()
    )
}

fn layout_desired_key(params: &MossGenerationParams, aspect: &str) -> String {
    let (width, height) = params.base.resolved_size();
    format!(
        "{}|{width}x{height}",
        layout_context_key(&params.editorial, aspect)
    )
}

fn pose_preview_body(params: &MossGenerationParams, aspect: &str) -> Option<Value> {
    let ed = &params.editorial;
    if ed.pose_id.trim().is_empty() {
        return None;
    }
    let mut body = json!({
        "pose_id": ed.pose_id,
        "aspect": aspect,
        "align": ed.pose_align_box,
        "pose_mode": ed.pose_mode,
    });
    if let Ok(layout) = serde_json::from_str::<Value>(ed.layout_data.trim()) {
        if layout.get("items").is_some_and(Value::is_array) {
            body["layout"] = layout;
            return Some(body);
        }
    }
    body["motif"] = json!(ed.motif);
    Some(body)
}

fn depth_lora_from_listing(value: &Value) -> Option<String> {
    let items = value.get("items")?.as_array()?;
    for item in items {
        let file_path = item.get("file_path").and_then(Value::as_str).unwrap_or("");
        let rel = xyz_core::noobai::lora::lora_rel_path(file_path);
        if !rel.is_empty() && rel.to_ascii_lowercase().contains(MOSS_DEPTH_LORA_KEY) {
            return Some(rel);
        }
        let folder = item.get("folder").and_then(Value::as_str).unwrap_or("");
        let file = item.get("file_name").and_then(Value::as_str).unwrap_or("");
        if file.is_empty() {
            continue;
        }
        let mut name = if folder.is_empty() {
            file.to_owned()
        } else {
            format!("{folder}/{file}")
        };
        if !name.to_ascii_lowercase().contains(MOSS_DEPTH_LORA_KEY) {
            continue;
        }
        if !name.contains('.') {
            name.push_str(".safetensors");
        }
        return Some(name);
    }
    None
}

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
        let active = self.active_tab == TabId::Moss
            || self.moss_tab.editorial.modal_open
            || self.moss_tab.editorial.pose_picker_open;
        if !active {
            return;
        }
        self.ensure_moss_editorial(ctx);
        self.ensure_moss_char_detail(ctx);
        let (modal_open, tab, picker_open) = {
            let ed = &self.moss_tab.editorial;
            (ed.modal_open, ed.modal_tab, ed.pose_picker_open)
        };
        if modal_open && tab == MossEditorialTab::Chars {
            self.ensure_moss_chars(ctx);
        }
        if modal_open && tab == MossEditorialTab::Outfits {
            self.ensure_moss_outfits(ctx);
        }
        if picker_open || (modal_open && tab == MossEditorialTab::Pose) {
            self.ensure_moss_poses(ctx);
        }
        if modal_open {
            self.tick_moss_build(ctx, now);
        }
        if modal_open && tab == MossEditorialTab::Layout {
            self.tick_moss_layout(ctx, now);
        }
        if !self.moss_tab.params.editorial.pose_id.trim().is_empty() {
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
        let (manifest_loaded, manifest_loading, aux_loading) = {
            let ed = &self.moss_tab.editorial;
            (ed.manifest_loaded, ed.manifest_loading, ed.aux_loading)
        };
        if !manifest_loaded && !manifest_loading {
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
        if !aux_loading {
            self.moss_tab.editorial.aux_loading = true;
            let api = self.api.clone();
            let tx = self.tx.clone();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let send = |event: MossEditorialEvent| {
                    let _ = tx.send(AppEvent::MossEditorial(event));
                };
                send(MossEditorialEvent::Favs {
                    post: false,
                    result: parse_json(api.get_json("/comfy/mossed/favs")),
                });
                send(MossEditorialEvent::Pick {
                    post: false,
                    result: parse_json(api.get_json("/comfy/mossed/pick")),
                });
                send(MossEditorialEvent::Locks {
                    post: false,
                    result: parse_json(api.get_json("/comfy/mossed/charoutfit")),
                });
                send(MossEditorialEvent::MotifAspects {
                    post: false,
                    result: parse_json(api.get_json("/comfy/mossed/motif/aspect")),
                });
                ctx2.request_repaint();
            });
        }
    }

    pub fn refresh_moss_editorial(&mut self, ctx: &Context) {
        {
            let ed = &mut self.moss_tab.editorial;
            ed.manifest = None;
            ed.manifest_loaded = false;
            ed.manifest_loading = false;
            ed.manifest_error = None;
            ed.aux_loading = false;
            ed.aux_error = None;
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
            ed.build.key.clear();
            ed.build.loading_key.clear();
            ed.layout.key.clear();
            ed.layout.loading_key.clear();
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
        if self
            .moss_tab
            .editorial
            .char_detail
            .as_ref()
            .is_some_and(|c| c.id != character)
        {
            self.moss_tab.editorial.char_detail = None;
        }
        let id = character.clone();
        let path = format!(
            "/comfy/mossed/char?id={}",
            xyz_core::exampleimages::query_escape(&character)
        );
        let api = self.api.clone();
        let id2 = id.clone();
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
        if loading && loading_key == key {
            return;
        }
        if loaded_key == key {
            return;
        }
        self.moss_tab.editorial.chars.loading = true;
        self.moss_tab.editorial.chars.loading_key = key.clone();
        self.moss_tab.editorial.chars.error = None;
        let path = format!(
            "/comfy/mossed/chars?q={}&work={}&offset=0&limit=72",
            xyz_core::exampleimages::query_escape(&query),
            xyz_core::exampleimages::query_escape(&work)
        );
        let api = self.api.clone();
        let key2 = key.clone();
        spawn_moss_get(ctx, &self.tx, api, path, move |result| {
            MossEditorialEvent::Chars {
                key: key2,
                offset: 0,
                append: false,
                result: parse_json(result),
            }
        });
    }

    #[allow(dead_code)]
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
            "/comfy/mossed/chars?q={}&work={}&offset={}&limit=72",
            xyz_core::exampleimages::query_escape(&query),
            xyz_core::exampleimages::query_escape(&work),
            offset
        );
        let api = self.api.clone();
        spawn_moss_get(ctx, &self.tx, api, path, move |result| {
            MossEditorialEvent::Chars {
                key,
                offset,
                append: offset > 0,
                result: parse_json(result),
            }
        });
    }

    pub fn ensure_moss_outfits(&mut self, ctx: &Context) {
        let char_id = self.moss_desired_char();
        let (loading, loading_key, loaded_char, has_data) = {
            let c = &self.moss_tab.editorial.outfits;
            (
                c.loading,
                c.loading_key.clone(),
                c.loaded_char.clone(),
                c.data.is_some(),
            )
        };
        if loading && loading_key == char_id {
            return;
        }
        if has_data && loaded_char == char_id {
            return;
        }
        self.moss_tab.editorial.outfits.loading = true;
        self.moss_tab.editorial.outfits.loading_key = char_id.clone();
        self.moss_tab.editorial.outfits.error = None;
        let path = format!(
            "/comfy/mossed/outfits?char={}",
            xyz_core::exampleimages::query_escape(&char_id)
        );
        let api = self.api.clone();
        let char2 = char_id.clone();
        spawn_moss_get(ctx, &self.tx, api, path, move |result| {
            MossEditorialEvent::Outfits {
                char_id: char2,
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
        if loading && loading_key == key {
            return;
        }
        if loaded_key == key {
            return;
        }
        self.spawn_moss_poses_page(ctx, 0, &key);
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
        self.spawn_moss_poses_page(ctx, offset, &key);
    }

    fn spawn_moss_poses_page(&mut self, ctx: &Context, offset: usize, key: &str) {
        let (query, series, angle, cat) = {
            let p = &self.moss_tab.editorial.poses;
            (
                p.query.clone(),
                p.series.clone(),
                p.angle.clone(),
                p.cat.clone(),
            )
        };
        self.moss_tab.editorial.poses.loading = true;
        self.moss_tab.editorial.poses.loading_key = key.to_owned();
        self.moss_tab.editorial.poses.error = None;
        let path = format!(
            "/comfy/mossed/poses?q={}&series={}&angle={}&cat={}&offset={offset}&limit=48",
            xyz_core::exampleimages::query_escape(&query),
            xyz_core::exampleimages::query_escape(&series),
            xyz_core::exampleimages::query_escape(&angle),
            xyz_core::exampleimages::query_escape(&cat)
        );
        let api = self.api.clone();
        let key2 = key.to_owned();
        spawn_moss_get(ctx, &self.tx, api, path, move |result| {
            MossEditorialEvent::Poses {
                key: key2,
                offset,
                result: parse_json(result),
            }
        });
    }

    fn tick_moss_build(&mut self, ctx: &Context, now: f64) {
        let params = self.moss_tab.params.clone();
        let aspect = moss_aspect_for_base(&params.base);
        let key = build_key(&params, aspect);
        {
            let b = &self.moss_tab.editorial.build;
            if b.loading && b.loading_key == key {
                return;
            }
            if b.key == key {
                return;
            }
        }
        if self.moss_tab.editorial.build_due_key != key {
            self.moss_tab.editorial.build_due_key = key.clone();
            self.moss_tab.editorial.build_due_at = now + 0.35;
        }
        if now < self.moss_tab.editorial.build_due_at {
            return;
        }
        let (width, height) = params.base.resolved_size();
        let ed = &params.editorial;
        let body = json!({
            "motif": ed.motif,
            "char": ed.character,
            "aspect": aspect,
            "costume": ed.costume,
            "item": ed.item,
            "output_mode": ed.output_mode,
            "custom_layout": if ed.output_mode == "MOSS画框JSON" { ed.layout_data.clone() } else { String::new() },
            "width": width,
            "height": height,
            "pose_id": ed.pose_id,
            "pose_mode": ed.pose_mode,
            "art_style": ed.art_style,
        });
        self.moss_tab.editorial.build.loading = true;
        self.moss_tab.editorial.build.loading_key = key.clone();
        let api = self.api.clone();
        spawn_moss_post(
            ctx,
            &self.tx,
            api,
            "/comfy/mossed/build".to_owned(),
            body,
            move |result| MossEditorialEvent::Build {
                key,
                result: parse_json(result),
            },
        );
    }

    fn tick_moss_layout(&mut self, ctx: &Context, now: f64) {
        let params = self.moss_tab.params.clone();
        let aspect = moss_aspect_for_base(&params.base);
        let key = layout_desired_key(&params, aspect);
        {
            let l = &self.moss_tab.editorial.layout;
            if l.loading && l.loading_key == key {
                return;
            }
            if l.key == key && l.layout.is_some() {
                return;
            }
        }
        if self.moss_tab.editorial.layout_due_key != key {
            self.moss_tab.editorial.layout_due_key = key.clone();
            self.moss_tab.editorial.layout_due_at = now + 0.35;
        }
        if now < self.moss_tab.editorial.layout_due_at {
            return;
        }
        let (width, height) = params.base.resolved_size();
        let ed = &params.editorial;
        let path = format!(
            "/comfy/mossed/layout?motif={}&char={}&aspect={}&costume={}&item={}&width={}&height={}&pose_id={}&pose_mode={}&art_style={}&lora={}",
            xyz_core::exampleimages::query_escape(&ed.motif),
            xyz_core::exampleimages::query_escape(&ed.character),
            xyz_core::exampleimages::query_escape(aspect),
            xyz_core::exampleimages::query_escape(&ed.costume),
            xyz_core::exampleimages::query_escape(&ed.item),
            width,
            height,
            xyz_core::exampleimages::query_escape(&ed.pose_id),
            xyz_core::exampleimages::query_escape(&ed.pose_mode),
            xyz_core::exampleimages::query_escape(&ed.art_style),
            if ed.lora_outfit_triggers { "1" } else { "0" },
        );
        self.moss_tab.editorial.layout.loading = true;
        self.moss_tab.editorial.layout.loading_key = key.clone();
        let api = self.api.clone();
        spawn_moss_get(ctx, &self.tx, api, path, move |result| {
            MossEditorialEvent::Layout {
                key,
                result: parse_json(result),
            }
        });
    }

    pub fn reload_moss_layout(&mut self, ctx: &Context) {
        self.moss_tab.editorial.layout.key.clear();
        self.moss_tab.editorial.layout.loading_key.clear();
        self.moss_tab.editorial.layout.loading = false;
        self.moss_tab.editorial.layout_due_key.clear();
        self.moss_tab.editorial.layout_due_at = 0.0;
        self.tick_moss_layout(ctx, 0.0);
    }

    fn tick_moss_pose_preview(&mut self, ctx: &Context, now: f64) {
        let params = self.moss_tab.params.clone();
        let aspect = moss_aspect_for_base(&params.base);
        let Some(body) = pose_preview_body(&params, aspect) else {
            let ed = &mut self.moss_tab.editorial;
            ed.pose_preview.key.clear();
            ed.pose_preview.loading_key.clear();
            ed.pose_preview.loading = false;
            ed.pose_preview.error = None;
            ed.pose_preview.has_image = false;
            ed.preview_due_key.clear();
            return;
        };
        let key = serde_json::to_string(&body).unwrap_or_default();
        {
            let p = &self.moss_tab.editorial.pose_preview;
            if p.loading && p.loading_key == key {
                return;
            }
            if p.key == key && p.has_image {
                return;
            }
        }
        if self.moss_tab.editorial.preview_due_key != key {
            self.moss_tab.editorial.preview_due_key = key.clone();
            self.moss_tab.editorial.preview_due_at = now + 0.25;
        }
        if now < self.moss_tab.editorial.preview_due_at {
            return;
        }
        self.moss_tab.editorial.pose_preview.loading = true;
        self.moss_tab.editorial.pose_preview.loading_key = key.clone();
        self.moss_tab.editorial.pose_preview.error = None;
        let api = self.api.clone();
        spawn_moss_post_bytes(
            ctx,
            &self.tx,
            api,
            "/comfy/mossed/pose/preview".to_owned(),
            body,
            move |result| MossEditorialEvent::PosePreview { key, result },
        );
    }

    pub fn ensure_moss_depth_lora(&mut self, ctx: &Context, force: bool) {
        if MossEditorialParams::has_depth_lora(&self.moss_tab.params.base.loras) {
            self.moss_tab.editorial.depth_lora_error = None;
            return;
        }
        if self.moss_tab.editorial.depth_lora_lookup {
            return;
        }
        if !force && self.moss_tab.editorial.depth_lora_attempted {
            return;
        }
        self.moss_tab.editorial.depth_lora_attempted = true;
        self.moss_tab.editorial.depth_lora_lookup = true;
        self.moss_tab.editorial.depth_lora_error = None;
        let path =
            format!("/comfy/api/lm/loras/list?page=1&page_size=20&search={MOSS_DEPTH_LORA_KEY}");
        let api = self.api.clone();
        spawn_moss_get(ctx, &self.tx, api, path, |result| {
            MossEditorialEvent::DepthLora(result.map(|value| depth_lora_from_listing(&value)))
        });
    }

    #[allow(dead_code)]
    pub fn moss_editorial_toggle_fav(&mut self, ctx: &Context, kind: &str, id: &str, on: bool) {
        let body = json!({ "kind": kind, "id": id, "on": on });
        let api = self.api.clone();
        spawn_moss_post(
            ctx,
            &self.tx,
            api,
            "/comfy/mossed/favs".to_owned(),
            body,
            |result| MossEditorialEvent::Favs {
                post: true,
                result: parse_json(result),
            },
        );
    }

    #[allow(dead_code)]
    pub fn moss_editorial_set_pick(&mut self, ctx: &Context, body: Value) {
        let api = self.api.clone();
        spawn_moss_post(
            ctx,
            &self.tx,
            api,
            "/comfy/mossed/pick".to_owned(),
            body,
            |result| MossEditorialEvent::Pick {
                post: true,
                result: parse_json(result),
            },
        );
    }

    #[allow(dead_code)]
    pub fn moss_editorial_set_charoutfit(&mut self, ctx: &Context, char: &str, id: &str) {
        let body = json!({ "char": char, "id": id });
        let api = self.api.clone();
        spawn_moss_post(
            ctx,
            &self.tx,
            api,
            "/comfy/mossed/charoutfit".to_owned(),
            body,
            |result| MossEditorialEvent::Locks {
                post: true,
                result: parse_json(result),
            },
        );
    }

    #[allow(dead_code)]
    pub fn moss_editorial_set_motif_aspect(&mut self, ctx: &Context, id: &str, aspect: &str) {
        let body = json!({ "id": id, "aspect": aspect });
        let api = self.api.clone();
        let id = id.to_owned();
        spawn_moss_post(
            ctx,
            &self.tx,
            api,
            "/comfy/mossed/motif/aspect".to_owned(),
            body,
            move |result| MossEditorialEvent::MotifAspects {
                post: true,
                result: result.map(|value| {
                    let mut map = BTreeMap::new();
                    if let Some(effective) = value.get("aspect").and_then(Value::as_str) {
                        map.insert(id, effective.to_owned());
                    }
                    MossMotifAspectResponse {
                        aspects: map,
                        count: value.get("count").and_then(Value::as_i64).unwrap_or(0),
                    }
                }),
            },
        );
    }

    pub fn moss_editorial_block_reason(&self, params: &MossGenerationParams) -> Option<String> {
        if !params.editorial.enabled {
            return None;
        }
        if !self.default_tab.options.moss_editorial_available {
            return Some(
                "本机 ComfyUI 缺少 MOSSEditorialBuilder 节点：请安装 Comfyui-MOSS-Editorial 插件并重启 ComfyUI"
                    .to_owned(),
            );
        }
        if params.editorial.uses_pose_control() {
            if !self.default_tab.options.moss_image_control_available {
                return Some(
                    "动作控制需要 MOSSImageControl 节点（ComfyUI 0.50+ 内置），当前不可用"
                        .to_owned(),
                );
            }
            if !MossEditorialParams::has_depth_lora(&params.base.loras) {
                return Some(
                    "动作控制需要深度 LoRA（moss_image_color_depth_control），请在动作控制卡片点击「自动查找并添加」"
                        .to_owned(),
                );
            }
        }
        if !params.editorial.character_is_keep()
            && self.moss_tab.editorial.char_detail_id == params.editorial.character.trim()
            && self.moss_tab.editorial.char_error.is_some()
        {
            return Some(format!(
                "角色不存在：{}（请重新选择角色）",
                params.editorial.character
            ));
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
            MossEditorialEvent::Chars {
                key,
                offset,
                append,
                result,
            } => {
                let loading_match = self.moss_tab.editorial.chars.loading_key == key;
                if loading_match {
                    self.moss_tab.editorial.chars.loading = false;
                }
                let desired = chars_key(
                    &self.moss_tab.editorial.chars.query,
                    &self.moss_tab.editorial.chars.work,
                );
                if key != desired {
                    return;
                }
                match result {
                    Ok(response) => {
                        if append && offset > 0 {
                            self.moss_tab.editorial.chars.items.extend(response.items);
                        } else {
                            self.moss_tab.editorial.chars.items = response.items;
                        }
                        self.moss_tab.editorial.chars.total = response.total;
                        self.moss_tab.editorial.chars.works = response.works;
                        self.moss_tab.editorial.favs.characters = response.fav;
                        self.moss_tab.editorial.chars.loaded_key = key;
                        self.moss_tab.editorial.chars.error = None;
                    }
                    Err(err) => {
                        self.moss_tab.editorial.chars.loaded_key = key;
                        self.moss_tab.editorial.chars.error = Some(err);
                    }
                }
            }
            MossEditorialEvent::Char { id, result } => {
                self.moss_tab.editorial.char_loading = false;
                match result {
                    Ok(character) => {
                        if self.moss_tab.params.editorial.character.trim() == id {
                            self.moss_tab.editorial.char_detail_id = id;
                            self.moss_tab.editorial.char_detail = Some(character);
                            self.moss_tab.editorial.char_error = None;
                        }
                    }
                    Err(err) => {
                        self.moss_tab.editorial.char_detail_id = id.clone();
                        self.moss_tab.editorial.char_error = Some(err.clone());
                        if self.moss_tab.params.editorial.character.trim() == id {
                            if id != "miku" {
                                self.moss_tab.params.editorial.character = "miku".to_owned();
                                self.moss_tab.editorial.char_detail_id.clear();
                                self.moss_tab.editorial.char_detail = None;
                                self.persist_moss_params();
                                self.push_toast(
                                    ToastKind::Warning,
                                    "角色不存在",
                                    format!("{id} 不存在，已重置为 miku"),
                                    now,
                                );
                            } else {
                                self.push_toast(
                                    ToastKind::Error,
                                    "角色校验失败",
                                    format!("miku 无法读取：{err}"),
                                    now,
                                );
                            }
                        }
                    }
                }
            }
            MossEditorialEvent::Outfits { char_id, result } => {
                if self.moss_tab.editorial.outfits.loading_key == char_id {
                    self.moss_tab.editorial.outfits.loading = false;
                }
                if char_id != self.moss_desired_char() {
                    return;
                }
                match result {
                    Ok(response) => {
                        self.moss_tab.editorial.outfits.data = Some(response);
                        self.moss_tab.editorial.outfits.loaded_char = char_id;
                        self.moss_tab.editorial.outfits.error = None;
                    }
                    Err(err) => {
                        self.moss_tab.editorial.outfits.error = Some(err);
                    }
                }
            }
            MossEditorialEvent::Poses {
                key,
                offset,
                result,
            } => {
                if self.moss_tab.editorial.poses.loading_key == key {
                    self.moss_tab.editorial.poses.loading = false;
                }
                let desired = poses_key(
                    &self.moss_tab.editorial.poses.query,
                    &self.moss_tab.editorial.poses.series,
                    &self.moss_tab.editorial.poses.angle,
                    &self.moss_tab.editorial.poses.cat,
                );
                if key != desired {
                    return;
                }
                match result {
                    Ok(response) => {
                        if offset == 0 {
                            self.moss_tab.editorial.poses.items = response.items;
                        } else {
                            self.moss_tab.editorial.poses.items.extend(response.items);
                        }
                        self.moss_tab.editorial.poses.offset = response.offset as usize;
                        self.moss_tab.editorial.poses.total = response.total;
                        self.moss_tab.editorial.poses.facets = response.facets;
                        self.moss_tab.editorial.poses.loaded_key = key;
                        self.moss_tab.editorial.poses.error = None;
                    }
                    Err(err) => {
                        self.moss_tab.editorial.poses.loaded_key = key;
                        self.moss_tab.editorial.poses.error = Some(err);
                    }
                }
            }
            MossEditorialEvent::Build { key, result } => {
                if self.moss_tab.editorial.build.loading_key == key {
                    self.moss_tab.editorial.build.loading = false;
                }
                if self.moss_tab.editorial.build.loading_key != key {
                    return;
                }
                self.moss_tab.editorial.build.key = key;
                match result {
                    Ok(response) if response.ok => {
                        self.moss_tab.editorial.build.text = response.text;
                        self.moss_tab.editorial.build.log = response.log;
                        self.moss_tab.editorial.build.words = response.words;
                        self.moss_tab.editorial.build.paras = response.paras;
                        self.moss_tab.editorial.build.pct = response.pct;
                        self.moss_tab.editorial.build.issues = response.issues;
                        self.moss_tab.editorial.build.error = None;
                        self.moss_tab.editorial.build.ok = true;
                    }
                    Ok(response) => {
                        self.moss_tab.editorial.build.error =
                            Some(response.error.unwrap_or_else(|| "构建预览失败".to_owned()));
                        self.moss_tab.editorial.build.ok = false;
                    }
                    Err(err) => {
                        self.moss_tab.editorial.build.error = Some(err);
                        self.moss_tab.editorial.build.ok = false;
                    }
                }
            }
            MossEditorialEvent::Layout { key, result } => {
                if self.moss_tab.editorial.layout.loading_key == key {
                    self.moss_tab.editorial.layout.loading = false;
                }
                if self.moss_tab.editorial.layout.loading_key != key {
                    return;
                }
                self.moss_tab.editorial.layout.key = key;
                match result {
                    Ok(response) if response.ok => {
                        if response.layout.is_some() {
                            self.moss_tab.editorial.layout.layout = response.layout;
                            self.moss_tab.editorial.layout.selected = 0;
                            self.moss_tab.editorial.layout.dirty = false;
                        }
                        self.moss_tab.editorial.layout.width = response.width;
                        self.moss_tab.editorial.layout.height = response.height;
                        self.moss_tab.editorial.layout.log = response.log;
                        self.moss_tab.editorial.layout.error = None;
                    }
                    Ok(response) => {
                        self.moss_tab.editorial.layout.error =
                            Some(response.error.unwrap_or_else(|| "画框融合失败".to_owned()));
                    }
                    Err(err) => {
                        self.moss_tab.editorial.layout.error = Some(err);
                    }
                }
            }
            MossEditorialEvent::PosePreview { key, result } => {
                if self.moss_tab.editorial.pose_preview.loading_key == key {
                    self.moss_tab.editorial.pose_preview.loading = false;
                }
                if self.moss_tab.editorial.pose_preview.loading_key != key {
                    return;
                }
                match result {
                    Ok(bytes) => match xyz_media::decode_image(&bytes) {
                        Ok(image) => {
                            let image = xyz_media::cap_texture_size(image);
                            self.textures.insert(ctx, "mossed-pose-preview", image);
                            self.moss_tab.editorial.pose_preview.key = key;
                            self.moss_tab.editorial.pose_preview.texture_key =
                                "mossed-pose-preview".to_owned();
                            self.moss_tab.editorial.pose_preview.has_image = true;
                            self.moss_tab.editorial.pose_preview.error = None;
                        }
                        Err(err) => {
                            self.moss_tab.editorial.pose_preview.error = Some(err);
                        }
                    },
                    Err(err) => {
                        self.moss_tab.editorial.pose_preview.error = Some(err);
                    }
                }
            }
            MossEditorialEvent::Favs { post, result } => match result {
                Ok(favs) => {
                    self.moss_tab.editorial.favs = favs;
                    self.moss_tab.editorial.aux_error = None;
                }
                Err(err) => {
                    if post {
                        self.push_toast(ToastKind::Error, "收藏操作失败", err, now);
                    } else {
                        self.moss_tab.editorial.aux_error = Some(err);
                    }
                }
            },
            MossEditorialEvent::Pick { post, result } => match result {
                Ok(pick) => {
                    self.moss_tab.editorial.picks = pick.motif;
                }
                Err(err) => {
                    if post {
                        self.push_toast(ToastKind::Error, "随机池操作失败", err, now);
                    }
                }
            },
            MossEditorialEvent::Locks { post, result } => match result {
                Ok(locks) => {
                    self.moss_tab.editorial.locks = locks.locks;
                }
                Err(err) => {
                    if post {
                        self.push_toast(ToastKind::Error, "角色服装锁定失败", err, now);
                    }
                }
            },
            MossEditorialEvent::MotifAspects { post, result } => match result {
                Ok(response) => {
                    if post {
                        for (id, aspect) in response.aspects {
                            self.moss_tab.editorial.motif_aspects.insert(id, aspect);
                        }
                    } else if response.count > 0 || !response.aspects.is_empty() {
                        self.moss_tab.editorial.motif_aspects = response.aspects;
                    }
                }
                Err(err) => {
                    if post {
                        self.push_toast(ToastKind::Error, "母题画幅保存失败", err, now);
                    }
                }
            },
            MossEditorialEvent::DepthLora(result) => {
                self.moss_tab.editorial.depth_lora_lookup = false;
                match result {
                    Ok(Some(name)) => {
                        if !MossEditorialParams::has_depth_lora(&self.moss_tab.params.base.loras) {
                            self.moss_tab
                                .params
                                .base
                                .loras
                                .push(LoraSelection::new(name.clone(), 1.0));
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
                        let message = "未找到 moss_image_color_depth_control LoRA，请确认 LoRA Manager 已安装该模型"
                            .to_owned();
                        self.moss_tab.editorial.depth_lora_error = Some(message.clone());
                        self.push_toast(ToastKind::Error, "缺少深度控制 LoRA", message, now);
                    }
                    Err(err) => {
                        self.moss_tab.editorial.depth_lora_error = Some(err.clone());
                        self.push_toast(ToastKind::Error, "深度控制 LoRA 查找失败", err, now);
                    }
                }
            }
        }
    }
}

/* ------------------------------------------------------------------ *
 * UI：Moss 入口卡片 / 动作控制卡片 / 基础场景面板 / 姿势选择器
 * ------------------------------------------------------------------ */

fn combo_labeled(
    ui: &mut Ui,
    theme: &xyz_ui::tokens::Theme,
    id: impl std::hash::Hash + std::fmt::Debug,
    selected: &mut String,
    options: &[(String, String)],
    width: f32,
) -> bool {
    let current = options
        .iter()
        .find(|(value, _)| value == selected)
        .map(|(_, label)| label.as_str())
        .unwrap_or(selected.as_str());
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .selected_text(
            RichText::new(current)
                .font(fonts::regular(13.0))
                .color(theme.text()),
        )
        .width(width)
        .height(320.0)
        .show_ui(ui, |ui| {
            for (value, label) in options {
                if ui
                    .selectable_value(selected, value.clone(), label)
                    .changed()
                {
                    changed = true;
                }
            }
        });
    changed
}

fn card_frame(theme: &xyz_ui::tokens::Theme) -> egui::Frame {
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(14, 10))
}

fn resolution_aspect_label(state: &AppState) -> String {
    let base = &state.moss_tab.params.base;
    let aspect = moss_aspect_for_base(base);
    let (w, h) = base.resolved_size();
    format!("{aspect} · {w}×{h}")
}

pub fn entry_card(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, changed: &mut bool) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let options = state.default_tab.options.clone();
    let mut ed = state.moss_tab.params.editorial.clone();
    let mut local = false;
    let manifest = state.moss_tab.editorial.manifest.clone();
    let char_detail = state.moss_tab.editorial.char_detail.clone();
    let manifest_loading = state.moss_tab.editorial.manifest_loading;
    let manifest_error = state.moss_tab.editorial.manifest_error.clone();
    let build = state.moss_tab.editorial.build.clone();
    let pose_detail = state.moss_tab.editorial.pose_detail.clone();
    let aspect_label = resolution_aspect_label(state);

    card_frame(&theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("MOSS 场景换装")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(if ed.enabled { "已启用" } else { "未启用" })
                    .font(fonts::regular(11.0))
                    .color(if ed.enabled {
                        theme.accent()
                    } else {
                        theme.muted()
                    }),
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
                    state.refresh_moss_editorial(&ctx);
                }
                if checkbox_field(ui, &theme, &mut ed.enabled, "启用", 84.0) {
                    local = true;
                }
            });
        });
        ui.label(
            RichText::new(
                "使用本机 Comfyui-MOSS-Editorial 插件的 MOSSEditorialBuilder 生成提示词；启用时工作流跳过 TIPO 与正向分块。数据经 /mossed/* 读取（不复制插件词库）。",
            )
            .font(fonts::regular(11.0))
            .color(theme.muted()),
        );
        if ed.enabled && !options.moss_editorial_available {
            ui.label(
                RichText::new(
                    "缺少 MOSSEditorialBuilder 节点：启用后提交会被阻止，请安装 Comfyui-MOSS-Editorial 插件并重启 ComfyUI",
                )
                .font(fonts::regular(12.0))
                .color(theme.warning()),
            );
        }
        if manifest_loading && manifest.is_none() {
            muted_label(ui, &theme, "正在读取 /mossed/manifest …");
        }
        if let Some(err) = &manifest_error {
            ui.label(
                RichText::new(format!("插件数据读取失败：{err}"))
                    .font(fonts::regular(11.0))
                    .color(theme.warning()),
            );
        }
        ui.add_space(4.0);

        let char_label = if ed.character_is_keep() {
            "保持母题原样".to_owned()
        } else if let Some(detail) = &char_detail {
            format!("{}（{}）", detail.zh, detail.id)
        } else {
            ed.character.clone()
        };
        let motif_label = manifest
            .as_ref()
            .and_then(|m| m.motif(&ed.motif))
            .map(|m| {
                if m.zh.is_empty() {
                    m.id.clone()
                } else {
                    format!("{}（{}）", m.zh, m.id)
                }
            })
            .unwrap_or_else(|| ed.motif.clone());
        let costume_label = if ed.costume == MOSS_EDITORIAL_AUTO_COSTUME
            || ed.costume == MOSS_EDITORIAL_KEEP_COSTUME
        {
            ed.costume.clone()
        } else if let Some(m) = &manifest {
            format!("{}（{}）", m.costume_zh(&ed.costume), ed.costume)
        } else {
            ed.costume.clone()
        };
        let pose_label = if ed.pose_id.is_empty() {
            "未选择姿势".to_owned()
        } else if let Some(pose) = &pose_detail {
            if pose.id == ed.pose_id {
                format!(
                    "{} {} · {}",
                    pose.code,
                    pose.name_zh,
                    ed.pose_mode
                )
            } else {
                format!("{} · {}", ed.pose_id, ed.pose_mode)
            }
        } else {
            format!("{} · {}", ed.pose_id, ed.pose_mode)
        };
        let counts = manifest
            .as_ref()
            .map(|m| format!("{} 母题 / {} 服装模板", m.motifs.len(), m.costume_templates.len()))
            .unwrap_or_else(|| "未加载数据".to_owned());
        ui.label(
            RichText::new(format!(
                "角色：{char_label}　母题：{motif_label}　服装：{costume_label}"
            ))
            .font(fonts::regular(12.0))
            .color(theme.text()),
        );
        ui.label(
            RichText::new(format!(
                "画幅：{aspect_label}（由宽高比派生）　风格：{}　输出：{}　姿势：{pose_label}",
                ed.art_style, ed.output_mode
            ))
            .font(fonts::regular(12.0))
            .color(theme.text()),
        );
        ui.label(
            RichText::new(format!(
                "数据：{counts}　节点：MOSSEditorialBuilder {} / MOSSImageControl {}",
                if options.moss_editorial_available { "可用" } else { "缺失" },
                if options.moss_image_control_available { "可用" } else { "缺失" },
            ))
            .font(fonts::regular(11.0))
            .color(theme.muted()),
        );
        if ed.enabled && build.ok {
            ui.label(
                RichText::new(format!(
                    "提示词预览：{} 字/词 · {} 段 · {} 个问题",
                    build.words,
                    build.paras,
                    build.issues.len()
                ))
                .font(fonts::regular(11.0))
                .color(if build.issues.is_empty() {
                    theme.muted()
                } else {
                    theme.warning()
                }),
            );
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if button_sized(
                ui,
                cx,
                ButtonKind::Primary,
                ButtonSize::Sm,
                "场景换装面板",
                Some("SlidersHorizontal"),
                true,
            )
            .clicked()
            {
                state.moss_tab.editorial.modal_open = true;
                state.ensure_moss_editorial(&ctx);
                if state.moss_tab.editorial.pose_picker_open {
                    state.moss_tab.editorial.pose_picker_open = false;
                }
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "选择姿势",
                Some("PersonStanding"),
                true,
            )
            .clicked()
            {
                state.moss_tab.editorial.pose_picker_open = true;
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
                state.moss_tab.params.editorial.pose_id.clear();
                state.moss_tab.editorial.pose_detail = None;
                state.moss_tab.editorial.depth_lora_attempted = false;
                state.moss_tab.editorial.depth_lora_error = None;
                state.moss_tab.editorial.pose_preview.has_image = false;
                state.moss_tab.editorial.pose_preview.key.clear();
                *changed = true;
            }
        });
    });
    if local {
        state.moss_tab.params.editorial = ed;
        *changed = true;
    }
}

pub fn action_control_card(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, changed: &mut bool) {
    if !state.moss_tab.params.editorial.enabled {
        return;
    }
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
                RichText::new("动作控制（MOSSImageControl）")
                    .font(fonts::bold(13.0))
                    .color(theme.text()),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(if ed.pose_id.is_empty() {
                    "未选择姿势"
                } else if ed.pose_mode == "仅转画框" {
                    "仅转画框（深度旁路）"
                } else {
                    "深度控制启用"
                })
                .font(fonts::regular(11.0))
                .color(if ed.pose_id.is_empty() {
                    theme.muted()
                } else {
                    theme.accent()
                }),
            );
        });
        let pose_label = if ed.pose_id.is_empty() {
            "未选择姿势（点击「选择姿势」从 /mossed/poses 图库选择）".to_owned()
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
        ui.label(
            RichText::new(format!("当前姿势：{pose_label}"))
                .font(fonts::regular(12.0))
                .color(theme.text()),
        );
        ui.horizontal(|ui| {
            if button_sized(
                ui,
                cx,
                ButtonKind::Primary,
                ButtonSize::Sm,
                "选择姿势",
                Some("PersonStanding"),
                true,
            )
            .clicked()
            {
                state.moss_tab.editorial.pose_picker_open = true;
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
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("姿势模式")
                    .font(fonts::regular(12.0))
                    .color(theme.muted()),
            );
            for mode in MOSS_EDITORIAL_POSE_MODES {
                let active = ed.pose_mode == mode;
                let kind = if active {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                };
                if button_sized(ui, cx, kind, ButtonSize::Sm, mode, None, true).clicked() {
                    ed.pose_mode = mode.to_owned();
                    local = true;
                }
            }
        });
        ui.label(
            RichText::new("精准深度：按深度图约束动作；宽松深度：柔化深度图（建议结束步占比 0.25–0.35）；仅转画框：只用姿势构图框，旁路深度控制、不锁身材。")
                .font(fonts::regular(11.0))
                .color(theme.muted()),
        );
        let mut align = ed.pose_align_box;
        if checkbox_field(ui, &theme, &mut align, "对齐人物框（姿势深度图对齐角色画框）", 360.0) {
            ed.pose_align_box = align;
            local = true;
        }
        let mut strength = ed.pose_strength;
        if f64_slider(ui, &theme, &mut strength, 0.0..=2.0, 280.0) {
            ed.pose_strength = ((strength / 0.05).round() * 0.05).clamp(0.0, 2.0);
            local = true;
        }
        ui.label(
            RichText::new(format!(
                "姿势控制强度：{:.2}（0 = 关闭，1.0 = 训练强度，范围 0–2）{}",
                ed.pose_strength,
                if ed.pose_mode == "仅转画框" {
                    " · 仅转画框模式下强度归零"
                } else {
                    ""
                }
            ))
            .font(fonts::regular(11.0))
            .color(theme.muted()),
        );
        let mut end_percent = ed.pose_end_percent;
        if f64_slider(ui, &theme, &mut end_percent, 0.0..=1.0, 280.0) {
            ed.pose_end_percent = (end_percent.clamp(0.0, 1.0) * 1000.0).round() / 1000.0;
            local = true;
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "结束步占比（end_percent）：{:.2}（结束越早越放松形体，默认 0.65）",
                    ed.pose_end_percent
                ))
                .font(fonts::regular(11.0))
                .color(theme.muted()),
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
        if ed.pose_mode == "宽松深度" {
            ui.label(
                RichText::new("宽松深度建议结束步占比 0.25–0.35（一键 0.30），让后半段采样放松人物形体。")
                    .font(fonts::regular(11.0))
                    .color(theme.warning()),
            );
        }
        ui.add_space(4.0);
        if ed.pose_id.is_empty() || ed.pose_mode == "仅转画框" {
            ui.label(
                RichText::new(if ed.pose_mode == "仅转画框" {
                    "仅转画框模式旁路 MOSSImageControl，不需要深度控制 LoRA。"
                } else {
                    "选择姿势后可合成深度预览，并在需要时自动查找深度控制 LoRA。"
                })
                .font(fonts::regular(11.0))
                .color(theme.muted()),
            );
        } else if !options.moss_image_control_available {
            ui.label(
                RichText::new("缺少 MOSSImageControl 节点：动作控制提交会被阻止，请升级 ComfyUI 到 0.50+")
                    .font(fonts::regular(12.0))
                    .color(theme.warning()),
            );
        } else if !has_depth_lora {
            ui.label(
                RichText::new(format!(
                    "缺少深度控制 LoRA（{MOSS_DEPTH_LORA_KEY}）：选中姿势后会自动经 LoRA Manager 查找并添加（权重 1.0）"
                ))
                .font(fonts::regular(12.0))
                .color(theme.warning()),
            );
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                if depth_lookup { "查找中…" } else { "自动查找并添加" },
                Some("Download"),
                !depth_lookup,
            )
            .clicked()
            {
                state.ensure_moss_depth_lora(&ctx, true);
            }
        } else {
            ui.label(
                RichText::new(format!(
                    "深度控制 LoRA 已加载：{}",
                    depth_lora_name.unwrap_or_default()
                ))
                .font(fonts::regular(11.0))
                .color(theme.accent()),
            );
        }
        if let Some(err) = &depth_error {
            ui.label(
                RichText::new(err)
                    .font(fonts::regular(11.0))
                    .color(theme.warning()),
            );
        }
        if !ed.pose_id.is_empty() && ed.pose_mode != "仅转画框" {
            ui.add_space(6.0);
            ui.label(
                RichText::new("合成深度预览")
                    .font(fonts::bold(12.0))
                    .color(theme.text()),
            );
            if let Some(tex_id) = preview_tex {
                let width = ui.available_width().min(280.0);
                let height = (width * 1.35).min(320.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
                rounded_rect(
                    ui.painter(),
                    rect,
                    8,
                    theme.surface(),
                    Some(Stroke::new(1.0, theme.border())),
                );
                rounded_image(
                    ui.painter(),
                    tex_id,
                    rect.shrink(2.0),
                    egui::CornerRadius::same(6),
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            } else if preview.loading {
                muted_label(ui, &theme, "正在合成深度预览…");
            } else if let Some(err) = &preview.error {
                ui.label(
                    RichText::new(format!("深度预览失败：{err}"))
                        .font(fonts::regular(11.0))
                        .color(theme.warning()),
                );
            } else {
                muted_label(ui, &theme, "等待合成深度预览…");
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "刷新预览",
                None,
                !preview.loading,
            )
            .clicked()
            {
                state.moss_tab.editorial.pose_preview.key.clear();
                state.moss_tab.editorial.pose_preview.loading_key.clear();
                state.moss_tab.editorial.preview_due_key.clear();
                state.moss_tab.editorial.preview_due_at = 0.0;
                state.moss_tab.editorial.pose_preview.has_image = false;
            }
        }
    });
    if local {
        let pose_changed = state.moss_tab.params.editorial.pose_id != ed.pose_id
            || state.moss_tab.params.editorial.pose_mode != ed.pose_mode;
        state.moss_tab.params.editorial = ed;
        if pose_changed {
            state.moss_tab.editorial.depth_lora_attempted = false;
            state.moss_tab.editorial.depth_lora_error = None;
            state.moss_tab.editorial.pose_preview.key.clear();
            state.moss_tab.editorial.pose_preview.loading_key.clear();
            state.moss_tab.editorial.preview_due_key.clear();
            state.moss_tab.editorial.preview_due_at = 0.0;
            state.moss_tab.editorial.pose_preview.has_image = false;
            if state.moss_tab.params.editorial.uses_pose_control() {
                state.ensure_moss_depth_lora(&ctx, false);
            }
        }
        *changed = true;
    }
}

pub fn show_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    if state.moss_tab.editorial.pose_picker_open {
        pose_picker_modal(ctx, cx, state, now);
    }
    if state.moss_tab.editorial.modal_open && !state.moss_tab.editorial.pose_picker_open {
        scene_modal(ctx, cx, state, now);
    }
}

fn scene_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let theme = cx.theme.clone();
    let manifest = state.moss_tab.editorial.manifest.clone();
    let char_detail = state.moss_tab.editorial.char_detail.clone();
    let char_loading = state.moss_tab.editorial.char_loading;
    let char_error = state.moss_tab.editorial.char_error.clone();
    let build = state.moss_tab.editorial.build.clone();
    let mut ed = state.moss_tab.params.editorial.clone();
    let aspect_label = resolution_aspect_label(state);
    let preview_text = if !build.ok && build.text.is_empty() {
        String::new()
    } else {
        apply_preview_overrides(&build.text, &ed.override_prompt, &ed.trigger_input)
    };
    let mut changed = false;
    let mut start_generation = false;
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("moss-editorial-modal"),
        "MOSS 场景换装",
        900.0,
        |ui, cx| {
            let body_h = (ctx.content_rect().height() * 0.86 - 170.0).clamp(240.0, 520.0);
            ScrollArea::vertical()
                .id_salt("moss-editorial-modal-scroll")
                .max_height(body_h)
                .min_scrolled_height(body_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let gap = 14.0;
                    let inner_w = ui.available_width();
                    let col_w = ((inner_w - gap * 2.0) / 3.0).max(150.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.allocate_ui_with_layout(
                            Vec2::new(col_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(col_w);
                                field(ui, &theme, "画面风格", |ui| {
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
                                    let mut current = ed.art_style.clone();
                                    if !styles.contains(&current) {
                                        current = styles[0].clone();
                                        ed.art_style = current.clone();
                                        changed = true;
                                    }
                                    if crate::screens::anima::select_list(
                                        ui,
                                        &theme,
                                        "mossed-art-style",
                                        &mut current,
                                        &styles,
                                        col_w,
                                    ) {
                                        ed.art_style = current;
                                        changed = true;
                                    }
                                });
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(col_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(col_w);
                                field(ui, &theme, "输出模式", |ui| {
                                    let options: Vec<(String, String)> =
                                        MOSS_EDITORIAL_OUTPUT_MODES
                                            .iter()
                                            .map(|s| ((*s).to_owned(), (*s).to_owned()))
                                            .collect();
                                    if combo_labeled(
                                        ui,
                                        &theme,
                                        "mossed-output-mode",
                                        &mut ed.output_mode,
                                        &options,
                                        col_w,
                                    ) {
                                        changed = true;
                                    }
                                });
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(col_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(col_w);
                                field(ui, &theme, "画幅（由宽高比派生）", |ui| {
                                    ui.label(
                                        RichText::new(&aspect_label)
                                            .font(fonts::regular(13.0))
                                            .color(theme.text()),
                                    );
                                });
                                ui.label(
                                    RichText::new(
                                        "修改请关闭面板，在 Moss 页调整宽高比 / 百万像素 / 倍数",
                                    )
                                    .font(fonts::regular(11.0))
                                    .color(theme.muted()),
                                );
                            },
                        );
                    });
                    ui.add_space(8.0);

                    let gap2 = 14.0;
                    let col2 = ((ui.available_width() - gap2) / 2.0).max(180.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap2;
                        ui.allocate_ui_with_layout(
                            Vec2::new(col2, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(col2);
                                field(ui, &theme, "角色 ID", |ui| {
                                    if text_input(
                                        ui,
                                        &theme,
                                        &mut ed.character,
                                        "miku / furina（留空 = 保持母题原样）",
                                        col2,
                                    )
                                    .changed()
                                    {
                                        changed = true;
                                    }
                                });
                                let char_line = if ed.character_is_keep() {
                                    "保持母题原样：不替换角色".to_owned()
                                } else if char_loading {
                                    "正在校验角色…".to_owned()
                                } else if let Some(err) = &char_error {
                                    format!("角色校验失败：{err}")
                                } else if let Some(detail) = &char_detail {
                                    if detail.id == ed.character.trim() {
                                        format!(
                                            "{} · {}（{}）",
                                            detail.zh, detail.work_zh, detail.id
                                        )
                                    } else {
                                        format!("{}（{}）", detail.zh, detail.id)
                                    }
                                } else {
                                    "等待校验角色".to_owned()
                                };
                                ui.label(
                                    RichText::new(char_line).font(fonts::regular(11.0)).color(
                                        if char_error.is_some() {
                                            theme.warning()
                                        } else {
                                            theme.muted()
                                        },
                                    ),
                                );
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(col2, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(col2);
                                field(ui, &theme, "母题", |ui| {
                                    if let Some(m) = &manifest {
                                        if !m.motifs.is_empty() {
                                            let options: Vec<(String, String)> = m
                                                .motifs
                                                .iter()
                                                .map(|motif| {
                                                    let label = if motif.title.is_empty() {
                                                        format!("{}（{}）", motif.zh, motif.id)
                                                    } else {
                                                        format!(
                                                            "{} · {}（{}）",
                                                            motif.zh, motif.title, motif.id
                                                        )
                                                    };
                                                    (motif.id.clone(), label)
                                                })
                                                .collect();
                                            if !options.iter().any(|(v, _)| v == &ed.motif) {
                                                ed.motif = options[0].0.clone();
                                                changed = true;
                                            }
                                            if combo_labeled(
                                                ui,
                                                &theme,
                                                "mossed-motif",
                                                &mut ed.motif,
                                                &options,
                                                col2,
                                            ) {
                                                changed = true;
                                            }
                                        }
                                    } else if text_input(ui, &theme, &mut ed.motif, "母题 ID", col2)
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                });
                            },
                        );
                    });
                    ui.add_space(6.0);

                    let gap2 = 14.0;
                    let col2 = ((ui.available_width() - gap2) / 2.0).max(180.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap2;
                        ui.allocate_ui_with_layout(
                            Vec2::new(col2, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(col2);
                                field(ui, &theme, "服装", |ui| {
                                    let mut options = vec![
                                        (
                                            MOSS_EDITORIAL_AUTO_COSTUME.to_owned(),
                                            MOSS_EDITORIAL_AUTO_COSTUME.to_owned(),
                                        ),
                                        (
                                            MOSS_EDITORIAL_KEEP_COSTUME.to_owned(),
                                            MOSS_EDITORIAL_KEEP_COSTUME.to_owned(),
                                        ),
                                    ];
                                    if let Some(m) = &manifest {
                                        for t in &m.costume_templates {
                                            options.push((
                                                t.id.clone(),
                                                format!("{}（{}）", t.zh, t.id),
                                            ));
                                        }
                                    }
                                    if !options.iter().any(|(v, _)| v == &ed.costume) {
                                        ed.costume = MOSS_EDITORIAL_AUTO_COSTUME.to_owned();
                                        changed = true;
                                    }
                                    if combo_labeled(
                                        ui,
                                        &theme,
                                        "mossed-costume",
                                        &mut ed.costume,
                                        &options,
                                        col2,
                                    ) {
                                        changed = true;
                                    }
                                });
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(col2, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(col2);
                                field(ui, &theme, "单品（char: / lib:）", |ui| {
                                    if text_input(
                                        ui,
                                        &theme,
                                        &mut ed.item,
                                        "char:default 或 lib:ol_denim_tee",
                                        col2,
                                    )
                                    .changed()
                                    {
                                        changed = true;
                                    }
                                });
                            },
                        );
                    });
                    ui.add_space(6.0);
                    field(
                        ui,
                        &theme,
                        "覆盖提示词（留空 = 使用插件装配）",
                        |ui| {
                            if text_area(
                                ui,
                                &theme,
                                &mut ed.override_prompt,
                                "覆盖提示词会跳过插件装配与随机抽取",
                                2,
                                ui.available_width(),
                            )
                            .changed()
                            {
                                changed = true;
                            }
                        },
                    );
                    field(
                        ui,
                        &theme,
                        "触发词输入（会合并进提示词）",
                        |ui| {
                            if text_input(
                                ui,
                                &theme,
                                &mut ed.trigger_input,
                                "额外触发词（如角色 LoRA 触发词）",
                                ui.available_width(),
                            )
                            .changed()
                            {
                                changed = true;
                            }
                        },
                    );
                    ui.add_space(4.0);
                    field(
                        ui,
                        &theme,
                        "画框布局数据（JSON，可留空）",
                        |ui| {
                            if text_area(
                                ui,
                                &theme,
                                &mut ed.layout_data,
                                "{\"items\":[...]}；仅 MOSS画框JSON 模式生效",
                                3,
                                ui.available_width(),
                            )
                            .changed()
                            {
                                changed = true;
                            }
                        },
                    );
                    ui.horizontal(|ui| {
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Secondary,
                            ButtonSize::Sm,
                            "重新融合画框",
                            None,
                            true,
                        )
                        .clicked()
                        {
                            state.reload_moss_layout(ctx);
                        }
                        if !ed.layout_data.is_empty()
                            && button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "清空画框布局",
                                None,
                                true,
                            )
                            .clicked()
                        {
                            ed.layout_data.clear();
                            changed = true;
                        }
                    });
                    ui.add_space(6.0);

                    egui::Frame::new()
                        .fill(theme.surface())
                        .stroke(Stroke::new(1.0, theme.border()))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("提示词实时预览（/mossed/build + 触发词注入）")
                                        .font(fonts::bold(12.0))
                                        .color(theme.text()),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if button_sized(
                                        ui,
                                        cx,
                                        ButtonKind::Secondary,
                                        ButtonSize::Sm,
                                        "刷新预览",
                                        None,
                                        !build.loading,
                                    )
                                    .clicked()
                                    {
                                        state.moss_tab.editorial.build.key.clear();
                                        state.moss_tab.editorial.build.loading_key.clear();
                                        state.moss_tab.editorial.build.loading = false;
                                        state.moss_tab.editorial.build_due_key.clear();
                                        state.moss_tab.editorial.build_due_at = 0.0;
                                    }
                                });
                            });
                            if build.loading {
                                muted_label(ui, &theme, "正在生成预览…");
                            } else if let Some(err) = &build.error {
                                ui.label(
                                    RichText::new(format!("预览失败：{err}"))
                                        .font(fonts::regular(12.0))
                                        .color(theme.warning()),
                                );
                            } else if preview_text.is_empty() {
                                muted_label(ui, &theme, "暂无预览");
                            } else {
                                ui.label(
                                    RichText::new(format!(
                                        "{} 字/词 · {} 段 · {} 个问题{}",
                                        build.words,
                                        build.paras,
                                        build.issues.len(),
                                        if ed.character_pool != "关闭" || ed.scene_pool != "关闭"
                                        {
                                            " · 随机池在生成时由节点抽取，预览未套用"
                                        } else {
                                            ""
                                        }
                                    ))
                                    .font(fonts::regular(11.0))
                                    .color(theme.muted()),
                                );
                                let mut shown = preview_text.clone();
                                egui::ScrollArea::vertical()
                                    .id_salt("mossed-build-preview")
                                    .max_height(140.0)
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::TextEdit::multiline(&mut shown)
                                                .font(fonts::regular(12.0))
                                                .text_color(theme.text())
                                                .desired_width(f32::INFINITY)
                                                .interactive(false),
                                        );
                                    });
                                for issue in &build.issues {
                                    ui.label(
                                        RichText::new(format!("⚠ {issue}"))
                                            .font(fonts::regular(11.0))
                                            .color(theme.warning()),
                                    );
                                }
                            }
                        });
                });
            ui.add_space(8.0);
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked() {
                    return Some(false);
                }
                if button(
                    ui,
                    cx,
                    ButtonKind::Primary,
                    "保存并生成",
                    Some("Zap"),
                    !state.progress.running,
                )
                .clicked()
                {
                    return Some(true);
                }
                None
            })
        },
    );
    if changed {
        state.moss_tab.params.editorial = ed;
        state.persist_moss_params();
    }
    let result = result.flatten();
    if outcome.closed || result.is_some() {
        state.moss_tab.editorial.modal_open = false;
        if result == Some(true) {
            start_generation = true;
        }
    }
    if start_generation {
        state.start_moss_generation(ctx);
    }
    let _ = now;
}

fn pose_picker_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, _now: f64) {
    let theme = cx.theme.clone();
    let mut query = state.moss_tab.editorial.poses.query.clone();
    let mut series = state.moss_tab.editorial.poses.series.clone();
    let items = state.moss_tab.editorial.poses.items.clone();
    let total = state.moss_tab.editorial.poses.total;
    let offset = state.moss_tab.editorial.poses.offset;
    let facets = state.moss_tab.editorial.poses.facets.clone();
    let loading = state.moss_tab.editorial.poses.loading;
    let error = state.moss_tab.editorial.poses.error.clone();
    let current_pose = state.moss_tab.params.editorial.pose_id.clone();
    let mut reload = false;
    let mut selected: Option<MossPose> = None;
    let mut page_offset: Option<usize> = None;
    let mut clear_pose = false;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("mossed-pose-picker"),
        "选择姿势参考（/mossed/poses）",
        900.0,
        |ui, cx| {
            ui.set_width(ui.available_width());
            let gap = 8.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let search_w = 240.0;
                if text_input(ui, &theme, &mut query, "搜索姿势名称 / 编号", search_w).changed()
                {
                    // 输入时不立刻请求，点击搜索或回车再加载。
                }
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
                {
                    reload = true;
                }
                let mut series_opts = vec![("".to_owned(), "全部系列".to_owned())];
                for facet in &facets.series {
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
                    240.0,
                ) {
                    reload = true;
                }
                ui.label(
                    RichText::new(format!(
                        "共 {total} 条 · 当前 {}-{}",
                        offset + 1,
                        (offset + items.len()).min(total.max(0) as usize)
                    ))
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
                );
            });
            if let Some(err) = &error {
                ui.label(
                    RichText::new(format!("姿势加载失败：{err}"))
                        .font(fonts::regular(12.0))
                        .color(theme.warning()),
                );
            }
            ui.add_space(4.0);
            let cols = 6usize;
            let gap = 8.0;
            let inner_w = ui.available_width();
            let cell_w = ((inner_w - gap * (cols as f32 - 1.0)) / cols as f32).max(90.0);
            let cell_h = cell_w * 1.35 + 42.0;
            ScrollArea::vertical()
                .id_salt("mossed-pose-grid")
                .max_height(500.0)
                .show(ui, |ui| {
                    let rows = items.len().div_ceil(cols);
                    for row in 0..rows {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for col in 0..cols {
                                let Some(pose) = items.get(row * cols + col) else {
                                    continue;
                                };
                                let (rect, resp) = ui
                                    .allocate_exact_size(Vec2::new(cell_w, cell_h), Sense::click());
                                let selected_now = pose.id == current_pose;
                                let fill = if selected_now {
                                    theme.accent_soft()
                                } else if resp.hovered() {
                                    theme.surface()
                                } else {
                                    theme.surface_alt()
                                };
                                let stroke = if selected_now {
                                    Stroke::new(1.5, theme.accent())
                                } else {
                                    Stroke::new(1.0, theme.border())
                                };
                                rounded_rect(ui.painter(), rect, 8, fill, Some(stroke));
                                let img_rect = Rect::from_min_size(
                                    rect.min + Vec2::new(4.0, 4.0),
                                    Vec2::new(cell_w - 8.0, cell_w * 1.35 - 8.0),
                                );
                                let url = format!(
                                    "/comfy/mossed/pose/img/thumb/{}",
                                    xyz_core::exampleimages::query_escape(&pose.id)
                                );
                                state.ensure_image(ctx, &url);
                                if let Some(tex) = state.textures.get(&url) {
                                    rounded_image(
                                        ui.painter(),
                                        tex.id(),
                                        img_rect,
                                        egui::CornerRadius::same(6),
                                        Rect::from_min_max(
                                            egui::pos2(0.0, 0.0),
                                            egui::pos2(1.0, 1.0),
                                        ),
                                        egui::Color32::WHITE,
                                    );
                                } else {
                                    ui.painter().text(
                                        img_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "加载中…",
                                        fonts::regular(11.0),
                                        theme.muted(),
                                    );
                                }
                                let title = if pose.name_zh.is_empty() {
                                    pose.name.clone()
                                } else {
                                    pose.name_zh.clone()
                                };
                                ui.painter().text(
                                    egui::pos2(rect.left() + 6.0, img_rect.bottom() + 12.0),
                                    egui::Align2::LEFT_CENTER,
                                    format!("{} {}", pose.code, title),
                                    fonts::regular(10.5),
                                    theme.text(),
                                );
                                if resp.clicked() {
                                    selected = Some(pose.clone());
                                }
                            }
                        });
                        ui.add_space(gap);
                    }
                });
            if items.is_empty() && !loading {
                muted_label(ui, &theme, "没有匹配的姿势");
            }
            if loading {
                muted_label(ui, &theme, "正在加载姿势…");
            }
            ui.add_space(6.0);
            modal_actions(ui, |ui| {
                if button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked() {
                    return Some(0);
                }
                if !current_pose.is_empty()
                    && button(ui, cx, ButtonKind::Secondary, "清除姿势", None, true).clicked()
                {
                    clear_pose = true;
                    return Some(1);
                }
                if offset > 0
                    && button(ui, cx, ButtonKind::Secondary, "上一页", None, !loading).clicked()
                {
                    page_offset = Some(offset.saturating_sub(48));
                }
                if (offset + 48) < total.max(0) as usize
                    && button(ui, cx, ButtonKind::Primary, "下一页", None, !loading).clicked()
                {
                    page_offset = Some(offset + 48);
                }
                None
            })
        },
    );
    let closed = outcome.closed;
    let current_key = poses_key(
        &state.moss_tab.editorial.poses.query,
        &state.moss_tab.editorial.poses.series,
        &state.moss_tab.editorial.poses.angle,
        &state.moss_tab.editorial.poses.cat,
    );
    let new_key = poses_key(
        &query,
        &series,
        &state.moss_tab.editorial.poses.angle,
        &state.moss_tab.editorial.poses.cat,
    );
    if reload || new_key != current_key {
        state.moss_tab.editorial.poses.query = query;
        state.moss_tab.editorial.poses.series = series;
        state.moss_tab.editorial.poses.loaded_key.clear();
        state.moss_tab.editorial.poses.loading_key.clear();
        state.moss_tab.editorial.poses.loading = false;
        state.moss_tab.editorial.poses.offset = 0;
        state.load_moss_poses_page(ctx, 0);
    }
    if let Some(next_offset) = page_offset {
        state.load_moss_poses_page(ctx, next_offset);
    }
    if let Some(pose) = selected {
        state.moss_tab.params.editorial.pose_id = pose.id.clone();
        state.moss_tab.editorial.pose_detail = Some(pose);
        state.moss_tab.editorial.pose_picker_open = false;
        state.moss_tab.editorial.depth_lora_attempted = false;
        state.moss_tab.editorial.depth_lora_error = None;
        state.moss_tab.editorial.pose_preview.key.clear();
        state.moss_tab.editorial.pose_preview.loading_key.clear();
        state.moss_tab.editorial.preview_due_key.clear();
        state.moss_tab.editorial.preview_due_at = 0.0;
        state.moss_tab.editorial.pose_preview.has_image = false;
        state.persist_moss_params();
        if state.moss_tab.params.editorial.uses_pose_control() {
            state.ensure_moss_depth_lora(ctx, false);
        }
    } else if clear_pose {
        state.moss_tab.params.editorial.pose_id.clear();
        state.moss_tab.editorial.pose_detail = None;
        state.moss_tab.editorial.depth_lora_attempted = false;
        state.moss_tab.editorial.depth_lora_error = None;
        state.moss_tab.editorial.pose_preview.has_image = false;
        state.moss_tab.editorial.pose_preview.key.clear();
        state.persist_moss_params();
        state.moss_tab.editorial.pose_picker_open = false;
    } else if closed {
        state.moss_tab.editorial.pose_picker_open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_state() -> AppState {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let api = LocalApi::new("http://127.0.0.1:1");
        AppState::new(api, runtime.handle().clone(), false)
    }

    #[test]
    fn gate_blocks_missing_nodes_and_depth_lora() {
        let mut state = test_state();
        let mut params = MossGenerationParams::default();
        params.normalize();
        params.editorial.enabled = true;
        params.editorial.pose_id = "full_sexy_P001_front".to_owned();
        state.default_tab.options.moss_editorial_available = false;
        assert!(state
            .moss_editorial_block_reason(&params)
            .unwrap()
            .contains("MOSSEditorialBuilder"));
        state.default_tab.options.moss_editorial_available = true;
        state.default_tab.options.moss_image_control_available = false;
        assert!(state
            .moss_editorial_block_reason(&params)
            .unwrap()
            .contains("MOSSImageControl"));
        state.default_tab.options.moss_image_control_available = true;
        assert!(state
            .moss_editorial_block_reason(&params)
            .unwrap()
            .contains("深度 LoRA"));
        params.base.loras.push(LoraSelection::new(
            "MOSSLora/Style/moss_image_color_depth_control.safetensors",
            1.0,
        ));
        assert!(state.moss_editorial_block_reason(&params).is_none());
        params.editorial.pose_mode = "仅转画框".to_owned();
        state.default_tab.options.moss_image_control_available = false;
        params.base.loras.clear();
        assert!(state.moss_editorial_block_reason(&params).is_none());
        params.editorial.enabled = false;
        state.default_tab.options.moss_editorial_available = false;
        assert!(state.moss_editorial_block_reason(&params).is_none());
    }

    #[test]
    fn depth_lora_event_adds_lora_once_and_persists() {
        let mut state = test_state();
        let ctx = Context::default();
        let event = MossEditorialEvent::DepthLora(Ok(Some(
            "MOSSLora/Style/moss_image_color_depth_control.safetensors".to_owned(),
        )));
        state.handle_moss_editorial_event(&ctx, event.clone(), 1.0);
        assert_eq!(state.moss_tab.params.base.loras.len(), 1);
        assert_eq!(state.moss_tab.params.base.loras[0].strength, 1.0);
        assert_eq!(state.moss_tab.params.base.loras[0].clip_strength, 1.0);
        assert!(MossEditorialParams::has_depth_lora(
            &state.moss_tab.params.base.loras
        ));
        assert!(state.pending_writes.contains_key("comfyui_moss_params"));
        state.handle_moss_editorial_event(&ctx, event, 2.0);
        assert_eq!(state.moss_tab.params.base.loras.len(), 1);
        assert!(state.moss_tab.editorial.depth_lora_error.is_none());
    }

    #[test]
    fn manifest_event_validates_ids_and_marks_loaded() {
        let mut state = test_state();
        let ctx = Context::default();
        let manifest = MossManifest {
            motifs: vec![xyz_core::moss_editorial::MossMotif {
                id: "m1".to_owned(),
                zh: "母题一".to_owned(),
                ..Default::default()
            }],
            costume_templates: vec![xyz_core::moss_editorial::MossCostumeTemplate {
                id: "tailored_suit".to_owned(),
                zh: "利落西装式".to_owned(),
                desc: String::new(),
            }],
            art_styles: vec!["跟随母题（默认）".to_owned(), "90年代复古动画".to_owned()],
            ..Default::default()
        };
        {
            let ed = &mut state.moss_tab.params.editorial;
            ed.motif = "missing".to_owned();
            ed.costume = "missing".to_owned();
            ed.art_style = "missing".to_owned();
        }
        state.handle_moss_editorial_event(&ctx, MossEditorialEvent::Manifest(Ok(manifest)), 1.0);
        assert!(state.moss_tab.editorial.manifest_loaded);
        assert!(!state.moss_tab.editorial.manifest_loading);
        assert!(state.moss_tab.editorial.manifest_error.is_none());
        let ed = &state.moss_tab.params.editorial;
        assert_eq!(ed.motif, "m1");
        assert_eq!(ed.costume, MOSS_EDITORIAL_AUTO_COSTUME);
        assert_eq!(ed.art_style, "跟随母题（默认）");
        assert!(state.pending_writes.contains_key("comfyui_moss_params"));
    }

    #[test]
    fn char_error_resets_unknown_character_to_miku() {
        let mut state = test_state();
        let ctx = Context::default();
        state.moss_tab.params.editorial.character = "ghost_char".to_owned();
        state.handle_moss_editorial_event(
            &ctx,
            MossEditorialEvent::Char {
                id: "ghost_char".to_owned(),
                result: Err("HTTP 404".to_owned()),
            },
            1.0,
        );
        assert_eq!(state.moss_tab.params.editorial.character, "miku");
        assert_eq!(state.moss_tab.editorial.char_detail_id, "");
        assert!(state.moss_tab.editorial.char_error.is_some());
        assert!(state
            .notification_log
            .iter()
            .any(|record| record.title == "角色不存在"));
    }

    #[test]
    fn build_event_stores_preview_and_issues() {
        let mut state = test_state();
        let ctx = Context::default();
        state.moss_tab.editorial.build.loading = true;
        state.moss_tab.editorial.build.loading_key = "k1".to_owned();
        state.handle_moss_editorial_event(
            &ctx,
            MossEditorialEvent::Build {
                key: "k1".to_owned(),
                result: Ok(MossBuildResponse {
                    ok: true,
                    text: "{\"summary\":{\"caption\":\"cap\"},\"items\":[]}".to_owned(),
                    words: 42,
                    paras: 2,
                    pct: json!("JSON"),
                    issues: vec!["提示".to_owned()],
                    ..Default::default()
                }),
            },
            1.0,
        );
        assert!(!state.moss_tab.editorial.build.loading);
        assert!(state.moss_tab.editorial.build.ok);
        assert_eq!(state.moss_tab.editorial.build.words, 42);
        assert_eq!(state.moss_tab.editorial.build.issues.len(), 1);
        assert_eq!(state.moss_tab.editorial.build.key, "k1");
    }

    #[test]
    fn depth_lora_listing_parsing_prefers_file_path() {
        let value = json!({
            "items": [{
                "folder": "MOSSLora/Style",
                "file_name": "moss_image_color_depth_control",
                "file_path": "F:/AIimg/ComfyUI/models/loras/MOSSLora/Style/moss_image_color_depth_control.safetensors"
            }]
        });
        assert_eq!(
            depth_lora_from_listing(&value).as_deref(),
            Some("MOSSLora/Style/moss_image_color_depth_control.safetensors")
        );
        let fallback = json!({
            "items": [{"folder": "MOSSLora/Style", "file_name": "moss_image_color_depth_control"}]
        });
        assert_eq!(
            depth_lora_from_listing(&fallback).as_deref(),
            Some("MOSSLora/Style/moss_image_color_depth_control.safetensors")
        );
        let none = json!({"items": [{"file_name": "other.safetensors"}]});
        assert_eq!(depth_lora_from_listing(&none), None);
    }

    #[test]
    fn pose_preview_body_uses_layout_or_motif() {
        let mut params = MossGenerationParams::default();
        params.editorial.pose_id = "pose1".to_owned();
        let body = pose_preview_body(&params, "3:4").unwrap();
        assert_eq!(body["pose_id"], "pose1");
        assert_eq!(body["motif"], params.editorial.motif);
        params.editorial.layout_data =
            json!({"items": [{"id": "a", "bbox": [0.1, 0.1, 0.9, 0.9]}]}).to_string();
        let body = pose_preview_body(&params, "3:4").unwrap();
        assert!(body.get("layout").is_some());
        assert!(body.get("motif").is_none());
        params.editorial.pose_id.clear();
        assert!(pose_preview_body(&params, "3:4").is_none());
    }

    #[test]
    fn build_and_layout_keys_change_with_context() {
        let mut params = MossGenerationParams::default();
        params.normalize();
        let aspect = moss_aspect_for_base(&params.base);
        let key1 = build_key(&params, aspect);
        params.editorial.motif = "other".to_owned();
        let key2 = build_key(&params, aspect);
        assert_ne!(key1, key2);
        let layout1 = layout_desired_key(&params, aspect);
        params.editorial.pose_id = "p1".to_owned();
        assert_ne!(layout1, layout_desired_key(&params, aspect));
    }
}
