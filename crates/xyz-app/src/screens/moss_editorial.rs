//! S3.26 MOSS 场景换装（Comfyui-MOSS-Editorial 插件数据层 + 入口/动作控制卡片 + 基础面板）。
//!
//! 所有数据经本地服务 `/comfy/mossed/*` 读取（运行时通过本机插件接口，不复制插件代码/词库）。
//! 插件作者：灵冻不冻、辞雪沐春、Gia；许可：PolyForm Strict 1.0.0。

use std::collections::{BTreeMap, BTreeSet};

use egui::{Align, Context, Id, Layout, Rect, RichText, ScrollArea, Sense, Stroke, Ui, Vec2};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use xyz_core::moss::MossGenerationParams;
use xyz_core::moss_editorial::{
    apply_preview_overrides, layout_context_key, layout_data_json, moss_aspect_for_base,
    MossBuildResponse, MossCharacter, MossCharsResponse, MossEditorialParams, MossFavs,
    MossLocksResponse, MossManifest, MossMotif, MossMotifAspectResponse, MossOutfitsResponse,
    MossPickResponse, MossPose, MossPoseFacets, MossPosesResponse, MossWork, MOSS_DEPTH_LORA_KEY,
    MOSS_EDITORIAL_AUTO_COSTUME, MOSS_EDITORIAL_KEEP_CHARACTER, MOSS_EDITORIAL_KEEP_COSTUME,
    MOSS_EDITORIAL_OUTPUT_MODES, MOSS_EDITORIAL_POSE_MODES,
};
use xyz_core::workflow::LoraSelection;
use xyz_ui::fonts;
use xyz_ui::widgets::{
    button, button_sized, checkbox_field, field, modal, modal_actions, muted_label, number_input,
    rounded_image, rounded_rect, text_area, text_input, ButtonKind, ButtonSize, ToastKind, UiCtx,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MossLayoutDrag {
    pub index: usize,
    pub resize: bool,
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
    pub prompt_editor_open: bool,
    pub prompt_editor_draft: String,
    pub build_due_key: String,
    pub build_due_at: f64,
    pub preview_due_key: String,
    pub preview_due_at: f64,
    pub layout_due_key: String,
    pub layout_due_at: f64,
    pub aux_error: Option<String>,
    pub outfit_fav_only: bool,
    pub outfit_cat: String,
    pub outfit_season: String,
    pub outfit_query: String,
    pub motif_flat: bool,
    pub motif_fav_only: bool,
    pub motif_branch: String,
    pub motif_aspect: String,
    pub motif_ref: String,
    pub motif_q: String,
    pub motif_multi: bool,
    pub motif_tags: BTreeSet<String>,
    pub motif_genres: BTreeSet<String>,
    pub motif_series: BTreeSet<String>,
    pub motif_shots: BTreeSet<String>,
    pub motif_seasons: BTreeSet<String>,
    pub layout_hide_bg: bool,
    pub layout_drag: Option<MossLayoutDrag>,
    pub last_pose_id: String,
    pub status: String,
}

#[derive(Debug, Clone)]
pub enum MossEditorialEvent {
    Manifest(Result<MossManifest, String>),
    Chars {
        key: String,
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

fn saved_layout_ctx_key(layout_data: &str) -> Option<String> {
    let value: Value = serde_json::from_str(layout_data.trim()).ok()?;
    value
        .get("_ctx_key")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|key| !key.is_empty())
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
        if modal_open {
            self.ensure_moss_outfits(ctx);
        }
        let pose_id = self.moss_tab.params.editorial.pose_id.trim().to_owned();
        let pose_detail_missing = !pose_id.is_empty()
            && self
                .moss_tab
                .editorial
                .pose_detail
                .as_ref()
                .is_none_or(|pose| pose.id != pose_id);
        if picker_open || (modal_open && tab == MossEditorialTab::Pose) || pose_detail_missing {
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
                append: false,
                result: parse_json(result),
            }
        });
    }

    pub fn load_moss_chars_page(&mut self, ctx: &Context, offset: usize) {
        let (query, work, current_offset) = {
            let c = &self.moss_tab.editorial.chars;
            (c.query.clone(), c.work.clone(), c.offset)
        };
        let append = offset == current_offset + 72;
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
                append,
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
        let ctx_key = layout_context_key(&params.editorial, aspect);
        let saved_key = saved_layout_ctx_key(&params.editorial.layout_data);
        if !params.editorial.layout_data.trim().is_empty()
            && saved_key.as_deref().is_some_and(|key| key != ctx_key)
        {
            self.moss_tab.params.editorial.layout_data.clear();
            self.persist_moss_params();
            let l = &mut self.moss_tab.editorial.layout;
            l.layout = None;
            l.key.clear();
            l.loading_key.clear();
            l.loading = false;
            l.dirty = false;
            l.selected = 0;
            l.error = None;
            self.moss_tab.editorial.layout_due_key.clear();
            self.moss_tab.editorial.layout_due_at = 0.0;
        }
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
        if !self.moss_tab.params.editorial.layout_data.is_empty() {
            self.moss_tab.params.editorial.layout_data.clear();
            self.persist_moss_params();
        }
        let l = &mut self.moss_tab.editorial.layout;
        l.layout = None;
        l.key.clear();
        l.loading_key.clear();
        l.loading = false;
        l.dirty = false;
        l.selected = 0;
        l.error = None;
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

    fn set_moss_aspect_ratio(&mut self, aspect: &str) -> bool {
        let base = &mut self.moss_tab.params.base;
        let current = base.resolution.clone().unwrap_or_else(|| {
            xyz_core::resolution::ResolutionParams::from_legacy_size(base.width, base.height)
        });
        let next = xyz_core::resolution::ResolutionParams::new(
            xyz_core::resolution::canonical_aspect_ratio(aspect),
            current.megapixels,
            current.multiple,
        );
        let changed = base.resolution.as_ref() != Some(&next);
        base.resolution = Some(next);
        base.sync_resolution_size();
        changed
    }

    pub fn moss_editorial_pick_motif(&mut self, motif: &MossMotif) {
        let mut ed = self.moss_tab.params.editorial.clone();
        let switching = ed.motif != motif.id;
        let mut notes: Vec<String> = Vec::new();
        if switching {
            ed.override_prompt.clear();
        }
        ed.motif = motif.id.clone();
        if !ed.pose_id.trim().is_empty() {
            self.moss_tab.editorial.last_pose_id = ed.pose_id.clone();
            ed.pose_id.clear();
            self.moss_tab.editorial.pose_detail = None;
            self.moss_tab.editorial.depth_lora_attempted = false;
            self.moss_tab.editorial.depth_lora_error = None;
            let preview = &mut self.moss_tab.editorial.pose_preview;
            preview.key.clear();
            preview.loading_key.clear();
            preview.loading = false;
            preview.has_image = false;
            preview.error = None;
            self.moss_tab.editorial.preview_due_key.clear();
            self.moss_tab.editorial.preview_due_at = 0.0;
            notes.push("已切回场景母题".to_owned());
        }
        let asp = if motif.aspect.trim().is_empty() {
            "landscape"
        } else {
            motif.aspect.trim()
        };
        if asp != "both" {
            let exact = if !motif.reference.trim().is_empty() {
                xyz_core::resolution::ASPECT_RATIOS
                    .iter()
                    .find(|(label, _, _)| {
                        label.split_whitespace().next() == Some(motif.ratio.trim())
                    })
                    .map(|(label, _, _)| (*label).to_owned())
            } else {
                None
            };
            let want = exact.unwrap_or_else(|| {
                match asp {
                    "portrait" => "3:4",
                    "square" => "1:1",
                    _ => "16:9",
                }
                .to_owned()
            });
            let short = want.split_whitespace().next().unwrap_or(&want).to_owned();
            if moss_aspect_for_base(&self.moss_tab.params.base) != short {
                self.set_moss_aspect_ratio(&want);
                notes.push(format!("画幅切到 {short}"));
            }
        }
        let rc = motif.recommend_char.trim().to_owned();
        let valid_rc = !rc.is_empty()
            && rc.chars().all(|c| {
                c.is_ascii_alphanumeric() || matches!(c, '_' | '(' | ')' | '-' | ':' | '.')
            });
        if switching && valid_rc {
            if ed.character != rc {
                ed.character = rc.clone();
                self.moss_tab.editorial.char_detail = None;
                self.moss_tab.editorial.char_detail_id.clear();
                self.moss_tab.editorial.char_loading = false;
                self.moss_tab.editorial.char_error = None;
                if !ed.item.starts_with("lib:") {
                    ed.item = self
                        .moss_tab
                        .editorial
                        .locks
                        .get(&rc)
                        .map(|id| format!("char:{id}"))
                        .unwrap_or_default();
                }
                notes.push(format!("角色带出 {rc}"));
            }
            if ed.costume != MOSS_EDITORIAL_KEEP_COSTUME {
                ed.costume = MOSS_EDITORIAL_KEEP_COSTUME.to_owned();
                notes.push("服装保持母题原样".to_owned());
            }
        }
        let name = if motif.zh.is_empty() {
            if motif.title.is_empty() {
                motif.id.clone()
            } else {
                motif.title.clone()
            }
        } else {
            motif.zh.clone()
        };
        self.moss_tab.params.editorial = ed;
        self.persist_moss_params();
        let tail = if notes.is_empty() {
            String::new()
        } else {
            format!("（{}）", notes.join("，"))
        };
        self.moss_tab.editorial.status = format!("已选择场景：{name}{tail}");
    }

    pub fn moss_editorial_set_character(&mut self, character: &MossCharacter) {
        let mut ed = self.moss_tab.params.editorial.clone();
        ed.character = character.id.clone();
        if !ed.item.starts_with("lib:") {
            ed.item = self
                .moss_tab
                .editorial
                .locks
                .get(&character.id)
                .map(|id| format!("char:{id}"))
                .unwrap_or_default();
        }
        self.moss_tab.params.editorial = ed;
        self.moss_tab.editorial.char_detail = Some(character.clone());
        self.moss_tab.editorial.char_detail_id = character.id.clone();
        self.moss_tab.editorial.char_error = None;
        self.moss_tab.editorial.char_loading = false;
        self.persist_moss_params();
        let name = if character.zh.is_empty() {
            character.id.clone()
        } else {
            format!("{}（{}）", character.zh, character.id)
        };
        self.moss_tab.editorial.status = format!("已选择角色：{name}");
    }

    pub fn moss_editorial_switch_to_pose(&mut self, ctx: &Context, pose: &MossPose) {
        let mut ed = self.moss_tab.params.editorial.clone();
        ed.pose_id = pose.id.clone();
        let mut note = String::new();
        if ed.scene_pool != "关闭" {
            ed.scene_pool = "关闭".to_owned();
            note = "（场景随机池已自动暂停）".to_owned();
        }
        self.moss_tab.params.editorial = ed;
        self.moss_tab.editorial.last_pose_id = pose.id.clone();
        self.moss_tab.editorial.pose_detail = Some(pose.clone());
        self.moss_tab.editorial.depth_lora_attempted = false;
        self.moss_tab.editorial.depth_lora_error = None;
        let preview = &mut self.moss_tab.editorial.pose_preview;
        preview.key.clear();
        preview.loading_key.clear();
        preview.loading = false;
        preview.has_image = false;
        preview.error = None;
        self.moss_tab.editorial.preview_due_key.clear();
        self.moss_tab.editorial.preview_due_at = 0.0;
        self.persist_moss_params();
        let name = if pose.name_zh.is_empty() {
            pose.name.clone()
        } else {
            pose.name_zh.clone()
        };
        self.moss_tab.editorial.status = format!(
            "已切换为深度图：{} {}（{}）{note}",
            pose.code, name, self.moss_tab.params.editorial.pose_mode
        );
        if self.moss_tab.params.editorial.uses_pose_control() {
            self.ensure_moss_depth_lora(ctx, false);
        }
    }

    pub fn moss_editorial_clear_pose(&mut self, remember: bool) {
        let mut ed = self.moss_tab.params.editorial.clone();
        if remember && !ed.pose_id.trim().is_empty() {
            self.moss_tab.editorial.last_pose_id = ed.pose_id.clone();
        }
        ed.pose_id.clear();
        self.moss_tab.params.editorial = ed;
        self.moss_tab.editorial.pose_detail = None;
        self.moss_tab.editorial.depth_lora_attempted = false;
        self.moss_tab.editorial.depth_lora_error = None;
        let preview = &mut self.moss_tab.editorial.pose_preview;
        preview.key.clear();
        preview.loading_key.clear();
        preview.loading = false;
        preview.has_image = false;
        preview.error = None;
        self.moss_tab.editorial.preview_due_key.clear();
        self.moss_tab.editorial.preview_due_at = 0.0;
        self.persist_moss_params();
        self.moss_tab.editorial.status = if self.moss_tab.editorial.last_pose_id.is_empty() {
            "已切回场景母题".to_owned()
        } else {
            format!(
                "已切回场景母题（记住上次姿势：{}）",
                self.moss_tab.editorial.last_pose_id
            )
        };
    }

    pub fn moss_editorial_restore_last_pose(&mut self, ctx: &Context) {
        let pid = self.moss_tab.editorial.last_pose_id.trim().to_owned();
        if pid.is_empty() {
            return;
        }
        let mut ed = self.moss_tab.params.editorial.clone();
        ed.pose_id = pid.clone();
        if ed.scene_pool != "关闭" {
            ed.scene_pool = "关闭".to_owned();
        }
        self.moss_tab.params.editorial = ed;
        if self
            .moss_tab
            .editorial
            .pose_detail
            .as_ref()
            .is_some_and(|pose| pose.id != pid)
        {
            self.moss_tab.editorial.pose_detail = None;
        }
        self.moss_tab.editorial.depth_lora_attempted = false;
        self.moss_tab.editorial.depth_lora_error = None;
        let preview = &mut self.moss_tab.editorial.pose_preview;
        preview.key.clear();
        preview.loading_key.clear();
        preview.loading = false;
        preview.has_image = false;
        preview.error = None;
        self.moss_tab.editorial.preview_due_key.clear();
        self.moss_tab.editorial.preview_due_at = 0.0;
        self.persist_moss_params();
        self.moss_tab.editorial.status = format!("已恢复上次深度图：{pid}");
        if self.moss_tab.params.editorial.uses_pose_control() {
            self.ensure_moss_depth_lora(ctx, false);
        }
    }

    pub fn moss_editorial_cycle_motif_aspect(&mut self, ctx: &Context, motif_id: &str) {
        let current = self
            .moss_tab
            .editorial
            .motif_aspects
            .get(motif_id)
            .cloned()
            .or_else(|| {
                self.moss_tab
                    .editorial
                    .manifest
                    .as_ref()
                    .and_then(|manifest| manifest.motif(motif_id))
                    .map(|motif| motif.aspect.clone())
            })
            .unwrap_or_else(|| "landscape".to_owned());
        let next = match current.trim() {
            "portrait" => "landscape",
            "landscape" => "square",
            "square" => "portrait",
            _ => "portrait",
        };
        let want = match next {
            "portrait" => "3:4",
            "square" => "1:1",
            _ => "16:9",
        };
        let mut note = String::new();
        if moss_aspect_for_base(&self.moss_tab.params.base) != want {
            self.set_moss_aspect_ratio(want);
            self.persist_moss_params();
            note = format!("，当前画幅切到 {want}");
        }
        self.moss_editorial_set_motif_aspect(ctx, motif_id, next);
        let label = match next {
            "portrait" => "竖屏",
            "landscape" => "横屏",
            "square" => "方屏",
            _ => next,
        };
        self.moss_tab.editorial.status = format!("默认画幅 → {label}{note}");
    }

    pub fn moss_editorial_random_motif(&mut self) {
        let Some(manifest) = self.moss_tab.editorial.manifest.clone() else {
            return;
        };
        let ed = &self.moss_tab.params.editorial;
        let candidates: Vec<MossMotif> = match ed.scene_pool.as_str() {
            "收藏场景" if !self.moss_tab.editorial.favs.motifs.is_empty() => {
                let favs = &self.moss_tab.editorial.favs.motifs;
                manifest
                    .motifs
                    .iter()
                    .filter(|motif| favs.contains(&motif.id))
                    .cloned()
                    .collect()
            }
            "勾选场景" if !self.moss_tab.editorial.picks.is_empty() => {
                let picks = &self.moss_tab.editorial.picks;
                manifest
                    .motifs
                    .iter()
                    .filter(|motif| picks.contains(&motif.id))
                    .cloned()
                    .collect()
            }
            _ => manifest.motifs.clone(),
        };
        let candidates = if candidates.is_empty() {
            manifest.motifs.clone()
        } else {
            candidates
        };
        if candidates.is_empty() {
            return;
        }
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos() as usize)
            .unwrap_or(0);
        let motif = candidates[seed % candidates.len()].clone();
        self.moss_editorial_pick_motif(&motif);
    }

    pub fn moss_editorial_lock_outfit(&mut self, ctx: &Context, char_id: &str, outfit_id: &str) {
        let char_id = char_id.trim();
        if char_id.is_empty() {
            return;
        }
        let outfit_id = outfit_id.trim();
        if outfit_id.is_empty() {
            self.moss_tab.editorial.locks.remove(char_id);
        } else {
            self.moss_tab
                .editorial
                .locks
                .insert(char_id.to_owned(), outfit_id.to_owned());
        }
        let mut ed = self.moss_tab.params.editorial.clone();
        if outfit_id.is_empty() {
            if ed.item.starts_with("char:") {
                ed.item.clear();
            }
            self.moss_tab.editorial.status = "已解除官方服装锁定".to_owned();
        } else {
            ed.item = format!("char:{outfit_id}");
            self.moss_tab.editorial.status = format!("已锁定官方服装：{outfit_id}");
        }
        self.moss_tab.params.editorial = ed;
        self.persist_moss_params();
        self.moss_editorial_set_charoutfit(ctx, char_id, outfit_id);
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
                        if append {
                            self.moss_tab.editorial.chars.items.extend(response.items);
                        } else {
                            self.moss_tab.editorial.chars.items = response.items;
                        }
                        let chars = &mut self.moss_tab.editorial.chars;
                        chars.total = response.total;
                        chars.offset = response.offset.max(0) as usize;
                        if chars.query.trim().is_empty() && chars.work.trim().is_empty() {
                            chars.all_total = response.total;
                        }
                        chars.works = response.works;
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
                        let current_offset = self.moss_tab.editorial.poses.offset;
                        let append = offset == current_offset + 48;
                        if append {
                            self.moss_tab.editorial.poses.items.extend(response.items);
                        } else {
                            self.moss_tab.editorial.poses.items = response.items;
                        }
                        self.moss_tab.editorial.poses.offset = response.offset.max(0) as usize;
                        self.moss_tab.editorial.poses.total = response.total;
                        self.moss_tab.editorial.poses.facets = response.facets;
                        self.moss_tab.editorial.poses.loaded_key = key;
                        self.moss_tab.editorial.poses.error = None;
                        let pose_id = self.moss_tab.params.editorial.pose_id.trim().to_owned();
                        if !pose_id.is_empty()
                            && self
                                .moss_tab
                                .editorial
                                .pose_detail
                                .as_ref()
                                .is_none_or(|pose| pose.id != pose_id)
                        {
                            if let Some(pose) = self
                                .moss_tab
                                .editorial
                                .poses
                                .items
                                .iter()
                                .find(|pose| pose.id == pose_id)
                                .cloned()
                            {
                                self.moss_tab.editorial.pose_detail = Some(pose);
                            }
                        }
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
                            if let Some(manifest) = self.moss_tab.editorial.manifest.as_mut() {
                                if let Some(motif) = manifest.motifs.iter_mut().find(|m| m.id == id)
                                {
                                    motif.aspect = aspect.clone();
                                }
                            }
                            self.moss_tab.editorial.motif_aspects.insert(id, aspect);
                        }
                    } else {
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
    } else if state.moss_tab.editorial.prompt_editor_open {
        prompt_override_modal(ctx, cx, state, now);
    } else if state.moss_tab.editorial.modal_open {
        scene_modal(ctx, cx, state, now);
    }
}

