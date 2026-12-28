//! S2.15 Anima 词库页签（对齐 `AnimaLibraryPanel.tsx` + `AnimaGallery.tsx` + `AnimaComposer.tsx`
//! + `AnimaGachaPanel.tsx` + `AnimaDanbooruPanel.tsx` + `AnimaArtistPicker.tsx`）。
//!
//! 四个视图：画廊 / 拼接台 / 抽卡 / Danbooru；持久化键 `comfyui_anima_gallery`、
//! `comfyui_anima_favorites`、`comfyui_anima_composer`、`comfyui_anima_gacha`、
//! `comfyui_anima_danbooru`。词库数据按需从内嵌 dist 读取（`/data/anima/*.json`），
//! 离开页签时释放，画廊只为当前页物化卡片（4 万条画师不建全量索引）。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use egui::{
    Align, Align2, Color32, Context, CursorIcon, Id, Layout, Rect, Sense, Stroke, Ui, Vec2,
};
use serde_json::Value;
use xyz_core::anima_library::{
    append_tokens_to_slot, build_composer_preview, build_posts_url, compose_anima_prompt,
    filter_indices, merge_composer_slots, parse_artists, parse_characters, parse_costumes,
    parse_danbooru_attire, parse_manifest, parse_official, parse_posts, pick_one, pick_snapshot,
    proxied_danbooru_image_url, random_seed, sort_indices, split_section_tokens, to_apply_text,
    toggle_block_tags, unique_facet_values, unique_values, AnimaArtist, AnimaCharacter,
    AnimaCharacterDetail, AnimaClothingSource, AnimaComposerResult, AnimaComposerState,
    AnimaComposerValues, AnimaCostumeItem, AnimaDanbooruAttire, AnimaDataKind, AnimaFavoritesState,
    AnimaGachaOptions, AnimaGachaState, AnimaGalleryItem, AnimaGallerySort, AnimaGalleryState,
    AnimaLibrarySection, AnimaLibraryView, AnimaManifest, AnimaOfficialCharacter, ComposerSlot,
    DanbooruRating, DanbooruSettings, DanbooruSize, DanbooruSnapshot, DanbooruState,
    DanbooruTagGroup, GachaData, GalleryFacetField, GalleryFilter, GallerySource,
    GalleryValueField, Rng, DEFAULT_BLOCKED_TAGS, RECOMMENDED_BLOCK_PRESETS,
};
use xyz_core::tagging::append_prompt_text;
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, checkbox, divider, ellipsize, modal, modal_actions, muted_label,
    number_input, pill, rounded_image, rounded_rect, segmented_pills, select, text_area,
    text_input, text_width, ButtonKind, ButtonSize, UiCtx,
};

use crate::api::LocalApi;
use crate::state::{AppEvent, AppState};
use crate::tabs::TabId;

pub const ANIMA_GALLERY_KEY: &str = "comfyui_anima_gallery";
pub const ANIMA_FAVORITES_KEY: &str = "comfyui_anima_favorites";
pub const ANIMA_COMPOSER_KEY: &str = "comfyui_anima_composer";
pub const ANIMA_GACHA_KEY: &str = "comfyui_anima_gacha";
pub const ANIMA_DANBOORU_KEY: &str = "comfyui_anima_danbooru";
pub const WORKBENCH_KEY: &str = "comfyui_workbench";

