//! S2.16 Anima 造型台（对齐 `WardrobePanel.tsx` + `useWardrobe.ts` + `lib/wardrobe/*`）。
//!
//! 引擎在 `xyz-core::wardrobe`（201 例对拍全等）；本模块负责原生 UI、持久化五件套
//! （`comfyui_wardrobe_state` / `_favorites` / `_presets` / `_outfits` / `_generation`）、
//! 场景 / 服装覆盖层同步、一键生图与连续生图、缩略图 LRU。

pub mod chars;
pub mod outfits;
pub mod panel;
pub mod persist;
pub mod presets;
pub mod result;
pub mod scenes;
pub mod tree;

use std::collections::{BTreeMap, HashSet};

use egui::Context;
use serde_json::{json, Value};
use xyz_core::wardrobe::draw::{draw, DrawInput, DrawResult};
use xyz_core::wardrobe::near::{near_slim_profile, slim_weights_for_near};
use xyz_core::wardrobe::outfit_library::LibraryState;
use xyz_core::wardrobe::scenes::scene_list;
use xyz_core::wardrobe::{state_str, OutfitRecord, OutfitSet, WardrobeData};
use xyz_core::wardrobe_workbench::{
    apply_wardrobe_split_to_values, split_wardrobe_to_workbench, WorkbenchSplit,
};
use xyz_media::TextureCache;
use xyz_ui::icons::IconCache;
use xyz_ui::widgets::{ToastKind, UiCtx};

use crate::api::{spawn_task, LocalApi};
use crate::generation::{GenEvent, JobImage};
use crate::screens::notes::now_ms;
use crate::screens::workbench::WARDROBE_STATE_KEY;
use crate::state::{AppEvent, AppState, ProgressState};
use crate::tabs::TabId;

pub use persist::*;

/// 造型台缩略图 LRU 预算（2,432 角色头像 + 562 场景 + 120 服装预览按需加载）。
pub const WARDROBE_THUMB_BUDGET: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone)]
pub enum WardrobeConfirm {
    OverwritePrompt { message: String, text: String },
    SendToWorkbench { split: WorkbenchSplit },
}

#[derive(Debug, Clone)]
pub struct OutfitDialogState {
    pub role_tag: String,
    pub role_name: String,
    pub editing: Option<OutfitSet>,
    pub is_new: bool,
    pub tags_text: String,
}

pub struct WardrobeState {
    pub data: Option<WardrobeData>,
    pub data_error: Option<String>,
    pub data_loading: bool,
    pub ui: WardrobeUiState,
    pub favorites: WardrobeFavorites,
    pub presets: WardrobePresetStore,
    pub outfits: WardrobeOutfitStore,
    pub generation: WardrobeGenerationState,
    pub result: Option<DrawResult>,
    pub draft: String,
    pub show_dry: bool,
    pub show_settings: bool,
    pub show_lora_manager: bool,
    pub show_gallery: bool,
    pub result_collapsed: bool,
    pub generating: bool,
    pub loop_running: bool,
    pub loop_done: usize,
    pub loop_total: usize,
    pub loop_stop: bool,
    pub generated_images: Vec<JobImage>,
    pub thumbs: TextureCache,
    pub pending_thumbs: HashSet<String>,
    pub failed_thumbs: HashSet<String>,
    pub char_limit: usize,
    pub char_filter_key: String,
    pub char_failed: HashSet<String>,
    pub outfit_dialog: Option<OutfitDialogState>,
    pub outfit_cat: String,
    pub outfit_query: String,
    pub outfit_show_fine: bool,
    pub scene_fav_only: bool,
    pub scene_aspect: String,
    pub scene_sub: String,
    pub preset_name: String,
    pub option_field: Option<String>,
    pub option_query: String,
    pub option_in_level_only: bool,
    pub confirm: Option<WardrobeConfirm>,
    pub overlays_dirty: bool,
    pub image_service_pending: bool,
    pub scene_thumb_ids: HashSet<String>,
    pub outfit_thumb_ids: HashSet<String>,
    pub lora_picker_open: bool,
    pub lora_picker_query: String,
    pub lora_trigger_drafts: BTreeMap<String, String>,
    pub manual_trigger_draft: String,
}

impl Default for WardrobeState {
    fn default() -> Self {
        Self {
            data: None,
            data_error: None,
            data_loading: false,
            ui: WardrobeUiState::default(),
            favorites: WardrobeFavorites::default(),
            presets: WardrobePresetStore::default(),
            outfits: WardrobeOutfitStore::default(),
            generation: WardrobeGenerationState::default(),
            result: None,
            draft: String::new(),
            show_dry: false,
            show_settings: false,
            show_lora_manager: false,
            show_gallery: false,
            result_collapsed: false,
            generating: false,
            loop_running: false,
            loop_done: 0,
            loop_total: 0,
            loop_stop: false,
            generated_images: Vec::new(),
            thumbs: TextureCache::new(WARDROBE_THUMB_BUDGET),
            pending_thumbs: HashSet::new(),
            failed_thumbs: HashSet::new(),
            char_limit: 60,
            char_filter_key: String::new(),
            char_failed: HashSet::new(),
            outfit_dialog: None,
            outfit_cat: "all".to_owned(),
            outfit_query: String::new(),
            outfit_show_fine: false,
            scene_fav_only: false,
            scene_aspect: "all".to_owned(),
            scene_sub: "all".to_owned(),
            preset_name: String::new(),
            option_field: None,
            option_query: String::new(),
            option_in_level_only: false,
            confirm: None,
            overlays_dirty: false,
            image_service_pending: false,
            scene_thumb_ids: HashSet::new(),
            outfit_thumb_ids: HashSet::new(),
            lora_picker_open: false,
            lora_picker_query: String::new(),
            lora_trigger_drafts: BTreeMap::new(),
            manual_trigger_draft: String::new(),
        }
    }
}

impl WardrobeState {
    pub fn ready(&self) -> bool {
        self.data.is_some() || self.data_error.is_some()
    }

    pub fn active_loras(&self) -> usize {
        self.generation
            .params
            .base
            .loras
            .iter()
            .filter(|l| l.active)
            .count()
    }

    pub fn shown_text(&self) -> String {
        if let Some(result) = &self.result {
            return result.text.clone();
        }
        self.ui
            .last_result
            .as_ref()
            .map(|r| r.text.clone())
            .unwrap_or_default()
    }

    pub fn level_num(&self) -> i64 {
        if let Some(result) = &self.result {
            return result.level_num;
        }
        self.ui
            .last_result
            .as_ref()
            .map(|r| r.level_num)
            .unwrap_or_else(|| level_num_of(&self.ui.level))
    }

