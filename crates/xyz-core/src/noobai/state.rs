//! NoobAI 持久化与生图设置（对齐 `internal/noobai/{state,generation}.go`）：
//! `data/noobai-state.json`、`data/noobai-settings.json`、`data/noobai-generation.json`。

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::gojson::{escape_html_json, go_float};
use crate::resolution::{ResolutionParams, MAX_MULTIPLE, MIN_MULTIPLE};

use super::dataset::level_num_key;
use super::util::as_string;

pub const RECENT_MAX: usize = 12;
pub const FAV_MAX: usize = 400;
pub const MAX_GEN_LORAS: usize = 8;
pub const GEN_HISTORY_MAX: usize = 60;

// ── State ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct State {
    pub active_outfit: String,
    pub overrides: BTreeMap<String, String>,
    pub char_favorites: Vec<String>,
    pub artist_favorites: Vec<String>,
    pub outfit_favorites: Vec<String>,
    pub scene_favorites: Vec<String>,
    pub recent_chars: Vec<String>,
    pub recent_artists: Vec<String>,
    pub recent_outfits: Vec<String>,
    pub recent_scenes: Vec<String>,
    pub ui: Map<String, Value>,
}

impl Default for State {
    fn default() -> Self {
        let mut overrides = BTreeMap::new();
        overrides.insert("top".to_owned(), String::new());
        overrides.insert("bottom".to_owned(), String::new());
        Self {
            active_outfit: String::new(),
            overrides,
            char_favorites: Vec::new(),
            artist_favorites: Vec::new(),
            outfit_favorites: Vec::new(),
            scene_favorites: Vec::new(),
            recent_chars: Vec::new(),
            recent_artists: Vec::new(),
            recent_outfits: Vec::new(),
            recent_scenes: Vec::new(),
            ui: Map::new(),
        }
    }
}

impl State {
    pub fn clone_state(&self) -> State {
        let mut out = self.clone();
        out.overrides.entry("top".to_owned()).or_default();
        out.overrides.entry("bottom".to_owned()).or_default();
        out
    }
}

#[derive(Debug, Default, Deserialize)]
struct StoredState {
    #[serde(default)]
    active_outfit: String,
    #[serde(default)]
    overrides: Option<BTreeMap<String, String>>,
    #[serde(default)]
    char_favorites: Option<Vec<String>>,
    #[serde(default)]
    artist_favorites: Option<Vec<String>>,
    #[serde(default)]
    outfit_favorites: Option<Vec<String>>,
    #[serde(default)]
    scene_favorites: Option<Vec<String>>,
    #[serde(default)]
    recent_chars: Option<Vec<String>>,
    #[serde(default)]
    recent_artists: Option<Vec<String>>,
    #[serde(default)]
    recent_outfits: Option<Vec<String>>,
    #[serde(default)]
    recent_scenes: Option<Vec<String>>,
    #[serde(default)]
    ui: Option<Map<String, Value>>,
}

fn limit_list(items: &[String], limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for item in items {
        if item.is_empty() || !seen.insert(item.clone()) {
            continue;
        }
        out.push(item.clone());
        if out.len() >= limit {
            break;
        }
    }
    out
}

pub fn coerce_state(raw: &[u8]) -> State {
    let mut state = State::default();
    if raw.is_empty() {
        return state;
    }
    let Ok(stored) = serde_json::from_slice::<StoredState>(raw) else {
        return state;
    };
    state.active_outfit = stored.active_outfit;
    if let Some(overrides) = stored.overrides {
        state.overrides.insert(
            "top".to_owned(),
            overrides.get("top").cloned().unwrap_or_default(),
        );
        state.overrides.insert(
            "bottom".to_owned(),
            overrides.get("bottom").cloned().unwrap_or_default(),
        );
    }
    state.char_favorites = limit_list(stored.char_favorites.as_deref().unwrap_or(&[]), FAV_MAX);
    state.artist_favorites = limit_list(stored.artist_favorites.as_deref().unwrap_or(&[]), FAV_MAX);
    state.outfit_favorites = limit_list(stored.outfit_favorites.as_deref().unwrap_or(&[]), FAV_MAX);
    state.scene_favorites = limit_list(stored.scene_favorites.as_deref().unwrap_or(&[]), FAV_MAX);
    state.recent_chars = limit_list(stored.recent_chars.as_deref().unwrap_or(&[]), RECENT_MAX);
    state.recent_artists = limit_list(stored.recent_artists.as_deref().unwrap_or(&[]), RECENT_MAX);
    state.recent_outfits = limit_list(stored.recent_outfits.as_deref().unwrap_or(&[]), RECENT_MAX);
    state.recent_scenes = limit_list(stored.recent_scenes.as_deref().unwrap_or(&[]), RECENT_MAX);
    if let Some(ui) = stored.ui {
        state.ui = ui;
    }
    state
}