/* ------------------------------------------------------------------ *
 * 数据加载
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone)]
pub enum AnimaDataPayload {
    Artists(Arc<Vec<AnimaArtist>>),
    Characters(Arc<Vec<AnimaCharacter>>),
    Official(Arc<HashMap<String, AnimaOfficialCharacter>>),
    Clothing(Arc<Vec<AnimaCostumeItem>>),
    Backgrounds(Arc<Vec<AnimaCostumeItem>>),
    Poses(Arc<Vec<AnimaCostumeItem>>),
    DanbooruAttire(Arc<AnimaDanbooruAttire>),
    Manifest(Arc<AnimaManifest>),
}

pub fn load_embedded(kind: AnimaDataKind) -> Result<AnimaDataPayload, String> {
    let file = kind.file_name();
    let bytes = xyz_server::static_files::embedded_file(&format!("data/anima/{file}"))
        .ok_or_else(|| format!("词库加载失败：{file}（资源缺失）"))?;
    match kind {
        AnimaDataKind::Artists => {
            parse_artists(bytes).map(|v| AnimaDataPayload::Artists(Arc::new(v)))
        }
        AnimaDataKind::Characters => {
            parse_characters(bytes).map(|v| AnimaDataPayload::Characters(Arc::new(v)))
        }
        AnimaDataKind::Official => {
            parse_official(bytes).map(|v| AnimaDataPayload::Official(Arc::new(v)))
        }
        AnimaDataKind::Clothing => {
            parse_costumes(bytes, kind).map(|v| AnimaDataPayload::Clothing(Arc::new(v)))
        }
        AnimaDataKind::Backgrounds => {
            parse_costumes(bytes, kind).map(|v| AnimaDataPayload::Backgrounds(Arc::new(v)))
        }
        AnimaDataKind::Poses => {
            parse_costumes(bytes, kind).map(|v| AnimaDataPayload::Poses(Arc::new(v)))
        }
        AnimaDataKind::DanbooruAttire => {
            parse_danbooru_attire(bytes).map(|v| AnimaDataPayload::DanbooruAttire(Arc::new(v)))
        }
        AnimaDataKind::Manifest => {
            parse_manifest(bytes).map(|v| AnimaDataPayload::Manifest(Arc::new(v)))
        }
    }
}

pub fn spawn_anima_data(ctx: &Context, state: &AppState, kind: AnimaDataKind) {
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = load_embedded(kind);
        let _ = tx.send(AppEvent::AnimaData { kind, result });
        ctx.request_repaint();
    });
}

#[derive(Debug, Clone)]
pub struct AnimaGachaOutcome {
    pub result: AnimaComposerResult,
    pub loaded: Vec<AnimaDataPayload>,
}

fn cached_payload(data: &AnimaLibraryData, kind: AnimaDataKind) -> Option<AnimaDataPayload> {
    match kind {
        AnimaDataKind::Artists => data.artists.clone().map(AnimaDataPayload::Artists),
        AnimaDataKind::Characters => data.characters.clone().map(AnimaDataPayload::Characters),
        AnimaDataKind::Official => data.official.clone().map(AnimaDataPayload::Official),
        AnimaDataKind::Clothing => data.clothing.clone().map(AnimaDataPayload::Clothing),
        AnimaDataKind::Backgrounds => data.backgrounds.clone().map(AnimaDataPayload::Backgrounds),
        AnimaDataKind::Poses => data.poses.clone().map(AnimaDataPayload::Poses),
        AnimaDataKind::DanbooruAttire => data
            .danbooru_attire
            .clone()
            .map(AnimaDataPayload::DanbooruAttire),
        AnimaDataKind::Manifest => data.manifest.clone().map(AnimaDataPayload::Manifest),
    }
}

fn empty_artists() -> Arc<Vec<AnimaArtist>> {
    Arc::new(Vec::new())
}

fn empty_characters() -> Arc<Vec<AnimaCharacter>> {
    Arc::new(Vec::new())
}

fn empty_official() -> Arc<HashMap<String, AnimaOfficialCharacter>> {
    Arc::new(HashMap::new())
}

fn empty_costumes() -> Arc<Vec<AnimaCostumeItem>> {
    Arc::new(Vec::new())
}

fn empty_attire() -> Arc<AnimaDanbooruAttire> {
    Arc::new(AnimaDanbooruAttire::default())
}

pub fn spawn_anima_gacha(ctx: &Context, state: &AppState) {
    let options = state.anima_library.gacha.options.clone();
    let cached = state.anima_library.data.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = run_gacha_blocking(&options, &cached);
        let _ = tx.send(AppEvent::AnimaGachaDone(result.map(Box::new)));
        ctx.request_repaint();
    });
}

fn run_gacha_blocking(
    options: &AnimaGachaOptions,
    cached: &AnimaLibraryData,
) -> Result<AnimaGachaOutcome, String> {
    let needs_characters = options.enable.character
        || (options.enable.clothing
            && matches!(
                options.clothing_source,
                AnimaClothingSource::CharacterTags | AnimaClothingSource::Random
            ));
    let needs_attire =
        options.enable.clothing && options.clothing_source != AnimaClothingSource::Author;
    let mut needed: Vec<AnimaDataKind> = Vec::new();
    if options.enable.artist {
        needed.push(AnimaDataKind::Artists);
    }
    if needs_characters {
        needed.push(AnimaDataKind::Characters);
        needed.push(AnimaDataKind::Official);
    }
    if options.enable.clothing {
        needed.push(AnimaDataKind::Clothing);
    }
    if options.enable.background {
        needed.push(AnimaDataKind::Backgrounds);
    }
    if options.enable.pose {
        needed.push(AnimaDataKind::Poses);
    }
    if needs_attire {
        needed.push(AnimaDataKind::DanbooruAttire);
    }
    let mut loaded: Vec<AnimaDataPayload> = Vec::new();
    let mut artists = empty_artists();
    let mut characters = empty_characters();
    let mut official = empty_official();
    let mut clothing = empty_costumes();
    let mut backgrounds = empty_costumes();
    let mut poses = empty_costumes();
    let mut attire = empty_attire();
    for kind in needed {
        let payload = match cached_payload(cached, kind) {
            Some(payload) => payload,
            None => {
                let payload = load_embedded(kind)?;
                loaded.push(payload.clone());
                payload
            }
        };
        match payload {
            AnimaDataPayload::Artists(v) => artists = v,
            AnimaDataPayload::Characters(v) => characters = v,
            AnimaDataPayload::Official(v) => official = v,
            AnimaDataPayload::Clothing(v) => clothing = v,
            AnimaDataPayload::Backgrounds(v) => backgrounds = v,
            AnimaDataPayload::Poses(v) => poses = v,
            AnimaDataPayload::DanbooruAttire(v) => attire = v,
            AnimaDataPayload::Manifest(_) => {}
        }
    }
    let data = GachaData {
        artists: &artists,
        characters: &characters,
        official: &official,
        clothing: &clothing,
        backgrounds: &backgrounds,
        poses: &poses,
        danbooru_attire: &attire,
    };
    let result = compose_anima_prompt(&data, options);
    Ok(AnimaGachaOutcome { result, loaded })
}

pub fn spawn_anima_danbooru(ctx: &Context, state: &AppState) {
    let settings = state.anima_library.danbooru.settings.clone();
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = fetch_danbooru_blocking(&api, &settings);
        let _ = tx.send(AppEvent::AnimaDanbooruDone(result));
        ctx.request_repaint();
    });
}

fn danbooru_status_error(status: u16) -> String {
    match status {
        401 => "Danbooru 鉴权失败（401）".to_owned(),
        403 => "Danbooru 拒绝访问（403），可能被 Cloudflare 拦截".to_owned(),
        422 => "查询被拒绝（422）：匿名最多 2 个普通标签，rating 不占名额".to_owned(),
        429 => "Danbooru 限流（429），请稍后再试".to_owned(),
        other => format!("Danbooru 返回 HTTP {other}"),
    }
}

fn retryable_status(status: u16) -> bool {
    status == 429 || status >= 500
}

fn fetch_danbooru_blocking(
    api: &LocalApi,
    settings: &DanbooruSettings,
) -> Result<DanbooruSnapshot, String> {
    let url = build_posts_url(settings);
    let attempts = 3;
    let mut last_error = String::from("Danbooru 请求失败");
    for attempt in 1..=attempts {
        match api.get_json_url_status(&url, 15) {
            Ok((status, body)) if (200..300).contains(&status) => match parse_posts(&body) {
                Ok(posts) => {
                    if let Some(snapshot) = pick_snapshot(&posts, settings) {
                        return Ok(snapshot);
                    }
                    last_error = "抽到的是动图或已删除作品，请放宽查询条件".to_owned();
                    if attempt < attempts {
                        std::thread::sleep(Duration::from_millis(600 * attempt as u64));
                    }
                }
                Err(err) => {
                    last_error = err;
                    if attempt < attempts {
                        std::thread::sleep(Duration::from_millis(600 * attempt as u64));
                    }
                }
            },
            Ok((status, _)) => {
                let err = danbooru_status_error(status);
                if !retryable_status(status) || attempt == attempts {
                    return Err(err);
                }
                last_error = err;
                std::thread::sleep(Duration::from_millis(600 * attempt as u64));
            }
            Err(err) => {
                last_error = err;
                if attempt == attempts {
                    return Err(last_error);
                }
                std::thread::sleep(Duration::from_millis(600 * attempt as u64));
            }
        }
    }
    Err(last_error)
}

pub fn spawn_anima_danbooru_reference(ctx: &Context, state: &AppState, snapshot: DanbooruSnapshot) {
    let api = state.api.clone();
    let tx = state.tx.clone();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let result = upload_danbooru_reference(&api, &snapshot);
        let _ = tx.send(AppEvent::AnimaDanbooruUploaded(result));
        ctx.request_repaint();
    });
}

fn upload_danbooru_reference(
    api: &LocalApi,
    snapshot: &DanbooruSnapshot,
) -> Result<String, String> {
    let source = snapshot
        .file_url
        .clone()
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| snapshot.image_url.clone());
    let proxied = proxied_danbooru_image_url(&source);
    let bytes = api.get_bytes(&proxied)?;
    if bytes.len() > 15 * 1024 * 1024 {
        return Err("图片超过 15MB，请到 Danbooru 手动下载后上传".to_owned());
    }
    let ext = if snapshot.file_ext.is_empty() {
        "jpg"
    } else {
        snapshot.file_ext.as_str()
    };
    let name = format!("danbooru_{}.{ext}", snapshot.id);
    let part = reqwest::blocking::multipart::Part::bytes(bytes).file_name(name);
    let form = reqwest::blocking::multipart::Form::new()
        .part("image", part)
        .text("type", "input")
        .text("overwrite", "true");
    let value = api.post_multipart("/comfy/api/upload/image", form)?;
    value
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "上传响应缺少 name".to_owned())
}

/* ------------------------------------------------------------------ *
 * 状态
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, Default)]
pub struct AnimaLibraryData {
    pub artists: Option<Arc<Vec<AnimaArtist>>>,
    pub characters: Option<Arc<Vec<AnimaCharacter>>>,
    pub official: Option<Arc<HashMap<String, AnimaOfficialCharacter>>>,
    pub clothing: Option<Arc<Vec<AnimaCostumeItem>>>,
    pub backgrounds: Option<Arc<Vec<AnimaCostumeItem>>>,
    pub poses: Option<Arc<Vec<AnimaCostumeItem>>>,
    pub danbooru_attire: Option<Arc<AnimaDanbooruAttire>>,
    pub manifest: Option<Arc<AnimaManifest>>,
}

impl AnimaLibraryData {
    fn has(&self, kind: AnimaDataKind) -> bool {
        match kind {
            AnimaDataKind::Artists => self.artists.is_some(),
            AnimaDataKind::Characters => self.characters.is_some(),
            AnimaDataKind::Official => self.official.is_some(),
            AnimaDataKind::Clothing => self.clothing.is_some(),
            AnimaDataKind::Backgrounds => self.backgrounds.is_some(),
            AnimaDataKind::Poses => self.poses.is_some(),
            AnimaDataKind::DanbooruAttire => self.danbooru_attire.is_some(),
            AnimaDataKind::Manifest => self.manifest.is_some(),
        }
    }

    fn insert(&mut self, payload: AnimaDataPayload) {
        match payload {
            AnimaDataPayload::Artists(v) => self.artists = Some(v),
            AnimaDataPayload::Characters(v) => self.characters = Some(v),
            AnimaDataPayload::Official(v) => self.official = Some(v),
            AnimaDataPayload::Clothing(v) => self.clothing = Some(v),
            AnimaDataPayload::Backgrounds(v) => self.backgrounds = Some(v),
            AnimaDataPayload::Poses(v) => self.poses = Some(v),
            AnimaDataPayload::DanbooruAttire(v) => self.danbooru_attire = Some(v),
            AnimaDataPayload::Manifest(v) => self.manifest = Some(v),
        }
    }

    fn retain(&mut self, kinds: &[AnimaDataKind]) {
        if !kinds.contains(&AnimaDataKind::Artists) {
            self.artists = None;
        }
        if !kinds.contains(&AnimaDataKind::Characters) {
            self.characters = None;
        }
        if !kinds.contains(&AnimaDataKind::Official) {
            self.official = None;
        }
        if !kinds.contains(&AnimaDataKind::Clothing) {
            self.clothing = None;
        }
        if !kinds.contains(&AnimaDataKind::Backgrounds) {
            self.backgrounds = None;
        }
        if !kinds.contains(&AnimaDataKind::Poses) {
            self.poses = None;
        }
        if !kinds.contains(&AnimaDataKind::DanbooruAttire) {
            self.danbooru_attire = None;
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GalleryQueryKey {
    pub section: AnimaLibrarySection,
    pub search: String,
    pub category: String,
    pub trait_name: String,
    pub gender: String,
    pub hair: String,
    pub eye: String,
    pub favorites_only: bool,
    pub sort: AnimaGallerySort,
    pub shuffle_seed: i64,
    pub favorites_version: u64,
}

#[derive(Debug, Clone)]
pub struct GalleryIndex {
    pub key: GalleryQueryKey,
    pub order: Vec<u32>,
    pub total: usize,
    pub categories: Vec<String>,
    pub traits: Vec<String>,
    pub genders: Vec<String>,
    pub hairs: Vec<String>,
    pub eyes: Vec<String>,
}

#[derive(Debug, Clone)]
pub enum AnimaConfirm {
    OverwritePrompt { message: String, text: String },
    ClearComposer,
    FillComposerFromGacha,
}

pub struct AnimaLibraryState {
    pub gallery: AnimaGalleryState,
    pub favorites: AnimaFavoritesState,
    pub composer: AnimaComposerState,
    pub gacha: AnimaGachaState,
    pub danbooru: DanbooruState,
    pub data: AnimaLibraryData,
    pub loading: HashSet<AnimaDataKind>,
    pub errors: HashMap<AnimaDataKind, String>,
    pub entered: bool,
    pub search: String,
    pub category: String,
    pub trait_name: String,
    pub gender: String,
    pub hair: String,
    pub eye: String,
    pub page: usize,
    pub selected: HashSet<String>,
    pub shuffle_seed: i64,
    pub random_pick: Option<AnimaGalleryItem>,
    pub index: Option<GalleryIndex>,
    pub favorites_version: u64,
    pub gacha_running: bool,
    pub gacha_error: Option<String>,
    pub danbooru_loading: bool,
    pub danbooru_error: Option<String>,
    pub danbooru_uploading: bool,
    pub danbooru_image_attempt: usize,
    pub danbooru_image_failed: bool,
    pub artist_query: String,
    pub artist_open: bool,
    pub artist_started: bool,
    pub artist_loading: bool,
    pub artist_error: Option<String>,
    pub artists_sorted: Option<Arc<Vec<AnimaArtist>>>,
    pub artist_results_query: String,
    pub artist_results: Vec<AnimaArtist>,
    pub confirm: Option<AnimaConfirm>,
    pub shots_applied: bool,
}

impl Default for AnimaLibraryState {
    fn default() -> Self {
        Self {
            gallery: AnimaGalleryState::default(),
            favorites: AnimaFavoritesState::default(),
            composer: AnimaComposerState::default(),
            gacha: AnimaGachaState::default(),
            danbooru: DanbooruState::default(),
            data: AnimaLibraryData::default(),
            loading: HashSet::new(),
            errors: HashMap::new(),
            entered: false,
            search: String::new(),
            category: String::new(),
            trait_name: String::new(),
            gender: String::new(),
            hair: String::new(),
            eye: String::new(),
            page: 1,
            selected: HashSet::new(),
            shuffle_seed: 1,
            random_pick: None,
            index: None,
            favorites_version: 0,
            gacha_running: false,
            gacha_error: None,
            danbooru_loading: false,
            danbooru_error: None,
            danbooru_uploading: false,
            danbooru_image_attempt: 0,
            danbooru_image_failed: false,
            artist_query: String::new(),
            artist_open: false,
            artist_started: false,
            artist_loading: false,
            artist_error: None,
            artists_sorted: None,
            artist_results_query: String::new(),
            artist_results: Vec::new(),
            confirm: None,
            shots_applied: false,
        }
    }
}

fn gallery_source(
    data: &AnimaLibraryData,
    section: AnimaLibrarySection,
) -> Option<GallerySource<'_>> {
    match section {
        AnimaLibrarySection::Artist => data
            .artists
            .as_deref()
            .map(|list| GallerySource::Artists(list.as_slice())),
        AnimaLibrarySection::Character => data
            .characters
            .as_deref()
            .map(|list| GallerySource::Characters(list.as_slice())),
        AnimaLibrarySection::Clothing => data
            .clothing
            .as_deref()
            .map(|list| GallerySource::Costumes(section, list)),
        AnimaLibrarySection::Background => data
            .backgrounds
            .as_deref()
            .map(|list| GallerySource::Costumes(section, list)),
        AnimaLibrarySection::Pose => data
            .poses
            .as_deref()
            .map(|list| GallerySource::Costumes(section, list)),
    }
}

impl AppState {
    pub fn persist_anima_gallery(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.anima_library.gallery) {
            self.persist(ANIMA_GALLERY_KEY, value);
        }
    }

    pub fn persist_anima_favorites(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.anima_library.favorites) {
            self.persist(ANIMA_FAVORITES_KEY, value);
        }
    }

    pub fn persist_anima_composer(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.anima_library.composer) {
            self.persist(ANIMA_COMPOSER_KEY, value);
        }
    }

    pub fn persist_anima_gacha(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.anima_library.gacha) {
            self.persist(ANIMA_GACHA_KEY, value);
        }
    }

    pub fn persist_anima_danbooru(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.anima_library.danbooru) {
            self.persist(ANIMA_DANBOORU_KEY, value);
        }
    }

    pub fn persist_workbench(&mut self) {
        if let Ok(value) = serde_json::to_value(&self.workbench) {
            self.persist(WORKBENCH_KEY, value);
        }
    }

    pub fn anima_library_ensure(&mut self, ctx: &Context, kind: AnimaDataKind) {
        let lib = &mut self.anima_library;
        if lib.data.has(kind) || lib.loading.contains(&kind) || lib.errors.contains_key(&kind) {
            return;
        }
        lib.loading.insert(kind);
        spawn_anima_data(ctx, self, kind);
    }

    pub fn anima_library_retry(&mut self, ctx: &Context, kind: AnimaDataKind) {
        self.anima_library.errors.remove(&kind);
        self.anima_library.loading.remove(&kind);
        self.anima_library_ensure(ctx, kind);
    }

    fn anima_library_retain(&mut self, kinds: &[AnimaDataKind]) {
        self.anima_library.data.retain(kinds);
        if !kinds.contains(&AnimaDataKind::Artists) {
            self.anima_library.artists_sorted = None;
            self.anima_library.artist_results.clear();
            self.anima_library.artist_results_query.clear();
            self.anima_library.artist_started = false;
            self.anima_library.artist_loading = false;
        }
        self.anima_library.index = None;
    }

    fn anima_library_retain_for_view(&mut self) {
        let view = self.anima_library.gallery.active_view;
        match view {
            AnimaLibraryView::Gallery => {
                let kind = self.anima_library.gallery.section.data_kind();
                self.anima_library_retain(&[kind]);
            }
            AnimaLibraryView::Composer => self.anima_library_retain(&[AnimaDataKind::Artists]),
            AnimaLibraryView::Gacha => {}
            AnimaLibraryView::Danbooru => self.anima_library_retain(&[]),
        }
    }

    pub fn anima_library_enter(&mut self, ctx: &Context) {
        self.anima_library_ensure(ctx, AnimaDataKind::Manifest);
        if self.anima_library.gallery.active_view == AnimaLibraryView::Gallery {
            let kind = self.anima_library.gallery.section.data_kind();
            self.anima_library_ensure(ctx, kind);
        }
    }

    pub fn anima_library_set_view(&mut self, ctx: &Context, view: AnimaLibraryView) {
        if self.anima_library.gallery.active_view == view {
            return;
        }
        self.anima_library.gallery.active_view = view;
        self.persist_anima_gallery();
        self.anima_library_retain_for_view();
        if view == AnimaLibraryView::Gallery {
            let kind = self.anima_library.gallery.section.data_kind();
            self.anima_library_ensure(ctx, kind);
        }
    }

    fn anima_library_reset_gallery_filters(&mut self) {
        let lib = &mut self.anima_library;
        lib.search.clear();
        lib.category.clear();
        lib.trait_name.clear();
        lib.gender.clear();
        lib.hair.clear();
        lib.eye.clear();
        lib.page = 1;
        lib.selected.clear();
        lib.random_pick = None;
    }

    pub fn anima_library_set_section(&mut self, ctx: &Context, section: AnimaLibrarySection) {
        if self.anima_library.gallery.section == section {
            return;
        }
        self.anima_library.gallery.section = section;
        self.persist_anima_gallery();
        self.anima_library_reset_gallery_filters();
        self.anima_library_retain(&[section.data_kind()]);
        self.anima_library_ensure(ctx, section.data_kind());
    }

    pub fn anima_library_set_sort(&mut self, sort: AnimaGallerySort) {
        self.anima_library.gallery.sort = sort;
        if sort == AnimaGallerySort::Random {
            self.anima_library.shuffle_seed += 1;
        }
        self.anima_library.page = 1;
        self.persist_anima_gallery();
    }

    pub fn anima_library_set_page_size(&mut self, size: u32) {
        self.anima_library.gallery.page_size = size;
        self.anima_library.page = 1;
        self.persist_anima_gallery();
    }

    pub fn anima_library_toggle_favorite(&mut self, section: AnimaLibrarySection, key: &str) {
        let list = self
            .anima_library
            .favorites
            .items
            .entry(section.as_str().to_owned())
            .or_default();
        if let Some(pos) = list.iter().position(|k| k == key) {
            list.remove(pos);
        } else {
            list.push(key.to_owned());
            if list.len() > 2000 {
                let excess = list.len() - 2000;
                list.drain(0..excess);
            }
        }
        self.anima_library.favorites_version += 1;
        self.persist_anima_favorites();
    }

    pub fn anima_library_set_favorites(
        &mut self,
        section: AnimaLibrarySection,
        keys: &[String],
        value: bool,
    ) {
        let list = self
            .anima_library
            .favorites
            .items
            .entry(section.as_str().to_owned())
            .or_default();
        if value {
            for key in keys {
                if !list.iter().any(|k| k == key) {
                    list.push(key.clone());
                }
            }
            if list.len() > 2000 {
                let excess = list.len() - 2000;
                list.drain(0..excess);
            }
        } else {
            list.retain(|k| !keys.iter().any(|key| key == k));
        }
        self.anima_library.favorites_version += 1;
        self.persist_anima_favorites();
    }

    pub fn anima_library_add_to_composer(
        &mut self,
        section: AnimaLibrarySection,
        tokens: &[String],
    ) {
        if tokens.is_empty() {
            return;
        }
        let slot = match section {
            AnimaLibrarySection::Artist => ComposerSlot::Artist,
            AnimaLibrarySection::Character => ComposerSlot::Character,
            AnimaLibrarySection::Clothing => ComposerSlot::Clothing,
            AnimaLibrarySection::Background => ComposerSlot::Background,
            AnimaLibrarySection::Pose => ComposerSlot::Pose,
        };
        let current = self.anima_library.composer.values.get(slot).to_owned();
        let next = append_tokens_to_slot(&current, tokens);
        self.anima_library.composer.values.set(slot, next);
        self.persist_anima_composer();
    }

    /// 写入 Anima 正向提示词：追加按逗号去重，覆盖整段替换。
    pub fn anima_library_apply(&mut self, text: &str, replace: bool, now: f64) {
        let clean = to_apply_text(text);
        if clean.is_empty() {
            self.push_toast(
                xyz_ui::widgets::ToastKind::Info,
                "没有可写入的内容",
                "请先拼出或抽出一段提示词",
                now,
            );
            return;
        }
        let len = clean.chars().count();
        if replace {
            self.anima_tab.params.base.positive_prompt = clean;
        } else {
            let current = self.anima_tab.params.base.positive_prompt.clone();
            match append_prompt_text(&current, &clean, true) {
                Some(next) => self.anima_tab.params.base.positive_prompt = next,
                None => self.anima_tab.params.base.positive_prompt = current,
            }
        }
        self.persist_anima_params();
        self.push_toast(
            xyz_ui::widgets::ToastKind::Success,
            if replace {
                "已覆盖 Anima 提示词"
            } else {
                "已追加到 Anima 提示词"
            },
            format!("{len} 字符"),
            now,
        );
    }

    pub fn anima_library_apply_confirm(&mut self, text: &str, replace: bool, now: f64) {
        if replace {
            let current_len = self.anima_tab.params.base.positive_prompt.chars().count();
            let next_len = to_apply_text(text).chars().count();
            self.anima_library.confirm = Some(AnimaConfirm::OverwritePrompt {
                message: format!(
                    "当前提示词 {current_len} 字符将被替换为拼接结果（{next_len} 字符），此操作不可撤销。"
                ),
                text: text.to_owned(),
            });
        } else {
            self.anima_library_apply(text, false, now);
        }
    }

    pub fn anima_library_fill_composer_from_gacha(&mut self, now: f64) {
        let Some(last) = self.anima_library.gacha.last.clone() else {
            return;
        };
        let occupied = [
            ComposerSlot::Artist,
            ComposerSlot::Character,
            ComposerSlot::Clothing,
            ComposerSlot::Background,
            ComposerSlot::Pose,
        ]
        .iter()
        .any(|slot| {
            !self
                .anima_library
                .composer
                .values
                .get(*slot)
                .trim()
                .is_empty()
        });
        if occupied {
            self.anima_library.confirm = Some(AnimaConfirm::FillComposerFromGacha);
            return;
        }
        self.anima_library_do_fill_composer(&last, now);
    }

    fn anima_library_do_fill_composer(
        &mut self,
        last: &xyz_core::anima_library::GachaLast,
        now: f64,
    ) {
        let values = AnimaComposerValues {
            artist: last.sections.artist.join(", "),
            character: last.sections.character.join(", "),
            clothing: last.sections.clothing.join(", "),
            background: last.sections.background.join(", "),
            pose: last.sections.pose.join(", "),
            ..self.anima_library.composer.values.clone()
        };
        self.anima_library.composer.values = values;
        self.anima_library.gallery.active_view = AnimaLibraryView::Composer;
        self.persist_anima_composer();
        self.persist_anima_gallery();
        self.anima_library_retain_for_view();
        self.push_toast(
            xyz_ui::widgets::ToastKind::Success,
            "已填入拼接台",
            "可以继续手改，再写入提示词",
            now,
        );
    }

    pub fn anima_library_fill_composer_extra(&mut self, text: &str, now: f64) {
        let tokens = split_section_tokens(text);
        let current = self.anima_library.composer.values.extra.clone();
        self.anima_library.composer.values.extra = append_tokens_to_slot(&current, &tokens);
        self.anima_library.gallery.active_view = AnimaLibraryView::Composer;
        self.persist_anima_composer();
        self.persist_anima_gallery();
        self.anima_library_retain_for_view();
        self.push_toast(
            xyz_ui::widgets::ToastKind::Success,
            "已填入拼接台",
            "写在「额外提示词」分区",
            now,
        );
    }

    pub fn anima_library_send_to_workbench(&mut self, ctx: &Context, now: f64) {
        let values = self.anima_library.composer.values.clone();
        let incoming: Vec<(ComposerSlot, Vec<String>)> = ComposerSlot::ORDER
            .iter()
            .map(|slot| (*slot, split_section_tokens(values.get(*slot))))
            .collect();
        self.workbench.values = merge_composer_slots(&self.workbench.values, &incoming, false);
        self.persist_workbench();
        self.switch_tab(ctx, TabId::Workbench);
        self.push_toast(
            xyz_ui::widgets::ToastKind::Success,
            "已送入公共工作台",
            "词库拼接台的内容已并入工作台（重复词已去重）",
            now,
        );
    }

    pub fn anima_library_run_gacha(&mut self, ctx: &Context) {
        if self.anima_library.gacha_running {
            return;
        }
        self.anima_library.gacha_running = true;
        self.anima_library.gacha_error = None;
        spawn_anima_gacha(ctx, self);
    }

    pub fn anima_library_run_danbooru(&mut self, ctx: &Context) {
        if self.anima_library.danbooru_loading {
            return;
        }
        self.anima_library.danbooru_loading = true;
        self.anima_library.danbooru_error = None;
        spawn_anima_danbooru(ctx, self);
    }

    pub fn anima_library_use_danbooru_reference(
        &mut self,
        ctx: &Context,
        snapshot: DanbooruSnapshot,
    ) {
        if self.anima_library.danbooru_uploading {
            return;
        }
        self.anima_library.danbooru_uploading = true;
        spawn_anima_danbooru_reference(ctx, self, snapshot);
    }

    pub fn anima_library_artist_ensure(&mut self, ctx: &Context) {
        if self.anima_library.artist_started {
            return;
        }
        self.anima_library.artist_started = true;
        self.anima_library.artist_loading = true;
        self.anima_library.artist_error = None;
        self.anima_library_ensure(ctx, AnimaDataKind::Artists);
    }

    pub(crate) fn anima_library_refresh_artist_results(&mut self) {
        let lib = &mut self.anima_library;
        if lib.artist_results_query == lib.artist_query {
            return;
        }
        lib.artist_results_query = lib.artist_query.clone();
        let Some(artists) = lib.artists_sorted.clone() else {
            lib.artist_results.clear();
            return;
        };
        let needle = lib.artist_query.trim().to_lowercase();
        let needle = needle.trim_start_matches('@').to_owned();
        let mut out = Vec::new();
        for artist in artists.iter() {
            if out.len() >= 12 {
                break;
            }
            if needle.is_empty() {
                out.push(artist.clone());
                continue;
            }
            let raw = artist.name.to_lowercase();
            let bare = xyz_core::anima_library::unescape_artist_name(&artist.name).to_lowercase();
            if raw.contains(&needle) || bare.contains(&needle) {
                out.push(artist.clone());
            }
        }
        lib.artist_results = out;
    }

    pub fn ensure_anima_gallery_index(&mut self) {
        let lib = &mut self.anima_library;
        let section = lib.gallery.section;
        let Some(source) = gallery_source(&lib.data, section) else {
            lib.index = None;
            return;
        };
        let key = GalleryQueryKey {
            section,
            search: lib.search.clone(),
            category: lib.category.clone(),
            trait_name: lib.trait_name.clone(),
            gender: lib.gender.clone(),
            hair: lib.hair.clone(),
            eye: lib.eye.clone(),
            favorites_only: lib.gallery.favorites_only,
            sort: lib.gallery.sort,
            shuffle_seed: lib.shuffle_seed,
            favorites_version: lib.favorites_version,
        };
        if lib.index.as_ref().is_some_and(|index| index.key == key) {
            return;
        }
        let favorites: HashSet<String> = lib
            .favorites
            .items
            .get(section.as_str())
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .collect();
        let filter = GalleryFilter {
            search: &key.search,
            category: &key.category,
            trait_name: &key.trait_name,
            favorites_only: key.favorites_only,
            favorites: Some(&favorites),
            gender: &key.gender,
            hair: &key.hair,
            eye: &key.eye,
        };
        let mut order = filter_indices(&source, &filter);
        sort_indices(&source, &mut order, key.sort, key.shuffle_seed);
        let categories = unique_values(&source, GalleryValueField::Categories);
        let traits = unique_values(&source, GalleryValueField::Traits);
        let genders = unique_facet_values(&source, GalleryFacetField::Gender);
        let hairs = unique_facet_values(&source, GalleryFacetField::Hair);
        let eyes = unique_facet_values(&source, GalleryFacetField::Eye);
        let total = source.len();
        lib.index = Some(GalleryIndex {
            key,
            order,
            total,
            categories,
            traits,
            genders,
            hairs,
            eyes,
        });
        let page_count = lib
            .index
            .as_ref()
            .map(|index| {
                index
                    .order
                    .len()
                    .div_ceil(lib.gallery.page_size.max(1) as usize)
                    .max(1)
            })
            .unwrap_or(1);
        if lib.page > page_count {
            lib.page = page_count;
        }
        if lib.page == 0 {
            lib.page = 1;
        }
    }

    pub fn anima_library_ready(&self) -> bool {
        let lib = &self.anima_library;
        if !lib.entered {
            return true;
        }
        if lib.loading.contains(&AnimaDataKind::Manifest) {
            return false;
        }
        if lib.gacha_running || lib.danbooru_loading || lib.danbooru_uploading {
            return false;
        }
        match lib.gallery.active_view {
            AnimaLibraryView::Gallery => {
                let kind = lib.gallery.section.data_kind();
                if lib.loading.contains(&kind) {
                    return false;
                }
                lib.index.is_some() || lib.errors.contains_key(&kind)
            }
            _ => true,
        }
    }

    pub fn tick_anima_library(&mut self, ctx: &Context, now: f64) {
        let on_tab = self.active_tab == TabId::AnimaLibrary;
        if on_tab {
            if !self.anima_library.entered {
                self.anima_library.entered = true;
                self.anima_library_enter(ctx);
            }
            if self.anima_library.gallery.active_view == AnimaLibraryView::Gallery {
                let kind = self.anima_library.gallery.section.data_kind();
                self.anima_library_ensure(ctx, kind);
            }
            if self.anima_library.artist_open {
                self.anima_library_artist_ensure(ctx);
            }
            self.anima_library_shots(ctx, now);
            self.anima_library_refresh_artist_results();
        } else if self.anima_library.entered {
            self.anima_library.entered = false;
            self.anima_library_retain(&[]);
        }
    }

    fn anima_library_shots(&mut self, ctx: &Context, now: f64) {
        if self.anima_library.shots_applied {
            return;
        }
        let mut any = false;
        if let Ok(view) = std::env::var("XYZ_SHOTS_ANIMA_VIEW") {
            if let Some(view) = AnimaLibraryView::parse(&view) {
                self.anima_library_set_view(ctx, view);
                any = true;
            }
        }
        if let Ok(section) = std::env::var("XYZ_SHOTS_ANIMA_SECTION") {
            if let Some(section) = AnimaLibrarySection::parse(&section) {
                self.anima_library_set_section(ctx, section);
                any = true;
            }
        }
        if let Ok(search) = std::env::var("XYZ_SHOTS_ANIMA_SEARCH") {
            self.anima_library.search = search;
            any = true;
        }
        if std::env::var("XYZ_SHOTS_ANIMA_COMPOSER").is_ok() {
            self.anima_library.composer.values = AnimaComposerValues {
                quality: "masterpiece, best quality, score_9".to_owned(),
                artist: "@dairi, @wlop".to_owned(),
                character: "hatsune miku, vocaloid, aqua eyes, twintails".to_owned(),
                clothing: "evening gown, halterneck".to_owned(),
                background: "beach, sunset".to_owned(),
                pose: "standing, looking at viewer".to_owned(),
                extra: "depth of field".to_owned(),
            };
            any = true;
        }
        if std::env::var("XYZ_SHOTS_ANIMA_GACHA").is_ok() {
            self.anima_library.gacha.options.seed = 2026;
            self.anima_library_run_gacha(ctx);
            any = true;
        }
        if std::env::var("XYZ_SHOTS_ANIMA_DANBOORU").is_ok() {
            self.anima_library.danbooru.settings.query = "1girl".to_owned();
            self.anima_library_run_danbooru(ctx);
            any = true;
        }
        if any {
            self.anima_library.shots_applied = true;
            let _ = now;
        }
    }

    pub fn handle_anima_library_event(&mut self, ctx: &Context, event: AppEvent, now: f64) {
        match event {
            AppEvent::AnimaData { kind, result } => {
                self.anima_library.loading.remove(&kind);
                let accept = self.anima_library.entered
                    || (self.active_tab == TabId::Workbench && kind == AnimaDataKind::Artists);
                if !accept {
                    return;
                }
                match result {
                    Ok(payload) => {
                        self.anima_library.errors.remove(&kind);
                        self.anima_library.data.insert(payload);
                        if kind == AnimaDataKind::Artists {
                            if let Some(artists) = self.anima_library.data.artists.clone() {
                                let mut sorted = (*artists).clone();
                                sorted.sort_by_key(|a| std::cmp::Reverse(a.post_count));
                                self.anima_library.artists_sorted = Some(Arc::new(sorted));
                                self.anima_library.artist_results_query.clear();
                            }
                            self.anima_library.artist_loading = false;
                        }
                        if kind == AnimaDataKind::Manifest {
                            self.anima_library_ensure(ctx, AnimaDataKind::Manifest);
                        }
                    }
                    Err(err) => {
                        if kind == AnimaDataKind::Artists {
                            self.anima_library.artist_loading = false;
                            self.anima_library.artist_error = Some(err.clone());
                        }
                        self.anima_library.errors.insert(kind, err);
                    }
                }
            }
            AppEvent::AnimaGachaDone(result) => {
                self.anima_library.gacha_running = false;
                match result {
                    Ok(outcome) => {
                        self.anima_library.gacha_error = None;
                        for payload in outcome.loaded {
                            self.anima_library.data.insert(payload);
                        }
                        let result = outcome.result;
                        let options = &self.anima_library.gacha.options;
                        self.anima_library.gacha.last = Some(xyz_core::anima_library::GachaLast {
                            text: result.text,
                            sections: result.sections,
                            picks: result.picks,
                            used_seed: result.used_seed,
                            character_seed: options.character_seed,
                            clothing_seed: options.clothing_seed,
                            at: xyz_core::anima_library::now_ms(),
                        });
                        self.persist_anima_gacha();
                    }
                    Err(err) => self.anima_library.gacha_error = Some(err),
                }
            }
            AppEvent::AnimaDanbooruDone(result) => {
                self.anima_library.danbooru_loading = false;
                match result {
                    Ok(snapshot) => {
                        self.anima_library.danbooru_error = None;
                        self.anima_library.danbooru_image_attempt = 0;
                        self.anima_library.danbooru_image_failed = false;
                        self.anima_library.danbooru.last = Some(snapshot);
                        self.persist_anima_danbooru();
                    }
                    Err(err) => self.anima_library.danbooru_error = Some(err),
                }
            }
            AppEvent::AnimaDanbooruUploaded(result) => {
                self.anima_library.danbooru_uploading = false;
                match result {
                    Ok(name) => {
                        let id = self
                            .anima_library
                            .danbooru
                            .last
                            .as_ref()
                            .map(|last| last.id)
                            .unwrap_or(0);
                        self.anima_tab.params.img2img.image_name = name;
                        self.anima_tab.params.stages.img2img = true;
                        self.persist_anima_params();
                        self.switch_tab(ctx, TabId::Anima);
                        self.push_toast(
                            xyz_ui::widgets::ToastKind::Success,
                            "已设为 Anima 参考图",
                            format!("#{id} → 已开启图生图"),
                            now,
                        );
                    }
                    Err(err) => self.push_toast(
                        xyz_ui::widgets::ToastKind::Error,
                        "设为参考图失败",
                        err,
                        now,
                    ),
                }
            }
            _ => {}
        }
    }
}

/* ------------------------------------------------------------------ *
 * 界面
 * ------------------------------------------------------------------ */

