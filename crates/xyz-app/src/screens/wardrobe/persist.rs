//! 造型台持久化状态（`persist.ts` / `generation.ts`）：默认值、坏数据修复、JSON 形状与前端一致。
//!
//! 键：`comfyui_wardrobe_state` / `comfyui_wardrobe_favorites` / `comfyui_wardrobe_presets` /
//! `comfyui_wardrobe_outfits` / `comfyui_wardrobe_generation`。

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use xyz_core::anima::AnimaGenerationParams;
use xyz_core::wardrobe::draw::DrawnItem;
use xyz_core::wardrobe::outfit_library::OutfitPoolState;
use xyz_core::wardrobe::skin_moisture::skin_moisture_all_tags;
use xyz_core::wardrobe::slots::field_slot;
use xyz_core::wardrobe::weights::{parse_weights, WardrobeWeights};
use xyz_core::wardrobe::{OutfitRecord, OutfitSet};

pub const WARDROBE_FAVORITES_KEY: &str = "comfyui_wardrobe_favorites";
pub const WARDROBE_PRESETS_KEY: &str = "comfyui_wardrobe_presets";
pub const WARDROBE_OUTFITS_KEY: &str = "comfyui_wardrobe_outfits";
pub const WARDROBE_GENERATION_KEY: &str = "comfyui_wardrobe_generation";

pub const WARDROBE_SECTION_IDS: [&str; 15] = [
    "count",
    "hair",
    "face",
    "body",
    "makeup",
    "cloth_sfw",
    "pose_sfw",
    "camera",
    "scene",
    "lighting",
    "cloth_nsfw",
    "pose_nsfw",
    "special_nsfw",
    "canon",
    "nl_block",
];

pub const WARDROBE_LEVELS: [&str; 5] = ["sfw", "suggestive", "explicit", "hardcore", "extreme"];

pub const WARDROBE_TAG_CAPS: [&str; 9] = ["自动", "16", "20", "24", "28", "32", "36", "40", "48"];

pub const WARDROBE_BREAST_SIZES: [&str; 7] =
    ["不指定", "平胸", "小胸", "中等", "大胸", "巨乳", "爆乳"];

pub const WARDROBE_HAIR_PICKS: [&str; 4] = ["hair_len", "hair_tie", "hair_curl", "hair_acc"];

pub const WARDROBE_VIEWS: [&str; 4] = ["chars", "outfits", "scenes", "presets"];

pub const WARDROBE_SCENE_TABS: [&str; 5] = ["pair", "pose", "art", "weapon", "near"];

pub const WARDROBE_PICK_POOL_MODES: [&str; 4] = ["pose", "art", "weapon", "near"];

pub const WARDROBE_DRY_SKIN_GROUPS: [&str; 5] = ["skin", "weather", "hair", "cloth", "light"];

pub const WARDROBE_CONTINUOUS_MAX: i64 = 20;

pub const WARDROBE_OUTPUT_ROOT: &str = "造型台";
pub const WARDROBE_OUTPUT_PREFIX: &str = "造型台/%date:yyyy-MM-dd%/ComfyUI";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WardrobeDrySkinState {
    pub enabled: bool,
    pub groups: Vec<String>,
    pub only_tags: String,
}