#[derive(Default)]
struct EditorialActions {
    changed: bool,
    pick_motif: Option<String>,
    select_char: Option<MossCharacter>,
    select_pose: Option<MossPose>,
    switch_to_motif: bool,
    restore_last_pose: bool,
    toggle_fav: Option<(String, String, bool)>,
    pick_body: Option<Value>,
    lock_outfit: Option<(String, String)>,
    cycle_aspect: Option<String>,
    random_motif: bool,
    ensure_depth_lora: bool,
    reload_layout: bool,
    refresh_build: bool,
    layout_changed: bool,
    open_prompt_editor: Option<String>,
    send_to_moss_prompt: Option<String>,
    start_generation: bool,
    close: bool,
}

#[derive(Default)]
struct ImageCardHit {
    clicked: bool,
    star: bool,
    pick: bool,
    badge: bool,
}

#[derive(Default)]
struct TextCardHit {
    clicked: bool,
    star: bool,
    lock: bool,
}

#[derive(Default, Clone)]
struct MotifFilter {
    fav_only: bool,
    branch: String,
    aspect: String,
    ref_mode: String,
    q: String,
    multi: bool,
    tags: BTreeSet<String>,
    genres: BTreeSet<String>,
    series: BTreeSet<String>,
    shots: BTreeSet<String>,
    seasons: BTreeSet<String>,
}

fn path_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        let keep = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if keep {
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

fn pose_full_url(id: &str) -> String {
    format!("/comfy/mossed/pose/img/full/{}", path_escape(id))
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
    match branch {
        "" | "scene" | "moss_scene" => "scene",
        "poster" => "poster",
        "short" => "short",
        other => other,
    }
}

fn motif_matches(filter: &MotifFilter, motif: &MossMotif, favs: &MossFavs) -> bool {
    if filter.fav_only && !favs.motifs.contains(&motif.id) {
        return false;
    }
    if !filter.branch.is_empty() && motif_branch_kind(&motif.branch) != filter.branch {
        return false;
    }
    if !filter.aspect.is_empty() {
        let asp = if motif.aspect.trim().is_empty() {
            "landscape"
        } else {
            motif.aspect.trim()
        };
        if asp != filter.aspect {
            return false;
        }
    }
    if !filter.ref_mode.is_empty() && motif.reference.trim() != filter.ref_mode {
        return false;
    }
    if !filter.tags.is_empty() && !motif.tags.iter().any(|tag| filter.tags.contains(tag)) {
        return false;
    }
    if !filter.genres.is_empty() && !filter.genres.contains(&motif.genre) {
        return false;
    }
    if !filter.series.is_empty() && !filter.series.contains(&motif.series) {
        return false;
    }
    if !filter.shots.is_empty() && !filter.shots.contains(&motif.shot) {
        return false;
    }
    if !filter.seasons.is_empty()
        && !motif
            .seasons
            .iter()
            .any(|season| filter.seasons.contains(season))
    {
        return false;
    }
    let q = filter.q.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    [
        motif.zh.as_str(),
        motif.title.as_str(),
        motif.id.as_str(),
        motif.ratio.as_str(),
    ]
    .iter()
    .any(|value| value.to_lowercase().contains(&q))
}

fn apply_multi_chip(set: &mut BTreeSet<String>, value: &str, multi: bool) {
    if set.contains(value) {
        set.remove(value);
    } else {
        if !multi {
            set.clear();
        }
        set.insert(value.to_owned());
    }
}

fn chip_button(ui: &mut Ui, cx: &mut UiCtx, label: &str, active: bool) -> bool {
    let kind = if active {
        ButtonKind::Primary
    } else {
        ButtonKind::Secondary
    };
    button_sized(ui, cx, kind, ButtonSize::Sm, label, None, true).clicked()
}

#[allow(clippy::too_many_arguments)]
fn image_card(
    ui: &mut Ui,
    state: &mut AppState,
    ctx: &Context,
    theme: &xyz_ui::tokens::Theme,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
    image_h: f32,
    thumb_url: Option<&str>,
    title: &str,
    subtitle: &str,
    selected: bool,
    fav: Option<bool>,
    pick: Option<bool>,
    badge: Option<&str>,
    locked: bool,
) -> ImageCardHit {
    let total_h = image_h + 44.0;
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
        let visible = ui.clip_rect().expand(240.0).intersects(img_rect);
        if visible {
            state.ensure_image(ctx, url);
        }
        let tex_id = state.textures.get(url).map(|handle| handle.id());
        if let Some(tex_id) = tex_id {
            rounded_image(
                ui.painter(),
                tex_id,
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
                fonts::regular(11.0),
                theme.muted(),
            );
        }
    } else {
        rounded_rect(ui.painter(), img_rect, 6, theme.surface(), None);
        ui.painter().text(
            img_rect.center(),
            egui::Align2::CENTER_CENTER,
            "暂无预览",
            fonts::regular(11.0),
            theme.muted(),
        );
    }
    let pid = ui.make_persistent_id(id_salt);
    let mut hit = ImageCardHit::default();
    let mut overlay_hover = false;
    if let Some(fav_on) = fav {
        let star_rect = Rect::from_min_size(
            egui::pos2(rect.right() - 25.0, rect.top() + 4.0),
            Vec2::splat(21.0),
        );
        rounded_rect(
            ui.painter(),
            star_rect,
            5,
            egui::Color32::from_black_alpha(150),
            None,
        );
        ui.painter().text(
            star_rect.center(),
            egui::Align2::CENTER_CENTER,
            "★",
            fonts::regular(13.0),
            if fav_on {
                theme.accent()
            } else {
                egui::Color32::WHITE
            },
        );
        let star_resp = ui.interact(star_rect, pid.with("star"), Sense::click());
        overlay_hover |= star_resp.hovered();
        hit.star = star_resp.clicked();
    }
    if let Some(picked) = pick {
        let pick_rect = Rect::from_min_size(
            egui::pos2(rect.left() + 5.0, rect.top() + 5.0),
            Vec2::splat(20.0),
        );
        rounded_rect(
            ui.painter(),
            pick_rect,
            4,
            if picked {
                theme.accent()
            } else {
                egui::Color32::from_black_alpha(150)
            },
            Some(Stroke::new(1.0, egui::Color32::WHITE)),
        );
        if picked {
            ui.painter().text(
                pick_rect.center(),
                egui::Align2::CENTER_CENTER,
                "✓",
                fonts::bold(12.0),
                egui::Color32::WHITE,
            );
        }
        let pick_resp = ui.interact(pick_rect, pid.with("pick"), Sense::click());
        overlay_hover |= pick_resp.hovered();
        hit.pick = pick_resp.clicked();
    }
    if let Some(label) = badge {
        let bx = if pick.is_some() {
            rect.left() + 29.0
        } else {
            rect.left() + 5.0
        };
        let badge_rect =
            Rect::from_min_size(egui::pos2(bx, rect.top() + 5.0), Vec2::new(40.0, 20.0));
        rounded_rect(
            ui.painter(),
            badge_rect,
            5,
            egui::Color32::from_black_alpha(165),
            None,
        );
        ui.painter().text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            fonts::regular(10.5),
            theme.accent(),
        );
        let badge_resp = ui.interact(badge_rect, pid.with("badge"), Sense::click());
        overlay_hover |= badge_resp.hovered();
        hit.badge = badge_resp.clicked();
    }
    if locked {
        let lock_rect = Rect::from_min_size(
            egui::pos2(rect.left() + 6.0, img_rect.bottom() - 20.0),
            Vec2::new(44.0, 17.0),
        );
        rounded_rect(
            ui.painter(),
            lock_rect,
            4,
            egui::Color32::from_black_alpha(170),
            None,
        );
        ui.painter().text(
            lock_rect.center(),
            egui::Align2::CENTER_CENTER,
            "已锁定",
            fonts::regular(9.5),
            egui::Color32::WHITE,
        );
    }
    let painter = ui.painter().with_clip_rect(rect);
    painter.text(
        egui::pos2(rect.left() + 7.0, img_rect.bottom() + 14.0),
        egui::Align2::LEFT_CENTER,
        title,
        fonts::bold(11.5),
        theme.text(),
    );
    painter.text(
        egui::pos2(rect.left() + 7.0, img_rect.bottom() + 31.0),
        egui::Align2::LEFT_CENTER,
        subtitle,
        fonts::regular(10.5),
        theme.muted(),
    );
    hit.clicked = resp.clicked() && !overlay_hover && !hit.star && !hit.pick && !hit.badge;
    hit
}

#[allow(clippy::too_many_arguments)]
fn text_card(
    ui: &mut Ui,
    theme: &xyz_ui::tokens::Theme,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
    height: f32,
    title: &str,
    subtitle: &str,
    selected: bool,
    fav: Option<bool>,
    lock: Option<bool>,
) -> TextCardHit {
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
    let pid = ui.make_persistent_id(id_salt);
    let mut hit = TextCardHit::default();
    let mut overlay_hover = false;
    if let Some(fav_on) = fav {
        let star_rect = Rect::from_min_size(
            egui::pos2(rect.right() - 24.0, rect.top() + 4.0),
            Vec2::splat(20.0),
        );
        ui.painter().text(
            star_rect.center(),
            egui::Align2::CENTER_CENTER,
            "★",
            fonts::regular(13.0),
            if fav_on {
                theme.accent()
            } else {
                theme.muted()
            },
        );
        let star_resp = ui.interact(star_rect, pid.with("star"), Sense::click());
        overlay_hover |= star_resp.hovered();
        hit.star = star_resp.clicked();
    }
    if let Some(locked) = lock {
        let lock_rect = Rect::from_min_size(
            egui::pos2(rect.right() - 50.0, rect.bottom() - 23.0),
            Vec2::new(44.0, 18.0),
        );
        rounded_rect(
            ui.painter(),
            lock_rect,
            4,
            if locked {
                theme.accent()
            } else {
                theme.surface()
            },
            Some(Stroke::new(1.0, theme.border())),
        );
        ui.painter().text(
            lock_rect.center(),
            egui::Align2::CENTER_CENTER,
            if locked { "已锁" } else { "锁定" },
            fonts::regular(10.0),
            if locked {
                egui::Color32::WHITE
            } else {
                theme.muted()
            },
        );
        let lock_resp = ui.interact(lock_rect, pid.with("lock"), Sense::click());
        overlay_hover |= lock_resp.hovered();
        hit.lock = lock_resp.clicked();
    }
    let title_right = if fav.is_some() {
        rect.right() - 26.0
    } else {
        rect.right() - 8.0
    };
    let title_rect = Rect::from_min_max(
        egui::pos2(rect.left() + 10.0, rect.top() + 5.0),
        egui::pos2(title_right, rect.top() + 26.0),
    );
    ui.painter().with_clip_rect(title_rect).text(
        egui::pos2(title_rect.left(), title_rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        fonts::bold(12.0),
        theme.text(),
    );
    let sub_right = if lock.is_some() {
        rect.right() - 56.0
    } else {
        rect.right() - 10.0
    };
    let sub_rect = Rect::from_min_max(
        egui::pos2(rect.left() + 10.0, rect.top() + 28.0),
        egui::pos2(sub_right, rect.bottom() - 6.0),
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
    hit.clicked = resp.clicked() && !overlay_hover && !hit.star && !hit.lock;
    hit
}

fn chars_tab(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &xyz_ui::tokens::Theme,
    ed: &mut MossEditorialParams,
    actions: &mut EditorialActions,
    body_h: f32,
) {
    let ctx = ui.ctx().clone();
    let chars = state.moss_tab.editorial.chars.clone();
    let favs = state.moss_tab.editorial.favs.clone();
    let locks = state.moss_tab.editorial.locks.clone();
    let mut query = chars.query.clone();
    let mut work = chars.work.clone();
    let mut reload = false;
    let inner_w = ui.available_width();
    let left_w = 196.0_f32.min((inner_w * 0.28).max(150.0));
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
                    egui::Frame::new()
                        .fill(theme.surface_alt())
                        .stroke(Stroke::new(1.0, theme.border()))
                        .corner_radius(8)
                        .inner_margin(egui::Margin::same(6))
                        .show(ui, |ui| {
                            let inner_left_w = (left_w - 14.0).max(120.0);
                            let works_h = (body_h - 14.0).max(160.0);
                            ui.set_width(inner_left_w);
                            ui.set_min_height(works_h);
                            ScrollArea::vertical()
                                .id_salt("mossed-chars-works")
                                .max_height(works_h)
                                .min_scrolled_height(works_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(inner_left_w);
                                        let fav_sel = work == "__fav__";
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(inner_left_w, 28.0),
                                            Sense::click(),
                                        );
                                        if fav_sel {
                                            rounded_rect(
                                                ui.painter(),
                                                rect,
                                                6,
                                                theme.accent_soft(),
                                                None,
                                            );
                                        } else if resp.hovered() {
                                            rounded_rect(
                                                ui.painter(),
                                                rect,
                                                6,
                                                theme.surface(),
                                                None,
                                            );
                                        }
                                        ui.painter().text(
                                            egui::pos2(rect.left() + 8.0, rect.center().y),
                                            egui::Align2::LEFT_CENTER,
                                            format!("★ 收藏  {}", favs.characters.len()),
                                            fonts::regular(12.0),
                                            if fav_sel {
                                                theme.accent()
                                            } else {
                                                theme.text()
                                            },
                                        );
                                        if resp.clicked() {
                                            work = if work == "__fav__" {
                                                String::new()
                                            } else {
                                                "__fav__".to_owned()
                                            };
                                            reload = true;
                                        }
                                        ui.add_space(3.0);
                                        let total_label = if chars.all_total > 0 {
                                            chars.all_total
                                        } else {
                                            chars.total
                                        };
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(inner_left_w, 27.0),
                                            Sense::click(),
                                        );
                                        if work.is_empty() {
                                            rounded_rect(
                                                ui.painter(),
                                                rect,
                                                6,
                                                theme.accent_soft(),
                                                None,
                                            );
                                        } else if resp.hovered() {
                                            rounded_rect(
                                                ui.painter(),
                                                rect,
                                                6,
                                                theme.surface(),
                                                None,
                                            );
                                        }
                                        ui.painter().text(
                                            egui::pos2(rect.left() + 8.0, rect.center().y),
                                            egui::Align2::LEFT_CENTER,
                                            format!("全部作品  {total_label}"),
                                            fonts::bold(12.0),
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
                                        let sep_y = ui.cursor().top();
                                        let sep_rect = ui.available_rect_before_wrap();
                                        ui.painter().line_segment(
                                            [
                                                egui::pos2(sep_rect.left() + 4.0, sep_y),
                                                egui::pos2(
                                                    sep_rect.left() + inner_left_w - 4.0,
                                                    sep_y,
                                                ),
                                            ],
                                            Stroke::new(1.0, theme.border()),
                                        );
                                        ui.add_space(5.0);
                                        let mut works = chars.works.clone();
                                        works.sort_by(|a, b| {
                                            let fa = favs.works.iter().position(|w| w == &a.en);
                                            let fb = favs.works.iter().position(|w| w == &b.en);
                                            match (fa, fb) {
                                                (Some(ia), Some(ib)) => ia.cmp(&ib),
                                                (Some(_), None) => std::cmp::Ordering::Less,
                                                (None, Some(_)) => std::cmp::Ordering::Greater,
                                                (None, None) => b.count.cmp(&a.count),
                                            }
                                        });
                                        for item in works {
                                            let selected = work == item.en;
                                            let is_fav = favs.works.contains(&item.en);
                                            let (rect, resp) = ui.allocate_exact_size(
                                                Vec2::new(inner_left_w, 26.0),
                                                Sense::click(),
                                            );
                                            if selected {
                                                rounded_rect(
                                                    ui.painter(),
                                                    rect,
                                                    6,
                                                    theme.accent_soft(),
                                                    None,
                                                );
                                            } else if resp.hovered() {
                                                rounded_rect(
                                                    ui.painter(),
                                                    rect,
                                                    6,
                                                    theme.surface(),
                                                    None,
                                                );
                                            }
                                            let star_rect = Rect::from_min_size(
                                                egui::pos2(rect.right() - 22.0, rect.top() + 4.0),
                                                Vec2::splat(18.0),
                                            );
                                            ui.painter().text(
                                                star_rect.center(),
                                                egui::Align2::CENTER_CENTER,
                                                "★",
                                                fonts::regular(11.5),
                                                if is_fav {
                                                    theme.accent()
                                                } else {
                                                    theme.muted()
                                                },
                                            );
                                            let star_resp = ui.interact(
                                                star_rect,
                                                ui.make_persistent_id((
                                                    "mossed-work-star",
                                                    &item.en,
                                                )),
                                                Sense::click(),
                                            );
                                            let label = if item.zh.is_empty() {
                                                item.en.clone()
                                            } else {
                                                item.zh.clone()
                                            };
                                            let count_text = item.count.to_string();
                                            ui.painter().text(
                                                egui::pos2(rect.right() - 26.0, rect.center().y),
                                                egui::Align2::RIGHT_CENTER,
                                                &count_text,
                                                fonts::regular(10.5),
                                                theme.muted(),
                                            );
                                            let clip = Rect::from_min_max(
                                                egui::pos2(rect.left() + 6.0, rect.top()),
                                                egui::pos2(rect.right() - 52.0, rect.bottom()),
                                            );
                                            ui.painter().with_clip_rect(clip).text(
                                                egui::pos2(rect.left() + 8.0, rect.center().y),
                                                egui::Align2::LEFT_CENTER,
                                                label,
                                                fonts::regular(11.5),
                                                if selected {
                                                    theme.accent()
                                                } else {
                                                    theme.text()
                                                },
                                            );
                                            if star_resp.clicked() {
                                                actions.toggle_fav = Some((
                                                    "works".to_owned(),
                                                    item.en.clone(),
                                                    !is_fav,
                                                ));
                                            } else if resp.clicked() && !star_resp.hovered() {
                                                work = if work == item.en {
                                                    String::new()
                                                } else {
                                                    item.en.clone()
                                                };
                                                if ed.character_pool == "指定作品"
                                                    && !work.is_empty()
                                                    && work != "__fav__"
                                                {
                                                    ed.character_work = work.clone();
                                                    actions.changed = true;
                                                }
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
                    ui.set_width(right_w);
                    ui.set_min_height(body_h);
                    let top_before = ui.cursor().top();
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let search_w = (right_w - 205.0).clamp(140.0, 290.0);
                        let resp = text_input(
                            ui,
                            theme,
                            &mut query,
                            "搜索角色 / 作品…（全量 2400+）",
                            search_w,
                        );
                        let enter =
                            resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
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
                            || enter
                        {
                            reload = true;
                        }
                        let cur_work = if work == "__fav__" {
                            "★ 收藏".to_owned()
                        } else if work.is_empty() {
                            "全部作品".to_owned()
                        } else {
                            chars
                                .works
                                .iter()
                                .find(|w| w.en == work)
                                .map(|w| {
                                    if w.zh.is_empty() {
                                        w.en.clone()
                                    } else {
                                        w.zh.clone()
                                    }
                                })
                                .unwrap_or_else(|| work.clone())
                        };
                        ui.label(
                            RichText::new(format!("{cur_work} · 共 {} 个", chars.total))
                                .font(fonts::regular(11.0))
                                .color(theme.muted()),
                        );
                    });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(
                            RichText::new("角色随机池")
                                .font(fonts::regular(11.0))
                                .color(theme.muted()),
                        );
                        for pool in xyz_core::moss_editorial::MOSS_EDITORIAL_CHARACTER_POOLS {
                            let active = ed.character_pool == pool;
                            let label = match pool {
                                "收藏角色" => "★ 收藏角色",
                                "指定作品" => "作品内",
                                other => other,
                            };
                            if chip_button(ui, cx, label, active) {
                                ed.character_pool = if active {
                                    "关闭".to_owned()
                                } else {
                                    pool.to_owned()
                                };
                                if ed.character_pool == "指定作品"
                                    && ed.character_work.is_empty()
                                    && !work.is_empty()
                                    && work != "__fav__"
                                {
                                    ed.character_work = work.clone();
                                }
                                actions.changed = true;
                            }
                        }
                        let hint = if ed.character_pool == "关闭" {
                            "池：不随机".to_owned()
                        } else if ed.character_pool == "收藏角色" {
                            let n = favs.characters.len();
                            if n > 0 {
                                format!("池：{n} 人")
                            } else {
                                "池为空，将回退全库".to_owned()
                            }
                        } else {
                            chars
                                .works
                                .iter()
                                .find(|w| w.en == ed.character_work)
                                .map(|w| {
                                    format!(
                                        "池：{}（{} 人）",
                                        if w.zh.is_empty() {
                                            w.en.as_str()
                                        } else {
                                            w.zh.as_str()
                                        },
                                        w.count
                                    )
                                })
                                .unwrap_or_else(|| "未选作品，点左栏作品设定".to_owned())
                        };
                        ui.label(RichText::new(&hint).font(fonts::regular(11.0)).color(
                            if ed.character_pool != "关闭" && hint.contains("回退") {
                                theme.warning()
                            } else {
                                theme.muted()
                            },
                        ));
                    });
                    if let Some(err) = &chars.error {
                        ui.label(
                            RichText::new(format!("角色加载失败：{err}"))
                                .font(fonts::regular(11.5))
                                .color(theme.warning()),
                        );
                    }
                    ui.add_space(6.0);
                    let header_h = (ui.cursor().top() - top_before).max(52.0);
                    let footer_h = 34.0;
                    let grid_h = (body_h - header_h - footer_h).max(160.0);
                    let grid_w = (right_w - 8.0).max(200.0);
                    let gap = 8.0;
                    let cols = (((grid_w + gap) / (112.0 + gap)).floor() as usize).clamp(2, 7);
                    let card_w = ((grid_w - gap * (cols as f32 - 1.0)) / cols as f32).max(90.0);
                    let items = chars.items.clone();
                    ScrollArea::vertical()
                        .id_salt("mossed-chars-grid")
                        .max_height(grid_h)
                        .min_scrolled_height(grid_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(grid_w);
                            if items.is_empty() && !chars.loading {
                                muted_label(ui, theme, "没有匹配的角色");
                            }
                            ui.scope(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                                ui.horizontal_wrapped(|ui| {
                                    for c in &items {
                                        let selected =
                                            !ed.character_is_keep() && ed.character == c.id;
                                        let fav = favs.characters.contains(&c.id);
                                        let locked = locks.contains_key(&c.id);
                                        let url = moss_thumb_url(&c.thumb);
                                        let title = if c.zh.is_empty() {
                                            c.id.clone()
                                        } else {
                                            c.zh.clone()
                                        };
                                        let work_label = if c.work_zh.is_empty() {
                                            c.work.clone()
                                        } else {
                                            c.work_zh.clone()
                                        };
                                        let subtitle = if c.n_outfits > 0 {
                                            format!("{work_label} · {} 套", c.n_outfits)
                                        } else {
                                            work_label
                                        };
                                        let hit = image_card(
                                            ui,
                                            state,
                                            &ctx,
                                            theme,
                                            ("mossed-char", &c.id),
                                            card_w,
                                            card_w,
                                            url.as_deref(),
                                            &title,
                                            &subtitle,
                                            selected,
                                            Some(fav),
                                            None,
                                            None,
                                            locked,
                                        );
                                        if hit.star {
                                            actions.toggle_fav =
                                                Some(("characters".to_owned(), c.id.clone(), !fav));
                                        } else if hit.clicked {
                                            actions.select_char = Some(c.clone());
                                            ed.character = c.id.clone();
                                            if !ed.item.starts_with("lib:") {
                                                ed.item = locks
                                                    .get(&c.id)
                                                    .map(|id| format!("char:{id}"))
                                                    .unwrap_or_default();
                                            }
                                            actions.changed = true;
                                        }
                                    }
                                });
                            });
                        });
                    ui.add_space(6.0);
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
                            state.load_moss_chars_page(&ctx, chars.offset.saturating_sub(72));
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
                            state.load_moss_chars_page(&ctx, chars.offset + 72);
                        }
                        if chars.loading {
                            muted_label(ui, theme, "正在加载角色…");
                        }
                    });
                },
            );
        },
    );
    if reload {
        state.moss_tab.editorial.chars.query = query;
        state.moss_tab.editorial.chars.work = work;
        state.moss_tab.editorial.chars.loaded_key.clear();
        state.moss_tab.editorial.chars.loading_key.clear();
        state.moss_tab.editorial.chars.loading = false;
        state.moss_tab.editorial.chars.offset = 0;
        state.load_moss_chars_page(&ctx, 0);
    }
}

