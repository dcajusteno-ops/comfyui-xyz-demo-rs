//! 服装库（`outfitLibrary.ts`）：池抽取 / 覆盖层 / 生效三元组。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::characters::outfit_item;
use super::outfit_style::anchor_of;
use super::outfit_triplet::outfit_triplet;
use super::rng::WardrobeRandom;
use super::{OutfitCategory, OutfitSet, StateMap, WardrobeData};

pub type OutfitTriplet = (Vec<String>, Vec<String>, BTreeMap<String, String>);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutfitPoolState {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub cats: Vec<String>,
    #[serde(default = "default_max_level")]
    pub max_level: i64,
    #[serde(default)]
    pub ids: Vec<String>,
}

fn default_max_level() -> i64 {
    4
}

impl Default for OutfitPoolState {
    fn default() -> Self {
        OutfitPoolState {
            enabled: false,
            cats: Vec::new(),
            max_level: 4,
            ids: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct LibraryState {
    pub active: String,
    pub overrides: BTreeMap<String, String>,
    pub scene_override: bool,
    pub pool: OutfitPoolState,
    pub last: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LibraryPick {
    pub on: bool,
    pub item: Option<OutfitSet>,
    pub why: String,
}

pub fn normalize_cat(value: &str) -> String {
    let c = value.trim().to_lowercase();
    if c == "nsfw" {
        "nsfw_outfit".to_string()
    } else {
        c
    }
}

pub fn normalize_pool(raw: Option<&serde_json::Value>) -> OutfitPoolState {
    let Some(obj) = raw.and_then(|v| v.as_object()) else {
        return OutfitPoolState::default();
    };
    let mut cats: Vec<String> = Vec::new();
    if let Some(arr) = obj.get("cats").and_then(|v| v.as_array()) {
        for value in arr {
            let cat = normalize_cat(value.as_str().unwrap_or(""));
            if !cat.is_empty() && !cats.contains(&cat) {
                cats.push(cat);
            }
        }
    }
    let mut ids: Vec<String> = Vec::new();
    if let Some(arr) = obj.get("ids").and_then(|v| v.as_array()) {
        for value in arr {
            let id = value.as_str().unwrap_or("").trim().to_lowercase();
            if !id.is_empty() && !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    let cap = obj
        .get("maxLevel")
        .and_then(|v| v.as_f64())
        .map(|v| v.trunc() as i64)
        .unwrap_or(4);
    OutfitPoolState {
        enabled: obj
            .get("enabled")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        cats,
        max_level: cap.clamp(0, 4),
        ids,
    }
}

impl LibraryState {
    pub fn from_data(data: &WardrobeData) -> Self {
        let meta = &data.outfit_library.meta;
        let mut overrides: BTreeMap<String, String> = BTreeMap::new();
        for key in ["socks", "shoes"] {
            overrides.insert(
                key.to_string(),
                meta.overrides
                    .get(key)
                    .cloned()
                    .unwrap_or_default()
                    .trim()
                    .to_lowercase(),
            );
        }
        LibraryState {
            active: meta.active.trim().to_lowercase(),
            overrides,
            scene_override: meta.scene_override,
            pool: normalize_pool(meta.pool.as_ref()),
            last: String::new(),
        }
    }

    pub fn pool(&self) -> OutfitPoolState {
        self.pool.clone()
    }

    pub fn overrides(&self) -> (String, String) {
        (
            self.overrides.get("socks").cloned().unwrap_or_default(),
            self.overrides.get("shoes").cloned().unwrap_or_default(),
        )
    }
}

pub fn library_items(data: &WardrobeData) -> &[OutfitSet] {
    &data.outfit_library.outfits
}

pub fn library_categories(data: &WardrobeData) -> &[OutfitCategory] {
    &data.outfit_library.meta.categories
}

pub fn library_active_item<'a>(
    data: &'a WardrobeData,
    state: &LibraryState,
) -> Option<&'a OutfitSet> {
    let active = state.active.trim().to_lowercase();
    if active.is_empty() {
        return None;
    }
    library_items(data)
        .iter()
        .find(|item| item.id.to_lowercase() == active)
}

const SOCK_WORDS: [&str; 9] = [
    "thighhigh",
    "pantyhose",
    "sock",
    "stocking",
    "garter",
    "tights",
    "barefoot",
    "leg warmer",
    "kneehigh",
];
const SHOE_WORDS: [&str; 12] = [
    "heel",
    "boot",
    "shoe",
    "loafer",
    "sneaker",
    "sandal",
    "mary jane",
    "slipper",
    "geta",
    "uwabaki",
    "bare feet",
    "barefoot",
];

pub fn tag_class(tag: &str) -> &'static str {
    let t = tag.trim().to_lowercase();
    if t.is_empty() {
        return "";
    }
    if SOCK_WORDS.iter().any(|w| t.contains(w)) {
        return "socks";
    }
    if SHOE_WORDS.iter().any(|w| t.contains(w)) {
        return "shoes";
    }
    ""
}

const SWIM_TAG_WORDS: [&str; 5] = ["bikini", "swimsuit", "one-piece", "swim brief", "monokini"];

pub fn is_swim_suit(item: Option<&OutfitSet>) -> bool {
    let Some(item) = item else {
        return false;
    };
    let blob = item
        .tags
        .iter()
        .map(|x| x.to_lowercase())
        .collect::<Vec<_>>()
        .join(" ");
    SWIM_TAG_WORDS.iter().any(|w| blob.contains(w))
}

fn pool_anchor_not_swim(st: &StateMap, outfit_style: &str, data: &WardrobeData) -> bool {
    anchor_of(data, st, outfit_style).0 != "swim"
}

pub fn resolve_library_pick(
    data: &WardrobeData,
    state: &LibraryState,
    lv: i64,
    seed: Option<i64>,
    st: &StateMap,
    outfit_style: &str,
) -> LibraryPick {
    let pool = state.pool();
    if !pool.enabled {
        return LibraryPick {
            on: false,
            item: None,
            why: String::new(),
        };
    }
    let cap = pool.max_level;
    let top = lv.min(cap);
    let drop_swim = pool_anchor_not_swim(st, outfit_style, data);
    let cand: Vec<&OutfitSet> = library_items(data)
        .iter()
        .filter(|item| {
            if item.level.unwrap_or(0) > top {
                return false;
            }
            let id = item.id.to_lowercase();
            if !pool.ids.is_empty() {
                return pool.ids.contains(&id);
            }
            if !pool.cats.is_empty() {
                return pool.cats.contains(&normalize_cat(&item.cat));
            }
            true
        })
        .filter(|item| !(drop_swim && is_swim_suit(Some(item))))
        .collect();
    if cand.is_empty() {
        return LibraryPick {
            on: true,
            item: None,
            why: format!(
                "服装池：该档位/分类无可用套（lv={lv} cap={cap}）→ 本次不套用服装{}",
                if drop_swim {
                    "；已剔除泳装套（当前锚点非泳装）"
                } else {
                    ""
                }
            ),
        };
    }
    let mut rng = match seed {
        Some(s) if s >= 0 => WardrobeRandom::new(s),
        _ => WardrobeRandom::unseeded(),
    };
    let item = cand[rng.randrange(cand.len() as i64, None, 1) as usize].clone();
    let name = if item.zh.is_empty() {
        item.id.clone()
    } else {
        item.zh.clone()
    };
    LibraryPick {
        on: true,
        item: Some(item),
        why: format!("服装池 {} 套 → 本次抽到「{name}」", cand.len()),
    }
}

pub fn apply_library_overrides(
    state: &LibraryState,
    extras: &[String],
    drops: &[String],
    sets: &BTreeMap<String, String>,
) -> OutfitTriplet {
    let (socks, shoes) = state.overrides();
    if socks.is_empty() && shoes.is_empty() {
        return (extras.to_vec(), drops.to_vec(), sets.clone());
    }
    let mut next_extras: Vec<String> = extras.to_vec();
    let mut next_drops: Vec<String> = drops.to_vec();
    let mut next_sets: BTreeMap<String, String> = sets.clone();
    for (key, value) in [("socks", socks), ("shoes", shoes)] {
        let value = value.trim().to_lowercase();
        if value.is_empty() {
            continue;
        }
        let mut i = next_extras.len();
        while i > 0 {
            i -= 1;
            if tag_class(&next_extras[i]) == key {
                next_extras.remove(i);
            }
        }
        if !next_drops.iter().any(|d| d == key) {
            next_drops.push(key.to_string());
        }
        next_sets.insert(key.to_string(), value);
        if key == "shoes" {
            if !next_drops.iter().any(|d| d == "n_shoes_keep") {
                next_drops.push("n_shoes_keep".to_string());
            }
            next_sets.remove("n_shoes_keep");
        }
    }
    (next_extras, next_drops, next_sets)
}

pub fn library_outfit_item(
    data: &WardrobeData,
    state: &LibraryState,
    lv: i64,
    item: Option<&OutfitSet>,
) -> OutfitTriplet {
    let tri = outfit_triplet(data, item, lv);
    if tri.0.is_empty() && tri.1.is_empty() {
        return tri;
    }
    apply_library_overrides(state, &tri.0, &tri.1, &tri.2)
}

pub fn library_outfit_active(data: &WardrobeData, state: &LibraryState, lv: i64) -> OutfitTriplet {
    let chosen = library_active_item(data, state);
    library_outfit_item(data, state, lv, chosen)
}

pub fn effective_outfit(
    data: &WardrobeData,
    state: &LibraryState,
    role_trigger: &str,
    lv: i64,
    scene_has_outfit: bool,
    pick: Option<&LibraryPick>,
) -> OutfitTriplet {
    if let Some(item) = outfit_item(data, role_trigger) {
        return outfit_triplet(data, Some(item), lv);
    }
    if let Some(pick) = pick {
        if pick.on {
            return library_outfit_item(data, state, lv, pick.item.as_ref());
        }
    }
    if scene_has_outfit && !state.scene_override {
        return (Vec::new(), Vec::new(), BTreeMap::new());
    }
    library_outfit_active(data, state, lv)
}