impl Default for WardrobeDrySkinState {
    fn default() -> Self {
        Self {
            enabled: false,
            groups: WARDROBE_DRY_SKIN_GROUPS
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            only_tags: String::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WardrobePickPoolState {
    pub enabled: bool,
    pub mode: String,
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OutfitOverrides {
    pub socks: String,
    pub shoes: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WardrobeOutfitLibraryState {
    pub active: String,
    pub overrides: OutfitOverrides,
    pub scene_override: bool,
    pub pool: OutfitPoolState,
    pub last: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WardrobeNearBase {
    pub scene_id: String,
    pub weights: WardrobeWeights,
    pub disabled_sections: Vec<String>,
    pub locks: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WardrobeLastResult {
    pub text: String,
    pub level_num: i64,
    pub cap: i64,
    pub seed: i64,
    pub tag_count: i64,
    pub drawn: Vec<DrawnItem>,
    pub dropped: Vec<String>,
    pub repaired: Vec<String>,
    pub notes: Vec<String>,
    pub slots: Option<Value>,
    pub at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WardrobeUiStateUi {
    pub view: String,
    pub scene_tab: String,
    pub expanded: Vec<String>,
    pub open_field: Option<String>,
    pub char_query: String,
    pub char_work: String,
    pub char_fav_only: bool,
    pub char_sort: String,
    pub char_page_size: i64,
    pub scene_group: String,
    pub scene_query: String,
    pub aspect_override: BTreeMap<String, String>,
    pub show_scene_thumbs: bool,
    pub show_outfit_thumbs: bool,
    pub auto_level: bool,
}

impl Default for WardrobeUiStateUi {
    fn default() -> Self {
        Self {
            view: "chars".to_owned(),
            scene_tab: "pair".to_owned(),
            expanded: vec!["count".to_owned(), "hair".to_owned()],
            open_field: None,
            char_query: String::new(),
            char_work: String::new(),
            char_fav_only: false,
            char_sort: "pop".to_owned(),
            char_page_size: 60,
            scene_group: "sfw".to_owned(),
            scene_query: String::new(),
            aspect_override: BTreeMap::new(),
            show_scene_thumbs: true,
            show_outfit_thumbs: true,
            auto_level: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WardrobeUiState {
    pub version: i64,
    pub level: String,
    pub random_level: bool,
    pub seed: i64,
    pub base_prob: f64,
    pub tag_cap: String,
    pub outfit_style: String,
    pub breast_size: String,
    pub appearance_follow: bool,
    pub hair_follow: bool,
    pub hair_picks: BTreeMap<String, String>,
    pub extra_body: String,
    pub weights: WardrobeWeights,
    pub locks: Vec<String>,
    pub forced: BTreeMap<String, String>,
    pub disabled_sections: Vec<String>,
    pub selected_roles: Vec<String>,
    pub role_works: Vec<String>,
    pub role_fav_only: bool,
    pub role_pick: bool,
    pub scene_pick: bool,
    pub duo_role_fill: bool,
    pub dry_skin: WardrobeDrySkinState,
    pub pick_pool: WardrobePickPoolState,
    pub outfit_library: WardrobeOutfitLibraryState,
    pub near_base: Option<WardrobeNearBase>,
    pub force_role: String,
    pub apply_mode: String,
    pub quality_prefix: bool,
    pub last_result: Option<WardrobeLastResult>,
    pub ui: WardrobeUiStateUi,
}

impl Default for WardrobeUiState {
    fn default() -> Self {
        let mut hair_picks = BTreeMap::new();
        for key in WARDROBE_HAIR_PICKS {
            hair_picks.insert(key.to_owned(), "角色标签发型".to_owned());
        }
        Self {
            version: 1,
            level: "sfw".to_owned(),
            random_level: false,
            seed: -1,
            base_prob: 0.65,
            tag_cap: "自动".to_owned(),
            outfit_style: "随机".to_owned(),
            breast_size: "不指定".to_owned(),
            appearance_follow: true,
            hair_follow: true,
            hair_picks,
            extra_body: String::new(),
            weights: WardrobeWeights::default(),
            locks: Vec::new(),
            forced: BTreeMap::new(),
            disabled_sections: Vec::new(),
            selected_roles: Vec::new(),
            role_works: Vec::new(),
            role_fav_only: false,
            role_pick: true,
            scene_pick: false,
            duo_role_fill: true,
            dry_skin: WardrobeDrySkinState::default(),
            pick_pool: WardrobePickPoolState::default(),
            outfit_library: WardrobeOutfitLibraryState::default(),
            near_base: None,
            force_role: String::new(),
            apply_mode: "append".to_owned(),
            quality_prefix: false,
            last_result: None,
            ui: WardrobeUiStateUi::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WardrobeFavorites {
    pub version: i64,
    pub characters: Vec<String>,
    pub scenes: Vec<String>,
    pub works: Vec<String>,
}

impl Default for WardrobeFavorites {
    fn default() -> Self {
        Self {
            version: 1,
            characters: Vec::new(),
            scenes: Vec::new(),
            works: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WardrobeOutfitStore {
    pub version: i64,
    pub roles: BTreeMap<String, OutfitRecord>,
}

impl Default for WardrobeOutfitStore {
    fn default() -> Self {
        Self {
            version: 1,
            roles: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WardrobePreset {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub level: String,
    pub weights: WardrobeWeights,
    pub locks: Vec<String>,
    pub disabled_sections: Vec<String>,
    pub selected_roles: Vec<String>,
    pub outfit_style: String,
    pub extra_body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag_cap: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_prob: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub force_role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role_works: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub breast_size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub appearance_follow: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hair_follow: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role_fav_only: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role_pick: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene_pick: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duo_role_fill: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hair_picks: Option<BTreeMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dry_skin: Option<WardrobeDrySkinState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pick_pool: Option<WardrobePickPoolState>,
}

impl Default for WardrobePreset {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            created_at: 0,
            level: "sfw".to_owned(),
            weights: WardrobeWeights::default(),
            locks: Vec::new(),
            disabled_sections: Vec::new(),
            selected_roles: Vec::new(),
            outfit_style: "随机".to_owned(),
            extra_body: String::new(),
            tag_cap: None,
            base_prob: None,
            force_role: None,
            role_works: None,
            breast_size: None,
            appearance_follow: None,
            hair_follow: None,
            role_fav_only: None,
            role_pick: None,
            scene_pick: None,
            duo_role_fill: None,
            hair_picks: None,
            dry_skin: None,
            pick_pool: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WardrobePresetStore {
    pub version: i64,
    pub items: BTreeMap<String, WardrobePreset>,
}

impl Default for WardrobePresetStore {
    fn default() -> Self {
        Self {
            version: 1,
            items: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WardrobeGenerationState {
    pub version: i64,
    pub params: AnimaGenerationParams,
    pub auto_trigger: bool,
    pub manual_triggers: Vec<String>,
    pub continuous_count: i64,
}

impl Default for WardrobeGenerationState {
    fn default() -> Self {
        default_wardrobe_generation(&AnimaGenerationParams::default())
    }
}

/// 首次使用：继承 Anima 的模型 / 采样 / 尺寸作为起点，提示词与 LoRA 全部清空。
pub fn default_wardrobe_generation(anima: &AnimaGenerationParams) -> WardrobeGenerationState {
    WardrobeGenerationState {
        version: 1,
        params: default_wardrobe_generation_params(anima),
        auto_trigger: true,
        manual_triggers: Vec::new(),
        continuous_count: 4,
    }
}

/// 首次使用：继承 Anima 的模型 / 采样 / 尺寸作为起点，提示词与 LoRA 全部清空。
pub fn default_wardrobe_generation_params(anima: &AnimaGenerationParams) -> AnimaGenerationParams {
    let mut params = anima.clone();
    params.base.positive_prompt.clear();
    params.base.batch_size = 1;
    params.stages.img2img = false;
    params.img2img.image_name.clear();
    params.base.loras.clear();
    params.base.draw_text = None;
    params.base.prompt_blocks = None;
    params.base.tipo = None;
    params.base.filename_prefix = WARDROBE_OUTPUT_PREFIX.to_owned();
    params.base.ensure_resolution();
    params
}

/* ------------------------------------------------------------------ *
 * 归一化（`normalize*`）
 * ------------------------------------------------------------------ */

fn js_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Array(items) => items
            .iter()
            .map(|v| match v {
                Value::Null => String::new(),
                other => js_string(other),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

fn js_number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64().filter(|v| v.is_finite()),
        Value::String(s) => {
            let t = s.trim();
            if t.is_empty() {
                Some(0.0)
            } else {
                t.parse::<f64>().ok().filter(|v| v.is_finite())
            }
        }
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::Null => Some(0.0),
        _ => None,
    }
}

fn js_bool(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|v| v != 0.0).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        _ => false,
    }
}

fn str_slice(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

fn deep_merge(base: &mut Value, src: &Value) {
    match (base, src) {
        (Value::Object(b), Value::Object(s)) => {
            for (key, value) in s {
                match b.get_mut(key) {
                    Some(existing) if value.is_object() && existing.is_object() => {
                        deep_merge(existing, value);
                    }
                    _ => {
                        b.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (b, s) => *b = s.clone(),
    }
}

fn merged_object(default: Value, stored: Option<&Value>) -> Map<String, Value> {
    let mut base = default;
    if let Some(stored) = stored {
        if !stored.is_null() {
            deep_merge(&mut base, stored);
        }
    }
    match base {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

fn unique_strings(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for item in items {
        if seen.insert(item.clone()) {
            out.push(item);
        }
    }
    out
}

fn clamp_weight_string(value: &Value, fallback: f64) -> f64 {
    match js_number(value) {
        Some(n) if n.is_finite() => n.clamp(0.0, 3.0),
        _ => fallback,
    }
}

fn normalize_weights_value(raw: &Value) -> Value {
    let mut weights = parse_weights(raw);
    for bag in [&mut weights.sections, &mut weights.fields] {
        for value in bag.values_mut() {
            *value = value.clamp(0.0, 3.0);
        }
    }
    for sub in weights.options.values_mut() {
        for value in sub.values_mut() {
            *value = value.clamp(0.0, 3.0);
        }
    }
    serde_json::to_value(&weights).unwrap_or(Value::Null)
}

fn normalize_near_base(raw: &Value) -> Option<Value> {
    let Value::Object(rec) = raw else {
        return None;
    };
    let scene_id = js_string(rec.get("sceneId").unwrap_or(&Value::Null))
        .trim()
        .to_owned();
    if scene_id.is_empty() {
        return None;
    }
    let weights = normalize_weights_value(rec.get("weights").unwrap_or(&Value::Null));
    let disabled_sections: Vec<Value> = rec
        .get("disabledSections")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(js_string)
                .filter(|id| WARDROBE_SECTION_IDS.contains(&id.as_str()))
                .map(Value::String)
                .collect()
        })
        .unwrap_or_default();
    let locks: Vec<Value> = rec
        .get("locks")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(js_string)
                .filter(|key| field_slot(key).is_some())
                .map(Value::String)
                .collect()
        })
        .unwrap_or_default();
    let mut out = Map::new();
    out.insert("sceneId".to_owned(), Value::String(scene_id));
    out.insert("weights".to_owned(), weights);
    out.insert(
        "disabledSections".to_owned(),
        Value::Array(disabled_sections),
    );
    out.insert("locks".to_owned(), Value::Array(locks));
    Some(Value::Object(out))
}

fn normalize_last_result(raw: &Value) -> Option<Value> {
    let Value::Object(rec) = raw else {
        return None;
    };
    let text = str_slice(&js_string(rec.get("text").unwrap_or(&Value::Null)), 8000);
    if text.is_empty() {
        return None;
    }
    let drawn: Vec<Value> = rec
        .get("drawn")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().take(60).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|row| {
            let Value::Object(item) = row else {
                return None;
            };
            let mut out = Map::new();
            out.insert(
                "field".to_owned(),
                Value::String(js_string(item.get("field").unwrap_or(&Value::Null))),
            );
            out.insert(
                "zh".to_owned(),
                Value::String(js_string(item.get("zh").unwrap_or(&Value::Null))),
            );
            out.insert(
                "en".to_owned(),
                Value::String(js_string(item.get("en").unwrap_or(&Value::Null))),
            );
            out.insert(
                "level".to_owned(),
                Value::from(
                    js_number(item.get("level").unwrap_or(&Value::Null)).unwrap_or(0.0) as i64,
                ),
            );
            out.insert(
                "weight".to_owned(),
                Value::from(js_number(item.get("weight").unwrap_or(&Value::Null)).unwrap_or(0.0)),
            );
            Some(Value::Object(out))
        })
        .collect();
    let string_list = |key: &str, max: usize| -> Vec<Value> {
        rec.get(key)
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .take(max)
                    .map(|v| Value::String(js_string(v)))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut out = Map::new();
    out.insert("text".to_owned(), Value::String(text));
    out.insert(
        "levelNum".to_owned(),
        Value::from(js_number(rec.get("levelNum").unwrap_or(&Value::Null)).unwrap_or(0.0) as i64),
    );
    out.insert(
        "cap".to_owned(),
        Value::from(js_number(rec.get("cap").unwrap_or(&Value::Null)).unwrap_or(0.0) as i64),
    );
    out.insert(
        "seed".to_owned(),
        Value::from(js_number(rec.get("seed").unwrap_or(&Value::Null)).unwrap_or(-1.0) as i64),
    );
    out.insert(
        "tagCount".to_owned(),
        Value::from(js_number(rec.get("tagCount").unwrap_or(&Value::Null)).unwrap_or(0.0) as i64),
    );
    out.insert("drawn".to_owned(), Value::Array(drawn));
    out.insert(
        "dropped".to_owned(),
        Value::Array(string_list("dropped", 40)),
    );
    out.insert(
        "repaired".to_owned(),
        Value::Array(string_list("repaired", 40)),
    );
    out.insert("notes".to_owned(), Value::Array(string_list("notes", 20)));
    if let Some(slots) = rec.get("slots") {
        if slots.is_object() {
            out.insert("slots".to_owned(), slots.clone());
        }
    }
    let at = js_number(rec.get("at").unwrap_or(&Value::Null)).unwrap_or(0.0);
    let at = if at == 0.0 {
        crate::screens::notes::now_ms()
    } else {
        at as i64
    };
    out.insert("at".to_owned(), Value::from(at));
    Some(Value::Object(out))
}

pub fn normalize_wardrobe_state(stored: Option<&Value>) -> WardrobeUiState {
    let default = serde_json::to_value(WardrobeUiState::default()).expect("default state");
    let mut obj = merged_object(default, stored);

    let level = js_string(obj.get("level").unwrap_or(&Value::Null));
    obj.insert(
        "level".to_owned(),
        Value::String(if WARDROBE_LEVELS.contains(&level.as_str()) {
            level
        } else {
            "sfw".to_owned()
        }),
    );
    obj.insert(
        "randomLevel".to_owned(),
        Value::Bool(matches!(obj.get("randomLevel"), Some(Value::Bool(true)))),
    );
    let seed = js_number(obj.get("seed").unwrap_or(&Value::Null))
        .map(|v| (v.trunc() as i64).clamp(-1, 2_147_483_647))
        .unwrap_or(-1);
    obj.insert("seed".to_owned(), Value::from(seed));
    let prob = js_number(obj.get("baseProb").unwrap_or(&Value::Null)).unwrap_or(f64::NAN);
    obj.insert(
        "baseProb".to_owned(),
        Value::from(if prob.is_finite() && prob > 0.0 && prob <= 1.0 {
            prob
        } else {
            0.65
        }),
    );
    let tag_cap = js_string(obj.get("tagCap").unwrap_or(&Value::Null));
    obj.insert(
        "tagCap".to_owned(),
        Value::String(if WARDROBE_TAG_CAPS.contains(&tag_cap.as_str()) {
            tag_cap
        } else {
            "自动".to_owned()
        }),
    );
    let outfit_style = js_string(obj.get("outfitStyle").unwrap_or(&Value::Null));
    obj.insert(
        "outfitStyle".to_owned(),
        Value::String(if outfit_style.is_empty() {
            "随机".to_owned()
        } else {
            outfit_style
        }),
    );
    let breast = js_string(obj.get("breastSize").unwrap_or(&Value::Null));
    obj.insert(
        "breastSize".to_owned(),
        Value::String(if WARDROBE_BREAST_SIZES.contains(&breast.as_str()) {
            breast
        } else {
            "不指定".to_owned()
        }),
    );
    let not_false = |obj: &Map<String, Value>, key: &str| -> bool {
        !matches!(obj.get(key), Some(Value::Bool(false)))
    };
    obj.insert(
        "appearanceFollow".to_owned(),
        Value::Bool(not_false(&obj, "appearanceFollow")),
    );
    obj.insert(
        "hairFollow".to_owned(),
        Value::Bool(not_false(&obj, "hairFollow")),
    );
    obj.insert(
        "extraBody".to_owned(),
        Value::String(str_slice(
            &js_string(obj.get("extraBody").unwrap_or(&Value::Null)),
            2000,
        )),
    );
    obj.insert(
        "forceRole".to_owned(),
        Value::String(str_slice(
            &js_string(obj.get("forceRole").unwrap_or(&Value::Null)),
            200,
        )),
    );
    obj.insert(
        "applyMode".to_owned(),
        Value::String(
            if matches!(obj.get("applyMode"), Some(Value::String(s)) if s == "replace") {
                "replace".to_owned()
            } else {
                "append".to_owned()
            },
        ),
    );
    obj.insert(
        "qualityPrefix".to_owned(),
        Value::Bool(matches!(obj.get("qualityPrefix"), Some(Value::Bool(true)))),
    );
    obj.insert(
        "roleFavOnly".to_owned(),
        Value::Bool(matches!(obj.get("roleFavOnly"), Some(Value::Bool(true)))),
    );
    obj.insert(
        "rolePick".to_owned(),
        Value::Bool(not_false(&obj, "rolePick")),
    );
    obj.insert(
        "scenePick".to_owned(),
        Value::Bool(matches!(obj.get("scenePick"), Some(Value::Bool(true)))),
    );
    obj.insert(
        "duoRoleFill".to_owned(),
        Value::Bool(not_false(&obj, "duoRoleFill")),
    );

    // ── 干爽过滤
    let dry_default = serde_json::to_value(WardrobeDrySkinState::default()).expect("dry");
    let mut dry = merged_object(dry_default, obj.get("drySkin"));
    let all_tags = skin_moisture_all_tags();
    let groups: Vec<String> = unique_strings(
        dry.get("groups")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(js_string)
                    .filter(|id| WARDROBE_DRY_SKIN_GROUPS.contains(&id.as_str()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
    );
    let groups = if groups.is_empty() {
        WARDROBE_DRY_SKIN_GROUPS
            .iter()
            .map(|s| (*s).to_owned())
            .collect()
    } else {
        groups
    };
    dry.insert(
        "groups".to_owned(),
        Value::Array(groups.into_iter().map(Value::String).collect()),
    );
    dry.insert(
        "enabled".to_owned(),
        Value::Bool(matches!(dry.get("enabled"), Some(Value::Bool(true)))),
    );
    let only_raw = js_string(dry.get("onlyTags").unwrap_or(&Value::Null))
        .trim()
        .to_lowercase();
    let only_tags = if only_raw == "all" || only_raw == "none" {
        only_raw
    } else if !only_raw.is_empty() {
        unique_strings(
            only_raw
                .split(',')
                .map(|t| t.trim().to_owned())
                .filter(|t| all_tags.contains(t)),
        )
        .join(",")
    } else {
        String::new()
    };
    dry.insert("onlyTags".to_owned(), Value::String(only_tags));
    obj.insert("drySkin".to_owned(), Value::Object(dry));

    // ── 勾选池
    let pool_default = serde_json::to_value(WardrobePickPoolState::default()).expect("pool");
    let mut pool = merged_object(pool_default, obj.get("pickPool"));
    let mode = js_string(pool.get("mode").unwrap_or(&Value::Null));
    let mode = if WARDROBE_PICK_POOL_MODES.contains(&mode.as_str()) {
        mode
    } else {
        String::new()
    };
    let ids: Vec<Value> = unique_strings(
        pool.get("ids")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(js_string)
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
    )
    .into_iter()
    .take(500)
    .map(Value::String)
    .collect();
    let enabled = matches!(pool.get("enabled"), Some(Value::Bool(true))) && !mode.is_empty();
    pool.insert("mode".to_owned(), Value::String(mode));
    pool.insert("ids".to_owned(), Value::Array(ids));
    pool.insert("enabled".to_owned(), Value::Bool(enabled));
    obj.insert("pickPool".to_owned(), Value::Object(pool));

    // ── 全局服装库
    let lib_default =
        serde_json::to_value(WardrobeOutfitLibraryState::default()).expect("outfit library");
    let mut lib = merged_object(lib_default, obj.get("outfitLibrary"));
    let active = js_string(lib.get("active").unwrap_or(&Value::Null))
        .trim()
        .to_lowercase();
    let active_ok = !active.is_empty()
        && active
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    lib.insert(
        "active".to_owned(),
        Value::String(if active_ok { active } else { String::new() }),
    );
    let overrides_default = serde_json::to_value(OutfitOverrides::default()).expect("overrides");
    let mut overrides = merged_object(overrides_default, lib.get("overrides"));
    for key in ["socks", "shoes"] {
        let value = str_slice(
            &js_string(overrides.get(key).unwrap_or(&Value::Null))
                .trim()
                .to_lowercase(),
            60,
        );
        overrides.insert(key.to_owned(), Value::String(value));
    }
    lib.insert("overrides".to_owned(), Value::Object(overrides));
    lib.insert(
        "sceneOverride".to_owned(),
        Value::Bool(matches!(lib.get("sceneOverride"), Some(Value::Bool(true)))),
    );
    let raw_pool = lib
        .get("pool")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut pool_cats: Vec<String> = Vec::new();
    for raw in raw_pool
        .get("cats")
        .and_then(Value::as_array)
        .map(|a| a.as_slice())
        .unwrap_or(&[])
    {
        let mut id = js_string(raw).trim().to_lowercase();
        if id.is_empty() {
            continue;
        }
        if id == "nsfw" {
            id = "nsfw_outfit".to_owned();
        }
        if !pool_cats.contains(&id) {
            pool_cats.push(id);
        }
    }
    pool_cats.truncate(20);
    let max_level = js_number(raw_pool.get("maxLevel").unwrap_or(&Value::from(4)))
        .map(|v| v.trunc() as i64)
        .unwrap_or(4)
        .clamp(0, 4);
    let pool_ids: Vec<Value> = unique_strings(
        raw_pool
            .get("ids")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(|x| js_string(x).trim().to_owned())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
    )
    .into_iter()
    .take(400)
    .map(Value::String)
    .collect();
    let mut pool_obj = Map::new();
    pool_obj.insert(
        "enabled".to_owned(),
        Value::Bool(matches!(raw_pool.get("enabled"), Some(Value::Bool(true)))),
    );
    pool_obj.insert(
        "cats".to_owned(),
        Value::Array(pool_cats.into_iter().map(Value::String).collect()),
    );
    pool_obj.insert("maxLevel".to_owned(), Value::from(max_level));
    pool_obj.insert("ids".to_owned(), Value::Array(pool_ids));
    lib.insert("pool".to_owned(), Value::Object(pool_obj));
    lib.insert(
        "last".to_owned(),
        Value::String(str_slice(
            &js_string(lib.get("last").unwrap_or(&Value::Null))
                .trim()
                .to_lowercase(),
            60,
        )),
    );
    obj.insert("outfitLibrary".to_owned(), Value::Object(lib));

    // ── 特写快照
    match obj.get("nearBase").cloned() {
        Some(raw) => match normalize_near_base(&raw) {
            Some(value) => {
                obj.insert("nearBase".to_owned(), value);
            }
            None => {
                obj.remove("nearBase");
            }
        },
        None => {
            obj.remove("nearBase");
        }
    }

    // ── 发型选择器
    let hair_default = serde_json::to_value(WardrobeUiState::default().hair_picks).expect("hair");
    let mut hair = merged_object(hair_default, obj.get("hairPicks"));
    for key in WARDROBE_HAIR_PICKS {
        let value = js_string(hair.get(key).unwrap_or(&Value::Null));
        hair.insert(
            key.to_owned(),
            Value::String(if value.is_empty() {
                "角色标签发型".to_owned()
            } else {
                value
            }),
        );
    }
    obj.insert("hairPicks".to_owned(), Value::Object(hair));

    // ── 权重
    let weights = normalize_weights_value(obj.get("weights").unwrap_or(&Value::Null));
    obj.insert("weights".to_owned(), weights);

    // ── 锁 / 强制 / 关段 / 已选角色 / 作品
    let locks: Vec<Value> = unique_strings(
        obj.get("locks")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().map(js_string).collect::<Vec<_>>())
            .unwrap_or_default(),
    )
    .into_iter()
    .filter(|key| field_slot(key).is_some())
    .map(Value::String)
    .collect();
    obj.insert("locks".to_owned(), Value::Array(locks));
    let mut forced = Map::new();
    if let Some(Value::Object(raw)) = obj.get("forced") {
        for (key, value) in raw {
            if field_slot(key).is_some() {
                if let Value::String(text) = value {
                    if !text.trim().is_empty() {
                        forced.insert(key.clone(), Value::String(text.clone()));
                    }
                }
            }
        }
    }
    obj.insert("forced".to_owned(), Value::Object(forced));
    let disabled: Vec<Value> = unique_strings(
        obj.get("disabledSections")
            .and_then(Value::as_array)
            .map(|arr| arr.iter().map(js_string).collect::<Vec<_>>())
            .unwrap_or_default(),
    )
    .into_iter()
    .filter(|id| WARDROBE_SECTION_IDS.contains(&id.as_str()))
    .map(Value::String)
    .collect();
    obj.insert("disabledSections".to_owned(), Value::Array(disabled));
    let selected: Vec<Value> = unique_strings(
        obj.get("selectedRoles")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(js_string)
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
    )
    .into_iter()
    .take(8)
    .map(Value::String)
    .collect();
    obj.insert("selectedRoles".to_owned(), Value::Array(selected));
    let works: Vec<Value> = unique_strings(
        obj.get("roleWorks")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(js_string)
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
    )
    .into_iter()
    .take(20)
    .map(Value::String)
    .collect();
    obj.insert("roleWorks".to_owned(), Value::Array(works));

    match obj.get("lastResult").cloned() {
        Some(raw) => match normalize_last_result(&raw) {
            Some(value) => {
                obj.insert("lastResult".to_owned(), value);
            }
            None => {
                obj.remove("lastResult");
            }
        },
        None => {
            obj.remove("lastResult");
        }
    }

    // ── ui
    let ui_default = serde_json::to_value(WardrobeUiStateUi::default()).expect("ui");
    let mut ui = merged_object(ui_default, obj.get("ui"));
    let view = js_string(ui.get("view").unwrap_or(&Value::Null));
    ui.insert(
        "view".to_owned(),
        Value::String(if WARDROBE_VIEWS.contains(&view.as_str()) {
            view
        } else {
            "chars".to_owned()
        }),
    );
    let mut aspects = Map::new();
    if let Some(Value::Object(raw)) = ui.get("aspectOverride") {
        for (id, value) in raw {
            let key = id.trim();
            let v = js_string(value).trim().to_lowercase();
            if key.is_empty() || !matches!(v.as_str(), "portrait" | "landscape" | "both") {
                continue;
            }
            aspects.insert(key.to_owned(), Value::String(v));
        }
    }
    ui.insert("aspectOverride".to_owned(), Value::Object(aspects));
    ui.insert(
        "showSceneThumbs".to_owned(),
        Value::Bool(not_false(&ui, "showSceneThumbs")),
    );
    ui.insert(
        "showOutfitThumbs".to_owned(),
        Value::Bool(not_false(&ui, "showOutfitThumbs")),
    );
    ui.insert(
        "autoLevel".to_owned(),
        Value::Bool(not_false(&ui, "autoLevel")),
    );
    let scene_tab = js_string(ui.get("sceneTab").unwrap_or(&Value::Null));
    ui.insert(
        "sceneTab".to_owned(),
        Value::String(if WARDROBE_SCENE_TABS.contains(&scene_tab.as_str()) {
            scene_tab
        } else {
            "pair".to_owned()
        }),
    );
    let expanded: Vec<Value> = ui
        .get("expanded")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .map(js_string)
                .filter(|id| WARDROBE_SECTION_IDS.contains(&id.as_str()))
                .map(Value::String)
                .collect()
        })
        .unwrap_or_else(|| {
            WardrobeUiStateUi::default()
                .expanded
                .into_iter()
                .map(Value::String)
                .collect()
        });
    ui.insert("expanded".to_owned(), Value::Array(expanded));
    ui.insert(
        "charQuery".to_owned(),
        Value::String(str_slice(
            &js_string(ui.get("charQuery").unwrap_or(&Value::Null)),
            100,
        )),
    );
    ui.insert(
        "charWork".to_owned(),
        Value::String(js_string(ui.get("charWork").unwrap_or(&Value::Null))),
    );
    ui.insert(
        "charFavOnly".to_owned(),
        Value::Bool(matches!(ui.get("charFavOnly"), Some(Value::Bool(true)))),
    );
    ui.insert(
        "charSort".to_owned(),
        Value::String(
            if matches!(ui.get("charSort"), Some(Value::String(s)) if s == "name") {
                "name".to_owned()
            } else {
                "pop".to_owned()
            },
        ),
    );
    let page_size = js_number(ui.get("charPageSize").unwrap_or(&Value::Null)).unwrap_or(60.0);
    ui.insert(
        "charPageSize".to_owned(),
        Value::from(if [24.0, 60.0, 96.0].contains(&page_size) {
            page_size as i64
        } else {
            60
        }),
    );
    let scene_group = js_string(ui.get("sceneGroup").unwrap_or(&Value::Null));
    ui.insert(
        "sceneGroup".to_owned(),
        Value::String(if scene_group.is_empty() {
            "sfw".to_owned()
        } else {
            scene_group
        }),
    );
    ui.insert(
        "sceneQuery".to_owned(),
        Value::String(str_slice(
            &js_string(ui.get("sceneQuery").unwrap_or(&Value::Null)),
            100,
        )),
    );
    if !matches!(ui.get("openField"), Some(Value::String(_))) {
        ui.remove("openField");
    }
    obj.insert("ui".to_owned(), Value::Object(ui));

    serde_json::from_value(Value::Object(obj)).unwrap_or_default()
}

pub fn normalize_favorites(stored: Option<&Value>) -> WardrobeFavorites {
    let default = serde_json::to_value(WardrobeFavorites::default()).expect("favorites");
    let obj = merged_object(default, stored);
    let list = |key: &str, max: usize| -> Vec<String> {
        unique_strings(
            obj.get(key)
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .map(js_string)
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default(),
        )
        .into_iter()
        .take(max)
        .collect()
    };
    WardrobeFavorites {
        version: 1,
        characters: list("characters", 2000),
        scenes: list("scenes", 2000),
        works: list("works", 200),
    }
}

pub fn normalize_outfits(stored: Option<&Value>) -> WardrobeOutfitStore {
    let mut roles: BTreeMap<String, OutfitRecord> = BTreeMap::new();
    let source = stored
        .and_then(|v| v.get("roles"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    for (role, raw) in source {
        let Some(raw) = raw.as_object() else {
            continue;
        };
        let mut clean: Vec<OutfitSet> = Vec::new();
        for row in raw
            .get("list")
            .and_then(Value::as_array)
            .map(|a| a.as_slice())
            .unwrap_or(&[])
        {
            let Some(row) = row.as_object() else {
                continue;
            };
            let id = js_string(row.get("id").unwrap_or(&Value::Null))
                .trim()
                .to_owned();
            if id.is_empty() {
                continue;
            }
            let tags: Vec<String> = row
                .get("tags")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .map(|t| js_string(t).trim().to_lowercase())
                        .filter(|t| !t.is_empty())
                        .take(60)
                        .collect()
                })
                .unwrap_or_default();
            let mut fields: BTreeMap<String, String> = BTreeMap::new();
            if let Some(Value::Object(map)) = row.get("fields") {
                for (key, value) in map {
                    let v = js_string(value).trim().to_lowercase();
                    if !v.is_empty() {
                        fields.insert(key.clone(), v);
                    }
                }
            }
            let drop: Vec<String> = row
                .get("drop")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().take(20).map(js_string).collect())
                .unwrap_or_default();
            let note = str_slice(&js_string(row.get("note").unwrap_or(&Value::Null)), 300);
            clean.push(OutfitSet {
                id,
                zh: str_slice(&js_string(row.get("zh").unwrap_or(&Value::Null)), 60),
                cat: String::new(),
                level: Some(
                    js_number(row.get("level").unwrap_or(&Value::Null))
                        .unwrap_or(0.0)
                        .trunc()
                        .clamp(0.0, 4.0) as i64,
                ),
                tags,
                fields,
                drop,
                verified: matches!(row.get("verified"), Some(Value::Bool(true))),
                note,
                official: matches!(row.get("official"), Some(Value::Bool(true))),
            });
            if clean.len() >= 20 {
                break;
            }
        }
        let enabled = js_string(raw.get("enabled").unwrap_or(&Value::Null))
            .trim()
            .to_owned();
        roles.insert(
            role,
            OutfitRecord {
                enabled,
                list: clean,
            },
        );
        if roles.len() >= 400 {
            break;
        }
    }
    WardrobeOutfitStore { version: 1, roles }
}

pub fn normalize_presets(stored: Option<&Value>) -> WardrobePresetStore {
    let mut items: BTreeMap<String, WardrobePreset> = BTreeMap::new();
    let source = stored
        .and_then(|v| v.get("items"))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let now = crate::screens::notes::now_ms();
    for (id, raw) in source {
        let Some(rec) = raw.as_object() else {
            continue;
        };
        let name = js_string(rec.get("name").unwrap_or(&Value::Null))
            .trim()
            .to_owned();
        if name.is_empty() {
            continue;
        }
        let weights: WardrobeWeights = serde_json::from_value(normalize_weights_value(
            rec.get("weights").unwrap_or(&Value::Null),
        ))
        .unwrap_or_default();
        let level = js_string(rec.get("level").unwrap_or(&Value::Null));
        let created_at = js_number(rec.get("createdAt").unwrap_or(&Value::Null)).unwrap_or(0.0);
        let created_at = if created_at == 0.0 {
            now
        } else {
            created_at as i64
        };
        let mut preset = WardrobePreset {
            id: id.clone(),
            name: str_slice(&name, 60),
            created_at,
            level: if WARDROBE_LEVELS.contains(&level.as_str()) {
                level
            } else {
                "sfw".to_owned()
            },
            weights,
            locks: rec
                .get("locks")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().take(60).map(js_string).collect())
                .unwrap_or_default(),
            disabled_sections: rec
                .get("disabledSections")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .map(js_string)
                        .filter(|x| WARDROBE_SECTION_IDS.contains(&x.as_str()))
                        .collect()
                })
                .unwrap_or_default(),
            selected_roles: rec
                .get("selectedRoles")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().take(8).map(js_string).collect())
                .unwrap_or_default(),
            outfit_style: {
                let style = js_string(rec.get("outfitStyle").unwrap_or(&Value::Null));
                if style.is_empty() {
                    "随机".to_owned()
                } else {
                    style
                }
            },
            extra_body: str_slice(
                &js_string(rec.get("extraBody").unwrap_or(&Value::Null)),
                2000,
            ),
            ..WardrobePreset::default()
        };
        if let Some(value) = rec.get("tagCap") {
            if !value.is_null() {
                preset.tag_cap = Some(js_string(value));
            }
        }
        if let Some(value) = rec.get("baseProb") {
            if !value.is_null() {
                preset.base_prob = Some(clamp_weight_string(value, 0.65));
            }
        }
        if let Some(value) = rec.get("forceRole") {
            if !value.is_null() {
                preset.force_role = Some(js_string(value));
            }
        }
        if let Some(value) = rec.get("roleWorks") {
            if !value.is_null() {
                preset.role_works = Some(
                    value
                        .as_array()
                        .map(|arr| arr.iter().take(20).map(js_string).collect())
                        .unwrap_or_default(),
                );
            }
        }
        if let Some(value) = rec.get("breastSize") {
            if !value.is_null() {
                preset.breast_size = Some(js_string(value));
            }
        }
        for (key, slot) in [
            ("appearanceFollow", 0),
            ("hairFollow", 1),
            ("roleFavOnly", 2),
            ("rolePick", 3),
            ("scenePick", 4),
            ("duoRoleFill", 5),
        ] {
            if let Some(value) = rec.get(key) {
                if !value.is_null() {
                    let b = js_bool(value);
                    match slot {
                        0 => preset.appearance_follow = Some(b),
                        1 => preset.hair_follow = Some(b),
                        2 => preset.role_fav_only = Some(b),
                        3 => preset.role_pick = Some(b),
                        4 => preset.scene_pick = Some(b),
                        _ => preset.duo_role_fill = Some(b),
                    }
                }
            }
        }
        if let Some(Value::Object(map)) = rec.get("hairPicks") {
            let mut picks = BTreeMap::new();
            for (k, v) in map {
                picks.insert(k.clone(), js_string(v));
            }
            preset.hair_picks = Some(picks);
        }
        if let Some(Value::Object(dry)) = rec.get("drySkin") {
            let groups: Vec<String> = dry
                .get("groups")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .map(js_string)
                        .filter(|x| WARDROBE_DRY_SKIN_GROUPS.contains(&x.as_str()))
                        .collect()
                })
                .unwrap_or_else(|| {
                    WARDROBE_DRY_SKIN_GROUPS
                        .iter()
                        .map(|s| (*s).to_owned())
                        .collect()
                });
            preset.dry_skin = Some(WardrobeDrySkinState {
                enabled: js_bool(dry.get("enabled").unwrap_or(&Value::Null)),
                groups,
                only_tags: js_string(dry.get("onlyTags").unwrap_or(&Value::Null)),
            });
        }
        if let Some(Value::Object(pool)) = rec.get("pickPool") {
            let mode = js_string(pool.get("mode").unwrap_or(&Value::Null));
            preset.pick_pool = Some(WardrobePickPoolState {
                enabled: js_bool(pool.get("enabled").unwrap_or(&Value::Null)),
                mode: if WARDROBE_PICK_POOL_MODES.contains(&mode.as_str()) {
                    mode
                } else {
                    String::new()
                },
                ids: unique_strings(
                    pool.get("ids")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .map(js_string)
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default(),
                )
                .into_iter()
                .take(400)
                .collect(),
            });
        }
        items.insert(id, preset);
        if items.len() >= 60 {
            break;
        }
    }
    WardrobePresetStore { version: 1, items }
}

fn clamp_number(value: Option<f64>, min: f64, max: f64, fallback: f64) -> f64 {
    match value {
        Some(n) if n.is_finite() => n.clamp(min, max),
        _ => fallback,
    }
}

fn clamp_int(value: Option<f64>, min: f64, max: f64, fallback: i64) -> i64 {
    clamp_number(value, min, max, fallback as f64).trunc() as i64
}

fn unique_trimmed(items: Vec<String>, max: usize) -> Vec<String> {
    unique_strings(items).into_iter().take(max).collect()
}

pub fn normalize_wardrobe_generation_with(
    stored: Option<&Value>,
    defaults: &WardrobeGenerationState,
) -> WardrobeGenerationState {
    let default_value = serde_json::to_value(defaults).expect("generation defaults");
    let obj = merged_object(default_value, stored);
    let raw_params = obj
        .get("params")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut params: AnimaGenerationParams =
        serde_json::from_value(Value::Object(raw_params.clone())).unwrap_or_else(|_| {
            let mut p = default_wardrobe_generation_params(&defaults.params);
            p.base.negative_prompt =
                js_string(raw_params.get("negativePrompt").unwrap_or(&Value::Null));
            p
        });
    let num = |key: &str| js_number(raw_params.get(key).unwrap_or(&Value::Null));
    let model_stack = raw_params
        .get("modelStack")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let ms_str = |key: &str, fallback: &str| -> String {
        match model_stack.get(key) {
            Some(Value::Null) | None => fallback.to_owned(),
            Some(v) => js_string(v),
        }
    };
    let unet = ms_str("unetName", &params.model_stack.unet_name);
    let dtype = ms_str("weightDtype", &params.model_stack.weight_dtype);
    let clip = ms_str("clipName", &params.model_stack.clip_name);
    let clip_type = ms_str("clipType", &params.model_stack.clip_type);
    let vae = ms_str("vaeName", &params.model_stack.vae_name);
    params.model_stack.unet_name = unet;
    params.model_stack.weight_dtype = dtype;
    params.model_stack.clip_name = clip;
    params.model_stack.clip_type = clip_type;
    params.model_stack.vae_name = vae;
    params.base.width = clamp_int(num("width"), 16.0, 4096.0, params.base.width);
    params.base.height = clamp_int(num("height"), 16.0, 4096.0, params.base.height);
    let has_raw_resolution = stored
        .and_then(|value| value.get("params"))
        .and_then(|params| params.get("resolution"))
        .is_some_and(Value::is_object);
    if !has_raw_resolution {
        params.base.resolution = None;
    }
    params.base.ensure_resolution();
    if let Some(resolution) = params.base.resolution.clone() {
        params.base.resolution = Some(resolution.clamped_to_max_side(4096));
    }
    params.base.sync_resolution_size();
    params.base.steps = clamp_int(num("steps"), 1.0, 150.0, params.base.steps);
    params.base.cfg = clamp_number(num("cfg"), 0.0, 30.0, params.base.cfg);
    params.base.seed = clamp_int(num("seed"), 0.0, 2_147_483_647.0, params.base.seed as i64) as f64;
    params.base.randomize_seed = matches!(raw_params.get("randomizeSeed"), Some(Value::Bool(true)));
    params.base.sampler_name = match raw_params.get("samplerName") {
        Some(Value::Null) | None => params.base.sampler_name.clone(),
        Some(v) => js_string(v),
    };
    params.base.scheduler = match raw_params.get("scheduler") {
        Some(Value::Null) | None => params.base.scheduler.clone(),
        Some(v) => js_string(v),
    };
    params.base.negative_prompt = str_slice(
        &js_string(raw_params.get("negativePrompt").unwrap_or(&Value::Null)),
        8000,
    );
    params.base.positive_prompt.clear();
    params.base.batch_size = 1;
    params.base.draw_text = None;
    if let Some(Value::Object(stages)) = raw_params.get("stages") {
        for (key, value) in stages {
            if !value.is_null() {
                params.stages.set(key, js_bool(value));
            }
        }
    }
    params.stages.img2img = false;
    if let Some(Value::Object(img2img)) = raw_params.get("img2img") {
        if let Some(v) = img2img.get("enabled") {
            if !v.is_null() {
                params.img2img.enabled = js_bool(v);
            }
        }
        if let Some(v) = img2img.get("fit") {
            if !v.is_null() {
                params.img2img.fit = js_string(v);
            }
        }
        if let Some(v) = img2img.get("upscaleMethod") {
            if !v.is_null() {
                params.img2img.upscale_method = js_string(v);
            }
        }
    }
    params.img2img.image_name.clear();
    if let Some(Value::Object(hires)) = raw_params.get("hires") {
        if let Some(v) = hires.get("modelName") {
            if !v.is_null() {
                params.hires.model_name = js_string(v);
            }
        }
        if let Some(v) = hires.get("rescaleMethod") {
            if !v.is_null() {
                params.hires.rescale_method = js_string(v);
            }
        }
        params.hires.pre_percent = clamp_number(
            hires.get("prePercent").and_then(js_number),
            1.0,
            400.0,
            params.hires.pre_percent,
        );
        params.hires.post_percent = clamp_number(
            hires.get("postPercent").and_then(js_number),
            1.0,
            400.0,
            params.hires.post_percent,
        );
    }
    if let Some(Value::Object(refine)) = raw_params.get("refine") {
        params.refine.steps = clamp_int(
            refine.get("steps").and_then(js_number),
            1.0,
            150.0,
            params.refine.steps,
        );
        params.refine.cfg = clamp_number(
            refine.get("cfg").and_then(js_number),
            0.0,
            30.0,
            params.refine.cfg,
        );
        params.refine.denoise = clamp_number(
            refine.get("denoise").and_then(js_number),
            0.0,
            1.0,
            params.refine.denoise,
        );
        if let Some(v) = refine.get("samplerName") {
            if !v.is_null() {
                params.refine.sampler_name = js_string(v);
            }
        }
        if let Some(v) = refine.get("scheduler") {
            if !v.is_null() {
                params.refine.scheduler = js_string(v);
            }
        }
    }
    let mut loras = Vec::new();
    if let Some(arr) = raw_params.get("loras").and_then(Value::as_array) {
        for raw in arr {
            let Some(rec) = raw.as_object() else {
                continue;
            };
            let name = js_string(rec.get("name").unwrap_or(&Value::Null))
                .trim()
                .to_owned();
            if name.is_empty() {
                continue;
            }
            let trigger_words = rec
                .get("triggerWords")
                .and_then(Value::as_array)
                .map(|a| unique_trimmed(a.iter().map(js_string).collect::<Vec<_>>(), 50))
                .unwrap_or_default();
            let display_name = js_string(rec.get("displayName").unwrap_or(&Value::Null))
                .trim()
                .to_owned();
            let file_path = js_string(rec.get("filePath").unwrap_or(&Value::Null))
                .trim()
                .to_owned();
            let sha256 = js_string(rec.get("sha256").unwrap_or(&Value::Null))
                .trim()
                .to_owned();
            let preview_url = js_string(rec.get("previewUrl").unwrap_or(&Value::Null))
                .trim()
                .to_owned();
            loras.push(xyz_core::workflow::LoraSelection {
                name,
                display_name: if display_name.is_empty() {
                    None
                } else {
                    Some(display_name)
                },
                strength: clamp_number(rec.get("strength").and_then(js_number), -10.0, 10.0, 1.0),
                clip_strength: clamp_number(
                    rec.get("clipStrength").and_then(js_number),
                    -10.0,
                    10.0,
                    1.0,
                ),
                active: !matches!(rec.get("active"), Some(Value::Bool(false))),
                file_path: if file_path.is_empty() {
                    None
                } else {
                    Some(file_path)
                },
                sha256: if sha256.is_empty() {
                    None
                } else {
                    Some(sha256)
                },
                preview_url: if preview_url.is_empty() {
                    None
                } else {
                    Some(preview_url)
                },
                patch_name: None,
                trigger_words,
            });
            if loras.len() >= 50 {
                break;
            }
        }
    }
    params.base.loras = loras;
    let auto_trigger = !matches!(obj.get("autoTrigger"), Some(Value::Bool(false)));
    let manual_triggers = obj
        .get("manualTriggers")
        .and_then(Value::as_array)
        .map(|a| unique_trimmed(a.iter().map(js_string).collect::<Vec<_>>(), 60))
        .unwrap_or_default();
    let continuous_count = clamp_int(
        obj.get("continuousCount").and_then(js_number),
        1.0,
        WARDROBE_CONTINUOUS_MAX as f64,
        4,
    );
    WardrobeGenerationState {
        version: 1,
        params,
        auto_trigger,
        manual_triggers,
        continuous_count,
    }
}

/* ------------------------------------------------------------------ *
 * 生成文本辅助（`text.ts` / `generation.ts`）
 * ------------------------------------------------------------------ */

pub fn to_apply_text(text: &str, with_quality_prefix: bool) -> String {
    let clean = text.trim();
    if clean.is_empty() {
        return String::new();
    }
    if !with_quality_prefix {
        return clean.to_owned();
    }
    if clean.to_lowercase().contains("masterpiece") {
        return clean.to_owned();
    }
    format!("{}, {clean}", xyz_core::sheet::SHEET_DEFAULT_STYLE_ANIMA)
}

pub fn count_tags(text: &str) -> usize {
    text.split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .count()
}

pub fn wardrobe_trigger_words(state: &WardrobeGenerationState) -> Vec<String> {
    let mut words: Vec<String> = state.manual_triggers.clone();
    if state.auto_trigger {
        for lora in state.params.base.loras.iter().filter(|l| l.active) {
            words.extend(lora.trigger_words.iter().cloned());
        }
    }
    unique_trimmed(words, 80)
}

pub fn build_wardrobe_prompt(
    state: &WardrobeGenerationState,
    text: &str,
    quality_prefix: bool,
) -> String {
    let base = to_apply_text(text, quality_prefix);
    let base = base.trim();
    if base.is_empty() {
        return String::new();
    }
    let triggers = wardrobe_trigger_words(state);
    if triggers.is_empty() {
        base.to_owned()
    } else {
        format!("{base}, {}", triggers.join(", "))
    }
}

/// 交给 `build_anima_prompt` 的参数快照：强制单张 + 文生图 + 不带水印。
pub fn build_wardrobe_generation_params(
    state: &WardrobeGenerationState,
    prompt: &str,
) -> AnimaGenerationParams {
    let mut params = state.params.clone();
    params.base.positive_prompt = prompt.to_owned();
    params.base.batch_size = 1;
    params.base.draw_text = None;
    params.base.prompt_blocks = None;
    params.base.tipo = None;
    params.stages.img2img = false;
    params.img2img.image_name.clear();
    params.base.filename_prefix = WARDROBE_OUTPUT_PREFIX.to_owned();
    for lora in &mut params.base.loras {
        lora.trigger_words.clear();
    }
    params
}

/// 标准 LoRA 插入路径用的合并：按 name 去重，已有条目保留原触发词。
pub fn merge_wardrobe_lora(
    loras: &mut Vec<xyz_core::workflow::LoraSelection>,
    selection: xyz_core::workflow::LoraSelection,
) {
    if let Some(existing) = loras.iter_mut().find(|l| l.name == selection.name) {
        let keep_triggers = if selection.trigger_words.is_empty() {
            existing.trigger_words.clone()
        } else {
            selection.trigger_words.clone()
        };
        *existing = selection;
        existing.trigger_words = keep_triggers;
    } else {
        loras.push(selection);
    }
}

pub fn parse_triggers(value: &str) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut words: Vec<String> = Vec::new();
    for part in value.split([',', '，', '\n']) {
        let word = part.trim();
        let key = word.to_lowercase();
        if word.is_empty() || !seen.insert(key) {
            continue;
        }
        words.push(word.to_owned());
        if words.len() >= 50 {
            break;
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_state_round_trips() {
        let state = WardrobeUiState::default();
        let value = serde_json::to_value(&state).unwrap();
        let back = normalize_wardrobe_state(Some(&value));
        assert_eq!(back.level, "sfw");
        assert_eq!(back.seed, -1);
        assert_eq!(back.base_prob, 0.65);
        assert_eq!(back.ui.view, "chars");
        assert_eq!(back.ui.expanded, vec!["count", "hair"]);
        assert_eq!(
            back.hair_picks.get("hair_len").map(String::as_str),
            Some("角色标签发型")
        );
        assert!(back.role_pick);
        assert!(back.duo_role_fill);
        assert_eq!(back.dry_skin.groups.len(), 5);
    }

    #[test]
    fn normalize_repairs_bad_values() {
        let stored = json!({
            "level": "nope",
            "seed": "42.9",
            "baseProb": 5,
            "tagCap": "99",
            "breastSize": "?",
            "locks": ["role", "bogus", "role"],
            "forced": {"place": "street", "bogus": "x", "weather": "  "},
            "disabledSections": ["hair", "nope"],
            "selectedRoles": ["a", "a", "b"],
            "drySkin": {"enabled": true, "groups": ["skin", "bogus"], "onlyTags": "Wet Skin, bogus"},
            "pickPool": {"enabled": true, "mode": "pose", "ids": ["x", "x", ""]},
            "outfitLibrary": {"active": "Bad Id!", "overrides": {"socks": " Thighhighs "}, "pool": {"enabled": true, "cats": ["nsfw", "nsfw_outfit"], "maxLevel": 9}},
            "ui": {"view": "scenes", "aspectOverride": {"sc_1": "portrait", "sc_2": "nope"}, "charPageSize": 24, "expanded": ["hair", "bogus"]},
            "weights": {"sections": {"hair": 9}, "fields": {"place": "2"}, "options": {"socks": {"thighhighs": 5}}},
        });
        let state = normalize_wardrobe_state(Some(&stored));
        assert_eq!(state.level, "sfw");
        assert_eq!(state.seed, 42);
        assert_eq!(state.base_prob, 0.65);
        assert_eq!(state.tag_cap, "自动");
        assert_eq!(state.breast_size, "不指定");
        assert_eq!(state.locks, vec!["role"]);
        assert_eq!(state.forced.len(), 1);
        assert_eq!(
            state.forced.get("place").map(String::as_str),
            Some("street")
        );
        assert_eq!(state.disabled_sections, vec!["hair"]);
        assert_eq!(state.selected_roles, vec!["a", "b"]);
        assert!(state.dry_skin.enabled);
        assert_eq!(state.dry_skin.groups, vec!["skin"]);
        assert_eq!(state.dry_skin.only_tags, "wet skin");
        assert!(state.pick_pool.enabled);
        assert_eq!(state.pick_pool.ids, vec!["x"]);
        assert_eq!(state.outfit_library.active, "");
        assert_eq!(state.outfit_library.overrides.socks, "thighhighs");
        assert_eq!(state.outfit_library.pool.cats, vec!["nsfw_outfit"]);
        assert_eq!(state.outfit_library.pool.max_level, 4);
        assert_eq!(state.ui.view, "scenes");
        assert_eq!(state.ui.aspect_override.len(), 1);
        assert_eq!(state.ui.char_page_size, 24);
        assert_eq!(state.ui.expanded, vec!["hair"]);
        assert_eq!(state.weights.sections.get("hair"), Some(&3.0));
        assert_eq!(state.weights.fields.get("place"), Some(&2.0));
        assert_eq!(
            state
                .weights
                .options
                .get("socks")
                .and_then(|m| m.get("thighhighs")),
            Some(&3.0)
        );
    }

    #[test]
    fn normalize_favorites_and_outfits() {
        let fav = normalize_favorites(Some(&json!({"characters": ["a", "a", ""], "works": ["w"]})));
        assert_eq!(fav.characters, vec!["a"]);
        assert_eq!(fav.works, vec!["w"]);
        let store = normalize_outfits(Some(&json!({
            "roles": {
                "tifa": {"enabled": "default", "list": [
                    {"id": "default", "zh": "日常", "level": 9, "tags": [" A ", "b"], "fields": {"top": " Shirt ", "bottom": ""}, "verified": true},
                    {"id": "", "zh": "skip"}
                ]}
            }
        })));
        let rec = store.roles.get("tifa").unwrap();
        assert_eq!(rec.enabled, "default");
        assert_eq!(rec.list.len(), 1);
        assert_eq!(rec.list[0].level, Some(4));
        assert_eq!(rec.list[0].tags, vec!["a", "b"]);
        assert_eq!(
            rec.list[0].fields.get("top").map(String::as_str),
            Some("shirt")
        );
        assert!(rec.list[0].verified);
    }

    #[test]
    fn normalize_presets_keeps_optional_keys_absent() {
        let store = normalize_presets(Some(&json!({
            "items": {
                "p1": {"name": "老预设", "level": "explicit", "weights": {"sections": {"hair": 2}}},
                "p2": {"name": "新预设", "level": "sfw", "tagCap": "24", "baseProb": 0.5, "drySkin": {"enabled": true, "groups": ["skin"], "onlyTags": "all"}, "pickPool": {"enabled": true, "mode": "near", "ids": ["a"]}},
                "p3": {"name": ""}
            }
        })));
        assert_eq!(store.items.len(), 2);
        let old = store.items.get("p1").unwrap();
        assert!(old.tag_cap.is_none());
        assert!(old.dry_skin.is_none());
        assert!(old.pick_pool.is_none());
        assert_eq!(old.weights.sections.get("hair"), Some(&2.0));
        let new = store.items.get("p2").unwrap();
        assert_eq!(new.tag_cap.as_deref(), Some("24"));
        assert_eq!(new.base_prob, Some(0.5));
        assert_eq!(new.dry_skin.as_ref().unwrap().only_tags, "all");
        assert_eq!(new.pick_pool.as_ref().unwrap().mode, "near");
    }

    #[test]
    fn normalize_generation_forces_single_image_and_clears_loras_prompt() {
        let stored = json!({
            "params": {
                "positivePrompt": "should be cleared",
                "negativePrompt": "bad hands",
                "width": 99999,
                "steps": 0,
                "cfg": 99,
                "batchSize": 4,
                "stages": {"img2img": true, "refinePass": false},
                "img2img": {"imageName": "ref.png"},
                "loras": [
                    {"name": "a", "strength": 5, "triggerWords": ["x", "x", "y"]},
                    {"name": ""}
                ]
            },
            "autoTrigger": false,
            "manualTriggers": ["m", "m"],
            "continuousCount": 99
        });
        let state =
            normalize_wardrobe_generation_with(Some(&stored), &WardrobeGenerationState::default());
        assert_eq!(state.params.base.positive_prompt, "");
        assert_eq!(state.params.base.negative_prompt, "bad hands");
        let resolution = state.params.base.resolution.as_ref().unwrap();
        assert_eq!(
            (state.params.base.width, state.params.base.height),
            resolution.size()
        );
        assert!(state.params.base.width.max(state.params.base.height) <= 4096);
        assert_eq!(state.params.base.steps, 1);
        assert_eq!(state.params.base.cfg, 30.0);
        assert_eq!(state.params.base.batch_size, 1);
        assert!(!state.params.stages.img2img);
        assert!(!state.params.stages.refine_pass);
        assert_eq!(state.params.img2img.image_name, "");
        assert_eq!(state.params.base.loras.len(), 1);
        assert_eq!(state.params.base.loras[0].strength, 5.0);
        assert_eq!(state.params.base.loras[0].trigger_words, vec!["x", "y"]);
        assert!(!state.auto_trigger);
        assert_eq!(state.manual_triggers, vec!["m"]);
        assert_eq!(state.continuous_count, 20);
    }

    #[test]
    fn normalize_generation_migrates_and_clamps_resolution() {
        let defaults = WardrobeGenerationState::default();
        let default_res = defaults.params.base.resolution.as_ref().unwrap();
        assert_eq!(
            (defaults.params.base.width, defaults.params.base.height),
            default_res.size()
        );
        assert_eq!(
            (defaults.params.base.width, defaults.params.base.height),
            (1024, 1536)
        );

        let stored = json!({"params": {"width": 832, "height": 1216}});
        let state = normalize_wardrobe_generation_with(Some(&stored), &defaults);
        let res = state.params.base.resolution.as_ref().unwrap();
        assert_eq!(res.aspect_ratio, xyz_core::resolution::RATIO_PHOTO_V);
        assert_eq!(
            (state.params.base.width, state.params.base.height),
            (816, 1216)
        );

        let stored = json!({"params": {"resolution": {"aspectRatio": "2:3 (Portrait Photo)", "megapixels": 16.0, "multiple": 16}}});
        let state = normalize_wardrobe_generation_with(Some(&stored), &defaults);
        let res = state.params.base.resolution.as_ref().unwrap();
        assert!(res.megapixels < 16.0);
        assert!(state.params.base.width.max(state.params.base.height) <= 4096);
        assert_eq!(
            (state.params.base.width, state.params.base.height),
            res.size()
        );
    }

    #[test]
    fn prompt_building_and_triggers() {
        let mut state = WardrobeGenerationState::default();
        state
            .params
            .base
            .loras
            .push(xyz_core::workflow::LoraSelection {
                name: "style".to_owned(),
                trigger_words: vec!["watercolor".to_owned()],
                ..xyz_core::workflow::LoraSelection::new("style", 1.0)
            });
        state.manual_triggers = vec!["smile".to_owned()];
        assert_eq!(wardrobe_trigger_words(&state), vec!["smile", "watercolor"]);
        assert_eq!(
            build_wardrobe_prompt(&state, "1girl, solo", false),
            "1girl, solo, smile, watercolor"
        );
        let prefixed = build_wardrobe_prompt(&state, "1girl", true);
        assert!(prefixed.starts_with(xyz_core::sheet::SHEET_DEFAULT_STYLE_ANIMA));
        assert!(prefixed.ends_with("1girl, smile, watercolor"));
        let params = build_wardrobe_generation_params(&state, "1girl");
        assert_eq!(params.base.positive_prompt, "1girl");
        assert_eq!(params.base.batch_size, 1);
        assert_eq!(params.base.filename_prefix, WARDROBE_OUTPUT_PREFIX);
        assert!(params.base.loras[0].trigger_words.is_empty());
        assert_eq!(count_tags("a, b, ,c"), 3);
        assert_eq!(parse_triggers("a，b, a\nc"), vec!["a", "b", "c"]);
    }
}