fn outfits_tab(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &xyz_ui::tokens::Theme,
    ed: &mut MossEditorialParams,
    actions: &mut EditorialActions,
) {
    let outfits = state.moss_tab.editorial.outfits.data.clone();
    let favs = state.moss_tab.editorial.favs.clone();
    let locks = state.moss_tab.editorial.locks.clone();
    let char_id = if ed.character_is_keep() {
        String::new()
    } else {
        ed.character.trim().to_owned()
    };
    let mut fav_only = state.moss_tab.editorial.outfit_fav_only;
    let mut cat = state.moss_tab.editorial.outfit_cat.clone();
    let mut season = state.moss_tab.editorial.outfit_season.clone();
    let mut outfit_q = state.moss_tab.editorial.outfit_query.clone();
    let mut fav_only_changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if chip_button(
            ui,
            cx,
            &format!("★ 只看收藏（{}）", favs.costumes.len()),
            fav_only,
        ) {
            fav_only = !fav_only;
            fav_only_changed = true;
        }
        let mut lora = ed.lora_outfit_triggers;
        if checkbox_field(
            ui,
            theme,
            &mut lora,
            "LORA 服装触发词（不写版型 / 单品）",
            280.0,
        ) {
            ed.lora_outfit_triggers = lora;
            actions.changed = true;
        }
    });
    if fav_only_changed {
        state.moss_tab.editorial.outfit_fav_only = fav_only;
    }
    let Some(outfits) = outfits else {
        if state.moss_tab.editorial.outfits.loading {
            muted_label(ui, theme, "正在读取服装数据…");
        }
        if let Some(err) = &state.moss_tab.editorial.outfits.error {
            ui.label(
                RichText::new(format!("服装数据加载失败：{err}"))
                    .font(fonts::regular(11.5))
                    .color(theme.warning()),
            );
        }
        return;
    };
    let pass = |id: &str| !fav_only || favs.costumes.iter().any(|fav| fav == id);
    ui.add_space(6.0);
    ui.label(
        RichText::new("版型 · 决定剪裁与材质统一（8 套，任意角色可用）")
            .font(fonts::bold(12.0))
            .color(theme.text()),
    );
    let gap = 8.0;
    let inner_w = ui.available_width();
    let cols = (((inner_w + gap) / (220.0 + gap)).floor() as usize).clamp(1, 4);
    let card_w = ((inner_w - gap * (cols as f32 - 1.0)) / cols as f32).max(160.0);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
        ui.horizontal_wrapped(|ui| {
            if !fav_only {
                let hit = text_card(
                    ui,
                    theme,
                    "mossed-tpl-auto",
                    card_w,
                    80.0,
                    MOSS_EDITORIAL_AUTO_COSTUME,
                    "按角色推荐顺序随机挑一套。",
                    ed.costume == MOSS_EDITORIAL_AUTO_COSTUME,
                    None,
                    None,
                );
                if hit.clicked {
                    ed.costume = MOSS_EDITORIAL_AUTO_COSTUME.to_owned();
                    actions.changed = true;
                }
                let hit = text_card(
                    ui,
                    theme,
                    "mossed-tpl-keep",
                    card_w,
                    80.0,
                    MOSS_EDITORIAL_KEEP_COSTUME,
                    "不换装，保持母题原样。",
                    ed.costume == MOSS_EDITORIAL_KEEP_COSTUME,
                    None,
                    None,
                );
                if hit.clicked {
                    ed.costume = MOSS_EDITORIAL_KEEP_COSTUME.to_owned();
                    actions.changed = true;
                }
            }
            for (idx, template) in state
                .moss_tab
                .editorial
                .manifest
                .as_ref()
                .map(|m| m.costume_templates.clone())
                .unwrap_or_default()
                .iter()
                .enumerate()
            {
                let fav_id = format!("tpl:{}", template.id);
                if !pass(&fav_id) {
                    continue;
                }
                let fav_on = favs.costumes.contains(&fav_id);
                let title = format!("{}. {}", idx + 1, template.zh);
                let hit = text_card(
                    ui,
                    theme,
                    ("mossed-tpl", &template.id),
                    card_w,
                    80.0,
                    &title,
                    &template.desc,
                    ed.costume == template.id,
                    Some(fav_on),
                    None,
                );
                if hit.star {
                    actions.toggle_fav = Some(("costumes".to_owned(), fav_id, !fav_on));
                } else if hit.clicked {
                    ed.costume = template.id.clone();
                    actions.changed = true;
                }
            }
        });
    });
    ui.add_space(8.0);
    let char_name = state
        .moss_tab
        .editorial
        .char_detail
        .as_ref()
        .map(|c| {
            if c.zh.is_empty() {
                c.id.clone()
            } else {
                c.zh.clone()
            }
        })
        .unwrap_or_else(|| char_id.clone());
    ui.label(
        RichText::new(format!(
            "角色专属 · {char_name} 的原作服装（{} 套，来自 Anima）",
            outfits.character.len()
        ))
        .font(fonts::bold(12.0))
        .color(theme.text()),
    );
    let mut shown_char = 0usize;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
        ui.horizontal_wrapped(|ui| {
            for outfit in &outfits.character {
                let id = format!("char:{}", outfit.id);
                let fav_id = format!("pout:{char_id}:{}", outfit.id);
                if !pass(&fav_id) {
                    continue;
                }
                shown_char += 1;
                let fav_on = favs.costumes.contains(&fav_id);
                let locked = locks.get(&char_id).is_some_and(|lock| lock == &outfit.id);
                let tags = if outfit.tags_zh.is_empty() {
                    outfit.tags.join(" · ")
                } else {
                    outfit.tags_zh.join(" · ")
                };
                let title = if outfit.zh.is_empty() {
                    outfit.id.clone()
                } else {
                    outfit.zh.clone()
                };
                let hit = text_card(
                    ui,
                    theme,
                    ("mossed-char-outfit", &outfit.id),
                    card_w,
                    78.0,
                    &title,
                    &tags,
                    ed.item == id,
                    Some(fav_on),
                    Some(locked),
                );
                if hit.star {
                    actions.toggle_fav = Some(("costumes".to_owned(), fav_id, !fav_on));
                } else if hit.lock {
                    actions.lock_outfit = Some((
                        char_id.clone(),
                        if locked {
                            String::new()
                        } else {
                            outfit.id.clone()
                        },
                    ));
                } else if hit.clicked {
                    ed.item = if ed.item == id { String::new() } else { id };
                    actions.changed = true;
                }
            }
        });
    });
    if outfits.character.is_empty() {
        muted_label(ui, theme, "该角色没有专属服装预设，用下面的服装库单品。");
    } else if shown_char == 0 {
        muted_label(ui, theme, "该角色没有收藏的专属服装。");
    }
    ui.add_space(8.0);
    ui.label(
        RichText::new(format!(
            "服装库 · {} 套单品（来自 Anima 服装库）",
            outfits.library.len()
        ))
        .font(fonts::bold(12.0))
        .color(theme.text()),
    );
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let mut cat_changed = false;
        if chip_button(ui, cx, "全部", cat.is_empty()) {
            cat.clear();
            cat_changed = true;
        }
        for facet in &outfits.categories {
            let label = if facet.zh.is_empty() {
                facet.key.clone()
            } else {
                facet.zh.clone()
            };
            if chip_button(ui, cx, &label, cat == facet.key) {
                cat = if cat == facet.key {
                    String::new()
                } else {
                    facet.key.clone()
                };
                cat_changed = true;
            }
        }
        if cat_changed {
            state.moss_tab.editorial.outfit_cat = cat.clone();
        }
    });
    if !outfits.seasons.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new("季节")
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
            let mut season_changed = false;
            if chip_button(ui, cx, "全部", season.is_empty()) {
                season.clear();
                season_changed = true;
            }
            for facet in &outfits.seasons {
                let count = outfits
                    .library
                    .iter()
                    .filter(|o| o.season == facet.key)
                    .count();
                if count == 0 {
                    continue;
                }
                let label = format!(
                    "{} {count}",
                    if facet.zh.is_empty() {
                        facet.key.as_str()
                    } else {
                        facet.zh.as_str()
                    }
                );
                if chip_button(ui, cx, &label, season == facet.key) {
                    season = if season == facet.key {
                        String::new()
                    } else {
                        facet.key.clone()
                    };
                    season_changed = true;
                }
            }
            if season_changed {
                state.moss_tab.editorial.outfit_season = season.clone();
            }
        });
    }
    ui.horizontal(|ui| {
        let w = (ui.available_width() - 70.0).clamp(160.0, 360.0);
        if text_input(
            ui,
            theme,
            &mut outfit_q,
            "搜索服装库（中文 / id / 标签）",
            w,
        )
        .changed()
        {
            state.moss_tab.editorial.outfit_query = outfit_q.clone();
        }
        ui.label(
            RichText::new(format!(
                "当前单品：{}",
                if ed.item.is_empty() {
                    "无"
                } else {
                    ed.item.as_str()
                }
            ))
            .font(fonts::regular(11.0))
            .color(theme.muted()),
        );
    });
    let q = outfit_q.trim().to_lowercase();
    let library: Vec<xyz_core::moss_editorial::MossOutfit> = outfits
        .library
        .iter()
        .filter(|o| cat.is_empty() || o.cat == cat)
        .filter(|o| season.is_empty() || o.season == season)
        .filter(|o| pass(&format!("lib:{}", o.id)))
        .filter(|o| {
            if q.is_empty() {
                return true;
            }
            o.zh.to_lowercase().contains(&q)
                || o.id.to_lowercase().contains(&q)
                || o.tags.iter().any(|t| t.to_lowercase().contains(&q))
                || o.tags_zh.iter().any(|t| t.to_lowercase().contains(&q))
        })
        .cloned()
        .collect();
    ui.add_space(4.0);
    muted_label(ui, theme, &format!("匹配 {} 套单品", library.len()));
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
        ui.horizontal_wrapped(|ui| {
            for outfit in &library {
                let id = format!("lib:{}", outfit.id);
                let fav_id = id.clone();
                let fav_on = favs.costumes.contains(&fav_id);
                let tags = if outfit.tags_zh.is_empty() {
                    outfit.tags.join(" · ")
                } else {
                    outfit.tags_zh.join(" · ")
                };
                let title = if outfit.zh.is_empty() {
                    outfit.id.clone()
                } else {
                    outfit.zh.clone()
                };
                let hit = text_card(
                    ui,
                    theme,
                    ("mossed-lib-outfit", &outfit.id),
                    card_w,
                    80.0,
                    &title,
                    &tags,
                    ed.item == id,
                    Some(fav_on),
                    None,
                );
                if hit.star {
                    actions.toggle_fav = Some(("costumes".to_owned(), fav_id, !fav_on));
                } else if hit.clicked {
                    ed.item = if ed.item == id { String::new() } else { id };
                    actions.changed = true;
                }
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn render_motif_grid(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &xyz_ui::tokens::Theme,
    ed: &MossEditorialParams,
    actions: &mut EditorialActions,
    motifs: &[MossMotif],
    favs: &MossFavs,
    picks: &[String],
    width: f32,
) {
    let ctx = ui.ctx().clone();
    let gap = 8.0;
    let cols = (((width + gap) / (142.0 + gap)).floor() as usize).clamp(2, 7);
    let card_w = ((width - gap * (cols as f32 - 1.0)) / cols as f32).max(96.0);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
        ui.horizontal_wrapped(|ui| {
            for m in motifs {
                let asp = if m.aspect.trim().is_empty() {
                    "landscape"
                } else {
                    m.aspect.trim()
                };
                let image_h = match asp {
                    "portrait" => card_w * 1.33,
                    "square" => card_w,
                    _ => card_w * 0.5625,
                };
                let title = if !m.zh.is_empty() {
                    m.zh.clone()
                } else if !m.title.is_empty() {
                    m.title.clone()
                } else {
                    m.id.clone()
                };
                let mut subtitle_parts: Vec<String> = Vec::new();
                if !m.title.is_empty() && !m.zh.is_empty() {
                    subtitle_parts.push(m.title.clone());
                }
                if !m.ratio.is_empty() {
                    subtitle_parts.push(m.ratio.clone());
                }
                subtitle_parts.push(format!("{} 词", m.words));
                let subtitle = subtitle_parts.join(" · ");
                let fav = favs.motifs.contains(&m.id);
                let picked = picks.contains(&m.id);
                let url = moss_thumb_url(&m.thumb);
                let hit = image_card(
                    ui,
                    state,
                    &ctx,
                    theme,
                    ("mossed-motif", &m.id),
                    card_w,
                    image_h,
                    url.as_deref(),
                    &title,
                    &subtitle,
                    ed.motif == m.id,
                    Some(fav),
                    Some(picked),
                    Some(aspect_zh(asp)),
                    false,
                );
                if hit.badge {
                    actions.cycle_aspect = Some(m.id.clone());
                } else if hit.pick {
                    actions.pick_body = Some(if picked {
                        json!({ "remove": [m.id] })
                    } else {
                        json!({ "add": [m.id] })
                    });
                } else if hit.star {
                    actions.toggle_fav = Some(("motifs".to_owned(), m.id.clone(), !fav));
                } else if hit.clicked {
                    actions.pick_motif = Some(m.id.clone());
                }
            }
        });
    });
    let _ = cx;
}

fn motifs_tab(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &xyz_ui::tokens::Theme,
    ed: &mut MossEditorialParams,
    actions: &mut EditorialActions,
) {
    let manifest = state.moss_tab.editorial.manifest.clone();
    let Some(manifest) = manifest else {
        if state.moss_tab.editorial.manifest_loading {
            muted_label(ui, theme, "正在读取 /mossed/manifest …");
        }
        if let Some(err) = &state.moss_tab.editorial.manifest_error {
            ui.label(
                RichText::new(format!("插件数据读取失败：{err}"))
                    .font(fonts::regular(11.5))
                    .color(theme.warning()),
            );
        }
        return;
    };
    let favs = state.moss_tab.editorial.favs.clone();
    let picks = state.moss_tab.editorial.picks.clone();
    let mut filter = MotifFilter {
        fav_only: state.moss_tab.editorial.motif_fav_only,
        branch: state.moss_tab.editorial.motif_branch.clone(),
        aspect: state.moss_tab.editorial.motif_aspect.clone(),
        ref_mode: state.moss_tab.editorial.motif_ref.clone(),
        q: state.moss_tab.editorial.motif_q.clone(),
        multi: state.moss_tab.editorial.motif_multi,
        tags: state.moss_tab.editorial.motif_tags.clone(),
        genres: state.moss_tab.editorial.motif_genres.clone(),
        series: state.moss_tab.editorial.motif_series.clone(),
        shots: state.moss_tab.editorial.motif_shots.clone(),
        seasons: state.moss_tab.editorial.motif_seasons.clone(),
    };
    let mut flat = state.moss_tab.editorial.motif_flat;
    if !ed.pose_id.trim().is_empty() {
        let cur_name = manifest
            .motif(&ed.motif)
            .map(|m| {
                if m.zh.is_empty() {
                    m.title.clone()
                } else {
                    m.zh.clone()
                }
            })
            .unwrap_or_else(|| ed.motif.clone());
        egui::Frame::new()
            .fill(theme.accent_soft())
            .stroke(Stroke::new(1.0, theme.accent()))
            .corner_radius(8)
            .inner_margin(egui::Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(
                        RichText::new(format!(
                            "当前生效：姿势深度图（{}）。点击下方任意场景卡片即可立即切换为场景母题。",
                            ed.pose_id
                        ))
                        .font(fonts::regular(11.5))
                        .color(theme.text()),
                    );
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        &format!("切回场景母题（{cur_name}）"),
                        None,
                        true,
                    )
                    .clicked()
                    {
                        actions.switch_to_motif = true;
                    }
                });
            });
        ui.add_space(4.0);
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            RichText::new("视图")
                .font(fonts::regular(11.0))
                .color(theme.muted()),
        );
        if chip_button(ui, cx, "按系列分组", !flat) {
            flat = false;
        }
        if chip_button(ui, cx, "全部平铺", flat) {
            flat = true;
        }
        ui.label(
            RichText::new("│")
                .font(fonts::regular(11.0))
                .color(theme.border()),
        );
        if chip_button(
            ui,
            cx,
            &format!("★ 收藏（{}）", favs.motifs.len()),
            filter.fav_only,
        ) {
            filter.fav_only = !filter.fav_only;
        }
        ui.label(
            RichText::new("分类")
                .font(fonts::regular(11.0))
                .color(theme.muted()),
        );
        for (key, label) in [
            ("", "全部"),
            ("scene", "3D 场景"),
            ("poster", "平面海报"),
            ("short", "短提示词"),
        ] {
            if chip_button(ui, cx, label, filter.branch == key) {
                filter.branch = key.to_owned();
            }
        }
        if manifest
            .motifs
            .iter()
            .any(|m| !m.reference.trim().is_empty())
        {
            ui.label(
                RichText::new("参考图")
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
            for (key, label) in [("front", "正面全身"), ("sheet", "四视图")] {
                if chip_button(ui, cx, label, filter.ref_mode == key) {
                    filter.ref_mode = if filter.ref_mode == key {
                        String::new()
                    } else {
                        key.to_owned()
                    };
                }
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            RichText::new("画幅")
                .font(fonts::regular(11.0))
                .color(theme.muted()),
        );
        for (key, label) in [
            ("", "全部"),
            ("landscape", "横屏"),
            ("portrait", "竖屏"),
            ("both", "通用"),
            ("square", "方屏"),
        ] {
            if chip_button(ui, cx, label, filter.aspect == key) {
                filter.aspect = key.to_owned();
            }
        }
        if chip_button(
            ui,
            cx,
            if filter.multi {
                "多选分类：开"
            } else {
                "多选分类"
            },
            filter.multi,
        ) {
            filter.multi = !filter.multi;
            if !filter.multi {
                for set in [
                    &mut filter.tags,
                    &mut filter.genres,
                    &mut filter.series,
                    &mut filter.shots,
                    &mut filter.seasons,
                ] {
                    if set.len() > 1 {
                        let keep = set.iter().next().cloned();
                        set.clear();
                        if let Some(keep) = keep {
                            set.insert(keep);
                        }
                    }
                }
            }
        }
        let has_filters = !filter.q.trim().is_empty()
            || !filter.tags.is_empty()
            || !filter.genres.is_empty()
            || !filter.series.is_empty()
            || !filter.shots.is_empty()
            || !filter.seasons.is_empty()
            || !filter.branch.is_empty()
            || !filter.aspect.is_empty()
            || !filter.ref_mode.is_empty()
            || filter.fav_only;
        if has_filters && chip_button(ui, cx, "清除筛选", false) {
            filter.q.clear();
            filter.tags.clear();
            filter.genres.clear();
            filter.series.clear();
            filter.shots.clear();
            filter.seasons.clear();
            filter.branch.clear();
            filter.aspect.clear();
            filter.ref_mode.clear();
            filter.fav_only = false;
        }
        let q_w = 210.0_f32.min((ui.available_width() - 8.0).max(120.0));
        text_input(
            ui,
            theme,
            &mut filter.q,
            "搜索：场景名 / 英文标题 / 母题 id",
            q_w,
        );
    });
    if !manifest.shots.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new("景别")
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
            for facet in &manifest.shots {
                let label = if facet.zh.is_empty() {
                    format!("{} {}", facet.key, facet.count)
                } else {
                    format!("{} {}", facet.zh, facet.count)
                };
                if chip_button(ui, cx, &label, filter.shots.contains(&facet.key)) {
                    apply_multi_chip(&mut filter.shots, &facet.key, filter.multi);
                }
            }
        });
    }
    if !manifest.series.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new("系列")
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
            for facet in &manifest.series {
                let label = format!("{} {}", facet.zh, facet.count);
                if chip_button(ui, cx, &label, filter.series.contains(&facet.key)) {
                    apply_multi_chip(&mut filter.series, &facet.key, filter.multi);
                }
            }
        });
    }
    if !manifest.genres.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new("题材")
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
            for facet in &manifest.genres {
                let label = format!("{} {}", facet.zh, facet.count);
                if chip_button(ui, cx, &label, filter.genres.contains(&facet.key)) {
                    apply_multi_chip(&mut filter.genres, &facet.key, filter.multi);
                }
            }
        });
    }
    if !manifest.seasons.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new("季节")
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
            for facet in &manifest.seasons {
                let label = format!("{} {}", facet.zh, facet.count);
                if chip_button(ui, cx, &label, filter.seasons.contains(&facet.key)) {
                    apply_multi_chip(&mut filter.seasons, &facet.key, filter.multi);
                }
            }
        });
    }
    if !manifest.tags.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new("标签")
                    .font(fonts::regular(11.0))
                    .color(theme.muted()),
            );
            for facet in &manifest.tags {
                let label = format!("{} {}", facet.zh, facet.count);
                if chip_button(ui, cx, &label, filter.tags.contains(&facet.key)) {
                    apply_multi_chip(&mut filter.tags, &facet.key, filter.multi);
                }
            }
        });
    }
    let filtered: Vec<MossMotif> = manifest
        .motifs
        .iter()
        .filter(|m| motif_matches(&filter, m, &favs))
        .cloned()
        .collect();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            RichText::new("场景随机池")
                .font(fonts::regular(11.0))
                .color(theme.muted()),
        );
        for pool in xyz_core::moss_editorial::MOSS_EDITORIAL_SCENE_POOLS {
            let active = ed.scene_pool == pool;
            let label = match pool {
                "收藏场景" => format!("★ 收藏场景（{}）", favs.motifs.len()),
                "勾选场景" => format!("勾选场景 {}", picks.len()),
                other => other.to_owned(),
            };
            if chip_button(ui, cx, &label, active) {
                ed.scene_pool = if active {
                    "关闭".to_owned()
                } else {
                    pool.to_owned()
                };
                actions.changed = true;
                if ed.scene_pool != "关闭" && !ed.pose_id.trim().is_empty() {
                    actions.switch_to_motif = true;
                }
            }
        }
        ui.label(
            RichText::new("│")
                .font(fonts::regular(11.0))
                .color(theme.border()),
        );
        if chip_button(ui, cx, "全选当前", false) && !filtered.is_empty() {
            let ids: Vec<String> = filtered.iter().map(|m| m.id.clone()).collect();
            actions.pick_body = Some(json!({ "add": ids }));
        }
        if chip_button(ui, cx, "反选", false) && !filtered.is_empty() {
            let ids: Vec<String> = filtered.iter().map(|m| m.id.clone()).collect();
            let add: Vec<String> = ids
                .iter()
                .filter(|id| !picks.contains(id))
                .cloned()
                .collect();
            let remove: Vec<String> = ids
                .iter()
                .filter(|id| picks.contains(id))
                .cloned()
                .collect();
            actions.pick_body = Some(json!({ "add": add, "remove": remove }));
        }
        if !picks.is_empty() && chip_button(ui, cx, "清空勾选", false) {
            actions.pick_body = Some(json!({ "clear": true }));
        }
        let hint = if ed.scene_pool == "关闭" {
            "池：不随机".to_owned()
        } else if ed.scene_pool == "收藏场景" {
            if favs.motifs.is_empty() {
                "池为空，将回退全库".to_owned()
            } else {
                format!("池：{} 条", favs.motifs.len())
            }
        } else if picks.is_empty() {
            "池为空，将回退全库".to_owned()
        } else {
            format!("池：{} 条", picks.len())
        };
        ui.label(RichText::new(&hint).font(fonts::regular(11.0)).color(
            if ed.scene_pool != "关闭" && hint.contains("回退") {
                theme.warning()
            } else {
                theme.muted()
            },
        ));
    });
    ui.add_space(4.0);
    state.moss_tab.editorial.motif_fav_only = filter.fav_only;
    state.moss_tab.editorial.motif_branch = filter.branch.clone();
    state.moss_tab.editorial.motif_aspect = filter.aspect.clone();
    state.moss_tab.editorial.motif_ref = filter.ref_mode.clone();
    state.moss_tab.editorial.motif_q = filter.q.clone();
    state.moss_tab.editorial.motif_multi = filter.multi;
    state.moss_tab.editorial.motif_tags = filter.tags.clone();
    state.moss_tab.editorial.motif_genres = filter.genres.clone();
    state.moss_tab.editorial.motif_series = filter.series.clone();
    state.moss_tab.editorial.motif_shots = filter.shots.clone();
    state.moss_tab.editorial.motif_seasons = filter.seasons.clone();
    state.moss_tab.editorial.motif_flat = flat;
    let width = ui.available_width();
    if filtered.is_empty() {
        muted_label(ui, theme, "没有符合条件的结果，清掉筛选或换个关键词。");
        return;
    }
    if flat {
        render_motif_grid(
            ui, cx, state, theme, ed, actions, &filtered, &favs, &picks, width,
        );
    } else {
        let known: BTreeSet<String> = manifest.series.iter().map(|s| s.key.clone()).collect();
        let mut groups: Vec<(String, String, Vec<MossMotif>)> = Vec::new();
        for facet in &manifest.series {
            let list: Vec<MossMotif> = filtered
                .iter()
                .filter(|m| m.series == facet.key)
                .cloned()
                .collect();
            if !list.is_empty() {
                groups.push((facet.key.clone(), facet.zh.clone(), list));
            }
        }
        let extras: Vec<MossMotif> = filtered
            .iter()
            .filter(|m| !known.contains(&m.series))
            .cloned()
            .collect();
        if !extras.is_empty() {
            groups.push((String::new(), "其他系列".to_owned(), extras));
        }
        for (key, zh, list) in groups {
            if !key.is_empty() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
                if resp.hovered() {
                    rounded_rect(ui.painter(), rect, 6, theme.surface(), None);
                }
                ui.painter().text(
                    egui::pos2(rect.left() + 4.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    format!("{zh}  {} 条", list.len()),
                    fonts::bold(12.0),
                    theme.text(),
                );
                if resp.clicked() {
                    filter.series.clear();
                    filter.series.insert(key.clone());
                    state.moss_tab.editorial.motif_series = filter.series.clone();
                }
            } else {
                ui.label(
                    RichText::new(format!("{zh}  {} 条", list.len()))
                        .font(fonts::bold(12.0))
                        .color(theme.text()),
                );
            }
            render_motif_grid(
                ui, cx, state, theme, ed, actions, &list, &favs, &picks, width,
            );
            ui.add_space(6.0);
        }
    }
    muted_label(ui, theme, &format!("共 {} 条", filtered.len()));
}