fn cover_uv(image: Vec2, rect: Vec2) -> (f32, f32, f32, f32) {
    if image.x <= 0.0 || image.y <= 0.0 || rect.x <= 0.0 || rect.y <= 0.0 {
        return (0.0, 0.0, 1.0, 1.0);
    }
    let img_aspect = image.x / image.y;
    let rect_aspect = rect.x / rect.y;
    if img_aspect > rect_aspect {
        let frac = (rect_aspect / img_aspect).clamp(0.0, 1.0);
        let u0 = (1.0 - frac) / 2.0;
        (u0, 0.0, u0 + frac, 1.0)
    } else {
        let frac = (img_aspect / rect_aspect).clamp(0.0, 1.0);
        (0.0, 0.0, 1.0, frac)
    }
}

fn contain_rect(container: Rect, image: Vec2) -> Rect {
    if image.x <= 0.0 || image.y <= 0.0 {
        return container;
    }
    let scale = (container.width() / image.x).min(container.height() / image.y);
    Rect::from_center_size(container.center(), image * scale)
}

fn clamp_lines(
    painter: &egui::Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_width: f32,
    max_lines: usize,
) -> Arc<egui::Galley> {
    let full = painter.layout(text.to_owned(), font.clone(), color, max_width);
    if full.rows.len() <= max_lines {
        return full;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "…";
        let galley = painter.layout(candidate, font.clone(), color, max_width);
        if galley.rows.len() <= max_lines {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let candidate: String = chars[..lo].iter().collect::<String>() + "…";
    painter.layout(candidate, font, color, max_width)
}

fn readonly_text_area(
    ui: &mut Ui,
    theme: &Theme,
    text: &str,
    rows: usize,
    width: f32,
) -> egui::Response {
    let mut buffer = text.to_owned();
    ui.add(
        egui::TextEdit::multiline(&mut buffer)
            .desired_width(width)
            .desired_rows(rows)
            .font(fonts::regular(12.0))
            .text_color(theme.text())
            .frame(
                egui::Frame::new()
                    .fill(theme.input_bg())
                    .stroke(Stroke::new(1.0, theme.border()))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(egui::Margin::symmetric(10, 8)),
            )
            .interactive(false),
    )
}

fn search_box(ui: &mut Ui, cx: &mut UiCtx, value: &mut String, hint: &str, width: f32) -> bool {
    let theme = cx.theme;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        8,
        theme.input_bg(),
        Some(Stroke::new(1.0, theme.border())),
    );
    let icon_rect = Rect::from_center_size(
        egui::pos2(rect.left() + 18.0, rect.center().y),
        Vec2::splat(15.0),
    );
    cx.icon(ui, "Search", icon_rect, theme.muted());
    let edit_rect = Rect::from_min_max(
        egui::pos2(rect.left() + 32.0, rect.top() + 4.0),
        egui::pos2(rect.right() - 8.0, rect.bottom() - 4.0),
    );
    let response = ui.put(
        edit_rect,
        egui::TextEdit::singleline(value)
            .hint_text(egui::RichText::new(hint).color(theme.muted()))
            .font(fonts::regular(13.0))
            .text_color(theme.text())
            .frame(egui::Frame::NONE),
    );
    response.changed()
}

fn toggle_action(
    ui: &mut Ui,
    cx: &mut UiCtx,
    label: &str,
    icon: Option<&str>,
    active: bool,
    enabled: bool,
) -> egui::Response {
    let theme = cx.theme;
    let font = fonts::regular(13.0);
    let text_w = if label.is_empty() {
        0.0
    } else {
        text_width(ui, label, font.clone())
    };
    let icon_w = if icon.is_some() { 16.0 } else { 0.0 };
    let gap = if icon.is_some() && !label.is_empty() {
        6.0
    } else {
        0.0
    };
    let width = 12.0 + icon_w + gap + text_w + 12.0;
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(width, 34.0),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let painter = ui.painter().clone();
    let fill = if active {
        theme.accent_soft()
    } else if response.hovered() {
        theme.surface_hover()
    } else {
        theme.surface()
    };
    let stroke = if active {
        theme.accent()
    } else if response.hovered() {
        theme.border_strong()
    } else {
        theme.border()
    };
    rounded_rect(&painter, rect, 8, fill, Some(Stroke::new(1.0, stroke)));
    let fg = if !enabled {
        theme.muted()
    } else if active {
        theme.accent()
    } else {
        theme.text()
    };
    let mut x = rect.left() + 12.0;
    if let Some(icon) = icon {
        let icon_rect =
            Rect::from_center_size(egui::pos2(x + 8.0, rect.center().y), Vec2::splat(15.0));
        cx.icon(ui, icon, icon_rect, fg);
        x += icon_w + gap;
    }
    if !label.is_empty() {
        painter.text(
            egui::pos2(x, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            font,
            fg,
        );
    }
    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

fn manifest_label(state: &AppState) -> String {
    let lib = &state.anima_library;
    if let Some(err) = lib.errors.get(&AnimaDataKind::Manifest) {
        return format!("数据未就绪：{err}");
    }
    let Some(manifest) = lib.data.manifest.as_ref() else {
        return "数据加载中…".to_owned();
    };
    let total: u64 = ["artists", "characters", "clothing", "backgrounds", "poses"]
        .iter()
        .map(|key| manifest.counts.get(*key).copied().unwrap_or(0))
        .sum();
    format!(
        "数据 v{} · {:.2} 万条",
        manifest.source.version,
        total as f64 / 10000.0
    )
}

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    state.ensure_anima_gallery_index();
    header(ui, cx, state, &theme, &ctx);
    ui.add_space(8.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    match state.anima_library.gallery.active_view {
        AnimaLibraryView::Gallery => gallery_view(ui, cx, state, &theme, &ctx, now),
        AnimaLibraryView::Composer => composer_view(ui, cx, state, &theme, &ctx, now),
        AnimaLibraryView::Gacha => gacha_view(ui, cx, state, &theme, &ctx, now),
        AnimaLibraryView::Danbooru => danbooru_view(ui, cx, state, &theme, &ctx, now),
    }
    confirm_modal(&ctx, cx, state, now);
}

fn header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, theme: &Theme, ctx: &Context) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        cx.icon(ui, "LibraryBig", rect, theme.accent());
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("Anima 词库")
                .font(fonts::bold(17.0))
                .color(theme.text()),
        );
        ui.add_space(10.0);
        let meta = manifest_label(state);
        ui.add(
            egui::Label::new(
                egui::RichText::new(meta)
                    .font(fonts::regular(12.0))
                    .color(theme.muted()),
            )
            .truncate(),
        );
        let mut view = state.anima_library.gallery.active_view;
        let options = AnimaLibraryView::ALL.map(|v| (v, v.label()));
        let pill_font = fonts::regular(12.5);
        let total: f32 = options
            .iter()
            .map(|(_, label)| text_width(ui, label, pill_font.clone()) + 20.0)
            .sum::<f32>()
            + 6.0 * (options.len() - 1) as f32;
        let avail = ui.available_width();
        if avail > total {
            ui.add_space(avail - total);
        }
        if segmented_pills(ui, theme, &mut view, &options) {
            state.anima_library_set_view(ctx, view);
        }
    });
}

/* ---------------------------- 画廊 ---------------------------- */