    pub fn cap(&self) -> i64 {
        if let Some(result) = &self.result {
            return result.cap as i64;
        }
        self.ui.last_result.as_ref().map(|r| r.cap).unwrap_or(0)
    }

    pub fn shown_seed(&self) -> i64 {
        if self.result.is_some() {
            return self.ui.seed;
        }
        self.ui
            .last_result
            .as_ref()
            .map(|r| r.seed)
            .unwrap_or(self.ui.seed)
    }

    pub fn tag_count(&self) -> i64 {
        if let Some(result) = &self.result {
            return count_tags(&result.text) as i64;
        }
        self.ui
            .last_result
            .as_ref()
            .map(|r| r.tag_count)
            .unwrap_or(0)
    }

    pub fn notes(&self) -> Vec<String> {
        if let Some(result) = &self.result {
            return result.notes.clone();
        }
        self.ui
            .last_result
            .as_ref()
            .map(|r| r.notes.clone())
            .unwrap_or_default()
    }

    pub fn dropped(&self) -> Vec<String> {
        if let Some(result) = &self.result {
            return result.dropped.clone();
        }
        self.ui
            .last_result
            .as_ref()
            .map(|r| r.dropped.clone())
            .unwrap_or_default()
    }

    pub fn repaired(&self) -> Vec<String> {
        if let Some(result) = &self.result {
            return result.report.repaired.clone();
        }
        self.ui
            .last_result
            .as_ref()
            .map(|r| r.repaired.clone())
            .unwrap_or_default()
    }
}

pub fn level_num_of(level: &str) -> i64 {
    match level {
        "suggestive" => 1,
        "explicit" => 2,
        "hardcore" => 3,
        "extreme" => 4,
        _ => 0,
    }
}

pub fn level_label_of(level: &str) -> &'static str {
    match level {
        "suggestive" => "擦边",
        "explicit" => "成人",
        "hardcore" => "过激",
        "extreme" => "极端",
        _ => "全年龄",
    }
}

pub fn level_key_for(num: i64) -> &'static str {
    match num {
        1 => "suggestive",
        2 => "explicit",
        3 => "hardcore",
        4 => "extreme",
        _ => "sfw",
    }
}

fn state_pairs(state: &xyz_core::wardrobe::StateMap) -> Vec<(String, String)> {
    state
        .keys()
        .map(|key| (key.clone(), state_str(state, key)))
        .collect()
}

fn embedded_wardrobe_loader(name: &str) -> Result<String, String> {
    let path = format!("data/wardrobe/{name}");
    xyz_server::static_files::embedded_file(&path)
        .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
        .ok_or_else(|| format!("造型台数据缺失：{path}"))
}

pub fn spawn_wardrobe_data(ctx: &Context, state: &AppState) {
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = WardrobeData::load_with(embedded_wardrobe_loader).map(Box::new);
        let _ = tx.send(AppEvent::WardrobeData(result));
        ctx.request_repaint();
    });
}

pub fn spawn_wardrobe_thumb_with(
    ctx: &Context,
    api: LocalApi,
    tx: std::sync::mpsc::Sender<AppEvent>,
    url: String,
) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = api
            .get_bytes(&url)
            .and_then(|bytes| xyz_media::decode_image(&bytes));
        let _ = tx.send(AppEvent::WardrobeThumb { key: url, result });
        ctx.request_repaint();
    });
}

/// 缩略图 LRU（供 UI 在借用 `state.wardrobe` 时调用）：命中直接取；未命中起后台任务。
#[allow(clippy::too_many_arguments)]
pub fn wardrobe_thumb_for(
    ctx: &Context,
    api: &LocalApi,
    tx: &std::sync::mpsc::Sender<AppEvent>,
    thumbs: &mut TextureCache,
    pending: &mut HashSet<String>,
    failed: &HashSet<String>,
    url: &str,
) -> Option<egui::TextureHandle> {
    if let Some(tex) = thumbs.get(url) {
        return Some(tex.clone());
    }
    if failed.contains(url) || pending.contains(url) {
        return None;
    }
    pending.insert(url.to_owned());
    spawn_wardrobe_thumb_with(ctx, api.clone(), tx.clone(), url.to_owned());
    None
}

pub fn spawn_wardrobe_image_service(ctx: &Context, state: &AppState, dir: String) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = (|| -> Result<String, String> {
            let value = api.get_json("/xyz/images/service")?;
            let ok = value
                .get("success")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let url = value
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if !ok || url.is_empty() {
                let error = value
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("图片管理服务未启动");
                return Err(error.to_owned());
            }
            let dir = dir.trim();
            if dir.is_empty() {
                Ok(url)
            } else {
                let sep = if url.contains('?') { '&' } else { '?' };
                Ok(format!(
                    "{url}{sep}dir={}",
                    xyz_core::anima_library::encode_uri_component(dir)
                ))
            }
        })();
        let _ = tx.send(AppEvent::WardrobeImageService(result));
        ctx.request_repaint();
    });
}

impl AppState {
    pub fn wardrobe_ready(&self) -> bool {
        self.wardrobe.ready()
    }

    pub fn tick_wardrobe(&mut self, ctx: &Context, _now: f64) {
        if self.active_tab != TabId::Wardrobe {
            return;
        }
        if !self.wardrobe.ready() && !self.wardrobe.data_loading {
            self.wardrobe.data_loading = true;
            spawn_wardrobe_data(ctx, self);
        }
        if self.wardrobe.overlays_dirty {
            self.wardrobe_sync_overlays();
        }
    }

    /// 把 `comfyui_wardrobe_outfits` / `outfitLibrary` 覆盖层灌进引擎数据。
    pub fn wardrobe_sync_overlays(&mut self) {
        let WardrobeState {
            data,
            outfits,
            ui,
            overlays_dirty,
            ..
        } = &mut self.wardrobe;
        let Some(data) = data.as_mut() else {
            return;
        };
        data.apply_outfit_overlay(&outfits.roles);
        let lib = &ui.outfit_library;
        data.apply_library_overlay(
            &lib.active,
            &lib.overrides.socks,
            &lib.overrides.shoes,
            lib.scene_override,
            &lib.pool,
        );
        *overlays_dirty = false;
    }