fn pose_tab(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &xyz_ui::tokens::Theme,
    ed: &mut MossEditorialParams,
    actions: &mut EditorialActions,
) {
    let ctx = ui.ctx().clone();
    let poses = state.moss_tab.editorial.poses.clone();
    let pose_detail = state.moss_tab.editorial.pose_detail.clone();
    let preview = state.moss_tab.editorial.pose_preview.clone();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if !ed.pose_id.trim().is_empty() {
            let label = if let Some(pose) = &pose_detail {
                if pose.id == ed.pose_id {
                    format!("当前姿势：{} {}（{}）", pose.code, pose.name_zh, pose.id)
                } else {
                    format!("当前姿势：{}", ed.pose_id)
                }
            } else {
                format!("当前姿势：{}", ed.pose_id)
            };
            ui.label(
                RichText::new(label)
                    .font(fonts::regular(12.0))
                    .color(theme.text()),
            );
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "切回场景母题（记住姿势）",
                None,
                true,
            )
            .clicked()
            {
                actions.switch_to_motif = true;
            }
        } else if !state.moss_tab.editorial.last_pose_id.is_empty() {
            let last = state.moss_tab.editorial.last_pose_id.clone();
            ui.label(
                RichText::new(format!("当前为场景母题；上次姿势：{last}"))
                    .font(fonts::regular(11.5))
                    .color(theme.muted()),
            );
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                &format!("恢复上次姿势（{last}）"),
                None,
                true,
            )
            .clicked()
            {
                actions.restore_last_pose = true;
            }
        } else {
            muted_label(
                ui,
                theme,
                "请点击下方任意深度图卡片，即可切换为姿势深度图模式（母题让路）。",
            );
        }
    });
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            RichText::new("姿势模式")
                .font(fonts::regular(11.5))
                .color(theme.muted()),
        );
        for mode in MOSS_EDITORIAL_POSE_MODES {
            if chip_button(ui, cx, mode, ed.pose_mode == mode) {
                ed.pose_mode = mode.to_owned();
                actions.changed = true;
                if ed.uses_pose_control() {
                    actions.ensure_depth_lora = true;
                }
            }
        }
        let mut align = ed.pose_align_box;
        if checkbox_field(ui, theme, &mut align, "对齐人物框", 110.0) {
            ed.pose_align_box = align;
            actions.changed = true;
        }
    });
    ui.label(
        RichText::new(
            "精准深度：按深度图约束动作；宽松深度：柔化深度图（建议结束步占比 0.25–0.35）；仅转画框：只用姿势构图框，旁路深度控制、不锁身材。",
        )
        .font(fonts::regular(10.5))
        .color(theme.muted()),
    );
    card_frame(theme).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(
            RichText::new(format!(
                "姿势控制强度：{:.2}（0 = 关闭，1.0 = 训练强度，范围 0–2）",
                ed.pose_strength
            ))
            .font(fonts::regular(11.0))
            .color(theme.text()),
        );
        let mut strength = ed.pose_strength;
        if f64_slider(ui, theme, &mut strength, 0.0..=2.0, 260.0) {
            ed.pose_strength = ((strength / 0.05).round() * 0.05).clamp(0.0, 2.0);
            actions.changed = true;
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new(format!(
                    "结束步占比（end_percent）：{:.2}（默认 0.65）",
                    ed.pose_end_percent
                ))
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
                actions.changed = true;
            }
        });
        let mut end_percent = ed.pose_end_percent;
        if f64_slider(ui, theme, &mut end_percent, 0.0..=1.0, 260.0) {
            ed.pose_end_percent = (end_percent.clamp(0.0, 1.0) * 1000.0).round() / 1000.0;
            actions.changed = true;
        }
    });
    if ed.pose_mode == "宽松深度" {
        ui.label(
            RichText::new(
                "宽松深度建议结束步占比 0.25–0.35（一键 0.30），让后半段采样放松人物形体。",
            )
            .font(fonts::regular(10.5))
            .color(theme.warning()),
        );
    }
    if !ed.pose_id.trim().is_empty() && ed.pose_mode != "仅转画框" {
        if preview.has_image {
            ui.label(
                RichText::new("合成深度预览已生成，见右侧常驻预览栏。")
                    .font(fonts::regular(10.5))
                    .color(theme.muted()),
            );
        } else if preview.loading {
            muted_label(ui, theme, "正在合成深度预览…");
        } else if let Some(err) = &preview.error {
            ui.label(
                RichText::new(format!("深度预览失败：{err}"))
                    .font(fonts::regular(10.5))
                    .color(theme.warning()),
            );
        }
    }
    ui.add_space(6.0);
    let mut query = poses.query.clone();
    let mut series = poses.series.clone();
    let mut angle = poses.angle.clone();
    let mut cat = poses.cat.clone();
    let mut reload = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let search_w = 190.0_f32.min((ui.available_width() - 120.0).max(110.0));
        let resp = text_input(ui, theme, &mut query, "搜索姿势名称 / 编号", search_w);
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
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
            || enter
        {
            reload = true;
        }
        let series_opts = {
            let mut opts = vec![("".to_owned(), "全部系列".to_owned())];
            for facet in &poses.facets.series {
                let label = if facet.zh.is_empty() {
                    facet.key.clone()
                } else {
                    format!("{}（{}）", facet.zh, facet.count)
                };
                opts.push((facet.key.clone(), label));
            }
            opts
        };
        if combo_labeled(
            ui,
            theme,
            "mossed-pose-series-tab",
            &mut series,
            &series_opts,
            170.0,
        ) {
            reload = true;
        }
        let angle_opts = {
            let mut opts = vec![("".to_owned(), "全部视角".to_owned())];
            for facet in &poses.facets.angles {
                let label = if facet.zh.is_empty() {
                    facet.key.clone()
                } else {
                    format!("{}（{}）", facet.zh, facet.count)
                };
                opts.push((facet.key.clone(), label));
            }
            opts
        };
        if combo_labeled(
            ui,
            theme,
            "mossed-pose-angle-tab",
            &mut angle,
            &angle_opts,
            150.0,
        ) {
            reload = true;
        }
        let cat_opts = {
            let mut opts = vec![("".to_owned(), "全部分类".to_owned())];
            for facet in &poses.facets.cats {
                let label = if facet.zh.is_empty() {
                    facet.key.clone()
                } else {
                    format!("{}（{}）", facet.zh, facet.count)
                };
                opts.push((facet.key.clone(), label));
            }
            opts
        };
        if combo_labeled(ui, theme, "mossed-pose-cat-tab", &mut cat, &cat_opts, 160.0) {
            reload = true;
        }
        ui.label(
            RichText::new(format!("共 {} 条", poses.total))
                .font(fonts::regular(10.5))
                .color(theme.muted()),
        );
    });
    if let Some(err) = &poses.error {
        ui.label(
            RichText::new(format!("姿势加载失败：{err}"))
                .font(fonts::regular(11.5))
                .color(theme.warning()),
        );
    }
    ui.add_space(4.0);
    let gap = 8.0;
    let width = ui.available_width();
    let cols = (((width + gap) / (122.0 + gap)).floor() as usize).clamp(2, 7);
    let card_w = ((width - gap * (cols as f32 - 1.0)) / cols as f32).max(92.0);
    let items = poses.items.clone();
    if items.is_empty() && !poses.loading {
        muted_label(ui, theme, "没有匹配的姿势");
    }
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
        ui.horizontal_wrapped(|ui| {
            for pose in &items {
                let selected = ed.pose_id == pose.id;
                let url = pose_thumb_url(&pose.id);
                let title = format!(
                    "{} {}",
                    pose.code,
                    if pose.name_zh.is_empty() {
                        pose.name.as_str()
                    } else {
                        pose.name_zh.as_str()
                    }
                );
                let mut parts: Vec<String> = Vec::new();
                if !pose.angle_zh.is_empty() {
                    parts.push(pose.angle_zh.clone());
                }
                if !pose.cat_zh.is_empty() {
                    parts.push(pose.cat_zh.clone());
                }
                let subtitle = parts.join(" · ");
                let hit = image_card(
                    ui,
                    state,
                    &ctx,
                    theme,
                    ("mossed-pose", &pose.id),
                    card_w,
                    card_w * 1.35,
                    Some(url.as_str()),
                    &title,
                    &subtitle,
                    selected,
                    None,
                    None,
                    None,
                    false,
                );
                if hit.clicked {
                    actions.select_pose = Some(pose.clone());
                    ed.pose_id = pose.id.clone();
                }
            }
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
            state.load_moss_poses_page(&ctx, poses.offset.saturating_sub(48));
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
            !poses.loading && poses.offset + 48 < total,
        )
        .clicked()
        {
            state.load_moss_poses_page(&ctx, poses.offset + 48);
        }
        if poses.loading {
            muted_label(ui, theme, "正在加载姿势…");
        }
    });
    if !poses.facets.credit.is_empty() {
        ui.label(
            RichText::new(format!(
                "{}（{}）",
                poses.facets.credit, poses.facets.source_url
            ))
            .font(fonts::regular(10.0))
            .color(theme.muted()),
        );
    }
    let current_key = poses_key(&poses.query, &poses.series, &poses.angle, &poses.cat);
    let new_key = poses_key(&query, &series, &angle, &cat);
    if reload || new_key != current_key {
        state.moss_tab.editorial.poses.query = query;
        state.moss_tab.editorial.poses.series = series;
        state.moss_tab.editorial.poses.angle = angle;
        state.moss_tab.editorial.poses.cat = cat;
        state.moss_tab.editorial.poses.loaded_key.clear();
        state.moss_tab.editorial.poses.loading_key.clear();
        state.moss_tab.editorial.poses.loading = false;
        state.moss_tab.editorial.poses.offset = 0;
        state.load_moss_poses_page(&ctx, 0);
    }
}