fn gallery_view(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
) {
    let mut section = state.anima_library.gallery.section;
    let section_options = AnimaLibrarySection::ALL.map(|s| (s, s.label()));
    if segmented_pills(ui, theme, &mut section, &section_options) {
        state.anima_library_set_section(ctx, section);
    }
    ui.add_space(8.0);
    gallery_toolbar(ui, cx, state, theme, ctx, now);
    ui.add_space(6.0);
    gallery_meta(ui, cx, state, theme);
    ui.add_space(8.0);
    let has_selection = !state.anima_library.selected.is_empty();
    let bar_h = if has_selection { 56.0 } else { 0.0 };
    let scroll_h = (ui.available_height() - bar_h).max(240.0);
    egui::ScrollArea::vertical()
        .id_salt("anima-gallery-scroll")
        .max_height(scroll_h)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            gallery_scroll(ui, cx, state, theme, ctx, now);
        });
    if has_selection {
        ui.add_space(6.0);
        selection_bar(ui, cx, state, theme, ctx, now);
    }
}

fn gallery_toolbar(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    _ctx: &Context,
    now: f64,
) {
    let section = state.anima_library.gallery.section;
    let label = section.label();
    let width = ui.available_width();
    let facets = state.anima_library.index.as_ref().map(|index| {
        (
            index.genders.clone(),
            index.hairs.clone(),
            index.eyes.clone(),
            index.categories.clone(),
            index.traits.clone(),
        )
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
        let search_w = (width * 0.28).clamp(200.0, 340.0);
        let mut search = state.anima_library.search.clone();
        if search_box(
            ui,
            cx,
            &mut search,
            &format!("搜索{label}（中英文均可）"),
            search_w,
        ) {
            state.anima_library.search = search;
            state.anima_library.page = 1;
        }

        let mut sort = state.anima_library.gallery.sort;
        let sort_options = AnimaGallerySort::ALL.map(|s| (s, s.label()));
        if select(ui, theme, "anima-sort", &mut sort, &sort_options, 112.0) {
            state.anima_library_set_sort(sort);
        }

        if let Some((genders, hairs, eyes, categories, traits)) = facets {
            if section == AnimaLibrarySection::Character && !genders.is_empty() {
                let mut options: Vec<(String, String)> =
                    vec![(String::new(), "全部性别".to_owned())];
                options.extend(genders.into_iter().map(|v| (v.clone(), v)));
                let pairs: Vec<(String, &str)> = options
                    .iter()
                    .map(|(v, l)| (v.clone(), l.as_str()))
                    .collect();
                let mut value = state.anima_library.gender.clone();
                if select(ui, theme, "anima-gender", &mut value, &pairs, 128.0) {
                    state.anima_library.gender = value;
                    state.anima_library.page = 1;
                }
            }
            if section == AnimaLibrarySection::Character && !hairs.is_empty() {
                let mut options: Vec<(String, String)> =
                    vec![(String::new(), "全部发色".to_owned())];
                options.extend(hairs.into_iter().map(|v| (v.clone(), v)));
                let pairs: Vec<(String, &str)> = options
                    .iter()
                    .map(|(v, l)| (v.clone(), l.as_str()))
                    .collect();
                let mut value = state.anima_library.hair.clone();
                if select(ui, theme, "anima-hair", &mut value, &pairs, 128.0) {
                    state.anima_library.hair = value;
                    state.anima_library.page = 1;
                }
            }
            if section == AnimaLibrarySection::Character && !eyes.is_empty() {
                let mut options: Vec<(String, String)> =
                    vec![(String::new(), "全部瞳色".to_owned())];
                options.extend(eyes.into_iter().map(|v| (v.clone(), v)));
                let pairs: Vec<(String, &str)> = options
                    .iter()
                    .map(|(v, l)| (v.clone(), l.as_str()))
                    .collect();
                let mut value = state.anima_library.eye.clone();
                if select(ui, theme, "anima-eye", &mut value, &pairs, 128.0) {
                    state.anima_library.eye = value;
                    state.anima_library.page = 1;
                }
            }
            if !categories.is_empty() {
                let mut options: Vec<(String, String)> =
                    vec![(String::new(), "全部分类".to_owned())];
                options.extend(categories.into_iter().map(|v| (v.clone(), v)));
                let pairs: Vec<(String, &str)> = options
                    .iter()
                    .map(|(v, l)| (v.clone(), l.as_str()))
                    .collect();
                let mut value = state.anima_library.category.clone();
                if select(ui, theme, "anima-category", &mut value, &pairs, 140.0) {
                    state.anima_library.category = value;
                    state.anima_library.page = 1;
                }
            }
            if !traits.is_empty() {
                let mut options: Vec<(String, String)> =
                    vec![(String::new(), "全部特征".to_owned())];
                options.extend(traits.into_iter().map(|v| (v.clone(), v)));
                let pairs: Vec<(String, &str)> = options
                    .iter()
                    .map(|(v, l)| (v.clone(), l.as_str()))
                    .collect();
                let mut value = state.anima_library.trait_name.clone();
                if select(ui, theme, "anima-trait", &mut value, &pairs, 140.0) {
                    state.anima_library.trait_name = value;
                    state.anima_library.page = 1;
                }
            }
        }

        let favorites_only = state.anima_library.gallery.favorites_only;
        if toggle_action(ui, cx, "收藏", Some("Star"), favorites_only, true).clicked() {
            state.anima_library.gallery.favorites_only = !favorites_only;
            state.anima_library.page = 1;
            state.persist_anima_gallery();
        }

        let has_items = state
            .anima_library
            .index
            .as_ref()
            .is_some_and(|index| !index.order.is_empty());
        if toggle_action(ui, cx, "随机 1 个", Some("Dices"), false, has_items).clicked() {
            let picked = state.anima_library.index.as_ref().and_then(|index| {
                let mut rng = Rng::new(random_seed());
                pick_one(&mut rng, &index.order).copied()
            });
            if let (Some(idx), Some(source)) =
                (picked, gallery_source(&state.anima_library.data, section))
            {
                state.anima_library.random_pick = Some(source.item(idx as usize));
            }
        }

        if state.anima_library.gallery.sort == AnimaGallerySort::Random
            && toggle_action(ui, cx, "", Some("Shuffle"), false, true).clicked()
        {
            state.anima_library.shuffle_seed += 1;
        }
    });
    let _ = now;
}

fn gallery_meta(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, theme: &Theme) {
    let _ = cx;
    let (total, matched) = state
        .anima_library
        .index
        .as_ref()
        .map(|index| (index.total, index.order.len()))
        .unwrap_or((0, 0));
    ui.horizontal(|ui| {
        let mut text = format!(
            "共 {} 条",
            xyz_core::anima_library::format_thousands(total as u64)
        );
        if matched != total {
            text.push_str(&format!(
                " · 匹配 {} 条",
                xyz_core::anima_library::format_thousands(matched as u64)
            ));
        }
        ui.label(
            egui::RichText::new(text)
                .font(fonts::regular(12.0))
                .color(theme.muted()),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut size = state.anima_library.gallery.page_size;
            let options = [(24u32, "24"), (48, "48"), (96, "96")];
            if select(ui, theme, "anima-page-size", &mut size, &options, 72.0) {
                state.anima_library_set_page_size(size);
            }
            ui.label(
                egui::RichText::new("每页")
                    .font(fonts::regular(12.0))
                    .color(theme.muted()),
            );
        });
    });
}

enum CardClick {
    Select,
    Favorite,
    Add,
    Copy,
}

fn gallery_body_h(ui: &Ui, theme: &Theme, item: &AnimaGalleryItem, width: f32) -> f32 {
    let body_w = (width - 16.0).max(40.0);
    let title_galley = clamp_lines(
        ui.painter(),
        &item.title,
        fonts::bold(12.5),
        theme.text(),
        body_w,
        2,
    );
    let title_h = title_galley.size().y.min(36.0);
    let sub_h = if item.subtitle.is_empty() {
        0.0
    } else {
        3.0 + 15.0
    };
    (8.0 + title_h + sub_h + 4.0 + 24.0 + 8.0).max(80.0)
}

#[allow(clippy::too_many_arguments)]
fn gallery_card(
    ui: &mut Ui,
    cx: &mut UiCtx,
    theme: &Theme,
    item: &AnimaGalleryItem,
    selected: bool,
    favorite: bool,
    ratio: f32,
    width: f32,
    body_h: f32,
    tex: Option<(egui::TextureId, Vec2)>,
) -> Option<CardClick> {
    let cover_h = (width * ratio).round();
    let body_w = (width - 16.0).max(40.0);
    let title_galley = clamp_lines(
        ui.painter(),
        &item.title,
        fonts::bold(12.5),
        theme.text(),
        body_w,
        2,
    );
    let title_h = title_galley.size().y.min(36.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, cover_h + body_h), Sense::hover());
    let painter = ui.painter().clone();
    let hovered = ui.rect_contains_pointer(rect);
    let border = if selected {
        theme.accent()
    } else if hovered {
        theme.border_strong()
    } else {
        theme.border()
    };
    rounded_rect(
        &painter,
        rect,
        10,
        theme.surface(),
        Some(Stroke::new(if selected { 2.0 } else { 1.0 }, border)),
    );
    let cover = Rect::from_min_size(rect.min, Vec2::new(width, cover_h));
    painter.rect_filled(
        cover,
        egui::CornerRadius {
            nw: 9,
            ne: 9,
            sw: 0,
            se: 0,
        },
        theme.surface_alt(),
    );
    if let Some((tex_id, size)) = tex {
        let (u0, v0, u1, v1) = cover_uv(size, cover.size());
        rounded_image(
            &painter,
            tex_id,
            cover,
            egui::CornerRadius {
                nw: 9,
                ne: 9,
                sw: 0,
                se: 0,
            },
            Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1)),
            Color32::WHITE,
        );
    } else {
        cx.icon(
            ui,
            "ImageOff",
            Rect::from_center_size(cover.center(), Vec2::splat(18.0)),
            theme.muted(),
        );
    }
    let check_rect = Rect::from_min_size(
        egui::pos2(cover.left() + 6.0, cover.top() + 6.0),
        Vec2::splat(20.0),
    );
    let check_fill = if selected {
        theme.accent()
    } else {
        Color32::from_rgba_unmultiplied(0, 0, 0, 90)
    };
    painter.circle_filled(check_rect.center(), 10.0, check_fill);
    painter.circle_stroke(
        check_rect.center(),
        10.0,
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 191)),
    );
    if selected {
        cx.icon(ui, "Check", check_rect.shrink(3.5), Color32::WHITE);
    }
    let fav_rect = Rect::from_min_size(
        egui::pos2(cover.right() - 29.0, cover.top() + 5.0),
        Vec2::splat(24.0),
    );
    let fav_resp = ui.interact(
        fav_rect,
        ui.scope_id().with(("fav", &item.key)),
        Sense::click(),
    );
    if hovered || favorite {
        painter.circle_filled(
            fav_rect.center(),
            12.0,
            Color32::from_rgba_unmultiplied(0, 0, 0, 107),
        );
        let star_color = if favorite {
            Color32::from_rgb(0xfb, 0xbf, 0x24)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 217)
        };
        cx.icon(ui, "Star", fav_rect.shrink(5.0), star_color);
    }
    let body = Rect::from_min_size(
        egui::pos2(rect.left() + 8.0, cover.bottom() + 8.0),
        Vec2::new(body_w, body_h - 8.0),
    );
    painter.galley(body.min, title_galley, theme.text());
    let mut y = body.top() + title_h + 3.0;
    if !item.subtitle.is_empty() {
        let sub = ellipsize(ui, &item.subtitle, fonts::regular(11.0), body.width());
        painter.text(
            egui::pos2(body.left(), y),
            Align2::LEFT_TOP,
            sub,
            fonts::regular(11.0),
            theme.muted(),
        );
        y += 15.0;
    }
    let _ = y;
    let actions_rect = Rect::from_min_max(
        egui::pos2(body.left(), rect.bottom() - 8.0 - 24.0),
        egui::pos2(body.right(), rect.bottom() - 8.0),
    );
    let add_w = ((actions_rect.width() - 6.0) * 0.62).max(40.0);
    let add_rect = Rect::from_min_size(actions_rect.min, Vec2::new(add_w, 24.0));
    let copy_rect = Rect::from_min_size(
        egui::pos2(add_rect.right() + 6.0, actions_rect.top()),
        Vec2::new((actions_rect.width() - add_w - 6.0).max(24.0), 24.0),
    );
    let cover_resp = ui.interact(
        cover,
        ui.scope_id().with(("cover", &item.key)),
        Sense::click(),
    );
    let add_resp = ui.interact(
        add_rect,
        ui.scope_id().with(("add", &item.key)),
        Sense::click(),
    );
    let copy_resp = ui.interact(
        copy_rect,
        ui.scope_id().with(("copy", &item.key)),
        Sense::click(),
    );
    let (fill, stroke, fg) = if selected {
        (theme.accent_soft(), theme.accent(), theme.accent())
    } else if add_resp.hovered() || copy_resp.hovered() {
        (theme.surface_hover(), theme.accent(), theme.accent())
    } else {
        (theme.surface_alt(), theme.border_strong(), theme.text())
    };
    rounded_rect(&painter, add_rect, 6, fill, Some(Stroke::new(1.0, stroke)));
    let plus_rect = Rect::from_center_size(
        egui::pos2(add_rect.center().x - 14.0, add_rect.center().y),
        Vec2::splat(13.0),
    );
    cx.icon(ui, "Plus", plus_rect, fg);
    painter.text(
        egui::pos2(add_rect.center().x - 4.0, add_rect.center().y),
        Align2::LEFT_CENTER,
        "加入",
        fonts::regular(11.0),
        fg,
    );
    rounded_rect(&painter, copy_rect, 6, fill, Some(Stroke::new(1.0, stroke)));
    cx.icon(
        ui,
        "Copy",
        Rect::from_center_size(copy_rect.center(), Vec2::splat(13.0)),
        fg,
    );
    if fav_resp.clicked() {
        return Some(CardClick::Favorite);
    }
    if add_resp.clicked() {
        return Some(CardClick::Add);
    }
    if copy_resp.clicked() {
        return Some(CardClick::Copy);
    }
    if cover_resp.clicked() {
        return Some(CardClick::Select);
    }
    None
}