pub fn load_state(path: &Path) -> State {
    match fs::read(path) {
        Ok(raw) => coerce_state(&raw),
        Err(_) => State::default(),
    }
}

pub fn save_state(path: &Path, state: &State) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(state).map_err(|err| err.to_string())?;
    write_atomic(path, escape_html_json(&raw).as_bytes())
}

pub fn write_atomic(path: &Path, raw: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let tmp = format!("{}.tmp", path.display());
    let tmp_path = Path::new(&tmp);
    if let Err(err) = fs::write(tmp_path, raw) {
        let _ = fs::remove_file(tmp_path);
        return Err(err.to_string());
    }
    if let Err(err) = fs::rename(tmp_path, path) {
        let _ = fs::remove_file(tmp_path);
        return Err(err.to_string());
    }
    Ok(())
}

// ── Settings ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub nsfw_level: String,
    pub seed: i64,
    pub tag_cap: String,
    #[serde(serialize_with = "go_float::serialize")]
    pub base_prob: f64,
    pub quality_profile: String,
    pub extra_body: String,
    pub outfit_style: String,
    pub appearance_follow: bool,
    pub role_pick: bool,
    pub scene_pick: bool,
    pub pick_pool_mode: String,
    pub pick_pool_ids: String,
    pub appearance_mode: String,
    pub negative_profile: String,
    pub negative_extra: String,
    pub rating_tag: bool,
    pub outfit_prob: i64,
    pub avoid_repeat: bool,
    pub artist_pick: bool,
    pub artist_style: String,
    pub selected_artists: String,
    pub force_artist: String,
    pub artist_scope: String,
    pub selected_roles: String,
    pub weights_json: String,
    pub lock_fields: String,
    pub disabled_sections: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            nsfw_level: "sfw".to_owned(),
            seed: -1,
            tag_cap: "自动".to_owned(),
            base_prob: 0.6,
            quality_profile: "NoobAI 标准".to_owned(),
            extra_body: String::new(),
            outfit_style: "随机".to_owned(),
            appearance_follow: true,
            role_pick: false,
            scene_pick: false,
            pick_pool_mode: String::new(),
            pick_pool_ids: String::new(),
            appearance_mode: "完整核心".to_owned(),
            negative_profile: "自动（按档位）".to_owned(),
            negative_extra: String::new(),
            rating_tag: true,
            outfit_prob: 60,
            avoid_repeat: false,
            artist_pick: false,
            artist_style: "随机".to_owned(),
            selected_artists: String::new(),
            force_artist: String::new(),
            artist_scope: "curated".to_owned(),
            selected_roles: String::new(),
            weights_json: String::new(),
            lock_fields: String::new(),
            disabled_sections: String::new(),
        }
    }
}