fn layout_label_zh(label: &str) -> &'static str {
    match label {
        "character" => "人物",
        "text" => "画面文字",
        _ => "物体/背景",
    }
}

fn layout_label_color(label: &str) -> egui::Color32 {
    match label {
        "character" => egui::Color32::from_rgb(77, 163, 255),
        "text" => egui::Color32::from_rgb(245, 166, 35),
        _ => egui::Color32::from_rgb(62, 207, 142),
    }
}

fn bbox_screen_rect(stage: Rect, bbox: [f64; 4]) -> Rect {
    let y1 = bbox[0].clamp(0.0, 1.0) as f32;
    let x1 = bbox[1].clamp(0.0, 1.0) as f32;
    let y2 = bbox[2].clamp(0.0, 1.0) as f32;
    let x2 = bbox[3].clamp(0.0, 1.0) as f32;
    Rect::from_min_max(
        egui::pos2(
            stage.left() + x1 * stage.width(),
            stage.top() + y1 * stage.height(),
        ),
        egui::pos2(
            stage.left() + x2 * stage.width(),
            stage.top() + y2 * stage.height(),
        ),
    )
}

#[allow(clippy::too_many_arguments)]
fn layout_stage(
    ui: &mut Ui,
    state: &mut AppState,
    theme: &xyz_ui::tokens::Theme,
    lay: &mut xyz_core::moss_editorial::MossLayout,
    ed: &MossEditorialParams,
    aspect: &str,
    selected: &mut usize,
    show_bg: bool,
    drag: &mut Option<MossLayoutDrag>,
    col_w: f32,
    col_h: f32,
    canvas_w: i64,
    canvas_h: i64,
    motif_thumb: Option<&str>,
) -> bool {
    let ctx = ui.ctx().clone();
    let mut changed = false;
    let ratio = if canvas_w > 0 && canvas_h > 0 {
        canvas_w as f32 / canvas_h as f32
    } else {
        match aspect {
            "9:16" => 9.0 / 16.0,
            "2:3" => 2.0 / 3.0,
            "3:4" => 3.0 / 4.0,
            "1:1" => 1.0,
            "4:3" => 4.0 / 3.0,
            "3:2" => 3.0 / 2.0,
            "16:9" => 16.0 / 9.0,
            _ => 3.0 / 4.0,
        }
    };
    let max_w = (col_w - 8.0).max(140.0);
    let max_h = (col_h - 8.0).max(160.0);
    let mut stage_w = max_w;
    let mut stage_h = stage_w / ratio;
    if stage_h > max_h {
        stage_h = max_h;
        stage_w = stage_h * ratio;
    }
    let bg_tex = if show_bg {
        if !ed.pose_id.trim().is_empty() {
            if state.moss_tab.editorial.pose_preview.has_image {
                state
                    .textures
                    .get("mossed-pose-preview")
                    .map(|handle| handle.id())
            } else {
                let url = pose_full_url(&ed.pose_id);
                state.ensure_image(&ctx, &url);
                state.textures.get(&url).map(|handle| handle.id())
            }
        } else if let Some(thumb) = motif_thumb {
            if let Some(url) = moss_thumb_url(thumb) {
                state.ensure_image(&ctx, &url);
                state.textures.get(&url).map(|handle| handle.id())
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };
    let pid = ui.make_persistent_id("mossed-layout-stage");
    ui.allocate_ui_with_layout(
        Vec2::new(col_w, col_h),
        Layout::top_down(Align::Center),
        |ui| {
            let (stage_rect, _) =
                ui.allocate_exact_size(Vec2::new(stage_w, stage_h), Sense::hover());
            rounded_rect(
                ui.painter(),
                stage_rect,
                6,
                egui::Color32::from_rgb(14, 16, 22),
                Some(Stroke::new(1.0, theme.border())),
            );
            if let Some(tex_id) = bg_tex {
                ui.painter().with_clip_rect(stage_rect.shrink(1.0)).image(
                    tex_id,
                    stage_rect.shrink(1.0),
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::from_white_alpha(115),
                );
            }
            if lay.items.is_empty() {
                ui.painter().text(
                    stage_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "暂无画框，点击上方按钮新增",
                    fonts::regular(12.0),
                    theme.muted(),
                );
            }
            for (idx, item) in lay.items.iter().enumerate() {
                let rect = bbox_screen_rect(stage_rect, item.bbox);
                let color = layout_label_color(&item.label);
                let is_sel = idx == *selected;
                ui.painter().rect_filled(
                    rect,
                    2.0,
                    egui::Color32::from_rgba_unmultiplied(
                        color.r(),
                        color.g(),
                        color.b(),
                        if is_sel { 56 } else { 32 },
                    ),
                );
                ui.painter().rect_stroke(
                    rect,
                    2.0,
                    Stroke::new(
                        if is_sel { 2.5 } else { 1.5 },
                        if is_sel { egui::Color32::WHITE } else { color },
                    ),
                    egui::StrokeKind::Inside,
                );
                let hd_rect =
                    Rect::from_min_size(rect.min, Vec2::new(rect.width().min(150.0), 18.0));
                ui.painter().rect_filled(hd_rect, 2.0, color);
                let mut hd = format!("#{} {}", idx + 1, layout_label_zh(&item.label));
                if item.label == "text" && !item.text.is_empty() {
                    hd.push_str(&format!("「{}」", item.text));
                }
                ui.painter().with_clip_rect(hd_rect).text(
                    egui::pos2(hd_rect.left() + 4.0, hd_rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    hd,
                    fonts::bold(10.5),
                    egui::Color32::WHITE,
                );
                if !item.caption.is_empty() {
                    let cap_rect = Rect::from_min_max(
                        egui::pos2(rect.left() + 5.0, rect.top() + 21.0),
                        egui::pos2(rect.right() - 5.0, rect.bottom() - 5.0),
                    );
                    if cap_rect.width() > 16.0 && cap_rect.height() > 12.0 {
                        let cap_color = egui::Color32::from_rgba_unmultiplied(255, 255, 255, 235);
                        let galley = ui.painter().layout(
                            item.caption.clone(),
                            fonts::regular(10.0),
                            cap_color,
                            cap_rect.width(),
                        );
                        ui.painter().with_clip_rect(cap_rect).galley(
                            cap_rect.left_top(),
                            galley,
                            cap_color,
                        );
                    }
                }
                let handle = Rect::from_min_size(
                    egui::pos2(rect.right() - 8.0, rect.bottom() - 8.0),
                    Vec2::splat(12.0),
                );
                ui.painter().rect_filled(handle, 2.0, egui::Color32::WHITE);
                ui.painter().rect_stroke(
                    handle,
                    2.0,
                    Stroke::new(1.5, egui::Color32::from_rgb(20, 22, 28)),
                    egui::StrokeKind::Inside,
                );
            }
            for idx in (0..lay.items.len()).rev() {
                let item = &lay.items[idx];
                let rect = bbox_screen_rect(stage_rect, item.bbox);
                let handle = Rect::from_min_size(
                    egui::pos2(rect.right() - 8.0, rect.bottom() - 8.0),
                    Vec2::splat(12.0),
                );
                let box_resp = ui.interact(rect, pid.with(("box", idx)), Sense::click_and_drag());
                let handle_resp =
                    ui.interact(handle, pid.with(("handle", idx)), Sense::click_and_drag());
                if handle_resp.clicked() || box_resp.clicked() {
                    *selected = idx;
                    changed = true;
                }
                if handle_resp.drag_started() {
                    *drag = Some(MossLayoutDrag {
                        index: idx,
                        resize: true,
                    });
                    *selected = idx;
                } else if box_resp.drag_started() && !handle_resp.hovered() {
                    *drag = Some(MossLayoutDrag {
                        index: idx,
                        resize: false,
                    });
                    *selected = idx;
                }
            }
            if let Some(d) = *drag {
                let pointer_down = ui.ctx().input(|i| i.pointer.primary_down());
                let delta = ui.ctx().input(|i| i.pointer.delta());
                if pointer_down {
                    if delta != Vec2::ZERO && stage_w > 0.0 && stage_h > 0.0 {
                        let dx = delta.x as f64 / stage_w as f64;
                        let dy = delta.y as f64 / stage_h as f64;
                        if let Some(item) = lay.items.get_mut(d.index) {
                            let [y1, x1, y2, x2] = item.bbox;
                            if d.resize {
                                let ny2 = (y2 + dy).clamp(y1 + 0.04, 1.0);
                                let nx2 = (x2 + dx).clamp(x1 + 0.04, 1.0);
                                item.bbox = [y1, x1, ny2, nx2];
                            } else {
                                let bh = (y2 - y1).max(0.04);
                                let bw = (x2 - x1).max(0.04);
                                let ny1 = (y1 + dy).clamp(0.0, 1.0 - bh);
                                let nx1 = (x1 + dx).clamp(0.0, 1.0 - bw);
                                item.bbox = [ny1, nx1, ny1 + bh, nx1 + bw];
                            }
                            item.bbox = item.bbox.map(|v| (v * 10000.0).round() / 10000.0);
                            changed = true;
                        }
                    }
                } else {
                    *drag = None;
                }
            }
            if changed {
                ui.ctx().request_repaint();
            }
        },
    );
    changed
}

#[allow(clippy::too_many_arguments)]
fn layout_tab(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &xyz_ui::tokens::Theme,
    ed: &mut MossEditorialParams,
    layout_local: &mut MossLayoutCache,
    actions: &mut EditorialActions,
    body_h: f32,
) {
    let ctx = ui.ctx().clone();
    let aspect = moss_aspect_for_base(&state.moss_tab.params.base).to_owned();
    let manifest_motif = state
        .moss_tab
        .editorial
        .manifest
        .as_ref()
        .and_then(|m| m.motif(&ed.motif))
        .cloned();
    let canvas_w = layout_local.width;
    let canvas_h = layout_local.height;
    let mut lay = layout_local.layout.clone();
    let mut selected = layout_local.selected;
    let mut show_bg = !state.moss_tab.editorial.layout_hide_bg;
    let dirty = layout_local.dirty;
    let mut mark_dirty = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(
            RichText::new(format!(
                "输出模式：{}（仅 MOSS画框JSON 生效）",
                ed.output_mode
            ))
            .font(fonts::regular(11.0))
            .color(if ed.output_mode == "MOSS画框JSON" {
                theme.muted()
            } else {
                theme.warning()
            }),
        );
        if button_sized(
            ui,
            cx,
            ButtonKind::Primary,
            ButtonSize::Sm,
            "重新融合",
            None,
            true,
        )
        .clicked()
        {
            actions.reload_layout = true;
        }
        if lay.is_some() {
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
                mark_dirty = true;
                if let Some(l) = lay.as_mut() {
                    let n = l.items.len() + 1;
                    l.items.push(xyz_core::moss_editorial::MossLayoutItem {
                        id: format!("custom_character_{n}"),
                        label: "character".to_owned(),
                        caption: "新增人物区域描述。".to_owned(),
                        text: String::new(),
                        bbox: [0.22, 0.22, 0.78, 0.78],
                    });
                    selected = l.items.len() - 1;
                }
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "+ 物体/背景框",
                None,
                true,
            )
            .clicked()
            {
                mark_dirty = true;
                if let Some(l) = lay.as_mut() {
                    let n = l.items.len() + 1;
                    l.items.push(xyz_core::moss_editorial::MossLayoutItem {
                        id: format!("custom_object_{n}"),
                        label: "object".to_owned(),
                        caption: "新增前景道具或环境细节描述。".to_owned(),
                        text: String::new(),
                        bbox: [0.22, 0.22, 0.78, 0.78],
                    });
                    selected = l.items.len() - 1;
                }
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
                mark_dirty = true;
                if let Some(l) = lay.as_mut() {
                    let n = l.items.len() + 1;
                    l.items.push(xyz_core::moss_editorial::MossLayoutItem {
                        id: format!("custom_text_{n}"),
                        label: "text".to_owned(),
                        caption: "清晰醒目的中文排版标题，不遮挡人物面部。".to_owned(),
                        text: "自定义标题".to_owned(),
                        bbox: [0.05, 0.15, 0.17, 0.85],
                    });
                    selected = l.items.len() - 1;
                }
            }
            let has_items = lay.as_ref().is_some_and(|l| !l.items.is_empty());
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "删除选中框",
                None,
                has_items,
            )
            .clicked()
            {
                mark_dirty = true;
                if let Some(l) = lay.as_mut() {
                    if !l.items.is_empty() {
                        let idx = selected.min(l.items.len() - 1);
                        l.items.remove(idx);
                        selected = idx.saturating_sub(1);
                    }
                }
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "写回画框",
                None,
                true,
            )
            .clicked()
            {
                mark_dirty = true;
            }
        }
        if checkbox_field(ui, theme, &mut show_bg, "显示底图", 96.0) {
            state.moss_tab.editorial.layout_hide_bg = !show_bg;
        }
    });
    if actions.reload_layout {
        state.moss_tab.editorial.layout_drag = None;
        state.reload_moss_layout(&ctx);
        layout_local.layout = None;
        layout_local.dirty = false;
        layout_local.selected = 0;
        return;
    }
    if layout_local.loading && lay.is_none() {
        muted_label(ui, theme, "正在融合母题与人物服装画框…");
        return;
    }
    if let Some(err) = &layout_local.error {
        ui.label(
            RichText::new(format!("画框融合失败：{err}"))
                .font(fonts::regular(11.5))
                .color(theme.warning()),
        );
    }
    let Some(l) = lay.as_mut() else {
        muted_label(ui, theme, "暂无画框，点击「重新融合」生成。");
        return;
    };
    if l.items.is_empty() {
        selected = 0;
    } else if selected >= l.items.len() {
        selected = l.items.len() - 1;
    }
    let saved_key = saved_layout_ctx_key(&ed.layout_data);
    let ctx_key = layout_context_key(ed, &aspect);
    let status = if !ed.pose_id.trim().is_empty() {
        format!("深度图生效中（母题已让路 · {}）", ed.pose_id)
    } else if dirty {
        if saved_key.as_deref().is_some_and(|key| key != ctx_key) {
            "角色 / 母题已变，建议点「重新融合」".to_owned()
        } else {
            "已手动编辑（生成时使用自定义画框）".to_owned()
        }
    } else {
        "已自动融合".to_owned()
    };
    ui.label(
        RichText::new(status)
            .font(fonts::regular(11.0))
            .color(if dirty {
                if saved_key.as_deref().is_some_and(|key| key != ctx_key) {
                    theme.warning()
                } else {
                    theme.accent()
                }
            } else {
                theme.muted()
            }),
    );
    ui.add_space(4.0);
    let inner_w = ui.available_width();
    let gap = 10.0;
    let stage_col_w = ((inner_w - gap) * 0.5).max(240.0);
    let edit_w = (inner_w - stage_col_w - gap).max(180.0);
    let content_h = (body_h - 90.0).max(200.0);
    let mut drag = state.moss_tab.editorial.layout_drag;
    let mut stage_changed = false;
    ui.allocate_ui_with_layout(
        Vec2::new(inner_w, content_h),
        Layout::left_to_right(Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(
                Vec2::new(stage_col_w, content_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(stage_col_w);
                    stage_changed = layout_stage(
                        ui,
                        state,
                        theme,
                        l,
                        ed,
                        &aspect,
                        &mut selected,
                        show_bg,
                        &mut drag,
                        stage_col_w,
                        content_h,
                        canvas_w,
                        canvas_h,
                        manifest_motif.as_ref().map(|m| m.thumb.as_str()),
                    );
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(edit_w, content_h),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(edit_w);
                    ScrollArea::vertical()
                        .id_salt("mossed-layout-editor")
                        .max_height(content_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(edit_w);
                            ui.label(
                                RichText::new("全局场景与光影描述（summary.caption）")
                                    .font(fonts::bold(12.0))
                                    .color(theme.text()),
                            );
                            if text_area(ui, theme, &mut l.summary, "可自由修改中文", 3, edit_w)
                                .changed()
                            {
                                mark_dirty = true;
                            }
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!(
                                    "画框图层（共 {} 个，点击选中编辑）",
                                    l.items.len()
                                ))
                                .font(fonts::bold(12.0))
                                .color(theme.text()),
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                for (idx, item) in l.items.iter().enumerate() {
                                    let mut label =
                                        format!("#{} {}", idx + 1, layout_label_zh(&item.label));
                                    if item.label == "text" && !item.text.is_empty() {
                                        label.push_str(&format!("「{}」", item.text));
                                    }
                                    if chip_button(ui, cx, &label, idx == selected) {
                                        selected = idx;
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            if let Some(item) = l.items.get_mut(selected) {
                                let mut item_label = item.label.clone();
                                let opts = vec![
                                    ("character".to_owned(), "character（人物与服装）".to_owned()),
                                    ("object".to_owned(), "object（物体与背景）".to_owned()),
                                    ("text".to_owned(), "text（精准画面文字）".to_owned()),
                                ];
                                if combo_labeled(
                                    ui,
                                    theme,
                                    "mossed-layout-item-label",
                                    &mut item_label,
                                    &opts,
                                    edit_w.min(240.0),
                                ) {
                                    item.label = item_label;
                                    if item.label == "text" && item.text.is_empty() {
                                        item.text = "自定义标题".to_owned();
                                    }
                                    mark_dirty = true;
                                }
                                if item.label == "text" {
                                    ui.label(
                                        RichText::new("画面精准渲染文字（text）")
                                            .font(fonts::regular(10.5))
                                            .color(theme.muted()),
                                    );
                                    if text_input(
                                        ui,
                                        theme,
                                        &mut item.text,
                                        "输入要在画框内精准呈现的中文或英文文字",
                                        edit_w,
                                    )
                                    .changed()
                                    {
                                        mark_dirty = true;
                                    }
                                }
                                ui.label(
                                    RichText::new("区域中文内容描述（人物名与作品 IP 可保留英文）")
                                        .font(fonts::regular(10.5))
                                        .color(theme.muted()),
                                );
                                if text_area(ui, theme, &mut item.caption, "区域描述", 3, edit_w)
                                    .changed()
                                {
                                    mark_dirty = true;
                                }
                                let mut pct = [
                                    (item.bbox[0] * 100.0).round() as i64,
                                    (item.bbox[1] * 100.0).round() as i64,
                                    (item.bbox[2] * 100.0).round() as i64,
                                    (item.bbox[3] * 100.0).round() as i64,
                                ];
                                let coord_w = ((edit_w - 12.0) / 2.0).clamp(60.0, 110.0);
                                let mut coord_changed = false;
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    field(ui, theme, "上边 Y1 (%)", |ui| {
                                        if number_input(ui, theme, &mut pct[0], 0..=100, coord_w)
                                            .changed()
                                        {
                                            coord_changed = true;
                                        }
                                    });
                                    field(ui, theme, "左边 X1 (%)", |ui| {
                                        if number_input(ui, theme, &mut pct[1], 0..=100, coord_w)
                                            .changed()
                                        {
                                            coord_changed = true;
                                        }
                                    });
                                });
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    field(ui, theme, "下边 Y2 (%)", |ui| {
                                        if number_input(ui, theme, &mut pct[2], 0..=100, coord_w)
                                            .changed()
                                        {
                                            coord_changed = true;
                                        }
                                    });
                                    field(ui, theme, "右边 X2 (%)", |ui| {
                                        if number_input(ui, theme, &mut pct[3], 0..=100, coord_w)
                                            .changed()
                                        {
                                            coord_changed = true;
                                        }
                                    });
                                });
                                if coord_changed {
                                    let mut y1 = pct[0] as f64 / 100.0;
                                    let mut x1 = pct[1] as f64 / 100.0;
                                    let mut y2 = pct[2] as f64 / 100.0;
                                    let mut x2 = pct[3] as f64 / 100.0;
                                    y1 = y1.clamp(0.0, 1.0);
                                    x1 = x1.clamp(0.0, 1.0);
                                    y2 = y2.clamp(0.0, 1.0);
                                    x2 = x2.clamp(0.0, 1.0);
                                    if y2 < y1 + 0.04 {
                                        y2 = (y1 + 0.04).min(1.0);
                                        if y2 < y1 + 0.04 {
                                            y1 = (y2 - 0.04).max(0.0);
                                        }
                                    }
                                    if x2 < x1 + 0.04 {
                                        x2 = (x1 + 0.04).min(1.0);
                                        if x2 < x1 + 0.04 {
                                            x1 = (x2 - 0.04).max(0.0);
                                        }
                                    }
                                    item.bbox = [y1, x1, y2, x2];
                                    mark_dirty = true;
                                }
                            }
                            ui.add_space(6.0);
                            if !layout_local.log.is_empty() {
                                muted_label(
                                    ui,
                                    theme,
                                    &format!("融合日志：{}", layout_local.log.join(" · ")),
                                );
                            }
                        });
                },
            );
        },
    );
    state.moss_tab.editorial.layout_drag = drag;
    layout_local.selected = selected;
    layout_local.layout = lay;
    if stage_changed || mark_dirty {
        layout_local.dirty = true;
        actions.layout_changed = true;
    } else {
        layout_local.dirty = dirty;
    }
}