fn gallery_scroll(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
) {
    let section = state.anima_library.gallery.section;
    let width = ui.available_width();

    if let Some(pick) = state.anima_library.random_pick.clone() {
        random_pick_banner(ui, cx, state, theme, &pick, width, now);
        ui.add_space(10.0);
    }

    let kind = section.data_kind();
    let loading = state.anima_library.loading.contains(&kind);
    let error = state.anima_library.errors.get(&kind).cloned();
    let has_data = gallery_source(&state.anima_library.data, section).is_some();

    if !has_data {
        if let Some(err) = error {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 120.0), Sense::hover());
            let painter = ui.painter().clone();
            painter.text(
                egui::pos2(rect.center().x, rect.center().y - 14.0),
                Align2::CENTER_CENTER,
                err,
                fonts::regular(13.0),
                theme.danger(),
            );
            let btn_w = 96.0;
            let btn_rect = Rect::from_center_size(
                egui::pos2(rect.center().x - btn_w / 2.0, rect.center().y + 22.0),
                Vec2::new(btn_w, 30.0),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(btn_rect)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            if button_sized(
                &mut child,
                cx,
                ButtonKind::Secondary,
                ButtonSize::Sm,
                "重试",
                Some("RefreshCw"),
                true,
            )
            .clicked()
            {
                state.anima_library_retry(ctx, kind);
            }
        } else if loading || !state.anima_library.errors.contains_key(&kind) {
            empty_state(
                ui,
                theme,
                width,
                &format!("正在加载{}词库…", section.label()),
            );
        }
        return;
    }

    let Some(index) = state.anima_library.index.clone() else {
        return;
    };
    let page_size = state.anima_library.gallery.page_size.max(1) as usize;
    let page_count = index.order.len().div_ceil(page_size).max(1);
    let page = state.anima_library.page.clamp(1, page_count);
    let start = (page - 1) * page_size;
    let end = (start + page_size).min(index.order.len());
    let page_indices = &index.order[start..end];

    if page_indices.is_empty() {
        empty_state(ui, theme, width, "没有匹配的词条，试试清空搜索或切换筛选");
    } else {
        let min_w = 150.0;
        let gap = 12.0;
        let cols = (((width + gap) / (min_w + gap)).floor() as usize).max(1);
        let card_w = ((width - gap * (cols - 1) as f32) / cols as f32)
            .floor()
            .max(100.0);
        let ratio = if matches!(
            section,
            AnimaLibrarySection::Artist | AnimaLibrarySection::Character
        ) {
            4.0 / 3.0
        } else {
            3.0 / 2.0
        };
        let favorites: HashSet<String> = state
            .anima_library
            .favorites
            .items
            .get(section.as_str())
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .collect();
        let selected: HashSet<String> = state.anima_library.selected.clone();
        let mut actions: Vec<(CardClick, AnimaGalleryItem)> = Vec::new();
        for row_start in (0..page_indices.len()).step_by(cols) {
            let row_items: Vec<AnimaGalleryItem> =
                match gallery_source(&state.anima_library.data, section) {
                    Some(source) => page_indices
                        .iter()
                        .skip(row_start)
                        .take(cols)
                        .map(|idx| source.item(*idx as usize))
                        .collect(),
                    None => continue,
                };
            let row_body_h = row_items
                .iter()
                .map(|item| gallery_body_h(ui, theme, item, card_w))
                .fold(0.0_f32, f32::max);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for item in &row_items {
                    if !item.preview.is_empty() {
                        state.ensure_image(ctx, &item.preview);
                    }
                    let tex = state
                        .textures
                        .get(&item.preview)
                        .map(|texture| (texture.id(), texture.resolution_vec2()));
                    let is_selected = selected.contains(&item.key);
                    let is_favorite = favorites.contains(&item.key);
                    if let Some(click) = gallery_card(
                        ui,
                        cx,
                        theme,
                        item,
                        is_selected,
                        is_favorite,
                        ratio,
                        card_w,
                        row_body_h,
                        tex,
                    ) {
                        actions.push((click, item.clone()));
                    }
                }
            });
            ui.add_space(gap);
        }
        for (click, item) in actions {
            match click {
                CardClick::Select => {
                    if !state.anima_library.selected.remove(&item.key) {
                        state.anima_library.selected.insert(item.key.clone());
                    }
                }
                CardClick::Favorite => {
                    state.anima_library_toggle_favorite(section, &item.key);
                }
                CardClick::Add => {
                    state.anima_library_add_to_composer(section, &item.tokens);
                    state.push_toast(
                        xyz_ui::widgets::ToastKind::Success,
                        "已加入拼接台",
                        format!("{} → {}", item.title, section.label()),
                        now,
                    );
                }
                CardClick::Copy => {
                    ctx.copy_text(item.tokens.join(", "));
                    state.push_toast(
                        xyz_ui::widgets::ToastKind::Success,
                        "已复制",
                        item.title.clone(),
                        now,
                    );
                }
            }
        }
    }

    ui.add_space(4.0);
    let page_all_selected = !page_indices.is_empty()
        && page_indices.iter().all(|idx| {
            gallery_source(&state.anima_library.data, section)
                .map(|source| {
                    state
                        .anima_library
                        .selected
                        .contains(&source.key(*idx as usize))
                })
                .unwrap_or(false)
        });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "首页",
            None,
            page > 1,
        )
        .clicked()
        {
            state.anima_library.page = 1;
        }
        if toggle_action(ui, cx, "", Some("ChevronLeft"), false, page > 1).clicked() {
            state.anima_library.page = page.saturating_sub(1).max(1);
        }
        ui.label(
            egui::RichText::new(format!("{page} / {page_count}"))
                .font(fonts::regular(12.0))
                .color(theme.muted()),
        );
        if toggle_action(ui, cx, "", Some("ChevronRight"), false, page < page_count).clicked() {
            state.anima_library.page = (page + 1).min(page_count);
        }
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "末页",
            None,
            page < page_count,
        )
        .clicked()
        {
            state.anima_library.page = page_count;
        }
        let label = if page_all_selected {
            "取消本页"
        } else {
            "全选本页"
        };
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            label,
            None,
            true,
        )
        .clicked()
        {
            let keys: Vec<String> = page_indices
                .iter()
                .filter_map(|idx| {
                    gallery_source(&state.anima_library.data, section)
                        .map(|source| source.key(*idx as usize))
                })
                .collect();
            if page_all_selected {
                for key in keys {
                    state.anima_library.selected.remove(&key);
                }
            } else {
                for key in keys {
                    state.anima_library.selected.insert(key);
                }
            }
        }
    });
}

fn empty_state(ui: &mut Ui, theme: &Theme, width: f32, text: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 90.0), Sense::hover());
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        fonts::regular(13.0),
        theme.muted(),
    );
}

fn random_pick_banner(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    pick: &AnimaGalleryItem,
    width: f32,
    now: f64,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 68.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        10,
        theme.accent_soft(),
        Some(Stroke::new(1.0, theme.accent())),
    );
    let mut x = rect.left() + 10.0;
    painter.text(
        egui::pos2(x, rect.center().y),
        Align2::LEFT_CENTER,
        "随机结果",
        fonts::regular(12.0),
        theme.muted(),
    );
    x += 64.0;
    let thumb = Rect::from_min_size(egui::pos2(x, rect.center().y - 26.0), Vec2::new(40.0, 52.0));
    painter.rect_filled(thumb, egui::CornerRadius::same(6), theme.surface_alt());
    if !pick.preview.is_empty() {
        state.ensure_image(ui.ctx(), &pick.preview);
        if let Some((tex_id, size)) = state
            .textures
            .get(&pick.preview)
            .map(|texture| (texture.id(), texture.resolution_vec2()))
        {
            let (u0, v0, u1, v1) = cover_uv(size, thumb.size());
            rounded_image(
                &painter,
                tex_id,
                thumb,
                egui::CornerRadius::same(6),
                Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1)),
                Color32::WHITE,
            );
        }
    }
    x += 50.0;
    let text_w = (rect.right() - x - 220.0).max(80.0);
    let title = ellipsize(ui, &pick.title, fonts::bold(13.0), text_w);
    painter.text(
        egui::pos2(x, rect.center().y - 10.0),
        Align2::LEFT_CENTER,
        title,
        fonts::bold(13.0),
        theme.text(),
    );
    if !pick.subtitle.is_empty() {
        let sub = ellipsize(ui, &pick.subtitle, fonts::regular(11.0), text_w);
        painter.text(
            egui::pos2(x, rect.center().y + 10.0),
            Align2::LEFT_CENTER,
            sub,
            fonts::regular(11.0),
            theme.muted(),
        );
    }
    let mut actions_x = rect.right() - 10.0;
    let close_w = 64.0;
    actions_x -= close_w;
    let close_rect = Rect::from_min_size(
        egui::pos2(actions_x, rect.center().y - 15.0),
        Vec2::new(close_w, 30.0),
    );
    let add_w = 108.0;
    actions_x -= 8.0 + add_w;
    let add_rect = Rect::from_min_size(
        egui::pos2(actions_x, rect.center().y - 15.0),
        Vec2::new(add_w, 30.0),
    );
    let mut add_child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(add_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    if button_sized(
        &mut add_child,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "加入拼接台",
        None,
        true,
    )
    .clicked()
    {
        let section = state.anima_library.gallery.section;
        state.anima_library_add_to_composer(section, &pick.tokens);
        state.push_toast(
            xyz_ui::widgets::ToastKind::Success,
            "已加入拼接台",
            format!("{} → {}", pick.title, section.label()),
            now,
        );
    }
    let mut close_child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(close_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    if button_sized(
        &mut close_child,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "关闭",
        None,
        true,
    )
    .clicked()
    {
        state.anima_library.random_pick = None;
    }
}

fn selection_bar(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
) {
    let section = state.anima_library.gallery.section;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 50.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        10,
        theme.surface(),
        Some(Stroke::new(1.0, theme.border_strong())),
    );
    let count = state.anima_library.selected.len();
    painter.text(
        egui::pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        format!("已选 {count} 条"),
        fonts::bold(12.0),
        theme.text(),
    );
    let mut x = rect.left() + 110.0;
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(Rect::from_min_size(
                egui::pos2(x, rect.center().y - 15.0),
                Vec2::new(rect.width() - 120.0, 30.0),
            ))
            .layout(Layout::left_to_right(Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 8.0;
    let selected_items = |state: &AppState| -> Vec<AnimaGalleryItem> {
        let Some(source) = gallery_source(&state.anima_library.data, section) else {
            return Vec::new();
        };
        (0..source.len())
            .filter_map(|idx| {
                let key = source.key(idx);
                if state.anima_library.selected.contains(&key) {
                    Some(source.item(idx))
                } else {
                    None
                }
            })
            .collect()
    };
    if button_sized(
        &mut child,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "加入拼接台",
        None,
        true,
    )
    .clicked()
    {
        let items = selected_items(state);
        let tokens: Vec<String> = items.iter().flat_map(|item| item.tokens.clone()).collect();
        state.anima_library_add_to_composer(section, &tokens);
        state.push_toast(
            xyz_ui::widgets::ToastKind::Success,
            "已加入拼接台",
            format!("{} 条 → {}", items.len(), section.label()),
            now,
        );
    }
    if button_sized(
        &mut child,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "复制",
        None,
        true,
    )
    .clicked()
    {
        let items = selected_items(state);
        let text = items
            .iter()
            .flat_map(|item| item.tokens.clone())
            .collect::<Vec<_>>()
            .join(", ");
        ctx.copy_text(text);
        state.push_toast(
            xyz_ui::widgets::ToastKind::Success,
            "已复制选中词条",
            format!("{} 条", items.len()),
            now,
        );
    }
    if button_sized(
        &mut child,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "收藏",
        None,
        true,
    )
    .clicked()
    {
        let keys: Vec<String> = selected_items(state)
            .into_iter()
            .map(|item| item.key)
            .collect();
        state.anima_library_set_favorites(section, &keys, true);
        state.push_toast(
            xyz_ui::widgets::ToastKind::Success,
            "已收藏",
            format!("{} 条", keys.len()),
            now,
        );
    }
    if button_sized(
        &mut child,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "取消收藏",
        None,
        true,
    )
    .clicked()
    {
        let keys: Vec<String> = selected_items(state)
            .into_iter()
            .map(|item| item.key)
            .collect();
        state.anima_library_set_favorites(section, &keys, false);
        state.push_toast(
            xyz_ui::widgets::ToastKind::Success,
            "已取消收藏",
            format!("{} 条", keys.len()),
            now,
        );
    }
    if button_sized(
        &mut child,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        "清空",
        None,
        true,
    )
    .clicked()
    {
        state.anima_library.selected.clear();
    }
    let _ = x;
    x += 0.0;
    let _ = x;
}

/* ---------------------------- 拼接台 ---------------------------- */

/// 拼接台 UI 的宿主：Anima 词库的「拼接台」与独立的「Anima 工作台」共用同一套
/// 分区卡片 / 画师快取 / 预览面板，只是读写的持久化状态与按钮去向不同。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComposerTarget {
    Library,
    Workbench,
}

fn composer_values(state: &AppState, target: ComposerTarget) -> &AnimaComposerValues {
    match target {
        ComposerTarget::Library => &state.anima_library.composer.values,
        ComposerTarget::Workbench => &state.workbench.values,
    }
}

fn composer_values_mut(state: &mut AppState, target: ComposerTarget) -> &mut AnimaComposerValues {
    match target {
        ComposerTarget::Library => &mut state.anima_library.composer.values,
        ComposerTarget::Workbench => &mut state.workbench.values,
    }
}

fn composer_dedupe(state: &AppState, target: ComposerTarget) -> bool {
    match target {
        ComposerTarget::Library => state.anima_library.composer.dedupe,
        ComposerTarget::Workbench => state.workbench.dedupe,
    }
}

fn composer_set_dedupe(state: &mut AppState, target: ComposerTarget, value: bool) {
    match target {
        ComposerTarget::Library => state.anima_library.composer.dedupe = value,
        ComposerTarget::Workbench => state.workbench.dedupe = value,
    }
}

fn composer_persist(state: &mut AppState, target: ComposerTarget) {
    match target {
        ComposerTarget::Library => state.persist_anima_composer(),
        ComposerTarget::Workbench => state.persist_workbench(),
    }
}

fn composer_view(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
) {
    let width = ui.available_width();
    let stacked = width < 1180.0;
    if stacked {
        composer_sections_for(
            ui,
            cx,
            state,
            theme,
            ctx,
            now,
            width,
            ComposerTarget::Library,
        );
        ui.add_space(12.0);
        composer_preview_for(
            ui,
            cx,
            state,
            theme,
            ctx,
            now,
            width,
            ComposerTarget::Library,
        );
    } else {
        let left_w = width - 340.0 - 16.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.vertical(|ui| {
                ui.set_width(left_w);
                composer_sections_for(
                    ui,
                    cx,
                    state,
                    theme,
                    ctx,
                    now,
                    left_w,
                    ComposerTarget::Library,
                );
            });
            ui.vertical(|ui| {
                ui.set_width(340.0);
                composer_preview_for(
                    ui,
                    cx,
                    state,
                    theme,
                    ctx,
                    now,
                    340.0,
                    ComposerTarget::Library,
                );
            });
        });
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn composer_sections_for(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
    width: f32,
    target: ComposerTarget,
) {
    let _ = now;
    ui.label(
        egui::RichText::new(
            "输出顺序（Anima 官方）：质量 → 画师 → 角色 → 服装 → 背景 → 姿势 → 额外",
        )
        .font(fonts::regular(12.0))
        .color(theme.muted()),
    );
    ui.add_space(6.0);
    let counts = xyz_core::anima_library::composer_tokens(composer_values(state, target));
    let mut changed = false;
    for slot in ComposerSlot::ORDER {
        let value = composer_values(state, target).get(slot).to_owned();
        let count = counts.get(&slot).map(|list| list.len()).unwrap_or(0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
        let _ = rect;
        let mut frame_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_size(ui.cursor().min, Vec2::new(width, 10.0)))
                .layout(Layout::top_down(Align::LEFT)),
        );
        let _ = &mut frame_ui;
        let start = ui.cursor().top();
        ui.scope(|ui| {
            ui.set_width(width);
            let card_rect = Rect::from_min_size(
                egui::pos2(ui.cursor().left(), start),
                Vec2::new(width, 10.0),
            );
            let _ = card_rect;
            egui::Frame::new()
                .fill(theme.surface())
                .stroke(Stroke::new(1.0, theme.border()))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_width(width - 24.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(slot.label())
                                    .font(fonts::bold(13.0))
                                    .color(theme.text()),
                            );
                            ui.label(
                                egui::RichText::new(slot.hint())
                                    .font(fonts::regular(11.0))
                                    .color(theme.muted()),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if toggle_action(ui, cx, "", Some("Eraser"), false, !value.is_empty())
                                .clicked()
                            {
                                composer_values_mut(state, target).set(slot, String::new());
                                changed = true;
                            }
                            if let Some(section) = slot.section() {
                                if button_sized(
                                    ui,
                                    cx,
                                    ButtonKind::Secondary,
                                    ButtonSize::Sm,
                                    "词库",
                                    Some("LibraryBig"),
                                    true,
                                )
                                .clicked()
                                {
                                    match target {
                                        ComposerTarget::Library => {
                                            state.anima_library.gallery.section = section;
                                            state.anima_library.gallery.active_view =
                                                AnimaLibraryView::Gallery;
                                            state.anima_library_reset_gallery_filters();
                                            state.persist_anima_gallery();
                                            state.anima_library_retain(&[section.data_kind()]);
                                            state.anima_library_ensure(ctx, section.data_kind());
                                        }
                                        ComposerTarget::Workbench => {
                                            state.workbench_open_gallery(ctx);
                                        }
                                    }
                                }
                            }
                            ui.label(
                                egui::RichText::new(format!("{count} 个词条"))
                                    .font(fonts::regular(11.0))
                                    .color(theme.muted()),
                            );
                        });
                    });
                    ui.add_space(4.0);
                    let mut buffer = value.clone();
                    if text_area(ui, theme, &mut buffer, slot.placeholder(), 3, width - 24.0)
                        .changed()
                    {
                        composer_values_mut(state, target).set(slot, buffer);
                        changed = true;
                    }
                    if slot == ComposerSlot::Artist {
                        ui.add_space(6.0);
                        artist_picker_for(ui, cx, state, theme, ctx, width - 24.0, target);
                    }
                });
        });
        ui.add_space(10.0);
    }
    if changed {
        composer_persist(state, target);
    }
}