    pub fn handle_wardrobe_event(&mut self, ctx: &Context, event: AppEvent, now: f64) {
        match event {
            AppEvent::WardrobeData(result) => {
                self.wardrobe.data_loading = false;
                match result {
                    Ok(data) => {
                        let ids = |key: &str| -> HashSet<String> {
                            data.manifest
                                .get("counts")
                                .and_then(|c| c.get(key))
                                .and_then(Value::as_array)
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(Value::as_str)
                                        .map(|s| s.trim().to_owned())
                                        .filter(|s| !s.is_empty())
                                        .collect()
                                })
                                .unwrap_or_default()
                        };
                        self.wardrobe.scene_thumb_ids = ids("sceneThumbIds");
                        self.wardrobe.outfit_thumb_ids = ids("outfitThumbIds");
                        self.wardrobe.data = Some(*data);
                        self.wardrobe.data_error = None;
                        self.wardrobe.overlays_dirty = true;
                        self.wardrobe_sync_overlays();
                        match std::env::var("XYZ_SHOTS_WARDROBE_MODAL").as_deref() {
                            Ok("settings") => self.wardrobe.show_settings = true,
                            Ok("lora") => self.wardrobe.show_lora_manager = true,
                            Ok("dryskin") => self.wardrobe.show_dry = true,
                            Ok("gallery") => self.wardrobe.show_gallery = true,
                            Ok("lora-picker") => self.wardrobe.lora_picker_open = true,
                            Ok("outfit") => {
                                if let Some(c) = self
                                    .wardrobe
                                    .data
                                    .as_ref()
                                    .and_then(|d| d.merged_characters.first())
                                {
                                    self.wardrobe.outfit_dialog = Some(OutfitDialogState {
                                        role_tag: c.tag.clone(),
                                        role_name: if c.zh.is_empty() {
                                            c.name.clone()
                                        } else {
                                            c.zh.clone()
                                        },
                                        editing: None,
                                        is_new: false,
                                        tags_text: String::new(),
                                    });
                                }
                            }
                            _ => {}
                        }
                        if std::env::var("XYZ_SHOTS_WARDROBE_RUN").is_ok() {
                            self.wardrobe_run(ctx, None, now);
                        }
                    }
                    Err(err) => {
                        self.wardrobe.data_error = Some(err);
                    }
                }
            }
            AppEvent::WardrobeThumb { key, result } => {
                self.wardrobe.pending_thumbs.remove(&key);
                match result {
                    Ok(image) => {
                        self.wardrobe.thumbs.insert(ctx, &key, image);
                    }
                    Err(_) => {
                        self.wardrobe.failed_thumbs.insert(key);
                    }
                }
            }
            AppEvent::WardrobeImageService(result) => {
                self.wardrobe.image_service_pending = false;
                match result {
                    Ok(url) => xyz_platform::shell::open_url(&url),
                    Err(err) => {
                        self.push_toast(ToastKind::Error, "打开图片管理失败", err, now);
                    }
                }
            }
            _ => {}
        }
    }

    pub fn wardrobe_persist_state(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.wardrobe.ui) {
            self.persist(WARDROBE_STATE_KEY, value);
        }
    }

    pub fn wardrobe_persist_favorites(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.wardrobe.favorites) {
            self.persist(WARDROBE_FAVORITES_KEY, value);
        }
    }

    pub fn wardrobe_persist_presets(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.wardrobe.presets) {
            self.persist(WARDROBE_PRESETS_KEY, value);
        }
    }

    pub fn wardrobe_persist_outfits(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.wardrobe.outfits) {
            self.persist(WARDROBE_OUTFITS_KEY, value);
        }
        self.wardrobe.overlays_dirty = true;
    }

    pub fn wardrobe_persist_generation(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.wardrobe.generation) {
            self.persist(WARDROBE_GENERATION_KEY, value);
        }
    }

    /// 抽一次（`useWardrobe.run`）。
    pub fn wardrobe_run(&mut self, ctx: &Context, seed_override: Option<i64>, now: f64) -> bool {
        if self.wardrobe.data.is_none() {
            return false;
        }
        if self.wardrobe.overlays_dirty {
            self.wardrobe_sync_overlays();
        }
        let draw_seed = seed_override.unwrap_or(self.wardrobe.ui.seed);
        let draw_level = if self.wardrobe.ui.random_level {
            let index =
                (xyz_core::anima_library::random_seed() % WARDROBE_LEVELS.len() as i64) as usize;
            WARDROBE_LEVELS[index].to_owned()
        } else {
            self.wardrobe.ui.level.clone()
        };
        let ui = &self.wardrobe.ui;
        let enabled_sections: Vec<String> = WARDROBE_SECTION_IDS
            .iter()
            .filter(|id| !ui.disabled_sections.iter().any(|d| d == *id))
            .map(|s| (*s).to_owned())
            .collect();
        let input = DrawInput {
            level: Some(draw_level),
            seed: Some(draw_seed),
            base_prob: Some(ui.base_prob),
            weights: Some(serde_json::to_value(&ui.weights).unwrap_or(Value::Null)),
            enabled_sections: Some(enabled_sections),
            locks: Some(ui.locks.clone()),
            tag_cap: Some(Value::String(ui.tag_cap.clone())),
            forced: Some(ui.forced.clone()),
            force_role: Some(ui.force_role.clone()),
            extra_body: Some(ui.extra_body.clone()),
            max_retry: None,
            appearance_follow: Some(ui.appearance_follow),
            selected_roles: Some(json!(ui.selected_roles)),
            big_breasts: None,
            breast_size: Some(ui.breast_size.clone()),
            role_works: Some(json!(ui.role_works)),
            outfit_style: Some(ui.outfit_style.clone()),
            role_fav_only: Some(ui.role_fav_only),
            hair_follow: Some(ui.hair_follow),
            hair_picks: Some(ui.hair_picks.clone()),
            role_pick: Some(ui.role_pick),
            scene_pick: Some(ui.scene_pick),
            duo_role_fill: Some(ui.duo_role_fill),
            dry_skin_filter: Some(ui.dry_skin.enabled),
            dry_skin_groups: Some(ui.dry_skin.groups.join(",")),
            dry_skin_tags: Some(ui.dry_skin.only_tags.clone()),
            pick_pool_mode: Some(if ui.pick_pool.enabled {
                ui.pick_pool.mode.clone()
            } else {
                String::new()
            }),
            pick_pool_ids: Some(if ui.pick_pool.enabled {
                ui.pick_pool.ids.join(",")
            } else {
                String::new()
            }),
            favorites: Some(self.wardrobe.favorites.characters.clone()),
        };
        let Some(data) = self.wardrobe.data.as_ref() else {
            return false;
        };
        let result = draw(data, &input);
        let slots = split_wardrobe_to_workbench(&state_pairs(&result.state), &result.tags);
        let slots_value = serde_json::to_value(&slots).unwrap_or(Value::Null);
        let last = WardrobeLastResult {
            text: result.text.clone(),
            level_num: result.level_num,
            cap: result.cap as i64,
            seed: draw_seed,
            tag_count: count_tags(&result.text) as i64,
            drawn: result.report.drawn.clone(),
            dropped: result.dropped.clone(),
            repaired: result.report.repaired.clone(),
            notes: result.notes.iter().take(20).cloned().collect(),
            slots: Some(slots_value),
            at: now_ms(),
        };
        let lib_last = result
            .state
            .get("_lib_pick")
            .and_then(|v| v.get("item"))
            .and_then(|v| v.get("id"))
            .and_then(Value::as_str)
            .map(|s| s.trim().to_lowercase())
            .unwrap_or_default();
        let tag_count = count_tags(&result.text);
        let level_label = result.level_label.clone();
        self.wardrobe.draft = result.text.clone();
        self.wardrobe.ui.last_result = Some(last);
        if !lib_last.is_empty() {
            self.wardrobe.ui.outfit_library.last = lib_last;
        }
        self.wardrobe.result = Some(result);
        self.wardrobe_persist_state();
        self.push_toast(
            ToastKind::Success,
            "造型台已抽取",
            format!("{tag_count} 个标签 · {level_label}"),
            now,
        );
        let _ = ctx;
        true
    }

    pub fn wardrobe_toggle_role(&mut self, trigger: &str) {
        let roles = &mut self.wardrobe.ui.selected_roles;
        if let Some(index) = roles.iter().position(|t| t == trigger) {
            roles.remove(index);
        } else {
            roles.push(trigger.to_owned());
            roles.truncate(8);
        }
        self.wardrobe_persist_state();
    }

    pub fn wardrobe_toggle_favorite_character(&mut self, tag: &str) {
        let list = &mut self.wardrobe.favorites.characters;
        if let Some(index) = list.iter().position(|t| t == tag) {
            list.remove(index);
        } else {
            list.insert(0, tag.to_owned());
            list.truncate(2000);
        }
        self.wardrobe_persist_favorites();
    }

    pub fn wardrobe_toggle_favorite_scene(&mut self, id: &str) {
        let list = &mut self.wardrobe.favorites.scenes;
        if let Some(index) = list.iter().position(|t| t == id) {
            list.remove(index);
        } else {
            list.insert(0, id.to_owned());
            list.truncate(2000);
        }
        self.wardrobe_persist_favorites();
    }

    pub fn wardrobe_toggle_favorite_work(&mut self, slug: &str) {
        let list = &mut self.wardrobe.favorites.works;
        if let Some(index) = list.iter().position(|t| t == slug) {
            list.remove(index);
        } else {
            list.insert(0, slug.to_owned());
            list.truncate(200);
        }
        self.wardrobe_persist_favorites();
    }

    /// 场景套用（`useWardrobe.applyScene`）。
    pub fn wardrobe_apply_scene(&mut self, scene_id: &str, now: f64) {
        let Some(data) = self.wardrobe.data.as_ref() else {
            return;
        };
        let Some(scene) = data.scene(scene_id).cloned() else {
            return;
        };
        let mut ids: Vec<String> = data.pools.canon.keys().cloned().collect();
        for s in scene_list(data) {
            ids.push(s.id.clone());
        }
        let mut options: BTreeMap<String, f64> = BTreeMap::new();
        for id in &ids {
            options.insert(id.clone(), 0.0);
        }
        options.insert(scene.id.clone(), 3.0);
        let ui = &mut self.wardrobe.ui;
        let current_num = level_num_of(&ui.level);
        if ui.ui.auto_level && scene.level > current_num {
            ui.level = level_key_for(scene.level).to_owned();
        }
        if scene.no_role && !ui.locks.iter().any(|k| k == "role") {
            ui.locks.push("role".to_owned());
        }
        ui.pick_pool.enabled = false;
        ui.near_base = None;
        ui.disabled_sections.retain(|id| id != "canon");
        let canon_section = ui.weights.sections.get("canon").copied().unwrap_or(0.0);
        ui.weights.sections.insert(
            "canon".to_owned(),
            if canon_section == 0.0 {
                1.0
            } else {
                canon_section
            },
        );
        ui.weights.fields.insert("n_canon".to_owned(), 3.0);
        ui.weights.options.insert("n_canon".to_owned(), options);
        self.wardrobe_persist_state();
        let message = if scene.level > 0 {
            format!("{} · L{}", scene.zh, scene.level)
        } else {
            scene.zh.clone()
        };
        self.push_toast(ToastKind::Info, "已套用场景", message, now);
    }

    pub fn wardrobe_clear_scene(&mut self, now: f64) {
        let ui = &mut self.wardrobe.ui;
        ui.weights.fields.remove("n_canon");
        ui.weights.options.remove("n_canon");
        ui.near_base = None;
        self.wardrobe_persist_state();
        self.push_toast(ToastKind::Info, "已清除场景", "n_canon 权重已恢复默认", now);
    }

    /// 特写套用（`useWardrobe.applyNearScene`）：先快照原权重，再按 `nearSlimProfile` 收紧取景。
    pub fn wardrobe_apply_near_scene(&mut self, scene_id: &str, now: f64) {
        let Some(data) = self.wardrobe.data.as_ref() else {
            return;
        };
        let Some(scene) = data.scene(scene_id).cloned() else {
            return;
        };
        let profile = near_slim_profile(data, Some(&scene));
        let mut ids: Vec<String> = data.pools.canon.keys().cloned().collect();
        for s in scene_list(data) {
            ids.push(s.id.clone());
        }
        let ui = &mut self.wardrobe.ui;
        let start_weights = ui
            .near_base
            .as_ref()
            .map(|b| b.weights.clone())
            .unwrap_or_else(|| ui.weights.clone());
        let start_disabled = ui
            .near_base
            .as_ref()
            .map(|b| b.disabled_sections.clone())
            .unwrap_or_else(|| ui.disabled_sections.clone());
        let start_locks = ui
            .near_base
            .as_ref()
            .map(|b| b.locks.clone())
            .unwrap_or_else(|| ui.locks.clone());
        let start_level = ui.level.clone();
        let start_selected = ui.selected_roles.clone();
        let start_force = ui.force_role.clone();
        let start_auto = ui.ui.auto_level;
        let near_base = WardrobeNearBase {
            scene_id: scene.id.clone(),
            weights: start_weights.clone(),
            disabled_sections: start_disabled.clone(),
            locks: start_locks.clone(),
        };
        let mut slimmed = slim_weights_for_near(data, &start_weights, Some(&scene));
        let mut scene_opts: BTreeMap<String, f64> = BTreeMap::new();
        for id in &ids {
            scene_opts.insert(id.clone(), if *id == scene.id { 3.0 } else { 0.0 });
        }
        slimmed.fields.insert("n_canon".to_owned(), 3.0);
        slimmed.options.insert("n_canon".to_owned(), scene_opts);
        let current_num = level_num_of(&start_level);
        let next_level = if start_auto && scene.level > current_num {
            level_key_for(scene.level).to_owned()
        } else {
            start_level
        };
        let drop_role = profile.as_ref().map(|p| p.drop_role).unwrap_or(false);
        let mut locks = start_locks;
        if drop_role && !locks.iter().any(|k| k == "role") {
            locks.push("role".to_owned());
        }
        ui.level = next_level;
        ui.weights = slimmed;
        ui.locks = locks;
        ui.disabled_sections = start_disabled
            .into_iter()
            .filter(|id| id != "canon")
            .collect();
        if drop_role {
            ui.selected_roles.clear();
            ui.force_role.clear();
        } else {
            ui.selected_roles = start_selected;
            ui.force_role = start_force;
        }
        ui.near_base = Some(near_base);
        self.wardrobe_persist_state();
        let lock = scene.count_lock.clone();
        let lower = lock.to_lowercase();
        let duo_like = lower.contains("2girls") || lower.contains("multiple girls");
        let duo_tip = if duo_like {
            " · 双女人数，只选 1 位角色时引擎会自动补一位（同作品优先）"
        } else {
            ""
        };
        let (sections, fields) = profile
            .as_ref()
            .map(|p| (p.sections.len(), p.fields.len()))
            .unwrap_or((0, 0));
        self.push_toast(
            ToastKind::Info,
            "已套用特写并收紧取景",
            format!(
                "{} · 关 {sections} 段 / 清 {fields} 个字段{duo_tip}",
                scene.zh
            ),
            now,
        );
    }

    pub fn wardrobe_restore_near(&mut self, now: f64) {
        let ui = &mut self.wardrobe.ui;
        let Some(base) = ui.near_base.take() else {
            return;
        };
        ui.weights = base.weights;
        ui.disabled_sections = base.disabled_sections;
        ui.locks = base.locks;
        self.wardrobe_persist_state();
        self.push_toast(
            ToastKind::Info,
            "已还原特写前的权重",
            "段 / 字段 / 人数 / 锁定全部回到套用前",
            now,
        );
    }

    pub fn wardrobe_save_outfit(
        &mut self,
        role_tag: &str,
        item: OutfitSet,
        is_new: bool,
        now: f64,
    ) {
        let store = &mut self.wardrobe.outfits;
        let rec = store
            .roles
            .get(role_tag)
            .cloned()
            .or_else(|| {
                self.wardrobe
                    .data
                    .as_ref()
                    .and_then(|d| d.outfit_index.get(role_tag).cloned())
            })
            .unwrap_or_default();
        let mut list = rec.list.clone();
        let mut saved = item;
        if is_new {
            let used: HashSet<String> = list.iter().map(|row| row.id.clone()).collect();
            let stem = if saved.id.trim().is_empty() {
                "default".to_owned()
            } else {
                saved.id.trim().to_owned()
            };
            let mut id = stem.clone();
            let mut n = 2;
            while used.contains(&id) {
                id = format!("{stem}_{n}");
                n += 1;
            }
            saved.id = id;
            list.push(saved.clone());
        } else if let Some(index) = list.iter().position(|row| row.id == saved.id) {
            list[index] = saved.clone();
        } else {
            list.push(saved.clone());
        }
        store.roles.insert(
            role_tag.to_owned(),
            OutfitRecord {
                enabled: rec.enabled,
                list,
            },
        );
        self.wardrobe_persist_outfits();
        let title = if is_new {
            "服装预设已新增"
        } else {
            "服装预设已更新"
        };
        let label = if saved.zh.is_empty() {
            saved.id.clone()
        } else {
            saved.zh.clone()
        };
        self.push_toast(ToastKind::Success, title, label, now);
    }

    pub fn wardrobe_remove_outfit(&mut self, role_tag: &str, id: &str, now: f64) {
        let base = self
            .wardrobe
            .data
            .as_ref()
            .and_then(|d| d.outfit_index.get(role_tag).cloned())
            .unwrap_or_default();
        let store = &mut self.wardrobe.outfits;
        let rec = store.roles.get(role_tag).cloned().unwrap_or(base);
        let list: Vec<OutfitSet> = rec.list.into_iter().filter(|row| row.id != id).collect();
        let mut enabled = rec.enabled;
        if list.is_empty() || enabled == id {
            enabled.clear();
        }
        store
            .roles
            .insert(role_tag.to_owned(), OutfitRecord { enabled, list });
        self.wardrobe_persist_outfits();
        self.push_toast(ToastKind::Info, "服装预设已删除", id, now);
    }

    pub fn wardrobe_toggle_outfit(&mut self, role_tag: &str, id: &str, now: f64) {
        let base = self
            .wardrobe
            .data
            .as_ref()
            .and_then(|d| d.outfit_index.get(role_tag).cloned())
            .unwrap_or_default();
        let store = &mut self.wardrobe.outfits;
        let rec = store.roles.get(role_tag).cloned().unwrap_or(base);
        let mut next = rec.clone();
        if id.is_empty() {
            next.enabled.clear();
        } else {
            next.enabled = id.to_owned();
        }
        store.roles.insert(role_tag.to_owned(), next);
        self.wardrobe_persist_outfits();
        if !id.is_empty() {
            let want = rec
                .list
                .iter()
                .find(|row| row.id == id)
                .and_then(|row| row.level)
                .unwrap_or(0)
                .clamp(0, 4);
            if want > 0 && self.wardrobe.ui.ui.auto_level {
                let cur = level_num_of(&self.wardrobe.ui.level);
                if want > cur {
                    self.wardrobe.ui.level = level_key_for(want).to_owned();
                    self.wardrobe_persist_state();
                }
            }
        }
        self.push_toast(
            ToastKind::Info,
            if id.is_empty() {
                "已取消启用"
            } else {
                "已启用服装预设"
            },
            "随机抽到的衣服不会再出现",
            now,
        );
    }

    pub fn wardrobe_toggle_library_active(&mut self, id: &str) {
        let lib = &mut self.wardrobe.ui.outfit_library;
        lib.active = if lib.active == id {
            String::new()
        } else {
            id.to_owned()
        };
        self.wardrobe.overlays_dirty = true;
        self.wardrobe_persist_state();
    }

    pub fn wardrobe_set_library_override(&mut self, field: &str, value: &str) {
        let lib = &mut self.wardrobe.ui.outfit_library;
        match field {
            "socks" => lib.overrides.socks = value.to_owned(),
            "shoes" => lib.overrides.shoes = value.to_owned(),
            _ => {}
        }
        self.wardrobe.overlays_dirty = true;
        self.wardrobe_persist_state();
    }

    pub fn wardrobe_set_library_scene_override(&mut self, value: bool) {
        self.wardrobe.ui.outfit_library.scene_override = value;
        self.wardrobe.overlays_dirty = true;
        self.wardrobe_persist_state();
    }

    pub fn wardrobe_set_library_pool(
        &mut self,
        patch: impl FnOnce(&mut xyz_core::wardrobe::outfit_library::OutfitPoolState),
    ) {
        patch(&mut self.wardrobe.ui.outfit_library.pool);
        self.wardrobe.overlays_dirty = true;
        self.wardrobe_persist_state();
    }

    pub fn wardrobe_set_outfit_thumbs_visible(&mut self, value: bool) {
        self.wardrobe.ui.ui.show_outfit_thumbs = value;
        self.wardrobe_persist_state();
    }

    pub fn wardrobe_set_dry_skin(&mut self, patch: impl FnOnce(&mut WardrobeDrySkinState)) {
        patch(&mut self.wardrobe.ui.dry_skin);
        self.wardrobe_persist_state();
    }

    pub fn wardrobe_set_duo_role_fill(&mut self, value: bool) {
        self.wardrobe.ui.duo_role_fill = value;
        self.wardrobe_persist_state();
    }

    pub fn wardrobe_set_pick_pool_mode(&mut self, mode: &str) {
        let pool = &mut self.wardrobe.ui.pick_pool;
        let same = pool.mode == mode;
        pool.enabled = !mode.is_empty();
        pool.mode = mode.to_owned();
        if !same {
            pool.ids.clear();
        }
        self.wardrobe_persist_state();
    }

    pub fn wardrobe_toggle_pick_pool_id(&mut self, id: &str) {
        let pool = &mut self.wardrobe.ui.pick_pool;
        if let Some(index) = pool.ids.iter().position(|x| x == id) {
            pool.ids.remove(index);
        } else {
            pool.ids.push(id.to_owned());
        }
        self.wardrobe_persist_state();
    }

    pub fn wardrobe_clear_pick_pool(&mut self) {
        self.wardrobe.ui.pick_pool.ids.clear();
        self.wardrobe_persist_state();
    }

    pub fn wardrobe_save_preset(&mut self, name: &str, now: f64) {
        let ui = &self.wardrobe.ui;
        let id = format!(
            "p_{:x}_{:x}",
            now_ms(),
            (xyz_core::anima_library::random_seed() as u64) & 0xffff
        );
        let preset = WardrobePreset {
            id: id.clone(),
            name: {
                let trimmed = name.trim();
                if trimmed.is_empty() {
                    "未命名预设".to_owned()
                } else {
                    trimmed.chars().take(60).collect()
                }
            },
            created_at: now_ms(),
            level: ui.level.clone(),
            weights: ui.weights.clone(),
            locks: ui.locks.clone(),
            disabled_sections: ui.disabled_sections.clone(),
            selected_roles: ui.selected_roles.clone(),
            outfit_style: ui.outfit_style.clone(),
            extra_body: ui.extra_body.clone(),
            tag_cap: Some(ui.tag_cap.clone()),
            base_prob: Some(ui.base_prob),
            force_role: Some(ui.force_role.clone()),
            role_works: Some(ui.role_works.clone()),
            breast_size: Some(ui.breast_size.clone()),
            appearance_follow: Some(ui.appearance_follow),
            hair_follow: Some(ui.hair_follow),
            role_fav_only: Some(ui.role_fav_only),
            role_pick: Some(ui.role_pick),
            scene_pick: Some(ui.scene_pick),
            duo_role_fill: Some(ui.duo_role_fill),
            hair_picks: Some(ui.hair_picks.clone()),
            dry_skin: Some(ui.dry_skin.clone()),
            pick_pool: Some(ui.pick_pool.clone()),
        };
        let label = preset.name.clone();
        self.wardrobe.presets.items.insert(id, preset);
        self.wardrobe_persist_presets();
        self.push_toast(ToastKind::Success, "预设已保存", label, now);
    }

    pub fn wardrobe_load_preset(&mut self, id: &str, now: f64) {
        let Some(preset) = self.wardrobe.presets.items.get(id).cloned() else {
            return;
        };
        let ui = &mut self.wardrobe.ui;
        ui.level = preset.level.clone();
        ui.random_level = false;
        ui.weights = preset.weights.clone();
        ui.locks = preset.locks.clone();
        ui.disabled_sections = preset.disabled_sections.clone();
        ui.selected_roles = preset.selected_roles.clone();
        ui.outfit_style = preset.outfit_style.clone();
        ui.extra_body = preset.extra_body.clone();
        if let Some(v) = &preset.tag_cap {
            ui.tag_cap = v.clone();
        }
        if let Some(v) = preset.base_prob {
            ui.base_prob = v;
        }
        if let Some(v) = &preset.force_role {
            ui.force_role = v.clone();
        }
        if let Some(v) = &preset.role_works {
            ui.role_works = v.clone();
        }
        if let Some(v) = &preset.breast_size {
            ui.breast_size = v.clone();
        }
        if let Some(v) = preset.appearance_follow {
            ui.appearance_follow = v;
        }
        if let Some(v) = preset.hair_follow {
            ui.hair_follow = v;
        }
        if let Some(v) = preset.role_fav_only {
            ui.role_fav_only = v;
        }
        if let Some(v) = preset.role_pick {
            ui.role_pick = v;
        }
        if let Some(v) = preset.scene_pick {
            ui.scene_pick = v;
        }
        if let Some(v) = preset.duo_role_fill {
            ui.duo_role_fill = v;
        }
        if let Some(v) = &preset.hair_picks {
            for (key, value) in v {
                ui.hair_picks.insert(key.clone(), value.clone());
            }
        }
        if let Some(v) = &preset.dry_skin {
            ui.dry_skin = v.clone();
        }
        if let Some(v) = &preset.pick_pool {
            ui.pick_pool = v.clone();
        }
        self.wardrobe_persist_state();
        self.push_toast(ToastKind::Info, "预设已套用", preset.name, now);
    }

    pub fn wardrobe_delete_preset(&mut self, id: &str) {
        self.wardrobe.presets.items.remove(id);
        self.wardrobe_persist_presets();
    }

    /// 结果区「追加 / 替换」写入 Anima 正向提示词（与词库同一路径）。
    pub fn wardrobe_apply(&mut self, text: &str, replace: bool, now: f64) {
        let clean = text.trim();
        if clean.is_empty() {
            return;
        }
        if replace {
            self.anima_tab
                .params
                .base
                .replace_positive(clean.to_owned());
        } else {
            let current = self.anima_tab.params.base.positive_edit_text();
            if let Some(next) = xyz_core::tagging::append_prompt_text(&current, clean, true) {
                self.anima_tab.params.base.set_positive_edit_text(next);
            }
        }
        self.persist_anima_params();
        self.push_toast(
            ToastKind::Success,
            if replace {
                "已覆盖 Anima 提示词"
            } else {
                "已追加到 Anima 提示词"
            },
            format!("{} 字符 · 造型台", clean.chars().count()),
            now,
        );
    }

    pub fn wardrobe_apply_confirm(&mut self, text: &str, replace: bool, now: f64) {
        if replace {
            let current_len = self.anima_tab.params.base.positive_prompt.chars().count();
            let next_len = text.trim().chars().count();
            self.wardrobe.confirm = Some(WardrobeConfirm::OverwritePrompt {
                message: format!(
                    "当前正向提示词 {current_len} 字符将被替换为造型台结果（{next_len} 字符）。"
                ),
                text: text.to_owned(),
            });
        } else {
            self.wardrobe_apply(text, false, now);
        }
    }

    /// 结果区「工作台」：拆好的分区送进公共工作台（内容五区 replace、extra 追加、画师保留）。
    pub fn wardrobe_to_workbench(&mut self, ctx: &Context, now: f64) {
        let split = self
            .wardrobe
            .ui
            .last_result
            .as_ref()
            .and_then(|r| r.slots.as_ref())
            .and_then(WorkbenchSplit::from_json)
            .filter(|split| !split.is_empty())
            .or_else(|| {
                let result = self.wardrobe.result.as_ref()?;
                Some(split_wardrobe_to_workbench(
                    &state_pairs(&result.state),
                    &result.tags,
                ))
            });
        let Some(split) = split else {
            return;
        };
        let occupied = [
            xyz_core::anima_library::ComposerSlot::Quality,
            xyz_core::anima_library::ComposerSlot::Character,
            xyz_core::anima_library::ComposerSlot::Clothing,
            xyz_core::anima_library::ComposerSlot::Background,
            xyz_core::anima_library::ComposerSlot::Pose,
        ]
        .iter()
        .any(|slot| !self.workbench.values.get(*slot).trim().is_empty());
        if occupied {
            self.wardrobe.confirm = Some(WardrobeConfirm::SendToWorkbench { split });
            return;
        }
        self.wardrobe_send_to_workbench(ctx, &split, now);
    }

    pub fn wardrobe_send_to_workbench(&mut self, ctx: &Context, split: &WorkbenchSplit, now: f64) {
        self.workbench.values = apply_wardrobe_split_to_values(&self.workbench.values, split);
        self.persist_workbench();
        self.switch_tab(ctx, TabId::Workbench);
        self.push_toast(
            ToastKind::Success,
            "已送入公共工作台",
            "内容分区已更新，画师保留；可继续加画师后写入提示词",
            now,
        );
    }

    pub fn wardrobe_open_image_manager(&mut self, ctx: &Context) {
        if self.wardrobe.image_service_pending {
            return;
        }
        self.wardrobe.image_service_pending = true;
        spawn_wardrobe_image_service(ctx, self, WARDROBE_OUTPUT_ROOT.to_owned());
    }

    fn wardrobe_ensure_model(&mut self, now: f64) -> bool {
        if !self
            .wardrobe
            .generation
            .params
            .model_stack
            .unet_name
            .is_empty()
        {
            return true;
        }
        self.push_toast(
            ToastKind::Error,
            "未选择 UNet 模型",
            "请先在「生图设置」里选择模型",
            now,
        );
        self.wardrobe.show_settings = true;
        false
    }

    fn wardrobe_submit(&mut self, ctx: &Context, prompt: &str) {
        let mut params = build_wardrobe_generation_params(&self.wardrobe.generation, prompt);
        crate::screens::anima::normalize_model_stack(
            &mut params.model_stack,
            &self.default_tab.options,
        );
        if !self.default_tab.options.resolution_selector_available {
            params.base.clear_resolution_keep_size();
        }
        let workflow = xyz_core::workflow::build_anima_prompt(
            &params,
            &BTreeMap::new(),
            self.default_tab.options.anima_caps,
        );
        let preview = xyz_core::anima::anima_preview(&params);
        let meta = crate::generation::JobMeta {
            label: "造型台生图".to_owned(),
            width: preview.width as i64,
            height: preview.height as i64,
            steps: params.base.steps,
            seed: xyz_core::workflow::resolve_seed(params.base.seed, params.base.randomize_seed),
        };
        self.progress = ProgressState {
            running: true,
            value: 0.0,
            max: 1.0,
            node: None,
            label: "已进入队列".to_owned(),
            prompt_id: None,
            batch: None,
        };
        self.preview = None;
        crate::generation::spawn_generation(
            &self.runtime,
            self.api.base().to_owned(),
            workflow,
            meta,
            self.tx.clone(),
            ctx.clone(),
        );
    }

    /// 一键生图（`WardrobePanel.handleGenerate`）。
    pub fn wardrobe_generate(&mut self, ctx: &Context, now: f64) {
        if self.wardrobe.generating || self.wardrobe.loop_running {
            return;
        }
        if !self.wardrobe_ensure_model(now) {
            return;
        }
        let prompt = build_wardrobe_prompt(
            &self.wardrobe.generation,
            &self.wardrobe.draft,
            self.wardrobe.ui.quality_prefix,
        );
        if prompt.is_empty() {
            return;
        }
        self.wardrobe.generating = true;
        self.wardrobe_submit(ctx, &prompt);
    }

    /// 连续生图（`WardrobePanel.runContinuous`）：每轮重新抽词并生成一张。
    pub fn wardrobe_run_continuous(&mut self, ctx: &Context, now: f64) {
        if self.wardrobe.loop_running {
            self.wardrobe.loop_stop = true;
            let api = self.api.clone();
            spawn_task(ctx, &self.tx, move || {
                let _ = api.post_json("/comfy/api/interrupt", &json!({}));
                AppEvent::Toast(
                    ToastKind::Info,
                    "已请求停止连续生图".to_owned(),
                    String::new(),
                )
            });
            return;
        }
        if self.wardrobe.generating {
            return;
        }
        if !self.wardrobe_ensure_model(now) {
            return;
        }
        let total = self.wardrobe.generation.continuous_count.max(1) as usize;
        self.wardrobe.loop_stop = false;
        self.wardrobe.loop_running = true;
        self.wardrobe.loop_done = 0;
        self.wardrobe.loop_total = total;
        self.wardrobe_loop_next(ctx, now);
    }

    fn wardrobe_loop_next(&mut self, ctx: &Context, now: f64) {
        if self.wardrobe.loop_stop || self.wardrobe.loop_done >= self.wardrobe.loop_total {
            self.wardrobe.loop_running = false;
            self.wardrobe.loop_stop = false;
            self.wardrobe.generating = false;
            return;
        }
        let seed = xyz_core::anima_library::random_seed();
        if !self.wardrobe_run(ctx, Some(seed), now) {
            self.wardrobe.loop_running = false;
            self.wardrobe.loop_stop = false;
            return;
        }
        let prompt = build_wardrobe_prompt(
            &self.wardrobe.generation,
            &self.wardrobe.draft,
            self.wardrobe.ui.quality_prefix,
        );
        if prompt.is_empty() {
            self.wardrobe.loop_running = false;
            self.wardrobe.loop_stop = false;
            return;
        }
        self.wardrobe.generating = true;
        self.wardrobe_submit(ctx, &prompt);
    }

    /// 造型台生图事件（一键 / 连抽）。返回是否已处理。
    pub fn handle_wardrobe_gen_event(&mut self, ctx: &Context, event: GenEvent, now: f64) -> bool {
        if !(self.wardrobe.generating || self.wardrobe.loop_running) {
            return false;
        }
        match event {
            GenEvent::Submitted { prompt_id } => {
                self.progress.prompt_id = Some(prompt_id);
                self.progress.running = true;
                self.progress.label = "已进入队列".to_owned();
            }
            GenEvent::Progress {
                prompt_id,
                node,
                value,
                max,
                label,
            } => {
                self.progress.prompt_id = Some(prompt_id);
                self.progress.node = node;
                self.progress.value = value;
                self.progress.max = max;
                self.progress.label = label;
                self.progress.running = true;
            }
            GenEvent::Preview { image, .. } => {
                self.preview =
                    Some(ctx.load_texture("gen-preview", image, egui::TextureOptions::LINEAR));
            }
            GenEvent::Completed { result } => {
                if !result.images.is_empty() {
                    let mut images = result.images.clone();
                    images.extend(self.wardrobe.generated_images.clone());
                    images.truncate(24);
                    self.wardrobe.generated_images = images;
                }
                self.results.insert(0, result);
                self.progress.running = false;
                self.progress.value = 1.0;
                self.progress.max = 1.0;
                self.progress.label = "完成".to_owned();
                self.progress.node = None;
                self.preview = None;
                if self.modals.notifier.sound {
                    xyz_platform::shell::beep();
                }
                self.push_toast(ToastKind::Success, "生成完成", "", now);
                if self.wardrobe.loop_running && !self.wardrobe.loop_stop {
                    self.wardrobe.loop_done += 1;
                    if self.wardrobe.loop_done < self.wardrobe.loop_total {
                        self.wardrobe.generating = false;
                        self.wardrobe_loop_next(ctx, now);
                    } else {
                        self.wardrobe.loop_running = false;
                        self.wardrobe.loop_stop = false;
                        self.wardrobe.generating = false;
                    }
                } else {
                    self.wardrobe.generating = false;
                    self.wardrobe.loop_running = false;
                    self.wardrobe.loop_stop = false;
                }
            }
            GenEvent::Interrupted => {
                self.wardrobe.generating = false;
                self.wardrobe.loop_running = false;
                self.wardrobe.loop_stop = false;
                self.progress.running = false;
                self.progress.label = "已中断".to_owned();
                self.progress.value = 0.0;
                self.preview = None;
            }
            GenEvent::Failed(err) => {
                self.wardrobe.generating = false;
                self.wardrobe.loop_running = false;
                self.wardrobe.loop_stop = false;
                self.progress.running = false;
                self.progress.label = "失败".to_owned();
                self.preview = None;
                self.push_toast(ToastKind::Error, "生成失败", err, now);
            }
        }
        true
    }
}