fn preview_column(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &xyz_ui::tokens::Theme,
    ed: &mut MossEditorialParams,
    actions: &mut EditorialActions,
    body_h: f32,
) {
    let ctx = ui.ctx().clone();
    let manifest = state.moss_tab.editorial.manifest.clone();
    let favs = state.moss_tab.editorial.favs.clone();
    let locks = state.moss_tab.editorial.locks.clone();
    let char_detail = state.moss_tab.editorial.char_detail.clone();
    let char_loading = state.moss_tab.editorial.char_loading;
    let char_error = state.moss_tab.editorial.char_error.clone();
    let outfits = state.moss_tab.editorial.outfits.data.clone();
    let pose_detail = state.moss_tab.editorial.pose_detail.clone();
    let preview = state.moss_tab.editorial.pose_preview.clone();
    let build = state.moss_tab.editorial.build.clone();
    let preview_text = if !build.ok && build.text.is_empty() {
        String::new()
    } else {
        apply_preview_overrides(&build.text, &ed.override_prompt, &ed.trigger_input)
    };
    let preview_w = ui.available_width();
    card_frame(theme).show(ui, |ui| {
        let inner_w = (preview_w - 28.0).max(160.0);
        let scroll_h = (body_h - 62.0).max(140.0);
        ui.set_width(inner_w);
        ui.set_min_height((body_h - 22.0).max(160.0));
        ScrollArea::vertical()
            .id_salt("mossed-preview-scroll")
            .max_height(scroll_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(inner_w);
                if ed.character_is_keep() {
                    ui.label(
                        RichText::new("保持母题原样")
                            .font(fonts::bold(12.5))
                            .color(theme.text()),
                    );
                    muted_label(ui, theme, "不替换角色，保留母题原人物。");
                } else if let Some(detail) = &char_detail {
                    if detail.id == ed.character.trim() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            let (img_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(58.0), Sense::hover());
                            if let Some(url) = moss_thumb_url(&detail.thumb) {
                                state.ensure_image(&ctx, &url);
                                let tex_id = state.textures.get(&url).map(|h| h.id());
                                if let Some(tex_id) = tex_id {
                                    rounded_image(
                                        ui.painter(),
                                        tex_id,
                                        img_rect,
                                        egui::CornerRadius::same(6),
                                        Rect::from_min_max(
                                            egui::pos2(0.0, 0.0),
                                            egui::pos2(1.0, 1.0),
                                        ),
                                        egui::Color32::WHITE,
                                    );
                                } else {
                                    rounded_rect(
                                        ui.painter(),
                                        img_rect,
                                        6,
                                        theme.surface(),
                                        Some(Stroke::new(1.0, theme.border())),
                                    );
                                }
                            } else {
                                rounded_rect(
                                    ui.painter(),
                                    img_rect,
                                    6,
                                    theme.surface(),
                                    Some(Stroke::new(1.0, theme.border())),
                                );
                            }
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(if detail.zh.is_empty() {
                                        &detail.id
                                    } else {
                                        &detail.zh
                                    })
                                    .font(fonts::bold(13.0))
                                    .color(theme.text()),
                                );
                                ui.label(
                                    RichText::new(if detail.work_zh.is_empty() {
                                        &detail.work
                                    } else {
                                        &detail.work_zh
                                    })
                                    .font(fonts::regular(11.0))
                                    .color(theme.muted()),
                                );
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    ui.label(
                                        RichText::new(format!(
                                            "{} · {} 套",
                                            detail.id, detail.n_outfits
                                        ))
                                        .font(fonts::regular(10.0))
                                        .color(theme.muted()),
                                    );
                                    let is_fav = favs.characters.contains(&detail.id);
                                    if button_sized(
                                        ui,
                                        cx,
                                        if is_fav {
                                            ButtonKind::Primary
                                        } else {
                                            ButtonKind::Secondary
                                        },
                                        ButtonSize::Sm,
                                        if is_fav {
                                            "★ 已收藏"
                                        } else {
                                            "☆ 收藏"
                                        },
                                        None,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        actions.toggle_fav = Some((
                                            "characters".to_owned(),
                                            detail.id.clone(),
                                            !is_fav,
                                        ));
                                    }
                                });
                            });
                        });
                        if locks.contains_key(&detail.id) {
                            ui.label(
                                RichText::new(format!("官方服装已锁定：{}", locks[&detail.id]))
                                    .font(fonts::regular(10.5))
                                    .color(theme.accent()),
                            );
                        }
                    } else {
                        ui.label(
                            RichText::new(format!("角色：{}", ed.character))
                                .font(fonts::bold(12.0))
                                .color(theme.text()),
                        );
                    }
                } else if let Some(err) = &char_error {
                    ui.label(
                        RichText::new(format!("角色校验失败：{err}"))
                            .font(fonts::regular(11.0))
                            .color(theme.warning()),
                    );
                } else if char_loading {
                    muted_label(ui, theme, "正在校验角色…");
                } else {
                    ui.label(
                        RichText::new(format!("角色：{}", ed.character))
                            .font(fonts::bold(12.0))
                            .color(theme.text()),
                    );
                }
                if !ed.character_is_keep() {
                    if let Some(outfits) = &outfits {
                        if !outfits.character.is_empty() {
                            let char_id = ed.character.trim().to_owned();
                            let mut selected = locks.get(&char_id).cloned().unwrap_or_default();
                            let mut opts = vec![("".to_owned(), "不套用".to_owned())];
                            for o in &outfits.character {
                                let label = if o.zh.is_empty() {
                                    o.id.clone()
                                } else {
                                    o.zh.clone()
                                };
                                opts.push((o.id.clone(), label));
                            }
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(
                                    RichText::new("官方服装锁定")
                                        .font(fonts::regular(11.0))
                                        .color(theme.muted()),
                                );
                                let w = (preview_w - 12.0).min(220.0);
                                if combo_labeled(
                                    ui,
                                    theme,
                                    "mossed-lock-outfit",
                                    &mut selected,
                                    &opts,
                                    w,
                                ) {
                                    actions.lock_outfit = Some((char_id.clone(), selected));
                                }
                            });
                        }
                    }
                }
                ui.add_space(4.0);
                let costume_line = if ed.costume == MOSS_EDITORIAL_AUTO_COSTUME {
                    "自动：按角色推荐顺序随机".to_owned()
                } else if ed.costume == MOSS_EDITORIAL_KEEP_COSTUME {
                    "保持母题原样（不换装）".to_owned()
                } else if let Some(m) = &manifest {
                    let desc = m
                        .costume_templates
                        .iter()
                        .find(|t| t.id == ed.costume)
                        .map(|t| t.desc.clone())
                        .unwrap_or_default();
                    if desc.is_empty() {
                        m.costume_zh(&ed.costume)
                    } else {
                        format!("{}：{}", m.costume_zh(&ed.costume), desc)
                    }
                } else {
                    ed.costume.clone()
                };
                ui.label(
                    RichText::new(format!("版型：{costume_line}"))
                        .font(fonts::regular(11.0))
                        .color(theme.text()),
                );
                let item_line = if ed.lora_outfit_triggers {
                    "LORA 服装触发词模式：单品与版型都不写进提示词，服装由角色 LORA 的触发词决定"
                        .to_owned()
                } else if ed.item.is_empty() {
                    "未叠加单品".to_owned()
                } else if let Some(outfits) = &outfits {
                    let found = if let Some(id) = ed.item.strip_prefix("char:") {
                        outfits.character.iter().find(|o| o.id == id)
                    } else if let Some(id) = ed.item.strip_prefix("lib:") {
                        outfits.library.iter().find(|o| o.id == id)
                    } else {
                        None
                    };
                    if let Some(o) = found {
                        let tags = if o.tags_zh.is_empty() {
                            o.tags.join(" · ")
                        } else {
                            o.tags_zh.join(" · ")
                        };
                        format!("{}：{}", o.zh, tags)
                    } else {
                        ed.item.clone()
                    }
                } else {
                    ed.item.clone()
                };
                ui.label(
                    RichText::new(format!("单品：{item_line}"))
                        .font(fonts::regular(11.0))
                        .color(theme.text()),
                );
                ui.add_space(4.0);
                let pose_active = !ed.pose_id.trim().is_empty();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if chip_button(ui, cx, "场景母题", !pose_active) {
                        if pose_active {
                            actions.switch_to_motif = true;
                        } else {
                            state.moss_tab.editorial.modal_tab = MossEditorialTab::Motifs;
                        }
                    }
                    if chip_button(ui, cx, "深度图", pose_active) {
                        if pose_active {
                            state.moss_tab.editorial.modal_tab = MossEditorialTab::Pose;
                        } else if !state.moss_tab.editorial.last_pose_id.is_empty() {
                            actions.restore_last_pose = true;
                        } else {
                            state.moss_tab.editorial.modal_tab = MossEditorialTab::Pose;
                            state.moss_tab.editorial.status =
                                "请点击任意深度图卡片以切换为深度图模式".to_owned();
                        }
                    }
                });
                if pose_active {
                    let (w, h) = state.moss_tab.params.base.resolved_size();
                    let ratio = if w > 0 && h > 0 {
                        h as f32 / w as f32
                    } else {
                        1.33
                    };
                    let img_w = (inner_w - 4.0).max(120.0);
                    let img_h = (img_w * ratio).clamp(110.0, 190.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(img_w, img_h), Sense::hover());
                    rounded_rect(
                        ui.painter(),
                        rect,
                        6,
                        theme.surface(),
                        Some(Stroke::new(1.0, theme.border())),
                    );
                    let tex_id = if preview.has_image {
                        state
                            .textures
                            .get(&preview.texture_key)
                            .map(|handle| handle.id())
                    } else {
                        None
                    };
                    if let Some(tex_id) = tex_id {
                        rounded_image(
                            ui.painter(),
                            tex_id,
                            rect.shrink(1.0),
                            egui::CornerRadius::same(5),
                            Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                            egui::Color32::WHITE,
                        );
                    } else if preview.loading {
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "正在合成深度预览…",
                            fonts::regular(11.0),
                            theme.muted(),
                        );
                    } else if let Some(err) = &preview.error {
                        ui.painter().with_clip_rect(rect).text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("深度预览失败：{err}"),
                            fonts::regular(10.5),
                            theme.warning(),
                        );
                    } else {
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "等待合成深度预览…",
                            fonts::regular(11.0),
                            theme.muted(),
                        );
                    }
                    let title = if ed.pose_mode == "仅转画框" {
                        "姿势转画框（不锁身材）"
                    } else {
                        "姿势深度图（母题已让路）"
                    };
                    ui.label(
                        RichText::new(title)
                            .font(fonts::bold(12.0))
                            .color(theme.text()),
                    );
                    let pose_label = if let Some(pose) = &pose_detail {
                        if pose.id == ed.pose_id {
                            format!("{} {} · {}", pose.code, pose.name_zh, pose.id)
                        } else {
                            ed.pose_id.clone()
                        }
                    } else {
                        ed.pose_id.clone()
                    };
                    ui.label(
                        RichText::new(pose_label)
                            .font(fonts::regular(10.5))
                            .color(theme.muted()),
                    );
                    let pm = if ed.pose_mode == "仅转画框" {
                        "仅转画框 · 不锁身材（深度强度 0）".to_owned()
                    } else {
                        format!(
                            "{} · 强度 {:.2} · {}",
                            ed.pose_mode,
                            ed.pose_strength,
                            if ed.pose_align_box {
                                "对齐人物框"
                            } else {
                                "全画布居中"
                            }
                        )
                    };
                    ui.label(
                        RichText::new(pm)
                            .font(fonts::regular(10.5))
                            .color(theme.muted()),
                    );
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        "刷新深度预览",
                        None,
                        !preview.loading,
                    )
                    .clicked()
                    {
                        let p = &mut state.moss_tab.editorial.pose_preview;
                        p.key.clear();
                        p.loading_key.clear();
                        p.loading = false;
                        p.has_image = false;
                        p.error = None;
                        state.moss_tab.editorial.preview_due_key.clear();
                        state.moss_tab.editorial.preview_due_at = 0.0;
                    }
                } else if let Some(m) = manifest.as_ref().and_then(|man| man.motif(&ed.motif)) {
                    let asp = if m.aspect.trim().is_empty() {
                        "landscape"
                    } else {
                        m.aspect.trim()
                    };
                    let img_w = (inner_w - 4.0).max(120.0);
                    let img_h = match asp {
                        "portrait" => (img_w * 1.33).min(126.0),
                        "square" => img_w.min(108.0),
                        _ => (img_w * 0.5625).min(96.0),
                    };
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(img_w, img_h), Sense::hover());
                    rounded_rect(
                        ui.painter(),
                        rect,
                        6,
                        theme.surface(),
                        Some(Stroke::new(1.0, theme.border())),
                    );
                    if let Some(url) = moss_thumb_url(&m.thumb) {
                        state.ensure_image(&ctx, &url);
                        let tex_id = state.textures.get(&url).map(|h| h.id());
                        if let Some(tex_id) = tex_id {
                            rounded_image(
                                ui.painter(),
                                tex_id,
                                rect.shrink(1.0),
                                egui::CornerRadius::same(5),
                                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                egui::Color32::WHITE,
                            );
                        }
                    }
                    ui.label(
                        RichText::new(if m.zh.is_empty() {
                            m.id.as_str()
                        } else {
                            m.zh.as_str()
                        })
                        .font(fonts::bold(12.0))
                        .color(theme.text()),
                    );
                    if !m.title.is_empty() {
                        ui.label(
                            RichText::new(&m.title)
                                .font(fonts::regular(10.5))
                                .color(theme.muted()),
                        );
                    }
                    ui.label(
                        RichText::new(format!(
                            "{} 词 · {} 段 · 推荐画幅：{}{}",
                            m.words,
                            m.paras,
                            aspect_zh(asp),
                            if m.ratio.is_empty() {
                                String::new()
                            } else {
                                format!("（{}）", m.ratio)
                            }
                        ))
                        .font(fonts::regular(10.5))
                        .color(theme.muted()),
                    );
                    let branch = motif_branch_kind(&m.branch);
                    if branch == "poster" || branch == "short" {
                        ui.label(
                            RichText::new(if branch == "poster" {
                                "平面海报分支：保留版式与大标题，角色 / 版型 / 单品按海报语法适配。"
                            } else {
                                "短提示词分支：保留 4–8 段短句构图，只换身份并追加一句服装说明。"
                            })
                            .font(fonts::regular(10.0))
                            .color(theme.muted()),
                        );
                    }
                } else {
                    muted_label(ui, theme, "还没选场景");
                }
                if !pose_active && !state.moss_tab.editorial.last_pose_id.is_empty() {
                    let last = state.moss_tab.editorial.last_pose_id.clone();
                    if button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Sm,
                        &format!("切回深度图（{last}）"),
                        None,
                        true,
                    )
                    .clicked()
                    {
                        actions.restore_last_pose = true;
                    }
                }
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(theme.surface())
                    .stroke(Stroke::new(1.0, theme.border()))
                    .corner_radius(8)
                    .inner_margin(egui::Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_width((inner_w - 22.0).max(120.0));
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("提示词实时预览")
                                    .font(fonts::bold(11.5))
                                    .color(theme.text()),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    "刷新",
                                    None,
                                    !build.loading,
                                )
                                .clicked()
                                {
                                    actions.refresh_build = true;
                                }
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    "载入编辑",
                                    None,
                                    !preview_text.is_empty(),
                                )
                                .on_hover_text(
                                    "将当前装配的提示词载入大框覆盖编辑器，自由修改后再生成",
                                )
                                .clicked()
                                {
                                    actions.open_prompt_editor = Some(preview_text.clone());
                                }
                            });
                        });
                        if build.loading {
                            muted_label(ui, theme, "正在生成预览…");
                        } else if let Some(err) = &build.error {
                            ui.label(
                                RichText::new(format!("预览失败：{err}"))
                                    .font(fonts::regular(11.0))
                                    .color(theme.warning()),
                            );
                        } else if preview_text.is_empty() {
                            muted_label(ui, theme, "暂无预览");
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "{} 字/词 · {} 段 · {} 个问题{}",
                                    build.words,
                                    build.paras,
                                    build.issues.len(),
                                    if ed.character_pool != "关闭" || ed.scene_pool != "关闭" {
                                        " · 随机池在生成时由节点抽取，预览未套用"
                                    } else {
                                        ""
                                    }
                                ))
                                .font(fonts::regular(10.5))
                                .color(theme.muted()),
                            );
                            let mut shown = preview_text.clone();
                            ScrollArea::vertical()
                                .id_salt("mossed-build-preview")
                                .max_height(136.0)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::multiline(&mut shown)
                                            .font(fonts::regular(11.0))
                                            .text_color(theme.text())
                                            .desired_width(f32::INFINITY)
                                            .interactive(false),
                                    );
                                });
                            for issue in &build.issues {
                                ui.label(
                                    RichText::new(format!("提示：{issue}"))
                                        .font(fonts::regular(10.5))
                                        .color(theme.warning()),
                                );
                            }
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("触发词输入（会合并进提示词）")
                        .font(fonts::regular(10.5))
                        .color(theme.muted()),
                );
                if text_input(
                    ui,
                    theme,
                    &mut ed.trigger_input,
                    "额外触发词（如角色 LoRA 触发词）",
                    inner_w - 4.0,
                )
                .changed()
                {
                    actions.changed = true;
                }
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("覆盖提示词（留空 = 插件装配）")
                            .font(fonts::regular(10.5))
                            .color(if ed.override_prompt.trim().is_empty() {
                                theme.muted()
                            } else {
                                theme.accent()
                            }),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if button_sized(
                            ui,
                            cx,
                            ButtonKind::Secondary,
                            ButtonSize::Sm,
                            "精修",
                            None,
                            true,
                        )
                        .on_hover_text("打开大框提示词编辑器")
                        .clicked()
                        {
                            let seed = if ed.override_prompt.trim().is_empty() {
                                preview_text.clone()
                            } else {
                                ed.override_prompt.clone()
                            };
                            actions.open_prompt_editor = Some(seed);
                        }
                        if !ed.override_prompt.trim().is_empty()
                            && button_sized(
                                ui,
                                cx,
                                ButtonKind::Secondary,
                                ButtonSize::Sm,
                                "清空",
                                None,
                                true,
                            )
                            .on_hover_text("清空覆盖提示词，恢复插件自动装配")
                            .clicked()
                        {
                            ed.override_prompt.clear();
                            actions.changed = true;
                        }
                    });
                });
                if !ed.override_prompt.trim().is_empty() {
                    ui.label(
                        RichText::new(
                            "已启用自定义覆盖：生成时直接使用下方文本，跳过插件随机与装配",
                        )
                        .font(fonts::regular(10.0))
                        .color(theme.accent()),
                    );
                }
                if text_area(
                    ui,
                    theme,
                    &mut ed.override_prompt,
                    "点「载入编辑」可把预览文本放进来自由修改",
                    3,
                    inner_w - 4.0,
                )
                .changed()
                {
                    actions.changed = true;
                }
            });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "随机",
                None,
                true,
            )
            .on_hover_text("随机切换场景母题")
            .clicked()
            {
                actions.random_motif = true;
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "复制",
                None,
                !preview_text.is_empty(),
            )
            .on_hover_text("复制当前完整提示词")
            .clicked()
            {
                ui.ctx().copy_text(preview_text.clone());
                state.moss_tab.editorial.status = "已复制提示词".to_owned();
            }
            if button_sized(
                ui,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "发送到 Moss 提示词",
                None,
                !preview_text.is_empty(),
            )
            .on_hover_text(
                "将提示词写入 Moss 主页面正向输入框并关闭场景换装，方便用标签/权重/TIPO 自由调整",
            )
            .clicked()
            {
                actions.send_to_moss_prompt = Some(preview_text.clone());
            }
        });
    });
}