fn artist_picker_for(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    width: f32,
    target: ComposerTarget,
) {
    let mut query = state.anima_library.artist_query.clone();
    let total = state
        .anima_library
        .artists_sorted
        .as_ref()
        .map(|list| list.len())
        .unwrap_or(0);
    let loading = state.anima_library.artist_loading;
    let mut focused = false;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        rect,
        8,
        theme.input_bg(),
        Some(Stroke::new(1.0, theme.border())),
    );
    cx.icon(
        ui,
        "Search",
        Rect::from_center_size(
            egui::pos2(rect.left() + 16.0, rect.center().y),
            Vec2::splat(13.0),
        ),
        theme.muted(),
    );
    let edit_rect = Rect::from_min_max(
        egui::pos2(rect.left() + 28.0, rect.top() + 3.0),
        egui::pos2(rect.right() - 70.0, rect.bottom() - 3.0),
    );
    let response = ui.put(
        edit_rect,
        egui::TextEdit::singleline(&mut query)
            .hint_text(
                egui::RichText::new("搜画师（英文名 / 别号），点一下加入画师区")
                    .color(theme.muted()),
            )
            .font(fonts::regular(12.0))
            .text_color(theme.text())
            .frame(egui::Frame::NONE),
    );
    if response.gained_focus() {
        focused = true;
    }
    if response.changed() {
        state.anima_library.artist_query = query.clone();
        state.anima_library.artist_open = true;
        state.anima_library_artist_ensure(ctx);
    }
    if focused {
        state.anima_library.artist_open = true;
        state.anima_library_artist_ensure(ctx);
    }
    let total_label = if loading {
        "载入中…".to_owned()
    } else if total > 0 {
        format!("{total} 位")
    } else {
        "4 万位".to_owned()
    };
    painter.text(
        egui::pos2(rect.right() - 10.0, rect.center().y),
        Align2::RIGHT_CENTER,
        total_label,
        fonts::regular(11.0),
        theme.muted(),
    );
    if state.anima_library.artist_open {
        let error = state.anima_library.artist_error.clone();
        let results = state.anima_library.artist_results.clone();
        let has_artists = state.anima_library.artists_sorted.is_some();
        let list_w = width.min(420.0);
        let item_h = 30.0;
        let rows = if error.is_some() || !has_artists || results.is_empty() {
            1
        } else {
            results.len()
        };
        let list_h = rows as f32 * item_h + 8.0;
        let (list_rect, _) = ui.allocate_exact_size(Vec2::new(list_w, list_h), Sense::hover());
        let painter = ui.painter().clone();
        rounded_rect(
            &painter,
            list_rect,
            8,
            theme.surface(),
            Some(Stroke::new(1.0, theme.border_strong())),
        );
        if let Some(err) = error {
            painter.text(
                egui::pos2(list_rect.left() + 10.0, list_rect.top() + 18.0),
                Align2::LEFT_CENTER,
                err,
                fonts::regular(12.0),
                theme.danger(),
            );
        } else if !has_artists {
            painter.text(
                egui::pos2(list_rect.left() + 10.0, list_rect.top() + 18.0),
                Align2::LEFT_CENTER,
                "载入画师库…",
                fonts::regular(12.0),
                theme.muted(),
            );
        } else if results.is_empty() {
            painter.text(
                egui::pos2(list_rect.left() + 10.0, list_rect.top() + 18.0),
                Align2::LEFT_CENTER,
                "没有匹配的画师",
                fonts::regular(12.0),
                theme.muted(),
            );
        } else {
            let mut clicked: Option<AnimaArtist> = None;
            for (idx, artist) in results.iter().enumerate() {
                let row_rect = Rect::from_min_size(
                    egui::pos2(
                        list_rect.left() + 4.0,
                        list_rect.top() + 4.0 + idx as f32 * item_h,
                    ),
                    Vec2::new(list_rect.width() - 8.0, item_h),
                );
                let resp = ui.interact(
                    row_rect,
                    ui.scope_id().with(("artist-row", idx)),
                    Sense::click(),
                );
                if resp.hovered() {
                    rounded_rect(&painter, row_rect, 6, theme.surface_hover(), None);
                }
                let name = xyz_core::anima_library::unescape_artist_name(&artist.name);
                let name = ellipsize(ui, &name, fonts::regular(12.0), row_rect.width() - 110.0);
                painter.text(
                    egui::pos2(row_rect.left() + 8.0, row_rect.center().y),
                    Align2::LEFT_CENTER,
                    name,
                    fonts::regular(12.0),
                    theme.text(),
                );
                painter.text(
                    egui::pos2(row_rect.right() - 26.0, row_rect.center().y),
                    Align2::RIGHT_CENTER,
                    xyz_core::anima_library::format_thousands(artist.post_count),
                    fonts::regular(11.0),
                    theme.muted(),
                );
                cx.icon(
                    ui,
                    "Plus",
                    Rect::from_center_size(
                        egui::pos2(row_rect.right() - 12.0, row_rect.center().y),
                        Vec2::splat(13.0),
                    ),
                    theme.muted(),
                );
                if resp.clicked() {
                    clicked = Some(artist.clone());
                }
            }
            if let Some(artist) = clicked {
                let token = xyz_core::anima_library::artist_token(&artist.name);
                if !token.is_empty() {
                    let current = composer_values(state, target).artist.clone();
                    composer_values_mut(state, target).artist =
                        append_tokens_to_slot(&current, &[token]);
                    composer_persist(state, target);
                }
                state.anima_library.artist_query.clear();
                state.anima_library.artist_results_query.clear();
            }
        }
    }
    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("Anima 官方顺序：质量 → 画师 → 角色 → 服装 → 背景 → 姿势 → 额外；画师统一写成 @name，排在角色之前。")
            .font(fonts::regular(11.0))
            .color(theme.muted()),
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn composer_preview_for(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
    width: f32,
    target: ComposerTarget,
) {
    let _ = ctx;
    let values = composer_values(state, target).clone();
    let dedupe = composer_dedupe(state, target);
    let preview = build_composer_preview(&values, dedupe);
    let current_prompt = state.anima_tab.params.base.positive_prompt.clone();
    egui::Frame::new()
        .fill(theme.surface_alt())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(width - 24.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("拼接预览")
                        .font(fonts::bold(13.0))
                        .color(theme.text()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("{} 字符", preview.chars().count()))
                            .font(fonts::regular(11.0))
                            .color(theme.muted()),
                    );
                });
            });
            ui.add_space(4.0);
            readonly_text_area(ui, theme, &preview, 6, width - 24.0);
            ui.add_space(4.0);
            let mut dedupe_value = dedupe;
            if checkbox(ui, theme, &mut dedupe_value, "去重（忽略大小写）").changed() {
                composer_set_dedupe(state, target, dedupe_value);
                composer_persist(state, target);
            }
            ui.add_space(6.0);
            let has_preview = !preview.is_empty();
            let has_any = !values.is_empty();
            let half = (width - 24.0 - 8.0) / 2.0;
            if button_sized(
                ui,
                cx,
                ButtonKind::Primary,
                ButtonSize::Md,
                "追加到 Anima 提示词",
                Some("Plus"),
                has_preview,
            )
            .clicked()
            {
                match target {
                    ComposerTarget::Library => state.anima_library_apply(&preview, false, now),
                    ComposerTarget::Workbench => state.workbench_apply(&preview, false, now),
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Md,
                    "覆盖",
                    Some("Replace"),
                    has_preview,
                )
                .clicked()
                {
                    match target {
                        ComposerTarget::Library => {
                            state.anima_library_apply_confirm(&preview, true, now)
                        }
                        ComposerTarget::Workbench => {
                            state.workbench_apply_confirm(&preview, true, now)
                        }
                    }
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Md,
                    "复制",
                    Some("Copy"),
                    has_preview,
                )
                .clicked()
                {
                    ui.ctx().copy_text(preview.clone());
                    state.push_toast(
                        xyz_ui::widgets::ToastKind::Success,
                        "已复制拼接结果",
                        format!("{} 字符", preview.chars().count()),
                        now,
                    );
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Md,
                    "清空",
                    Some("Eraser"),
                    has_any,
                )
                .clicked()
                {
                    match target {
                        ComposerTarget::Library => {
                            state.anima_library.confirm = Some(AnimaConfirm::ClearComposer);
                        }
                        ComposerTarget::Workbench => {
                            state.workbench_confirm =
                                Some(crate::screens::workbench::WorkbenchConfirm::ClearAll);
                        }
                    }
                }
                if target == ComposerTarget::Library
                    && button_sized(
                        ui,
                        cx,
                        ButtonKind::Secondary,
                        ButtonSize::Md,
                        "送入工作台",
                        Some("Blocks"),
                        has_any,
                    )
                    .clicked()
                {
                    state.anima_library_send_to_workbench(ui.ctx(), now);
                }
            });
            let _ = half;
            ui.add_space(10.0);
            divider(ui, theme);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("当前 Anima 提示词")
                        .font(fonts::bold(13.0))
                        .color(theme.text()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("{} 字符", current_prompt.chars().count()))
                            .font(fonts::regular(11.0))
                            .color(theme.muted()),
                    );
                });
            });
            ui.add_space(4.0);
            let shown = if current_prompt.is_empty() {
                "（空）".to_owned()
            } else {
                current_prompt
            };
            readonly_text_area(ui, theme, &shown, 4, width - 24.0);
        });
}

/* ---------------------------- 抽卡 ---------------------------- */

fn gacha_view(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
) {
    let width = ui.available_width();
    let stacked = width < 1180.0;
    if stacked {
        gacha_form(ui, cx, state, theme, ctx, now, width);
        ui.add_space(12.0);
        gacha_result(ui, cx, state, theme, ctx, now, width);
    } else {
        let left_w = 430.0;
        let right_w = width - left_w - 16.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.vertical(|ui| {
                ui.set_width(left_w);
                gacha_form(ui, cx, state, theme, ctx, now, left_w);
            });
            ui.vertical(|ui| {
                ui.set_width(right_w);
                gacha_result(ui, cx, state, theme, ctx, now, right_w);
            });
        });
    }
}

fn gacha_cell(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui, f32)) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 62.0), Sense::hover());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::LEFT)),
    );
    add(&mut child, width);
}

fn gacha_form(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
    width: f32,
) {
    let _ = now;
    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(width - 28.0);
            let inner_w = width - 28.0;
            ui.label(
                egui::RichText::new("参与随机的内容")
                    .font(fonts::bold(12.0))
                    .color(theme.muted()),
            );
            ui.add_space(6.0);
            let mut enable = state.anima_library.gacha.options.enable.clone();
            let mut changed = false;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for section in AnimaLibrarySection::ALL {
                    let on = enable.get(section);
                    if pill(ui, theme, section.label(), on).clicked() {
                        enable.set(section, !on);
                        changed = true;
                    }
                }
            });
            if changed {
                state.anima_library.gacha.options.enable = enable;
                state.persist_anima_gacha();
            }
            ui.add_space(10.0);
            let col_w = (inner_w - 10.0) / 2.0;
            let mut options = state.anima_library.gacha.options.clone();
            let mut options_changed = false;
            let label_font = fonts::regular(12.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                gacha_cell(ui, col_w, |ui, w| {
                    ui.label(egui::RichText::new("随机种子").font(label_font.clone()).color(theme.muted()));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if number_input(ui, theme, &mut options.seed, -1..=2_147_483_647, (w - 100.0).max(80.0)).changed() {
                            options_changed = true;
                        }
                        if toggle_action(ui, cx, "", Some("Dices"), false, true).clicked() {
                            options.seed = random_seed();
                            options_changed = true;
                        }
                        if toggle_action(ui, cx, "-1", None, false, true).clicked() {
                            options.seed = -1;
                            options_changed = true;
                        }
                    });
                });
                gacha_cell(ui, col_w, |ui, w| {
                    ui.label(egui::RichText::new("画师数量").font(label_font.clone()).color(theme.muted()));
                    if number_input(ui, theme, &mut options.artist_count, 0..=20, w).changed() {
                        options_changed = true;
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                gacha_cell(ui, col_w, |ui, w| {
                    ui.label(egui::RichText::new("角色种子").font(label_font.clone()).color(theme.muted()));
                    if number_input(ui, theme, &mut options.character_seed, -1..=2_147_483_647, w).changed() {
                        options_changed = true;
                    }
                });
                gacha_cell(ui, col_w, |ui, w| {
                    ui.label(egui::RichText::new("服装种子").font(label_font.clone()).color(theme.muted()));
                    if number_input(ui, theme, &mut options.clothing_seed, -1..=2_147_483_647, w).changed() {
                        options_changed = true;
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                gacha_cell(ui, col_w, |ui, w| {
                    ui.label(egui::RichText::new("角色细节").font(label_font.clone()).color(theme.muted()));
                    let mut detail = options.character_detail;
                    let opts = [
                        (AnimaCharacterDetail::Trigger, "仅触发词"),
                        (AnimaCharacterDetail::TriggerTags, "触发词 + 全部 Tags"),
                        (AnimaCharacterDetail::TriggerRandomTags, "触发词 + 随机 Tags"),
                    ];
                    if select(ui, theme, "anima-gacha-detail", &mut detail, &opts, w) {
                        options.character_detail = detail;
                        options_changed = true;
                    }
                });
                gacha_cell(ui, col_w, |ui, w| {
                    ui.label(
                        egui::RichText::new("角色随机 Tags 数")
                            .font(label_font.clone())
                            .color(theme.muted()),
                    );
                    let enabled = options.character_detail == AnimaCharacterDetail::TriggerRandomTags;
                    ui.add_enabled_ui(enabled, |ui| {
                        if number_input(ui, theme, &mut options.character_tag_count, 0..=30, w).changed() {
                            options_changed = true;
                        }
                    });
                });
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                gacha_cell(ui, col_w, |ui, w| {
                    ui.label(egui::RichText::new("服装来源").font(label_font.clone()).color(theme.muted()));
                    let mut source = options.clothing_source;
                    let opts = [
                        (AnimaClothingSource::Author, "内置服装库"),
                        (AnimaClothingSource::Danbooru, "Danbooru 标签组"),
                        (AnimaClothingSource::CharacterTags, "角色 Tags 借用"),
                        (AnimaClothingSource::Random, "随机来源"),
                    ];
                    if select(ui, theme, "anima-gacha-source", &mut source, &opts, w) {
                        options.clothing_source = source;
                        options_changed = true;
                    }
                });
                gacha_cell(ui, col_w, |ui, _w| {
                    ui.add_space(18.0);
                    if checkbox(ui, theme, &mut options.character_keep_features, "保留角色发色/瞳色").changed() {
                        options_changed = true;
                    }
                });
            });
            if options_changed {
                state.anima_library.gacha.options = options;
                state.persist_anima_gacha();
            }
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("种子只在本工具内可复现：与 ComfyUI 插件节点填同一个数字不会得到同一结果（Python 与 JS 随机流不同）。「角色种子 / 服装种子」填 -1 表示跟随主种子；填固定值可单独锁定某一区，其余继续重抽。")
                    .font(fonts::regular(12.0))
                    .color(theme.muted()),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let running = state.anima_library.gacha_running;
                if button(
                    ui,
                    cx,
                    ButtonKind::Primary,
                    if running { "抽卡中…" } else { "抽一次" },
                    Some("Wand2"),
                    !running,
                )
                .clicked()
                {
                    state.anima_library_run_gacha(ctx);
                }
                if let Some(err) = &state.anima_library.gacha_error {
                    ui.label(
                        egui::RichText::new(err)
                            .font(fonts::regular(12.0))
                            .color(theme.danger()),
                    );
                }
            });
        });
}

fn gacha_result(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
    width: f32,
) {
    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(width - 28.0);
            let inner_w = width - 28.0;
            let Some(last) = state.anima_library.gacha.last.clone() else {
                empty_state(ui, theme, inner_w, "还没有抽过。选好范围后点「抽一次」。");
                return;
            };
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("本次结果")
                        .font(fonts::bold(14.0))
                        .color(theme.text()),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("seed {}", last.used_seed))
                            .font(fonts::regular(12.0))
                            .color(theme.muted()),
                    );
                });
            });
            ui.add_space(8.0);
            for section in AnimaLibrarySection::ALL {
                let parts = last.sections.get(section);
                if parts.is_empty() {
                    continue;
                }
                ui.label(
                    egui::RichText::new(section.label())
                        .font(fonts::bold(11.0))
                        .color(theme.muted()),
                );
                ui.add_space(3.0);
                chips_wrap(ui, theme, parts, inner_w);
                ui.add_space(8.0);
            }
            let text = if last.text.is_empty() {
                "（空，所有分区都被关闭了）".to_owned()
            } else {
                last.text.clone()
            };
            readonly_text_area(ui, theme, &text, 5, inner_w);
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "锁定种子",
                    Some("Lock"),
                    true,
                )
                .clicked()
                {
                    state.anima_library.gacha.options.seed = last.used_seed;
                    state.persist_anima_gacha();
                }
                let running = state.anima_library.gacha_running;
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "再抽一次",
                    Some("Dices"),
                    !running,
                )
                .clicked()
                {
                    state.anima_library_run_gacha(ctx);
                }
                let has_text = !last.text.is_empty();
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "填入拼接台",
                    None,
                    has_text,
                )
                .clicked()
                {
                    state.anima_library_fill_composer_from_gacha(now);
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Primary,
                    ButtonSize::Sm,
                    "追加",
                    Some("Plus"),
                    has_text,
                )
                .clicked()
                {
                    state.anima_library_apply(&last.text, false, now);
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "覆盖",
                    Some("Replace"),
                    has_text,
                )
                .clicked()
                {
                    state.anima_library_apply_confirm(&last.text, true, now);
                }
            });
        });
}

fn chips_wrap(ui: &mut Ui, theme: &Theme, parts: &[String], width: f32) {
    let font = fonts::regular(11.5);
    let mut x = 0.0;
    let mut row_h = 0.0;
    let mut first = true;
    let mut pending: Vec<(String, f32)> = Vec::new();
    let flush =
        |ui: &mut Ui, pending: &mut Vec<(String, f32)>, row_h: &mut f32, first: &mut bool| {
            if pending.is_empty() {
                return;
            }
            let height = *row_h;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                for (text, w) in pending.iter() {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(*w, 22.0), Sense::hover());
                    let painter = ui.painter().clone();
                    rounded_rect(
                        &painter,
                        rect,
                        11,
                        theme.surface_alt(),
                        Some(Stroke::new(1.0, theme.border())),
                    );
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        text,
                        font.clone(),
                        theme.text(),
                    );
                }
            });
            let _ = height;
            pending.clear();
            *row_h = 0.0;
            *first = false;
        };
    for part in parts {
        let w = text_width(ui, part, font.clone()) + 16.0;
        if !first && x + w > width {
            flush(ui, &mut pending, &mut row_h, &mut first);
            x = 0.0;
        }
        x += w + 6.0;
        row_h = row_h.max(22.0);
        pending.push((part.clone(), w));
    }
    flush(ui, &mut pending, &mut row_h, &mut first);
}