pub fn show_header(ui: &mut egui::Ui, cx: &mut UiCtx, state: &mut AppState) {
    panel::show_header(ui, cx, state);
}

pub fn show_body(ui: &mut egui::Ui, cx: &mut UiCtx, state: &mut AppState) {
    panel::show_body(ui, cx, state);
}

/// 供 `AppState::apply_ui_state` 调用：读入五个持久化键。
pub fn load_persisted(state: &mut AppState, data: &serde_json::Map<String, Value>) {
    if let Some(value) = data.get(WARDROBE_STATE_KEY) {
        state.wardrobe.ui = normalize_wardrobe_state(Some(value));
    }
    if let Some(value) = data.get(WARDROBE_FAVORITES_KEY) {
        state.wardrobe.favorites = normalize_favorites(Some(value));
    }
    if let Some(value) = data.get(WARDROBE_PRESETS_KEY) {
        state.wardrobe.presets = normalize_presets(Some(value));
    }
    if let Some(value) = data.get(WARDROBE_OUTFITS_KEY) {
        state.wardrobe.outfits = normalize_outfits(Some(value));
    }
    let generation_defaults = default_wardrobe_generation(&state.anima_tab.params);
    state.wardrobe.generation = match data.get(WARDROBE_GENERATION_KEY) {
        Some(value) => normalize_wardrobe_generation_with(Some(value), &generation_defaults),
        None => generation_defaults,
    };
    state.wardrobe.char_limit = state.wardrobe.ui.ui.char_page_size.max(1) as usize;
    state.wardrobe.overlays_dirty = true;
}

#[allow(dead_code)]
pub fn library_state(data: &WardrobeData) -> LibraryState {
    LibraryState::from_data(data)
}

#[allow(dead_code)]
pub fn wardrobe_icon() -> &'static str {
    "Shirt"
}

#[allow(dead_code)]
fn _keep_icon_cache(_: &mut IconCache) {}