fn scene_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let theme = cx.theme.clone();
    let mut ed = state.moss_tab.params.editorial.clone();
    let mut layout_local = state.moss_tab.editorial.layout.clone();
    let mut actions = EditorialActions::default();
    let manifest_loading = state.moss_tab.editorial.manifest_loading;
    let manifest_error = state.moss_tab.editorial.manifest_error.clone();
    let modal_w = (ctx.content_rect().width() - 48.0).clamp(780.0, 1280.0);
    let body_h = (ctx.content_rect().height() - 320.0).clamp(280.0, 650.0);
    let mut footer_result: Option<bool> = None;
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("mossed-editorial-modal"),
        "MOSS 场景换装 · 五页面板",
        modal_w,
        |ui, cx| {
            ui.set_width(ui.available_width());
            let manifest = state.moss_tab.editorial.manifest.clone();
            let inner_w = ui.available_width();
            egui::Frame::new()
                .fill(theme.surface_alt())
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(8)
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    let bar_w = ui.available_width();
                    let gap = 12.0;
                    let toggle_w = 132.0;
                    let aspect_w = 176.0;
                    let combo_w = ((bar_w - toggle_w - aspect_w - gap * 3.0) / 2.0).max(140.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(bar_w, 50.0),
                        Layout::left_to_right(Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                        ui.allocate_ui_with_layout(
                            Vec2::new(combo_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(combo_w);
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
                                        actions.changed = true;
                                    }
                                    if crate::screens::anima::select_list(
                                        ui,
                                        &theme,
                                        "mossed-art-style",
                                        &mut current,
                                        &styles,
                                        combo_w,
                                    ) {
                                        ed.art_style = current;
                                        actions.changed = true;
                                    }
                                });
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(combo_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(combo_w);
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
                                        combo_w,
                                    ) {
                                        actions.changed = true;
                                    }
                                });
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(aspect_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(aspect_w);
                                field(ui, &theme, "当前画幅", |ui| {
                                    let resp = ui.label(
                                        RichText::new(resolution_aspect_label(state))
                                            .font(fonts::bold(12.5))
                                            .color(theme.text()),
                                    );
                                    resp.on_hover_text(
                                        "由 Moss 页宽高比 / 百万像素 / 倍数派生，修改请关闭面板后在 Moss 页调整",
                                    );
                                });
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(toggle_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(toggle_w);
                                field(ui, &theme, "面板状态", |ui| {
                                    let label = if ed.enabled {
                                        "已启用"
                                    } else {
                                        "未启用"
                                    };
                                    if checkbox_field(ui, &theme, &mut ed.enabled, label, toggle_w)
                                    {
                                        actions.changed = true;
                                    }
                                });
                            },
                        );
                    });
                });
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
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let tabs = [
                    (MossEditorialTab::Chars, "① 角色"),
                    (MossEditorialTab::Outfits, "② 服装"),
                    (MossEditorialTab::Motifs, "③ 场景"),
                    (MossEditorialTab::Layout, "④ 画框布局"),
                    (MossEditorialTab::Pose, "⑤ 姿势参考"),
                ];
                for (tab, label) in tabs {
                    let active = state.moss_tab.editorial.modal_tab == tab;
                    if chip_button(ui, cx, label, active) {
                        state.moss_tab.editorial.modal_tab = tab;
                    }
                }
            });
            ui.add_space(4.0);
            let sep_rect = ui.available_rect_before_wrap();
            ui.painter().line_segment(
                [
                    egui::pos2(sep_rect.left(), sep_rect.top()),
                    egui::pos2(sep_rect.right(), sep_rect.top()),
                ],
                Stroke::new(1.0, theme.border()),
            );
            ui.add_space(8.0);
            let preview_w = if inner_w >= 1080.0 { 320.0 } else { 276.0 };
            let main_w = (inner_w - preview_w - 14.0).max(380.0);
            let tab = state.moss_tab.editorial.modal_tab;
            ui.allocate_ui_with_layout(
                Vec2::new(inner_w, body_h),
                Layout::left_to_right(Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    ui.allocate_ui_with_layout(
                        Vec2::new(main_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_width(main_w);
                            ui.set_min_height(body_h);
                            match tab {
                                MossEditorialTab::Chars => {
                                    chars_tab(ui, cx, state, &theme, &mut ed, &mut actions, body_h)
                                }
                                MossEditorialTab::Layout => layout_tab(
                                    ui,
                                    cx,
                                    state,
                                    &theme,
                                    &mut ed,
                                    &mut layout_local,
                                    &mut actions,
                                    body_h,
                                ),
                                _ => {
                                    let salt = match tab {
                                        MossEditorialTab::Outfits => "mossed-tab-outfits",
                                        MossEditorialTab::Motifs => "mossed-tab-motifs",
                                        MossEditorialTab::Pose => "mossed-tab-pose",
                                        MossEditorialTab::Chars => "mossed-tab-chars",
                                        MossEditorialTab::Layout => "mossed-tab-layout",
                                    };
                                    ScrollArea::vertical()
                                        .id_salt(salt)
                                        .max_height(body_h)
                                        .min_scrolled_height(body_h)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            ui.set_width((main_w - 8.0).max(200.0));
                                            match tab {
                                                MossEditorialTab::Outfits => outfits_tab(
                                                    ui,
                                                    cx,
                                                    state,
                                                    &theme,
                                                    &mut ed,
                                                    &mut actions,
                                                ),
                                                MossEditorialTab::Motifs => motifs_tab(
                                                    ui,
                                                    cx,
                                                    state,
                                                    &theme,
                                                    &mut ed,
                                                    &mut actions,
                                                ),
                                                MossEditorialTab::Pose => pose_tab(
                                                    ui,
                                                    cx,
                                                    state,
                                                    &theme,
                                                    &mut ed,
                                                    &mut actions,
                                                ),
                                                MossEditorialTab::Chars
                                                | MossEditorialTab::Layout => {}
                                            }
                                        });
                                }
                            }
                        },
                    );
                    ui.allocate_ui_with_layout(
                        Vec2::new(preview_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_width(preview_w);
                            ui.set_min_height(body_h);
                            preview_column(ui, cx, state, &theme, &mut ed, &mut actions, body_h);
                        },
                    );
                },
            );
            ui.add_space(6.0);
            let sep_rect2 = ui.available_rect_before_wrap();
            ui.painter().line_segment(
                [
                    egui::pos2(sep_rect2.left(), sep_rect2.top()),
                    egui::pos2(sep_rect2.right(), sep_rect2.top()),
                ],
                Stroke::new(1.0, theme.border()),
            );
            ui.add_space(6.0);
            let status = state.moss_tab.editorial.status.clone();
            let hint_text = if !ed.enabled {
                "提示：当前未启用场景换装，点击「保存并生成」会自动启用并应用本面板配置".to_owned()
            } else {
                status
            };
            ui.horizontal(|ui| {
                if !hint_text.is_empty() {
                    ui.label(RichText::new(hint_text).font(fonts::regular(11.0)).color(
                        if !ed.enabled {
                            theme.warning()
                        } else {
                            theme.muted()
                        },
                    ));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if button(
                        ui,
                        cx,
                        ButtonKind::Primary,
                        if state.progress.running {
                            "生成中…"
                        } else {
                            "保存并生成"
                        },
                        Some("Zap"),
                        !state.progress.running,
                    )
                    .clicked()
                    {
                        footer_result = Some(true);
                    }
                    if button(ui, cx, ButtonKind::Secondary, "关闭", None, true).clicked() {
                        footer_result = Some(false);
                    }
                });
            });
            if footer_result.is_some() {
                footer_result
            } else if actions.start_generation {
                Some(true)
            } else {
                None
            }
        },
    );
    let result = result.flatten();
    let closed = outcome.closed || result.is_some() || actions.close || actions.start_generation;
    let start_generation = result == Some(true) || actions.start_generation;
    if start_generation && !ed.enabled {
        ed.enabled = true;
        actions.changed = true;
    }
    if actions.layout_changed || layout_local.selected != state.moss_tab.editorial.layout.selected {
        let mut next_layout = layout_local.clone();
        if actions.layout_changed {
            next_layout.dirty = true;
        }
        state.moss_tab.editorial.layout = next_layout;
    }
    if actions.layout_changed {
        if let Some(lay) = state.moss_tab.editorial.layout.layout.clone() {
            let aspect = moss_aspect_for_base(&state.moss_tab.params.base).to_owned();
            ed.layout_data = layout_data_json(&lay, &ed, &aspect);
            actions.changed = true;
        }
    }
    if actions.changed {
        state.moss_tab.params.editorial = ed.clone();
        state.persist_moss_params();
    }
    if let Some(id) = actions.pick_motif.clone() {
        let motif = state
            .moss_tab
            .editorial
            .manifest
            .as_ref()
            .and_then(|m| m.motif(&id))
            .cloned();
        if let Some(motif) = motif {
            state.moss_editorial_pick_motif(&motif);
        }
    }
    if actions.switch_to_motif {
        state.moss_editorial_clear_pose(true);
    }
    if actions.restore_last_pose {
        state.moss_editorial_restore_last_pose(ctx);
    }
    if let Some(pose) = actions.select_pose.clone() {
        state.moss_editorial_switch_to_pose(ctx, &pose);
    }
    if let Some(character) = actions.select_char.clone() {
        state.moss_editorial_set_character(&character);
    }
    if let Some((kind, id, on)) = actions.toggle_fav.clone() {
        state.moss_editorial_toggle_fav(ctx, &kind, &id, on);
    }
    if let Some(body) = actions.pick_body.clone() {
        state.moss_editorial_set_pick(ctx, body);
    }
    if let Some((ch, id)) = actions.lock_outfit.clone() {
        state.moss_editorial_lock_outfit(ctx, &ch, &id);
    }
    if let Some(id) = actions.cycle_aspect.clone() {
        state.moss_editorial_cycle_motif_aspect(ctx, &id);
    }
    if actions.random_motif {
        state.moss_editorial_random_motif();
    }
    if actions.reload_layout {
        state.reload_moss_layout(ctx);
    }
    if actions.refresh_build {
        state.moss_tab.editorial.build.key.clear();
        state.moss_tab.editorial.build.loading_key.clear();
        state.moss_tab.editorial.build.loading = false;
        state.moss_tab.editorial.build_due_key.clear();
        state.moss_tab.editorial.build_due_at = 0.0;
    }
    if actions.ensure_depth_lora {
        state.ensure_moss_depth_lora(ctx, true);
    }
    if let Some(seed_text) = actions.open_prompt_editor {
        state.moss_tab.editorial.prompt_editor_draft = seed_text;
        state.moss_tab.editorial.prompt_editor_open = true;
    }
    if let Some(text) = actions.send_to_moss_prompt {
        state.moss_tab.params.base.set_positive_edit_text(text);
        state.moss_tab.params.editorial.enabled = false;
        state.moss_tab.editorial.modal_open = false;
        state.persist_moss_params();
        state.push_toast(
            ToastKind::Success,
            "已发送到 Moss 提示词",
            "已写入 Moss 正向提示词并关闭场景换装，可自由编辑或微调".to_owned(),
            now,
        );
    }
    if closed {
        state.moss_tab.editorial.modal_open = false;
        if start_generation {
            state.start_moss_generation(ctx);
        }
    }
    let _ = now;
}