/* ---------------------------- Danbooru ---------------------------- */

fn danbooru_view(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
) {
    let width = ui.available_width();
    let stacked = width < 1180.0;
    if stacked {
        danbooru_form(ui, cx, state, theme, ctx, now, width);
        ui.add_space(12.0);
        danbooru_result(ui, cx, state, theme, ctx, now, width);
    } else {
        let left_w = 380.0;
        let right_w = width - left_w - 16.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.vertical(|ui| {
                ui.set_width(left_w);
                danbooru_form(ui, cx, state, theme, ctx, now, left_w);
            });
            ui.vertical(|ui| {
                ui.set_width(right_w);
                danbooru_result(ui, cx, state, theme, ctx, now, right_w);
            });
        });
    }
}

fn ratings_select(ui: &mut Ui, theme: &Theme, ratings: &mut Vec<DanbooruRating>) -> bool {
    let summary = if ratings.is_empty() {
        "全部（不限）".to_owned()
    } else {
        DanbooruRating::ORDER
            .iter()
            .filter(|r| ratings.contains(r))
            .map(|r| r.short_label())
            .collect::<Vec<_>>()
            .join(" + ")
    };
    let mut changed = false;
    egui::ComboBox::from_id_salt("anima-danbooru-ratings")
        .selected_text(
            egui::RichText::new(summary)
                .font(fonts::regular(13.0))
                .color(theme.text()),
        )
        .width(180.0)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(ratings.is_empty(), "全部（不限）")
                .clicked()
                && !ratings.is_empty()
            {
                ratings.clear();
                changed = true;
            }
            for rating in DanbooruRating::ORDER {
                let mut on = ratings.contains(&rating);
                if ui.checkbox(&mut on, rating.label()).changed() {
                    if on {
                        if !ratings.contains(&rating) {
                            ratings.push(rating);
                        }
                    } else {
                        ratings.retain(|r| *r != rating);
                    }
                    *ratings = DanbooruRating::ORDER
                        .into_iter()
                        .filter(|r| ratings.contains(r))
                        .collect();
                    changed = true;
                }
            }
        });
    changed
}

fn danbooru_form(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
    width: f32,
) {
    let _ = now;
    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(width - 28.0);
            let inner_w = width - 28.0;
            let mut settings = state.anima_library.danbooru.settings.clone();
            let mut changed = false;
            let loading = state.anima_library.danbooru_loading;
            ui.label(
                egui::RichText::new("查询标签（空格分隔，最多 2 个普通标签）")
                    .font(fonts::regular(12.0))
                    .color(theme.muted()),
            );
            ui.add_space(4.0);
            let mut run = false;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let input_w = (inner_w - 110.0).max(120.0);
                let resp = text_input(
                    ui,
                    theme,
                    &mut settings.query,
                    "例如：1girl solo / flandre_scarlet",
                    input_w,
                );
                if resp.changed() {
                    changed = true;
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !loading {
                    run = true;
                }
                if button(
                    ui,
                    cx,
                    ButtonKind::Primary,
                    if loading { "抽取中…" } else { "抽一张" },
                    Some("Search"),
                    !loading,
                )
                .clicked()
                {
                    run = true;
                }
            });
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(10.0, 8.0);
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("分级（可多选）")
                            .font(fonts::regular(12.0))
                            .color(theme.muted()),
                    );
                    if ratings_select(ui, theme, &mut settings.ratings) {
                        changed = true;
                    }
                });
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("图片尺寸")
                            .font(fonts::regular(12.0))
                            .color(theme.muted()),
                    );
                    let mut size = settings.size;
                    let opts = DanbooruSize::ALL.map(|s| (s, s.as_str()));
                    if select(ui, theme, "anima-danbooru-size", &mut size, &opts, 120.0) {
                        settings.size = size;
                        changed = true;
                    }
                });
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                for group in DanbooruTagGroup::ORDER {
                    let mut on = settings.groups.get(group);
                    if checkbox(ui, theme, &mut on, group.label()).changed() {
                        settings.groups.set(group, on);
                        changed = true;
                    }
                }
                let mut default_block = settings.use_default_blocklist;
                let resp = checkbox(ui, theme, &mut default_block, "屏蔽上传类标签");
                if resp.changed() {
                    settings.use_default_blocklist = default_block;
                    changed = true;
                }
                resp.on_hover_text(DEFAULT_BLOCKED_TAGS.join(", "));
            });
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new("额外屏蔽词（逗号/空格分隔）")
                    .font(fonts::regular(12.0))
                    .color(theme.muted()),
            );
            ui.add_space(4.0);
            if text_input(
                ui,
                theme,
                &mut settings.block_tags,
                "例如：text, signature",
                inner_w,
            )
            .changed()
            {
                changed = true;
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                ui.label(
                    egui::RichText::new("推荐屏蔽词")
                        .font(fonts::regular(11.5))
                        .color(theme.muted()),
                );
                for preset in &RECOMMENDED_BLOCK_PRESETS {
                    let on =
                        xyz_core::anima_library::has_block_tags(&settings.block_tags, preset.tags);
                    let label = format!("{} {}", if on { "✓" } else { "+" }, preset.label);
                    if pill(ui, theme, &label, on)
                        .on_hover_text(preset.tags.join(", "))
                        .clicked()
                    {
                        settings.block_tags = toggle_block_tags(&settings.block_tags, preset.tags);
                        changed = true;
                    }
                }
            });
            if let Some(err) = &state.anima_library.danbooru_error {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(err)
                        .font(fonts::regular(12.0))
                        .color(theme.danger()),
                );
            }
            if changed {
                state.anima_library.danbooru.settings = settings;
                state.persist_anima_danbooru();
            }
            if run {
                state.anima_library_run_danbooru(ctx);
            }
        });
}

fn danbooru_image_candidates(last: &DanbooruSnapshot) -> Vec<String> {
    let raw: Vec<String> = match &last.image_urls {
        Some(list) if !list.is_empty() => list.clone(),
        _ => [Some(last.image_url.clone()), last.file_url.clone()]
            .into_iter()
            .flatten()
            .collect(),
    };
    let mut urls: Vec<String> = Vec::new();
    for url in raw {
        if !url.is_empty() && !urls.contains(&url) {
            urls.push(url);
        }
    }
    urls.iter().map(|u| proxied_danbooru_image_url(u)).collect()
}

fn danbooru_result(
    ui: &mut Ui,
    cx: &mut UiCtx,
    state: &mut AppState,
    theme: &Theme,
    ctx: &Context,
    now: f64,
    width: f32,
) {
    egui::Frame::new()
        .fill(theme.surface())
        .stroke(Stroke::new(1.0, theme.border()))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(width - 28.0);
            let inner_w = width - 28.0;
            let Some(last) = state.anima_library.danbooru.last.clone() else {
                empty_state(
                    ui,
                    theme,
                    inner_w,
                    "输入标签后抽一张随机图。抽到的标签会按画师 / 角色 / 作品 / 普通分组显示，可直接写入提示词。",
                );
                return;
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                let link = format!("#{}", last.id);
                let link_resp = ui.add(
                    egui::Label::new(
                        egui::RichText::new(link)
                            .font(fonts::bold(13.0))
                            .color(theme.info()),
                    )
                    .sense(Sense::click()),
                );
                if link_resp.clicked() {
                    xyz_platform::shell::open_url(&last.post_url);
                }
                ui.label(
                    egui::RichText::new(format!("rating {}", if last.rating.is_empty() { "?" } else { &last.rating }))
                        .font(fonts::regular(12.0))
                        .color(theme.muted()),
                );
                if let (Some(w), Some(h)) = (last.width, last.height) {
                    ui.label(
                        egui::RichText::new(format!("{w} × {h}"))
                            .font(fonts::regular(12.0))
                            .color(theme.muted()),
                    );
                }
            });
            ui.add_space(8.0);
            let candidates = danbooru_image_candidates(&last);
            let attempt = state
                .anima_library
                .danbooru_image_attempt
                .min(candidates.len().saturating_sub(1));
            let image_url = candidates.get(attempt).cloned().unwrap_or_default();
            if !image_url.is_empty() && state.failed_images.contains(&image_url) {
                if attempt + 1 < candidates.len() {
                    state.anima_library.danbooru_image_attempt = attempt + 1;
                } else {
                    state.anima_library.danbooru_image_failed = true;
                }
            }
            let image_failed = state.anima_library.danbooru_image_failed || image_url.is_empty();
            let area_h = (ui.ctx().content_rect().height() * 0.52).clamp(280.0, 520.0);
            let (area, _) = ui.allocate_exact_size(Vec2::new(inner_w, area_h), Sense::hover());
            let painter = ui.painter().clone();
            rounded_rect(
                &painter,
                area,
                10,
                theme.surface_alt(),
                Some(Stroke::new(1.0, theme.border())),
            );
            if image_failed {
                painter.text(
                    egui::pos2(area.center().x, area.center().y - 30.0),
                    Align2::CENTER_CENTER,
                    "图片加载失败（Danbooru 图片 CDN 可能不可达）",
                    fonts::regular(13.0),
                    theme.muted(),
                );
                let link_resp = ui.interact(
                    Rect::from_center_size(egui::pos2(area.center().x, area.center().y + 2.0), Vec2::new(220.0, 24.0)),
                    ui.scope_id().with("danbooru-open"),
                    Sense::click(),
                );
                painter.text(
                    egui::pos2(area.center().x, area.center().y + 2.0),
                    Align2::CENTER_CENTER,
                    "在 Danbooru 打开原图",
                    fonts::bold(13.0),
                    theme.info(),
                );
                if link_resp.clicked() {
                    xyz_platform::shell::open_url(&last.post_url);
                }
                let retry_rect = Rect::from_center_size(
                    egui::pos2(area.center().x - 40.0, area.center().y + 44.0),
                    Vec2::new(80.0, 30.0),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(retry_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                if button_sized(
                    &mut child,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "重试",
                    None,
                    true,
                )
                .clicked()
                {
                    state.anima_library.danbooru_image_failed = false;
                    state.anima_library.danbooru_image_attempt = 0;
                    state.failed_images.remove(&image_url);
                }
            } else {
                state.ensure_image(ctx, &image_url);
                if let Some((tex_id, size)) = state
                    .textures
                    .get(&image_url)
                    .map(|texture| (texture.id(), texture.resolution_vec2()))
                {
                    let dest = contain_rect(area.shrink(6.0), size);
                    rounded_image(
                        &painter,
                        tex_id,
                        dest,
                        egui::CornerRadius::same(8),
                        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    cx.icon(
                        ui,
                        "ImageIcon",
                        Rect::from_center_size(area.center(), Vec2::splat(34.0)),
                        theme.muted(),
                    );
                }
            }
            ui.add_space(10.0);
            for group in DanbooruTagGroup::ORDER {
                let text = last.groups.get(group);
                if text.is_empty() {
                    continue;
                }
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(group.label())
                            .font(fonts::bold(11.0))
                            .color(theme.muted()),
                    );
                    if toggle_action(ui, cx, "", Some("Copy"), false, true)
                        .on_hover_text("复制该组")
                        .clicked()
                    {
                        ui.ctx().copy_text(text.to_owned());
                        state.push_toast(
                            xyz_ui::widgets::ToastKind::Success,
                            "已复制",
                            group.label().to_owned(),
                            now,
                        );
                    }
                });
                ui.add_space(3.0);
                let tags: Vec<String> = text.split(", ").map(str::to_owned).collect();
                chips_wrap(ui, theme, &tags, inner_w);
                ui.add_space(8.0);
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                let has_prompt = !last.prompt.is_empty();
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Primary,
                    ButtonSize::Sm,
                    "追加到提示词",
                    None,
                    has_prompt,
                )
                .clicked()
                {
                    state.anima_library_apply(&last.prompt, false, now);
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "覆盖",
                    None,
                    has_prompt,
                )
                .clicked()
                {
                    state.anima_library_apply_confirm(&last.prompt, true, now);
                }
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "填入拼接台",
                    None,
                    has_prompt,
                )
                .clicked()
                {
                    state.anima_library_fill_composer_extra(&last.prompt, now);
                }
                let uploading = state.anima_library.danbooru_uploading;
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    if uploading { "上传中…" } else { "设为 Anima 参考图" },
                    Some("ImageDown"),
                    !uploading,
                )
                .clicked()
                {
                    state.anima_library_use_danbooru_reference(ctx, last.clone());
                }
                let loading = state.anima_library.danbooru_loading;
                if button_sized(
                    ui,
                    cx,
                    ButtonKind::Secondary,
                    ButtonSize::Sm,
                    "换一张",
                    None,
                    !loading,
                )
                .clicked()
                {
                    state.anima_library_run_danbooru(ctx);
                }
            });
        });
}

/* ---------------------------- 确认弹窗 ---------------------------- */