impl Settings {
    pub fn zero() -> Self {
        Self {
            nsfw_level: String::new(),
            seed: 0,
            tag_cap: String::new(),
            base_prob: 0.0,
            quality_profile: String::new(),
            extra_body: String::new(),
            outfit_style: String::new(),
            appearance_follow: false,
            role_pick: false,
            scene_pick: false,
            pick_pool_mode: String::new(),
            pick_pool_ids: String::new(),
            appearance_mode: String::new(),
            negative_profile: String::new(),
            negative_extra: String::new(),
            rating_tag: false,
            outfit_prob: 0,
            avoid_repeat: false,
            artist_pick: false,
            artist_style: String::new(),
            selected_artists: String::new(),
            force_artist: String::new(),
            artist_scope: String::new(),
            selected_roles: String::new(),
            weights_json: String::new(),
            lock_fields: String::new(),
            disabled_sections: String::new(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct SettingsPatch {
    #[serde(default)]
    nsfw_level: Option<String>,
    #[serde(default)]
    seed: Option<i64>,
    #[serde(default)]
    tag_cap: Option<String>,
    #[serde(default)]
    base_prob: Option<f64>,
    #[serde(default)]
    quality_profile: Option<String>,
    #[serde(default)]
    extra_body: Option<String>,
    #[serde(default)]
    outfit_style: Option<String>,
    #[serde(default)]
    appearance_follow: Option<bool>,
    #[serde(default)]
    role_pick: Option<bool>,
    #[serde(default)]
    scene_pick: Option<bool>,
    #[serde(default)]
    pick_pool_mode: Option<String>,
    #[serde(default)]
    pick_pool_ids: Option<String>,
    #[serde(default)]
    appearance_mode: Option<String>,
    #[serde(default)]
    negative_profile: Option<String>,
    #[serde(default)]
    negative_extra: Option<String>,
    #[serde(default)]
    rating_tag: Option<bool>,
    #[serde(default)]
    outfit_prob: Option<i64>,
    #[serde(default)]
    avoid_repeat: Option<bool>,
    #[serde(default)]
    artist_pick: Option<bool>,
    #[serde(default)]
    artist_style: Option<String>,
    #[serde(default)]
    selected_artists: Option<String>,
    #[serde(default)]
    force_artist: Option<String>,
    #[serde(default)]
    artist_scope: Option<String>,
    #[serde(default)]
    selected_roles: Option<String>,
    #[serde(default)]
    weights_json: Option<String>,
    #[serde(default)]
    lock_fields: Option<String>,
    #[serde(default)]
    disabled_sections: Option<String>,
}

impl SettingsPatch {
    fn apply(self, mut base: Settings) -> Settings {
        macro_rules! set {
            ($field:ident) => {
                if let Some(value) = self.$field {
                    base.$field = value;
                }
            };
        }
        set!(nsfw_level);
        set!(seed);
        set!(tag_cap);
        set!(base_prob);
        set!(quality_profile);
        set!(extra_body);
        set!(outfit_style);
        set!(appearance_follow);
        set!(role_pick);
        set!(scene_pick);
        set!(pick_pool_mode);
        set!(pick_pool_ids);
        set!(appearance_mode);
        set!(negative_profile);
        set!(negative_extra);
        set!(rating_tag);
        set!(outfit_prob);
        set!(avoid_repeat);
        set!(artist_pick);
        set!(artist_style);
        set!(selected_artists);
        set!(force_artist);
        set!(artist_scope);
        set!(selected_roles);
        set!(weights_json);
        set!(lock_fields);
        set!(disabled_sections);
        base
    }
}

pub fn normalize_settings(mut settings: Settings) -> Settings {
    let defaults = Settings::default();
    if level_num_key(&settings.nsfw_level).is_none() {
        settings.nsfw_level = defaults.nsfw_level;
    }
    if settings.tag_cap.is_empty() {
        settings.tag_cap = defaults.tag_cap;
    }
    settings.base_prob = settings.base_prob.clamp(0.0, 1.0);
    if settings.quality_profile.is_empty() {
        settings.quality_profile = defaults.quality_profile;
    }
    if settings.outfit_style.is_empty() {
        settings.outfit_style = defaults.outfit_style;
    }
    if settings.artist_style.is_empty() {
        settings.artist_style = defaults.artist_style;
    }
    if settings.artist_scope.is_empty() {
        settings.artist_scope = defaults.artist_scope;
    }
    if settings.appearance_mode.is_empty() {
        settings.appearance_mode = defaults.appearance_mode;
    }
    if settings.negative_profile.is_empty() {
        settings.negative_profile = defaults.negative_profile;
    }
    settings.outfit_prob = settings.outfit_prob.clamp(0, 100);
    settings
}

pub fn load_settings(path: &Path) -> Settings {
    let Ok(raw) = fs::read(path) else {
        return Settings::default();
    };
    match serde_json::from_slice::<SettingsPatch>(&raw) {
        Ok(patch) => normalize_settings(patch.apply(Settings::default())),
        Err(_) => Settings::default(),
    }
}

pub fn parse_settings_patch(raw: &[u8]) -> Result<Settings, String> {
    let value: Value = serde_json::from_slice(raw).map_err(|err| err.to_string())?;
    if value.is_null() {
        return Ok(normalize_settings(Settings::zero()));
    }
    let patch: SettingsPatch = serde_json::from_value(value).map_err(|err| err.to_string())?;
    Ok(normalize_settings(patch.apply(Settings::zero())))
}

pub fn save_settings(path: &Path, settings: &Settings) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(&normalize_settings(settings.clone()))
        .map_err(|err| err.to_string())?;
    write_atomic(path, escape_html_json(&raw).as_bytes())
}

// ── GenerationSettings ─────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LoraRef {
    #[serde(default)]
    pub name: String,
    #[serde(default, serialize_with = "go_float::serialize")]
    pub strength: f64,
    #[serde(default, serialize_with = "go_float::serialize")]
    pub clip_strength: f64,
    #[serde(default)]
    pub trigger_words: String,
    #[serde(default)]
    pub auto_trigger: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GenerationSettings {
    pub checkpoint: String,
    pub width: i64,
    pub height: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<ResolutionParams>,
    pub steps: i64,
    #[serde(serialize_with = "go_float::serialize")]
    pub cfg: f64,
    pub sampler: String,
    pub scheduler: String,
    pub seed: i64,
    pub hires_enabled: bool,
    #[serde(serialize_with = "go_float::serialize")]
    pub hires_scale: f64,
    pub hires_steps: i64,
    #[serde(serialize_with = "go_float::serialize")]
    pub hires_denoise: f64,
    pub hires_sampler: String,
    pub negative_extra: String,
    pub repeat: i64,
    pub loras: Vec<LoraRef>,
}

impl Default for GenerationSettings {
    fn default() -> Self {
        Self {
            checkpoint: String::new(),
            width: 816,
            height: 1216,
            resolution: Some(ResolutionParams::new("2:3 (Portrait Photo)", 0.95, 16)),
            steps: 28,
            cfg: 5.5,
            sampler: "euler_ancestral".to_owned(),
            scheduler: "normal".to_owned(),
            seed: -1,
            hires_enabled: false,
            hires_scale: 1.5,
            hires_steps: 12,
            hires_denoise: 0.5,
            hires_sampler: String::new(),
            negative_extra: String::new(),
            repeat: 1,
            loras: Vec::new(),
        }
    }
}

impl GenerationSettings {
    pub fn zero() -> Self {
        Self {
            checkpoint: String::new(),
            width: 0,
            height: 0,
            resolution: None,
            steps: 0,
            cfg: 0.0,
            sampler: String::new(),
            scheduler: String::new(),
            seed: 0,
            hires_enabled: false,
            hires_scale: 0.0,
            hires_steps: 0,
            hires_denoise: 0.0,
            hires_sampler: String::new(),
            negative_extra: String::new(),
            repeat: 0,
            loras: Vec::new(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct GenerationPatch {
    #[serde(default)]
    checkpoint: Option<String>,
    #[serde(default)]
    width: Option<i64>,
    #[serde(default)]
    height: Option<i64>,
    #[serde(default)]
    resolution: Option<ResolutionParams>,
    #[serde(default)]
    steps: Option<i64>,
    #[serde(default)]
    cfg: Option<f64>,
    #[serde(default)]
    sampler: Option<String>,
    #[serde(default)]
    scheduler: Option<String>,
    #[serde(default)]
    seed: Option<i64>,
    #[serde(default)]
    hires_enabled: Option<bool>,
    #[serde(default)]
    hires_scale: Option<f64>,
    #[serde(default)]
    hires_steps: Option<i64>,
    #[serde(default)]
    hires_denoise: Option<f64>,
    #[serde(default)]
    hires_sampler: Option<String>,
    #[serde(default)]
    negative_extra: Option<String>,
    #[serde(default)]
    repeat: Option<i64>,
    #[serde(default)]
    loras: Option<Vec<LoraRef>>,
}

impl GenerationPatch {
    fn apply(self, mut base: GenerationSettings) -> GenerationSettings {
        macro_rules! set {
            ($field:ident) => {
                if let Some(value) = self.$field {
                    base.$field = value;
                }
            };
        }
        set!(checkpoint);
        set!(width);
        set!(height);
        let has_size_patch = self.width.is_some() || self.height.is_some();
        if let Some(resolution) = self.resolution {
            base.resolution = Some(resolution);
        } else if has_size_patch {
            base.resolution = None;
        }
        set!(steps);
        set!(cfg);
        set!(sampler);
        set!(scheduler);
        set!(seed);
        set!(hires_enabled);
        set!(hires_scale);
        set!(hires_steps);
        set!(hires_denoise);
        set!(hires_sampler);
        set!(negative_extra);
        set!(repeat);
        set!(loras);
        base
    }
}

fn clamp_int(value: i64, low: i64, high: i64) -> i64 {
    value.clamp(low, high)
}

/// 倍数吸附到 8 的倍数（8,16,…128）：NoobAI 旧管线按 8 对齐，避免 12/20 等非 8 倍数偏差。
pub fn snap_noobai_multiple(multiple: i64) -> i64 {
    let snapped = ((multiple.max(0) + 4) / 8) * 8;
    snapped.clamp(MIN_MULTIPLE, MAX_MULTIPLE)
}

/// 归一化 NoobAI 分辨率：8 倍数 + 最短边 ≥256 / 最长边 ≤2048。
pub fn normalize_noobai_resolution(resolution: &ResolutionParams) -> ResolutionParams {
    let mut next = resolution.normalized();
    next.multiple = snap_noobai_multiple(next.multiple);
    next.clamped_to_side_range(256, 2048)
}

pub fn normalize_generation_settings(mut settings: GenerationSettings) -> GenerationSettings {
    let defaults = GenerationSettings::default();
    settings.checkpoint = settings.checkpoint.trim().to_owned();

    let resolution = match settings.resolution.take() {
        Some(resolution) => normalize_noobai_resolution(&resolution),
        None => {
            if settings.width <= 0 {
                settings.width = defaults.width;
            }
            settings.width = clamp_int(settings.width, 256, 2048) / 8 * 8;
            if settings.width < 256 {
                settings.width = 256;
            }
            if settings.height <= 0 {
                settings.height = defaults.height;
            }
            settings.height = clamp_int(settings.height, 256, 2048) / 8 * 8;
            if settings.height < 256 {
                settings.height = 256;
            }
            normalize_noobai_resolution(&ResolutionParams::from_legacy_size(
                settings.width,
                settings.height,
            ))
        }
    };
    let (width, height) = resolution.size();
    settings.width = width;
    settings.height = height;
    settings.resolution = Some(resolution);

    if settings.steps <= 0 {
        settings.steps = defaults.steps;
    }
    settings.steps = clamp_int(settings.steps, 1, 80);

    settings.cfg = settings.cfg.clamp(0.0, 30.0);

    settings.sampler = settings.sampler.trim().to_owned();
    if settings.sampler.is_empty() {
        settings.sampler = defaults.sampler;
    }
    settings.scheduler = settings.scheduler.trim().to_owned();
    if settings.scheduler.is_empty() {
        settings.scheduler = defaults.scheduler;
    }

    if settings.seed < -1 {
        settings.seed = -1;
    }

    if settings.hires_scale <= 0.0 {
        settings.hires_scale = defaults.hires_scale;
    }
    settings.hires_scale = settings.hires_scale.clamp(1.0, 2.0);
    if settings.hires_steps <= 0 {
        settings.hires_steps = defaults.hires_steps;
    }
    settings.hires_steps = clamp_int(settings.hires_steps, 1, 80);
    if settings.hires_denoise <= 0.0 {
        settings.hires_denoise = defaults.hires_denoise;
    }
    if settings.hires_denoise > 1.0 {
        settings.hires_denoise = 1.0;
    }
    settings.hires_sampler = settings.hires_sampler.trim().to_owned();

    settings.negative_extra = settings.negative_extra.trim().to_owned();
    if settings.negative_extra.len() > 2000 {
        let truncated = &settings.negative_extra.as_bytes()[..2000];
        settings.negative_extra = String::from_utf8_lossy(truncated).into_owned();
    }

    if settings.repeat <= 0 {
        settings.repeat = defaults.repeat;
    }
    settings.repeat = clamp_int(settings.repeat, 1, 12);

    let mut loras: Vec<LoraRef> = Vec::with_capacity(settings.loras.len());
    let mut seen = std::collections::HashSet::new();
    for mut lora in settings.loras {
        let name = lora.name.trim().to_owned();
        if name.is_empty() || !seen.insert(name.clone()) {
            continue;
        }
        lora.name = name;
        lora.strength = lora.strength.clamp(-2.0, 2.0);
        lora.clip_strength = lora.clip_strength.clamp(-2.0, 2.0);
        lora.trigger_words = lora.trigger_words.trim().to_owned();
        loras.push(lora);
        if loras.len() >= MAX_GEN_LORAS {
            break;
        }
    }
    settings.loras = loras;
    settings
}

pub fn load_generation_settings(path: &Path) -> GenerationSettings {
    let Ok(raw) = fs::read(path) else {
        return GenerationSettings::default();
    };
    match serde_json::from_slice::<GenerationPatch>(&raw) {
        Ok(patch) => normalize_generation_settings(patch.apply(GenerationSettings::default())),
        Err(_) => GenerationSettings::default(),
    }
}

pub fn parse_generation_patch(raw: &[u8]) -> Result<GenerationSettings, String> {
    let value: Value = serde_json::from_slice(raw).map_err(|err| err.to_string())?;
    if value.is_null() {
        return Ok(normalize_generation_settings(GenerationSettings::zero()));
    }
    let patch: GenerationPatch = serde_json::from_value(value).map_err(|err| err.to_string())?;
    Ok(normalize_generation_settings(
        patch.apply(GenerationSettings::zero()),
    ))
}

pub fn save_generation_settings(path: &Path, settings: &GenerationSettings) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(&normalize_generation_settings(settings.clone()))
        .map_err(|err| err.to_string())?;
    write_atomic(path, escape_html_json(&raw).as_bytes())
}

// ── GenJob / GenImage ──────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GenImage {
    pub filename: String,
    pub subfolder: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub seed: i64,
    pub prompt: String,
    pub negative: String,
    pub prompt_id: String,
}

impl GenImage {
    pub fn empty(filename: String, subfolder: String, kind: String) -> Self {
        Self {
            filename,
            subfolder,
            kind,
            url: String::new(),
            seed: 0,
            prompt: String::new(),
            negative: String::new(),
            prompt_id: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenJob {
    pub id: String,
    pub status: String,
    pub message: String,
    pub total: i64,
    pub done: i64,
    pub index: i64,
    pub prompt: String,
    pub negative: String,
    pub seed: i64,
    pub images: Vec<GenImage>,
    pub error: String,
    pub prompt_id: String,
    pub progress_value: i64,
    pub progress_total: i64,
    pub progress_node: String,
    pub started_at: String,
}

impl Default for GenJob {
    fn default() -> Self {
        Self {
            id: String::new(),
            status: "idle".to_owned(),
            message: String::new(),
            total: 0,
            done: 0,
            index: 0,
            prompt: String::new(),
            negative: String::new(),
            seed: 0,
            images: Vec::new(),
            error: String::new(),
            prompt_id: String::new(),
            progress_value: 0,
            progress_total: 0,
            progress_node: String::new(),
            started_at: String::new(),
        }
    }
}

/// `genJob.payload()` 的响应体：Go 返回 map（键按字母序），`images` 是结构体切片（字段保序）。
#[derive(Debug, Serialize)]
pub struct GenJobPayload<'a> {
    pub done: i64,
    pub error: &'a str,
    pub id: &'a str,
    pub images: &'a [GenImage],
    pub index: i64,
    pub message: &'a str,
    pub negative: &'a str,
    pub progress_node: &'a str,
    pub progress_total: i64,
    pub progress_value: i64,
    pub prompt: &'a str,
    pub prompt_id: &'a str,
    pub seed: i64,
    pub started_at: &'a str,
    pub status: &'a str,
    pub total: i64,
}

impl GenJob {
    pub fn payload(&self) -> GenJobPayload<'_> {
        GenJobPayload {
            done: self.done,
            error: &self.error,
            id: &self.id,
            images: &self.images,
            index: self.index,
            message: &self.message,
            negative: &self.negative,
            progress_node: &self.progress_node,
            progress_total: self.progress_total,
            progress_value: self.progress_value,
            prompt: &self.prompt,
            prompt_id: &self.prompt_id,
            seed: self.seed,
            started_at: &self.started_at,
            status: &self.status,
            total: self.total,
        }
    }
}

/// 对齐 `asString`（供 `UpdateState` 的 `cleanList` 复用）。
pub fn clean_list(items: &[Value], limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for item in items {
        let text = as_string(Some(item), "");
        let text = text.trim().to_owned();
        if text.is_empty() || !seen.insert(text.clone()) {
            continue;
        }
        out.push(text);
        if out.len() >= limit {
            break;
        }
    }
    out
}