fn prompt_override_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let theme = cx.theme.clone();
    let mut draft = state.moss_tab.editorial.prompt_editor_draft.clone();
    let build_text = state.moss_tab.editorial.build.text.clone();
    let modal_w = (ctx.content_rect().width() - 64.0).clamp(540.0, 920.0);
    let mut footer_action: Option<u8> = None;
    let (outcome, _) = modal(
        ctx,
        cx,
        Id::unique("mossed-prompt-override-modal"),
        "MOSS 提示词精修（覆盖提示词）",
        modal_w,
        |ui, cx| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(
                    RichText::new(format!("{} 字符", draft.chars().count()))
                        .font(fonts::regular(11.5))
                        .color(theme.muted()),
                );
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "从当前预览重新载入",
                    None,
                    !build_text.is_empty(),
                )
                .clicked()
                {
                    draft = apply_preview_overrides(
                        &build_text,
                        "",
                        &state.moss_tab.params.editorial.trigger_input,
                    );
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "清空覆盖",
                    None,
                    !draft.is_empty(),
                )
                .clicked()
                {
                    draft.clear();
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "复制",
                    None,
                    !draft.is_empty(),
                )
                .clicked()
                {
                    ui.ctx().copy_text(draft.clone());
                }
            });
            ui.add_space(6.0);
            muted_label(
                ui,
                &theme,
                "保存后将写入「覆盖提示词」，生成时直接使用此处内容（跳过插件随机与自动装配）；留空则恢复自动装配。",
            );
            ui.add_space(6.0);
            let editor_w = (ui.available_width() - 4.0).max(300.0);
            let editor_h = (ctx.content_rect().height() - 280.0).clamp(220.0, 520.0);
            ScrollArea::vertical()
                .id_salt("mossed-override-editor-scroll")
                .max_height(editor_h)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut draft)
                            .font(fonts::mono(12.0))
                            .text_color(theme.text())
                            .desired_width(editor_w)
                            .desired_rows(18)
                            .hint_text("在此自由编辑 MOSS 画框 JSON 或自然语言提示词…"),
                    );
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if button(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    "发送到 Moss 提示词（关闭换装）",
                    None,
                    !draft.trim().is_empty(),
                )
                .clicked()
                {
                    footer_action = Some(2);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if button(ui, cx, ButtonKind::Primary, "应用覆盖", None, true).clicked() {
                        footer_action = Some(1);
                    }
                    if button(ui, cx, ButtonKind::Secondary, "取消", None, true).clicked() {
                        footer_action = Some(0);
                    }
                });
            });
        },
    );
    state.moss_tab.editorial.prompt_editor_draft = draft.clone();
    if footer_action == Some(1) {
        state.moss_tab.params.editorial.override_prompt = draft;
        state.moss_tab.editorial.prompt_editor_open = false;
        state.moss_tab.editorial.status = if state
            .moss_tab
            .params
            .editorial
            .override_prompt
            .trim()
            .is_empty()
        {
            "已清空覆盖提示词，恢复插件装配".to_owned()
        } else {
            "已应用自定义覆盖提示词".to_owned()
        };
        state.persist_moss_params();
    } else if footer_action == Some(2) {
        state.moss_tab.params.base.set_positive_edit_text(draft);
        state.moss_tab.params.editorial.enabled = false;
        state.moss_tab.editorial.prompt_editor_open = false;
        state.moss_tab.editorial.modal_open = false;
        state.persist_moss_params();
        state.push_toast(
            ToastKind::Success,
            "已发送到 Moss 提示词",
            "已写入 Moss 正向提示词并关闭场景换装，可自由编辑或微调".to_owned(),
            now,
        );
    } else if outcome.closed || footer_action == Some(0) {
        state.moss_tab.editorial.prompt_editor_open = false;
    }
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
                                if ui.clip_rect().expand(240.0).intersects(img_rect) {
                                    state.ensure_image(ctx, &url);
                                }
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
    fn motif_pick_clears_pose_override_and_switches_aspect() {
        let mut state = test_state();
        {
            let ed = &mut state.moss_tab.params.editorial;
            ed.motif = "old".to_owned();
            ed.override_prompt = "keep me".to_owned();
            ed.pose_id = "pose_1".to_owned();
            ed.scene_pool = "勾选场景".to_owned();
        }
        let motif = MossMotif {
            id: "new_portrait".to_owned(),
            zh: "新场景".to_owned(),
            aspect: "portrait".to_owned(),
            ratio: "3:4".to_owned(),
            ..Default::default()
        };
        state.moss_editorial_pick_motif(&motif);
        let ed = &state.moss_tab.params.editorial;
        assert_eq!(ed.motif, "new_portrait");
        assert!(ed.pose_id.is_empty());
        assert_eq!(state.moss_tab.editorial.last_pose_id, "pose_1");
        assert!(ed.override_prompt.is_empty());
        assert_eq!(moss_aspect_for_base(&state.moss_tab.params.base), "3:4");
        assert!(state.moss_tab.editorial.status.contains("已选择场景"));

        state.moss_tab.params.editorial.override_prompt = "manual".to_owned();
        state.moss_editorial_pick_motif(&motif);
        assert_eq!(state.moss_tab.params.editorial.override_prompt, "manual");

        let landscape = MossMotif {
            id: "wide".to_owned(),
            aspect: "landscape".to_owned(),
            ratio: "16:9".to_owned(),
            ..Default::default()
        };
        state.moss_editorial_pick_motif(&landscape);
        assert_eq!(moss_aspect_for_base(&state.moss_tab.params.base), "16:9");
    }

    #[test]
    fn pose_switch_pauses_scene_pool_and_remembers_last_pose() {
        let mut state = test_state();
        let ctx = Context::default();
        state.moss_tab.params.editorial.pose_mode = "仅转画框".to_owned();
        state.moss_tab.params.editorial.scene_pool = "收藏场景".to_owned();
        let pose = MossPose {
            id: "full_sexy_P001_front".to_owned(),
            code: "P001".to_owned(),
            name_zh: "站姿".to_owned(),
            ..Default::default()
        };
        state.moss_editorial_switch_to_pose(&ctx, &pose);
        assert_eq!(
            state.moss_tab.params.editorial.pose_id,
            "full_sexy_P001_front"
        );
        assert_eq!(
            state.moss_tab.editorial.last_pose_id,
            "full_sexy_P001_front"
        );
        assert_eq!(state.moss_tab.params.editorial.scene_pool, "关闭");
        assert_eq!(
            state
                .moss_tab
                .editorial
                .pose_detail
                .as_ref()
                .map(|p| p.id.as_str()),
            Some("full_sexy_P001_front")
        );
        state.moss_editorial_clear_pose(true);
        assert!(state.moss_tab.params.editorial.pose_id.is_empty());
        assert_eq!(
            state.moss_tab.editorial.last_pose_id,
            "full_sexy_P001_front"
        );
        state.moss_editorial_restore_last_pose(&ctx);
        assert_eq!(
            state.moss_tab.params.editorial.pose_id,
            "full_sexy_P001_front"
        );
    }

    #[test]
    fn character_select_applies_locked_outfit_and_keeps_library_item() {
        let mut state = test_state();
        state
            .moss_tab
            .editorial
            .locks
            .insert("miku".to_owned(), "default".to_owned());
        let character = MossCharacter {
            id: "miku".to_owned(),
            zh: "初音未来".to_owned(),
            work_zh: "VOCALOID".to_owned(),
            n_outfits: 2,
            ..Default::default()
        };
        state.moss_editorial_set_character(&character);
        assert_eq!(state.moss_tab.params.editorial.character, "miku");
        assert_eq!(state.moss_tab.params.editorial.item, "char:default");
        assert_eq!(
            state
                .moss_tab
                .editorial
                .char_detail
                .as_ref()
                .map(|c| c.id.as_str()),
            Some("miku")
        );
        state.moss_tab.params.editorial.item = "lib:ol_knit_pleated".to_owned();
        let other = MossCharacter {
            id: "furina".to_owned(),
            ..Default::default()
        };
        state.moss_editorial_set_character(&other);
        assert_eq!(state.moss_tab.params.editorial.character, "furina");
        assert_eq!(state.moss_tab.params.editorial.item, "lib:ol_knit_pleated");
    }

    #[test]
    fn motif_filter_helpers_cover_all_dimensions() {
        let mut favs = MossFavs::default();
        favs.motifs.push("m1".to_owned());
        let motif = MossMotif {
            id: "m1".to_owned(),
            zh: "雨夜街头".to_owned(),
            title: "RAIN STREET".to_owned(),
            aspect: "portrait".to_owned(),
            ratio: "2:3".to_owned(),
            branch: "moss_scene".to_owned(),
            shot: "全景".to_owned(),
            tags: vec!["night".to_owned(), "rain".to_owned()],
            genre: "urban".to_owned(),
            series: "k2".to_owned(),
            seasons: vec!["autumn".to_owned()],
            reference: "front".to_owned(),
            ..Default::default()
        };
        let mut filter = MotifFilter {
            fav_only: true,
            branch: "scene".to_owned(),
            aspect: "portrait".to_owned(),
            ref_mode: "front".to_owned(),
            q: "rain".to_owned(),
            ..Default::default()
        };
        assert!(motif_matches(&filter, &motif, &favs));
        filter.tags.insert("night".to_owned());
        filter.genres.insert("urban".to_owned());
        filter.series.insert("k2".to_owned());
        filter.shots.insert("全景".to_owned());
        filter.seasons.insert("autumn".to_owned());
        assert!(motif_matches(&filter, &motif, &favs));
        filter.shots.clear();
        filter.shots.insert("特写".to_owned());
        assert!(!motif_matches(&filter, &motif, &favs));
        filter.shots.clear();
        filter.fav_only = false;
        favs.motifs.clear();
        assert!(motif_matches(&filter, &motif, &favs));

        let mut set = BTreeSet::new();
        apply_multi_chip(&mut set, "a", false);
        apply_multi_chip(&mut set, "b", false);
        assert_eq!(set.len(), 1);
        assert!(set.contains("b"));
        apply_multi_chip(&mut set, "a", true);
        assert_eq!(set.len(), 2);
        apply_multi_chip(&mut set, "a", true);
        assert_eq!(set.len(), 1);
    }

    #[test]
    fn chars_and_poses_events_append_or_replace_pages() {
        let mut state = test_state();
        let ctx = Context::default();
        let key = chars_key("", "");
        state.moss_tab.editorial.chars.loading_key = key.clone();
        state.moss_tab.editorial.chars.loading = true;
        let page1 = MossCharsResponse {
            total: 100,
            offset: 0,
            items: vec![MossCharacter {
                id: "a".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        };
        state.handle_moss_editorial_event(
            &ctx,
            MossEditorialEvent::Chars {
                key: key.clone(),
                append: false,
                result: Ok(page1),
            },
            1.0,
        );
        assert_eq!(state.moss_tab.editorial.chars.items.len(), 1);
        assert_eq!(state.moss_tab.editorial.chars.offset, 0);
        assert_eq!(state.moss_tab.editorial.chars.all_total, 100);
        let page2 = MossCharsResponse {
            total: 100,
            offset: 72,
            items: vec![MossCharacter {
                id: "b".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        };
        state.moss_tab.editorial.chars.loading_key = key.clone();
        state.handle_moss_editorial_event(
            &ctx,
            MossEditorialEvent::Chars {
                key: key.clone(),
                append: true,
                result: Ok(page2),
            },
            2.0,
        );
        assert_eq!(state.moss_tab.editorial.chars.items.len(), 2);
        assert_eq!(state.moss_tab.editorial.chars.offset, 72);
        state.moss_tab.editorial.chars.loading_key = key.clone();
        state.handle_moss_editorial_event(
            &ctx,
            MossEditorialEvent::Chars {
                key,
                append: false,
                result: Ok(MossCharsResponse {
                    total: 100,
                    offset: 0,
                    items: vec![MossCharacter {
                        id: "c".to_owned(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
            },
            3.0,
        );
        assert_eq!(state.moss_tab.editorial.chars.items.len(), 1);
        assert_eq!(state.moss_tab.editorial.chars.items[0].id, "c");

        let pose_key = poses_key("", "", "", "");
        state.moss_tab.editorial.poses.loading_key = pose_key.clone();
        state.moss_tab.params.editorial.pose_id = "p2".to_owned();
        state.handle_moss_editorial_event(
            &ctx,
            MossEditorialEvent::Poses {
                key: pose_key,
                offset: 0,
                result: Ok(MossPosesResponse {
                    total: 2,
                    offset: 0,
                    items: vec![
                        MossPose {
                            id: "p1".to_owned(),
                            ..Default::default()
                        },
                        MossPose {
                            id: "p2".to_owned(),
                            code: "P002".to_owned(),
                            name_zh: "站姿二".to_owned(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }),
            },
            4.0,
        );
        assert_eq!(
            state
                .moss_tab
                .editorial
                .pose_detail
                .as_ref()
                .map(|p| p.id.as_str()),
            Some("p2")
        );
    }

    #[test]
    fn saved_layout_context_key_and_data_json_roundtrip() {
        let mut params = MossGenerationParams::default();
        params.editorial.motif = "m1".to_owned();
        params.editorial.character = "miku".to_owned();
        let aspect = moss_aspect_for_base(&params.base);
        let ctx_key = layout_context_key(&params.editorial, aspect);
        let layout = xyz_core::moss_editorial::MossLayout {
            summary: "自定义全局".to_owned(),
            items: vec![xyz_core::moss_editorial::MossLayoutItem {
                id: "text_1".to_owned(),
                label: "text".to_owned(),
                caption: "标题描述".to_owned(),
                text: "自定义标题".to_owned(),
                bbox: [0.05, 0.15, 0.17, 0.85],
            }],
            ..Default::default()
        };
        let data = layout_data_json(&layout, &params.editorial, aspect);
        assert_eq!(
            saved_layout_ctx_key(&data).as_deref(),
            Some(ctx_key.as_str())
        );
        assert!(data.contains("自定义标题"));
        assert_eq!(saved_layout_ctx_key("not json"), None);
        assert_eq!(saved_layout_ctx_key("{\"items\":[]}"), None);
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