fn confirm_modal(ctx: &Context, cx: &mut UiCtx, state: &mut AppState, now: f64) {
    let Some(confirm) = state.anima_library.confirm.clone() else {
        return;
    };
    let theme = cx.theme.clone();
    let (title, message, confirm_label) = match &confirm {
        AnimaConfirm::OverwritePrompt { message, .. } => {
            ("覆盖 Anima 提示词", message.clone(), "覆盖")
        }
        AnimaConfirm::ClearComposer => (
            "清空分区",
            "确定清空七个分区的全部内容吗？".to_owned(),
            "清空",
        ),
        AnimaConfirm::FillComposerFromGacha => (
            "覆盖拼接台分区",
            "抽卡结果会替换画师 / 角色 / 服装 / 背景 / 姿势五个分区（质量与额外提示词保留）。"
                .to_owned(),
            "覆盖",
        ),
    };
    let (outcome, result) = modal(
        ctx,
        cx,
        Id::unique("anima-confirm-modal"),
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
            state.anima_library.confirm = None;
            match confirm {
                AnimaConfirm::OverwritePrompt { text, .. } => {
                    state.anima_library_apply(&text, true, now);
                }
                AnimaConfirm::ClearComposer => {
                    state.anima_library.composer.values = AnimaComposerValues::default();
                    state.persist_anima_composer();
                }
                AnimaConfirm::FillComposerFromGacha => {
                    if let Some(last) = state.anima_library.gacha.last.clone() {
                        state.anima_library_do_fill_composer(&last, now);
                    }
                }
            }
        }
        Some(false) => state.anima_library.confirm = None,
        None => {
            if outcome.closed || !outcome.open {
                state.anima_library.confirm = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn test_state() -> AppState {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let api = LocalApi::new("http://127.0.0.1:1");
        AppState::new(api, runtime.handle().clone(), false)
    }

    fn sample_artists() -> Arc<Vec<AnimaArtist>> {
        Arc::new(vec![
            AnimaArtist {
                id: "1".into(),
                name: "dairi".into(),
                post_count: 100,
                uniqueness_score: None,
            },
            AnimaArtist {
                id: "2".into(),
                name: "hammer \\(sunset beach\\)".into(),
                post_count: 50,
                uniqueness_score: None,
            },
        ])
    }

    fn sample_characters() -> Arc<Vec<AnimaCharacter>> {
        Arc::new(vec![
            AnimaCharacter {
                name: "hatsune miku".into(),
                copyright: "vocaloid".into(),
                post_count: 100,
                gender: Some("1girl".into()),
                hair: Some("blue".into()),
                eye: Some("blue".into()),
            },
            AnimaCharacter {
                name: "kaito".into(),
                copyright: "vocaloid".into(),
                post_count: 40,
                gender: Some("1boy".into()),
                hair: Some("blue".into()),
                eye: Some("blue".into()),
            },
        ])
    }

    #[test]
    fn apply_ui_state_reads_anima_library_keys() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.apply_ui_state(
            &ctx,
            &json!({
                "data": {
                    "comfyui_anima_gallery": {
                        "version": 1, "activeView": "gacha", "section": "clothing",
                        "sort": "random", "pageSize": 24, "favoritesOnly": true
                    },
                    "comfyui_anima_favorites": {
                        "version": 1, "items": { "artist": ["artist:1", "artist:1", 42] }
                    },
                    "comfyui_anima_composer": {
                        "version": 1, "values": { "quality": "masterpiece", "artist": "dairi" },
                        "dedupe": true, "applyMode": "replace"
                    },
                    "comfyui_anima_gacha": {
                        "version": 1, "options": { "seed": 42, "artistCount": 3 },
                        "last": { "text": "a, b", "sections": { "artist": ["@dairi"] }, "usedSeed": 42 }
                    },
                    "comfyui_anima_danbooru": {
                        "version": 1,
                        "settings": { "query": "rating:explicit 1girl", "size": "original" },
                        "last": { "id": 123, "imageUrl": "https://cdn.donmai.us/a.jpg", "prompt": "1girl" }
                    },
                    "comfyui_workbench": {
                        "version": 1, "values": { "extra": "depth of field" }, "dedupe": false
                    }
                }
            }),
        );
        let lib = &state.anima_library;
        assert_eq!(lib.gallery.active_view, AnimaLibraryView::Gacha);
        assert_eq!(lib.gallery.section, AnimaLibrarySection::Clothing);
        assert_eq!(lib.gallery.sort, AnimaGallerySort::Random);
        assert_eq!(lib.gallery.page_size, 24);
        assert!(lib.gallery.favorites_only);
        assert_eq!(
            lib.favorites.items.get("artist").unwrap(),
            &vec!["artist:1".to_owned()]
        );
        assert_eq!(lib.composer.values.quality, "masterpiece");
        assert_eq!(lib.composer.values.artist, "dairi");
        assert!(lib.composer.dedupe);
        assert_eq!(lib.composer.apply_mode, "replace");
        assert_eq!(lib.gacha.options.seed, 42);
        assert_eq!(lib.gacha.options.artist_count, 3);
        assert_eq!(lib.gacha.last.as_ref().unwrap().text, "a, b");
        assert_eq!(lib.danbooru.settings.query, "1girl");
        assert_eq!(lib.danbooru.settings.ratings, vec![DanbooruRating::E]);
        assert_eq!(lib.danbooru.settings.size, DanbooruSize::Original);
        assert_eq!(lib.danbooru.last.as_ref().unwrap().id, 123);
        assert_eq!(state.workbench.values.extra, "depth of field");
    }

    #[test]
    fn gallery_index_filters_sorts_and_paginates() {
        let mut state = test_state();
        state.anima_library.data.artists = Some(sample_artists());
        state.anima_library.gallery.section = AnimaLibrarySection::Artist;
        state.ensure_anima_gallery_index();
        let index = state.anima_library.index.as_ref().unwrap();
        assert_eq!(index.total, 2);
        assert_eq!(index.order, vec![0, 1]);

        state.anima_library.search = "sunset".to_owned();
        state.ensure_anima_gallery_index();
        let index = state.anima_library.index.as_ref().unwrap();
        assert_eq!(index.order, vec![1]);

        state.anima_library.search.clear();
        state.anima_library.gallery.sort = AnimaGallerySort::Name;
        state.ensure_anima_gallery_index();
        let index = state.anima_library.index.as_ref().unwrap();
        assert_eq!(index.order, vec![0, 1]);

        state.anima_library.gallery.sort = AnimaGallerySort::Popular;
        state.anima_library_toggle_favorite(AnimaLibrarySection::Artist, "artist:2");
        state.anima_library.gallery.favorites_only = true;
        state.ensure_anima_gallery_index();
        let index = state.anima_library.index.as_ref().unwrap();
        assert_eq!(index.order, vec![1]);
        assert_eq!(index.total, 2);

        state.anima_library.gallery.favorites_only = false;
        state.anima_library.gallery.page_size = 24;
        state.anima_library.page = 99;
        state.ensure_anima_gallery_index();
        assert_eq!(state.anima_library.page, 1);

        state.anima_library.data.characters = Some(sample_characters());
        state.anima_library.gallery.section = AnimaLibrarySection::Character;
        state.anima_library.index = None;
        state.ensure_anima_gallery_index();
        let index = state.anima_library.index.as_ref().unwrap();
        assert_eq!(index.genders, vec!["1boy".to_owned(), "1girl".to_owned()]);
        assert_eq!(index.hairs, vec!["blue".to_owned()]);
        state.anima_library.gender = "1girl".to_owned();
        state.ensure_anima_gallery_index();
        assert_eq!(state.anima_library.index.as_ref().unwrap().order, vec![0]);
    }

    #[test]
    fn composer_apply_appends_and_replaces_prompt() {
        let mut state = test_state();
        state.anima_tab.params.base.positive_prompt = "masterpiece, 1girl".to_owned();
        state.anima_library_apply("1girl, blue eyes,  ", false, 1.0);
        assert_eq!(
            state.anima_tab.params.base.positive_prompt,
            "masterpiece, 1girl, blue eyes"
        );
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("已追加到 Anima 提示词")
        );
        state.anima_library_apply("solo, smile", true, 2.0);
        assert_eq!(state.anima_tab.params.base.positive_prompt, "solo, smile");
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("已覆盖 Anima 提示词")
        );
        state.anima_library_apply("   ", false, 3.0);
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("没有可写入的内容")
        );
        assert!(state.pending_writes.contains_key("comfyui_anima_params"));

        state.anima_library_apply_confirm("new prompt", true, 4.0);
        assert!(matches!(
            state.anima_library.confirm,
            Some(AnimaConfirm::OverwritePrompt { .. })
        ));
        state.anima_library.confirm = None;
    }

    #[test]
    fn gallery_add_to_composer_and_favorites_persist() {
        let mut state = test_state();
        state.anima_library_add_to_composer(
            AnimaLibrarySection::Artist,
            &["@dairi".to_owned(), "@wlop".to_owned()],
        );
        assert_eq!(state.anima_library.composer.values.artist, "@dairi, @wlop");
        state.anima_library_add_to_composer(AnimaLibrarySection::Artist, &["@dairi".to_owned()]);
        assert_eq!(state.anima_library.composer.values.artist, "@dairi, @wlop");
        assert!(state.pending_writes.contains_key(ANIMA_COMPOSER_KEY));

        state.anima_library_toggle_favorite(AnimaLibrarySection::Artist, "artist:1");
        state.anima_library_toggle_favorite(AnimaLibrarySection::Artist, "artist:2");
        assert_eq!(
            state
                .anima_library
                .favorites
                .items
                .get("artist")
                .unwrap()
                .len(),
            2
        );
        state.anima_library_toggle_favorite(AnimaLibrarySection::Artist, "artist:1");
        assert_eq!(
            state.anima_library.favorites.items.get("artist").unwrap(),
            &vec!["artist:2".to_owned()]
        );
        state.anima_library_set_favorites(
            AnimaLibrarySection::Artist,
            &["artist:1".to_owned(), "artist:2".to_owned()],
            true,
        );
        assert_eq!(
            state
                .anima_library
                .favorites
                .items
                .get("artist")
                .unwrap()
                .len(),
            2
        );
        state.anima_library_set_favorites(
            AnimaLibrarySection::Artist,
            &["artist:2".to_owned()],
            false,
        );
        assert_eq!(
            state.anima_library.favorites.items.get("artist").unwrap(),
            &vec!["artist:1".to_owned()]
        );
        assert!(state.pending_writes.contains_key(ANIMA_FAVORITES_KEY));
    }

    #[test]
    fn view_and_section_switch_persist_and_retain() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.anima_library.data.artists = Some(sample_artists());
        state.anima_library.data.characters = Some(sample_characters());
        state.anima_library.entered = true;
        state.anima_library_set_section(&ctx, AnimaLibrarySection::Character);
        assert_eq!(
            state.anima_library.gallery.section,
            AnimaLibrarySection::Character
        );
        assert!(state.anima_library.data.artists.is_none());
        assert!(state.anima_library.data.characters.is_some());
        assert!(state.pending_writes.contains_key(ANIMA_GALLERY_KEY));

        state.anima_library_set_view(&ctx, AnimaLibraryView::Danbooru);
        assert!(state.anima_library.data.characters.is_none());
        state.anima_library_set_view(&ctx, AnimaLibraryView::Composer);
        assert!(state.anima_library.data.characters.is_none());
        state.anima_library_set_sort(AnimaGallerySort::Random);
        assert_eq!(state.anima_library.shuffle_seed, 2);
        state.anima_library_set_page_size(96);
        assert_eq!(state.anima_library.gallery.page_size, 96);
    }

    #[test]
    fn gacha_event_updates_last_and_fills_composer() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.anima_library.entered = true;
        state.anima_library.gallery.active_view = AnimaLibraryView::Gacha;
        state.anima_library.gacha_running = true;
        state.anima_library.gacha.options.character_seed = 77;
        state.anima_library.gacha.options.clothing_seed = -1;
        let result = AnimaComposerResult {
            text: "@dairi, hatsune miku, vocaloid".to_owned(),
            parts: vec!["@dairi".into(), "hatsune miku".into(), "vocaloid".into()],
            used_seed: 2026,
            sections: xyz_core::anima_library::GachaSections {
                artist: vec!["@dairi".into()],
                character: vec!["hatsune miku".into(), "vocaloid".into()],
                ..Default::default()
            },
            picks: Default::default(),
        };
        state.handle_event(
            &ctx,
            AppEvent::AnimaGachaDone(Ok(Box::new(AnimaGachaOutcome {
                result,
                loaded: vec![AnimaDataPayload::Artists(sample_artists())],
            }))),
            1.0,
        );
        assert!(!state.anima_library.gacha_running);
        assert!(state.anima_library.data.artists.is_some());
        let last = state.anima_library.gacha.last.as_ref().unwrap();
        assert_eq!(last.used_seed, 2026);
        assert_eq!(last.character_seed, 77);
        assert_eq!(last.clothing_seed, -1);
        assert_eq!(last.sections.artist, vec!["@dairi".to_owned()]);
        assert!(state.pending_writes.contains_key(ANIMA_GACHA_KEY));

        state.anima_library.composer.values.quality = "masterpiece".to_owned();
        state.anima_library.composer.values.artist = "@wlop".to_owned();
        state.anima_library_fill_composer_from_gacha(2.0);
        assert!(matches!(
            state.anima_library.confirm,
            Some(AnimaConfirm::FillComposerFromGacha)
        ));
        state.anima_library.confirm = None;
        state.anima_library.composer.values.artist.clear();
        state.anima_library.composer.values.character.clear();
        state.anima_library_fill_composer_from_gacha(3.0);
        assert_eq!(state.anima_library.composer.values.artist, "@dairi");
        assert_eq!(
            state.anima_library.composer.values.character,
            "hatsune miku, vocaloid"
        );
        assert_eq!(state.anima_library.composer.values.quality, "masterpiece");
        assert_eq!(
            state.anima_library.gallery.active_view,
            AnimaLibraryView::Composer
        );
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("已填入拼接台")
        );
    }

    #[test]
    fn danbooru_events_and_apply() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.anima_library.entered = true;
        state.anima_library.danbooru_loading = true;
        let snapshot = DanbooruSnapshot {
            id: 123,
            post_url: "https://danbooru.donmai.us/posts/123".to_owned(),
            image_url: "https://cdn.donmai.us/sample/a.jpg".to_owned(),
            file_url: Some("https://cdn.donmai.us/original/a.jpg".to_owned()),
            image_urls: Some(vec![
                "https://cdn.donmai.us/sample/a.jpg".to_owned(),
                "https://cdn.donmai.us/original/a.jpg".to_owned(),
            ]),
            file_ext: "jpg".to_owned(),
            rating: "g".to_owned(),
            width: Some(1200),
            height: Some(1600),
            groups: xyz_core::anima_library::DanbooruGroups {
                artist: "@dairi".to_owned(),
                character: "hatsune miku".to_owned(),
                copyright: "vocaloid".to_owned(),
                general: "1girl, long hair".to_owned(),
                meta: String::new(),
            },
            prompt: "@dairi, hatsune miku, vocaloid, 1girl, long hair".to_owned(),
            at: 1,
        };
        state.handle_event(&ctx, AppEvent::AnimaDanbooruDone(Ok(snapshot)), 1.0);
        assert!(!state.anima_library.danbooru_loading);
        assert_eq!(state.anima_library.danbooru.last.as_ref().unwrap().id, 123);
        assert!(state.pending_writes.contains_key(ANIMA_DANBOORU_KEY));
        let candidates =
            danbooru_image_candidates(state.anima_library.danbooru.last.as_ref().unwrap());
        assert_eq!(candidates.len(), 2);
        assert!(candidates[0].starts_with("/xyz/anima/image?url="));

        state.anima_library_fill_composer_extra("@dairi, hatsune miku, vocaloid", 2.0);
        assert_eq!(
            state.anima_library.composer.values.extra,
            "@dairi, hatsune miku, vocaloid"
        );
        assert_eq!(
            state.anima_library.gallery.active_view,
            AnimaLibraryView::Composer
        );

        state.anima_library.danbooru_uploading = true;
        state.handle_event(
            &ctx,
            AppEvent::AnimaDanbooruUploaded(Ok("danbooru_123.jpg".to_owned())),
            3.0,
        );
        assert!(!state.anima_library.danbooru_uploading);
        assert_eq!(
            state.anima_tab.params.img2img.image_name,
            "danbooru_123.jpg"
        );
        assert!(state.anima_tab.params.stages.img2img);
        assert_eq!(state.active_tab, TabId::Anima);
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("已设为 Anima 参考图")
        );

        state.anima_library.danbooru_loading = true;
        state.handle_event(
            &ctx,
            AppEvent::AnimaDanbooruDone(Err("Danbooru 限流（429），请稍后再试".to_owned())),
            4.0,
        );
        assert_eq!(
            state.anima_library.danbooru_error.as_deref(),
            Some("Danbooru 限流（429），请稍后再试")
        );
    }

    #[test]
    fn data_event_populates_and_release_on_leave() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.active_tab = TabId::AnimaLibrary;
        state.anima_library.entered = true;
        state.anima_library.loading.insert(AnimaDataKind::Artists);
        state.handle_event(
            &ctx,
            AppEvent::AnimaData {
                kind: AnimaDataKind::Artists,
                result: Ok(AnimaDataPayload::Artists(sample_artists())),
            },
            1.0,
        );
        assert!(!state
            .anima_library
            .loading
            .contains(&AnimaDataKind::Artists));
        assert!(state.anima_library.data.artists.is_some());
        assert!(state.anima_library.artists_sorted.is_some());
        state.anima_library.artist_query = "sunset".to_owned();
        state.anima_library_refresh_artist_results();
        assert_eq!(state.anima_library.artist_results.len(), 1);
        assert_eq!(state.anima_library.artist_results[0].id, "2");

        state
            .anima_library
            .loading
            .insert(AnimaDataKind::Characters);
        state.handle_event(
            &ctx,
            AppEvent::AnimaData {
                kind: AnimaDataKind::Characters,
                result: Err("词库解析失败：characters.json（bad）".to_owned()),
            },
            2.0,
        );
        assert_eq!(
            state
                .anima_library
                .errors
                .get(&AnimaDataKind::Characters)
                .map(String::as_str),
            Some("词库解析失败：characters.json（bad）")
        );

        state.active_tab = TabId::Default;
        state.tick_anima_library(&ctx, 3.0);
        assert!(!state.anima_library.entered);
        assert!(state.anima_library.data.artists.is_none());
        assert!(state.anima_library.artists_sorted.is_none());
    }

    #[test]
    fn send_to_workbench_merges_and_switches_tab() {
        let mut state = test_state();
        let ctx = egui::Context::default();
        state.workbench.values.quality = "masterpiece".to_owned();
        state.workbench.values.artist = "@wlop".to_owned();
        state.anima_library.composer.values.artist = "@dairi".to_owned();
        state.anima_library.composer.values.character = "hatsune miku, vocaloid".to_owned();
        state.anima_library_send_to_workbench(&ctx, 1.0);
        assert_eq!(state.workbench.values.quality, "masterpiece");
        assert_eq!(state.workbench.values.artist, "@wlop, @dairi");
        assert_eq!(state.workbench.values.character, "hatsune miku, vocaloid");
        assert_eq!(state.active_tab, TabId::Workbench);
        assert!(state.pending_writes.contains_key(WORKBENCH_KEY));
        assert_eq!(
            state.notification_log.first().map(|r| r.title.as_str()),
            Some("已送入公共工作台")
        );
    }

    #[test]
    fn embedded_data_loads_all_kinds() {
        for kind in [
            AnimaDataKind::Manifest,
            AnimaDataKind::Artists,
            AnimaDataKind::Characters,
            AnimaDataKind::Official,
            AnimaDataKind::Clothing,
            AnimaDataKind::Backgrounds,
            AnimaDataKind::Poses,
            AnimaDataKind::DanbooruAttire,
        ] {
            let payload =
                load_embedded(kind).unwrap_or_else(|err| panic!("{}: {err}", kind.file_name()));
            let matched = matches!(
                (kind, &payload),
                (AnimaDataKind::Manifest, AnimaDataPayload::Manifest(_))
                    | (AnimaDataKind::Artists, AnimaDataPayload::Artists(_))
                    | (AnimaDataKind::Characters, AnimaDataPayload::Characters(_))
                    | (AnimaDataKind::Official, AnimaDataPayload::Official(_))
                    | (AnimaDataKind::Clothing, AnimaDataPayload::Clothing(_))
                    | (AnimaDataKind::Backgrounds, AnimaDataPayload::Backgrounds(_))
                    | (AnimaDataKind::Poses, AnimaDataPayload::Poses(_))
                    | (
                        AnimaDataKind::DanbooruAttire,
                        AnimaDataPayload::DanbooruAttire(_)
                    )
            );
            assert!(matched, "{}", kind.file_name());
        }
    }
}
