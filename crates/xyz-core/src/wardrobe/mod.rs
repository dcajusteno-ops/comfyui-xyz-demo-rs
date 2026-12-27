//! Anima 造型台引擎（`desktop-source/src/lib/wardrobe/` 的 Rust 移植）。
//!
//! 数据表从 `assets/dist/data/wardrobe/` 的 20 个 JSON 一次性加载，加载时建好
//! 全部索引（字段表 / 合并角色库 / 作品表 / 场景表 / 档位覆盖 / 互斥正则）。

pub mod characters;
pub mod collect;
pub mod draw;
pub mod duo;
pub mod levels;
pub mod link;
pub mod mutex;
pub mod near;
pub mod nsfw;
pub mod outfit_library;
pub mod outfit_style;
pub mod outfit_triplet;
pub mod overrides;
pub mod pose_pack;
pub mod repair;
pub mod rng;
pub mod sanitize;
pub mod scene_clothing;
pub mod scenes;
pub mod skin_moisture;
pub mod slots;
pub mod weights;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};

fn de_null_string<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}

fn de_null_vec<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Vec<T>, D::Error> {
    Ok(Option::<Vec<T>>::deserialize(d)?.unwrap_or_default())
}

fn de_null_map<'de, D: Deserializer<'de>, V: Deserialize<'de>>(
    d: D,
) -> Result<BTreeMap<String, V>, D::Error> {
    Ok(Option::<BTreeMap<String, V>>::deserialize(d)?.unwrap_or_default())
}

/// 有序字符串表（保留 JSON 文档顺序）：场景 tags 与法典预设的字段顺序决定
/// `_preset_fields` 与 state 插入顺序，进而决定正文标签顺序。
#[derive(Debug, Clone, Default)]
pub struct PresetMap {
    entries: Vec<(String, String)>,
}

impl PresetMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, key: String, value: String) {
        if let Some(entry) = self.entries.iter_mut().find(|(k, _)| *k == key) {
            entry.1 = value;
        } else {
            self.entries.push((key, value));
        }
    }

    pub fn get(&self, key: &str) -> Option<&String> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.entries.iter().any(|(k, _)| k == key)
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.entries.iter().map(|(k, _)| k)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &String)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

impl<'de> Deserialize<'de> for PresetMap {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct PresetVisitor;
        impl<'de> serde::de::Visitor<'de> for PresetVisitor {
            type Value = PresetMap;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a map of strings")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<PresetMap, A::Error> {
                let mut out = PresetMap::default();
                while let Some((k, v)) = map.next_entry::<String, Option<String>>()? {
                    out.insert(k, v.unwrap_or_default());
                }
                Ok(out)
            }
            fn visit_none<E>(self) -> Result<PresetMap, E> {
                Ok(PresetMap::default())
            }
            fn visit_unit<E>(self) -> Result<PresetMap, E> {
                Ok(PresetMap::default())
            }
        }
        d.deserialize_any(PresetVisitor)
    }
}

fn de_null_preset<'de, D: Deserializer<'de>>(d: D) -> Result<PresetMap, D::Error> {
    Ok(Option::<PresetMap>::deserialize(d)?.unwrap_or_default())
}

pub type FieldOpt = (String, String);

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Field {
    #[serde(default, deserialize_with = "de_null_string")]
    pub key: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub lab: String,
    #[serde(default)]
    pub req: bool,
    #[serde(rename = "type", default, deserialize_with = "de_null_string")]
    pub kind: String,
    #[serde(default)]
    pub tail: bool,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub opts: Vec<FieldOpt>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Section {
    #[serde(default, deserialize_with = "de_null_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub title: String,
    #[serde(default)]
    pub open: bool,
    #[serde(default, deserialize_with = "de_null_string")]
    pub cls: String,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MutexSide {
    #[serde(default, deserialize_with = "de_null_string")]
    pub source: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub flags: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MutexGroup {
    #[serde(default, deserialize_with = "de_null_string")]
    pub id: String,
    #[serde(default)]
    pub a: MutexSide,
    #[serde(default)]
    pub b: MutexSide,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Pools {
    #[serde(default, deserialize_with = "de_null_vec")]
    pub sections: Vec<Section>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub canon: BTreeMap<String, PresetMap>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub appear: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub mutex_groups: Vec<MutexGroup>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Levels {
    #[serde(default, deserialize_with = "de_null_map")]
    pub section_max: BTreeMap<String, i64>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub section_floor: BTreeMap<String, i64>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub canon_levels: BTreeMap<String, i64>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub tag_levels: BTreeMap<String, i64>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub option_levels: BTreeMap<String, BTreeMap<String, i64>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct NsfwTable {
    #[serde(default, deserialize_with = "de_null_string")]
    pub label: String,
    #[serde(default)]
    pub level: i64,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub tags: Vec<String>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub patterns: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ScaleRow {
    #[serde(default, deserialize_with = "de_null_string")]
    pub key: String,
    #[serde(default)]
    pub num: i64,
    #[serde(default, deserialize_with = "de_null_string")]
    pub zh: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub desc: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NsfwTables {
    #[serde(default, deserialize_with = "de_null_vec")]
    pub category_order: Vec<String>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub exact_only: Vec<String>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub explicit_exceptions: Vec<String>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub explicit_patterns: Vec<String>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub explicit_tags: Vec<String>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub extreme_categories: Vec<String>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub hardcore_categories: Vec<String>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub level_alias: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub level_rank: BTreeMap<String, i64>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub level_zh: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub levels: Vec<String>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub nsfw_key_of_num: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub nsfw_label: BTreeMap<String, String>,
    #[serde(default)]
    pub nsfw_max: i64,
    #[serde(default, deserialize_with = "de_null_map")]
    pub num_of: BTreeMap<String, i64>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub scale: Vec<ScaleRow>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub suggestive_tags: Vec<String>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub tables: BTreeMap<String, NsfwTable>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub target_num: BTreeMap<String, i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkData {
    #[serde(default, deserialize_with = "de_null_map")]
    pub act_pos_ban: BTreeMap<String, Vec<String>>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub emotion_ban: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub hand_all: Vec<String>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub hand_order: Vec<String>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub hand_priority: BTreeMap<String, i64>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub hand_slot: BTreeMap<String, Vec<String>>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub place_theme: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub theme_ban: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub theme_weight: BTreeMap<String, BTreeMap<String, BTreeMap<String, f64>>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OverrideRow {
    #[serde(default, deserialize_with = "de_null_string")]
    pub field: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub en: String,
    #[serde(default)]
    pub level: i64,
    #[serde(default, deserialize_with = "de_null_string")]
    pub why: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overrides {
    #[serde(default, deserialize_with = "de_null_map")]
    pub section_floor: BTreeMap<String, i64>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub level_demote: Vec<OverrideRow>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub level_raise: Vec<OverrideRow>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Work {
    #[serde(default, deserialize_with = "de_null_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub en: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub zh: String,
    #[serde(default)]
    pub count: i64,
    #[serde(default)]
    pub pop: i64,
    #[serde(default)]
    pub target: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Character {
    #[serde(default, deserialize_with = "de_null_string")]
    pub tag: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub name: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub zh: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub work: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub trigger: String,
    #[serde(default)]
    pub pop: i64,
    #[serde(default, deserialize_with = "de_null_string")]
    pub hair: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub eyes: String,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub tags: Vec<String>,
    #[serde(default, deserialize_with = "de_null_string")]
    pub src: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub thumb: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CharactersFile {
    #[serde(default, deserialize_with = "de_null_vec")]
    pub works: Vec<Work>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub characters: Vec<Character>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct UserCharacters {
    #[serde(default, deserialize_with = "de_null_map")]
    pub edits: BTreeMap<String, serde_json::Value>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub custom: Vec<Character>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Scene {
    #[serde(default, deserialize_with = "de_null_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub zh: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub group: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub desc: String,
    #[serde(default, deserialize_with = "de_null_preset")]
    pub tags: PresetMap,
    #[serde(default, deserialize_with = "de_null_string")]
    pub extra: String,
    #[serde(default)]
    pub level: i64,
    #[serde(default, deserialize_with = "de_null_string")]
    pub theme: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub count_lock: String,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub drop_fields: Vec<String>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub random_fields: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub random_variants: Option<serde_json::Value>,
    #[serde(default)]
    pub manual_only: bool,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub ban_tags: Vec<String>,
    #[serde(default)]
    pub no_role: bool,
    #[serde(default)]
    pub role_ok: bool,
    #[serde(default, deserialize_with = "de_null_string")]
    pub scene_nl: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub aspect: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub nl: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub bg: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub weapon: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub weapon_en: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub work: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub work_zh: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SceneGroup {
    #[serde(default, deserialize_with = "de_null_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub title: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub desc: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ScenesFile {
    #[serde(default, deserialize_with = "de_null_vec")]
    pub groups: Vec<SceneGroup>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub scenes: Vec<Scene>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SceneAspectRec {
    #[serde(default, deserialize_with = "de_null_string")]
    pub a: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub why: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SceneAspectsFile {
    #[serde(default, deserialize_with = "de_null_map")]
    pub aspects: BTreeMap<String, SceneAspectRec>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ColorCell {
    #[serde(default, deserialize_with = "de_null_string")]
    pub tag: String,
    #[serde(default)]
    pub n: i64,
    #[serde(default)]
    pub ok: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ColorMatrixFile {
    #[serde(default, deserialize_with = "de_null_map")]
    pub matrix: BTreeMap<String, BTreeMap<String, ColorCell>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct HairStyleFile {
    #[serde(default, deserialize_with = "de_null_map")]
    pub styles: BTreeMap<String, PresetMap>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CharFeat {
    #[serde(default, deserialize_with = "de_null_string")]
    pub note: String,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub extras: Vec<String>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub drop: Vec<String>,
    #[serde(default, deserialize_with = "de_null_string")]
    pub drop_reason: String,
    #[serde(default, deserialize_with = "de_null_map")]
    pub set: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub pick: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub body: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CharFeatFile {
    #[serde(default, deserialize_with = "de_null_map")]
    pub feats: BTreeMap<String, CharFeat>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OutputTag {
    #[serde(default, deserialize_with = "de_null_string")]
    pub out: String,
    #[serde(rename = "ref", default)]
    pub reference: Option<String>,
    #[serde(default)]
    pub src: Option<String>,
    #[serde(default)]
    pub posts: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CharOutputTagsFile {
    #[serde(default, deserialize_with = "de_null_map")]
    pub tags: BTreeMap<String, OutputTag>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CharAliasesFile {
    #[serde(default, deserialize_with = "de_null_map")]
    pub aliases: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct OutfitSet {
    #[serde(default, deserialize_with = "de_null_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub zh: String,
    #[serde(
        default,
        deserialize_with = "de_null_string",
        skip_serializing_if = "String::is_empty"
    )]
    pub cat: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<i64>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub tags: Vec<String>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub fields: BTreeMap<String, String>,
    #[serde(
        default,
        deserialize_with = "de_null_vec",
        skip_serializing_if = "Vec::is_empty"
    )]
    pub drop: Vec<String>,
    #[serde(default)]
    pub verified: bool,
    #[serde(
        default,
        deserialize_with = "de_null_string",
        skip_serializing_if = "String::is_empty"
    )]
    pub note: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub official: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct OutfitRecord {
    #[serde(
        default,
        deserialize_with = "de_null_string",
        skip_serializing_if = "String::is_empty"
    )]
    pub enabled: String,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub list: Vec<OutfitSet>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CharacterOutfitsFile {
    #[serde(default, deserialize_with = "de_null_map")]
    pub outfits: BTreeMap<String, OutfitRecord>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OutfitListFile {
    #[serde(default, deserialize_with = "de_null_vec")]
    pub outfits: Vec<OutfitSet>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OutfitCategory {
    #[serde(default, deserialize_with = "de_null_string")]
    pub id: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub zh: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub desc: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OutfitLibraryMeta {
    #[serde(default, deserialize_with = "de_null_string")]
    pub active: String,
    #[serde(default, deserialize_with = "de_null_map")]
    pub overrides: BTreeMap<String, String>,
    #[serde(default)]
    pub scene_override: bool,
    #[serde(default)]
    pub pool: Option<serde_json::Value>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub categories: Vec<OutfitCategory>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct OutfitLibraryFile {
    #[serde(rename = "_meta", default)]
    pub meta: OutfitLibraryMeta,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub outfits: Vec<OutfitSet>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct StyleInfo {
    #[serde(default, deserialize_with = "de_null_string")]
    pub key: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub zh: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct StyleBanRow {
    #[serde(default, deserialize_with = "de_null_string")]
    pub field: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub style: String,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct AnchorBanRow {
    #[serde(default, deserialize_with = "de_null_string")]
    pub anchor: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub field: String,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct StyleFactorRow {
    #[serde(default, deserialize_with = "de_null_string")]
    pub a: String,
    #[serde(default, deserialize_with = "de_null_string")]
    pub b: String,
    #[serde(default)]
    pub factor: f64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutfitStyle {
    #[serde(default, deserialize_with = "de_null_vec")]
    pub styles: Vec<StyleInfo>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub style_choices: Vec<String>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub style_of: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub style_bans: Vec<StyleBanRow>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub style_compat: Vec<StyleFactorRow>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub style_makeup: BTreeMap<String, serde_json::Value>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub style_color: BTreeMap<String, Vec<String>>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub style_scene_bias: BTreeMap<String, BTreeMap<String, Vec<String>>>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub style_outfit_prefer: Vec<StyleFactorRow>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub place_style: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub anchor_bans: Vec<AnchorBanRow>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub outfit_partial: Vec<String>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub color_tags: Vec<String>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub color_zh: BTreeMap<String, String>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub sock_color_targets: Vec<String>,
    #[serde(default, deserialize_with = "de_null_vec")]
    pub body_color_targets: Vec<String>,
    #[serde(default, deserialize_with = "de_null_map")]
    pub constants: BTreeMap<String, f64>,
}

/// 编译后的正则（JS `new RegExp` 的等价物）。
#[derive(Debug, Clone)]
pub enum Pattern {
    Regex(regex::Regex),
    /// `^prefix (?!a|b|c)` 的等价物（Rust `regex` 不支持负向先行断言）。
    PrefixNot {
        prefix: String,
        alts: Vec<String>,
    },
    Never,
}

impl Pattern {
    pub fn is_match(&self, text: &str) -> bool {
        match self {
            Pattern::Regex(re) => re.is_match(text),
            Pattern::PrefixNot { prefix, alts } => match text.strip_prefix(prefix.as_str()) {
                Some(rest) => !alts.iter().any(|a| rest.starts_with(a.as_str())),
                None => false,
            },
            Pattern::Never => false,
        }
    }
}

pub fn compile_pattern(source: &str, ignore_case: bool) -> Pattern {
    if let Some(idx) = source.find(" (?!") {
        if source.starts_with('^') && source.ends_with(')') {
            let prefix = &source[1..idx];
            let alts = &source[idx + 4..source.len() - 1];
            if !prefix.contains('(') && !alts.contains('(') && !alts.contains('\\') {
                return Pattern::PrefixNot {
                    prefix: format!("{prefix} "),
                    alts: alts.split('|').map(|s| s.to_string()).collect(),
                };
            }
        }
    }
    let full = if ignore_case {
        format!("(?i){source}")
    } else {
        source.to_string()
    };
    match regex::Regex::new(&full) {
        Ok(re) => Pattern::Regex(re),
        Err(_) => Pattern::Never,
    }
}

#[derive(Debug, Clone)]
pub struct CompiledMutex {
    pub id: String,
    pub a: Pattern,
    pub b: Pattern,
}

pub type RoleOption = (String, String, i64);

pub struct WardrobeData {
    pub pools: Pools,
    pub levels: Levels,
    pub characters: CharactersFile,
    pub user_characters: UserCharacters,
    pub scenes: ScenesFile,
    pub scene_aspects: SceneAspectsFile,
    pub color_matrix: ColorMatrixFile,
    pub hair_style: HairStyleFile,
    pub char_feat: CharFeatFile,
    pub char_output_tags: CharOutputTagsFile,
    pub char_aliases: CharAliasesFile,
    pub character_outfits: CharacterOutfitsFile,
    pub term_hints_file: BTreeMap<String, serde_json::Value>,
    pub outfit_templates: OutfitListFile,
    pub outfit_library: OutfitLibraryFile,
    pub nsfw_tables: NsfwTables,
    pub overrides: Overrides,
    pub outfit_style: OutfitStyle,
    pub link: LinkData,
    pub manifest: serde_json::Value,

    pub field_section: HashMap<String, String>,
    pub fields: HashMap<String, Field>,
    pub field_opts: HashMap<String, Vec<String>>,
    pub field_opts_set: HashMap<String, HashSet<String>>,
    pub merged_characters: Vec<Character>,
    pub merged_works: Vec<Work>,
    pub char_index: HashMap<String, usize>,
    pub char_by_trigger: HashMap<String, usize>,
    pub role_options: Vec<RoleOption>,
    pub role_work_index: HashMap<String, String>,
    pub role_name_works: HashMap<String, HashSet<String>>,
    pub role_tag_index: HashMap<String, String>,
    pub char_feat_index: HashMap<String, CharFeat>,
    pub hair_style_index: HashMap<String, PresetMap>,
    pub output_tag_map: HashMap<String, String>,
    pub output_tag_set: HashSet<String>,
    pub outfit_index: HashMap<String, OutfitRecord>,
    pub base_outfits: BTreeMap<String, OutfitRecord>,
    pub scene_index: HashMap<String, usize>,
    pub canon: BTreeMap<String, PresetMap>,
    pub scene_aspects_map: BTreeMap<String, SceneAspectRec>,
    pub level_floor_tags: HashMap<String, i64>,
    pub level_ceiling_tags: HashMap<String, i64>,
    pub pose_l0_tokens: HashSet<String>,
    pub mutex_groups: Vec<CompiledMutex>,
    pub demote_map: HashMap<(String, String), i64>,
    pub raise_map: HashMap<(String, String), (i64, String)>,
    pub term_hints: BTreeMap<String, BTreeMap<String, String>>,
    pub nsfw_patterns: HashMap<String, Pattern>,
}

pub fn work_slug(en: &str) -> String {
    let lower = en.to_lowercase();
    let mut out = String::new();
    let mut last_us = false;
    for ch in lower.chars() {
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            out.push(ch);
            last_us = false;
        } else if !last_us {
            out.push('_');
            last_us = true;
        }
    }
    out.trim_matches('_').to_string()
}

const WORK_ZH_HINT: &[(&str, &str)] = &[("fx senshi kurumi-chan", "FX战士久留美")];

impl WardrobeData {
    pub fn load(dir: &Path) -> Result<Self, String> {
        Self::load_with(|name| {
            let path = dir.join(name);
            std::fs::read_to_string(&path).map_err(|e| format!("造型台数据加载失败：{name}（{e}）"))
        })
    }

    /// 从任意来源加载 20 个 JSON（桌面端走内嵌 dist，测试走磁盘目录）。
    pub fn load_with(loader: impl Fn(&str) -> Result<String, String>) -> Result<Self, String> {
        fn parse<T: DeserializeOwned>(
            loader: &impl Fn(&str) -> Result<String, String>,
            name: &str,
        ) -> Result<T, String> {
            let text = loader(name)?;
            serde_json::from_str(&text).map_err(|e| format!("造型台数据解析失败：{name}（{e}）"))
        }
        let pools: Pools = parse(&loader, "pools.json")?;
        let levels: Levels = parse(&loader, "levels.json")?;
        let characters: CharactersFile = parse(&loader, "characters.json")?;
        let user_characters: UserCharacters = parse(&loader, "user-characters.json")?;
        let scenes: ScenesFile = parse(&loader, "scenes.json")?;
        let scene_aspects: SceneAspectsFile = parse(&loader, "scene-aspects.json")?;
        let color_matrix: ColorMatrixFile = parse(&loader, "color-matrix.json")?;
        let hair_style: HairStyleFile = parse(&loader, "char-hair-style.json")?;
        let char_feat: CharFeatFile = parse(&loader, "char-feat.json")?;
        let char_output_tags: CharOutputTagsFile = parse(&loader, "char-output-tags.json")?;
        let char_aliases: CharAliasesFile = parse(&loader, "char-aliases.json")?;
        let character_outfits: CharacterOutfitsFile = parse(&loader, "character-outfits.json")?;
        let term_hints_file: BTreeMap<String, serde_json::Value> =
            parse(&loader, "term-hints.json")?;
        let outfit_templates: OutfitListFile = parse(&loader, "outfit-templates.json")?;
        let outfit_library: OutfitLibraryFile = parse(&loader, "outfit-library.json")?;
        let nsfw_tables: NsfwTables = parse(&loader, "nsfw-tables.json")?;
        let overrides: Overrides = parse(&loader, "overrides.json")?;
        let outfit_style: OutfitStyle = parse(&loader, "outfit-style.json")?;
        let link: LinkData = parse(&loader, "link.json")?;
        let manifest: serde_json::Value = parse(&loader, "manifest.json")?;
        Ok(Self::new(
            pools,
            levels,
            characters,
            user_characters,
            scenes,
            scene_aspects,
            color_matrix,
            hair_style,
            char_feat,
            char_output_tags,
            char_aliases,
            character_outfits,
            term_hints_file,
            outfit_templates,
            outfit_library,
            nsfw_tables,
            overrides,
            outfit_style,
            link,
            manifest,
        ))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        pools: Pools,
        levels: Levels,
        characters: CharactersFile,
        user_characters: UserCharacters,
        scenes: ScenesFile,
        scene_aspects: SceneAspectsFile,
        color_matrix: ColorMatrixFile,
        hair_style: HairStyleFile,
        char_feat: CharFeatFile,
        char_output_tags: CharOutputTagsFile,
        char_aliases: CharAliasesFile,
        character_outfits: CharacterOutfitsFile,
        term_hints_file: BTreeMap<String, serde_json::Value>,
        outfit_templates: OutfitListFile,
        outfit_library: OutfitLibraryFile,
        nsfw_tables: NsfwTables,
        overrides: Overrides,
        outfit_style: OutfitStyle,
        link: LinkData,
        manifest: serde_json::Value,
    ) -> Self {
        let mut data = WardrobeData {
            pools,
            levels,
            characters,
            user_characters,
            scenes,
            scene_aspects,
            color_matrix,
            hair_style,
            char_feat,
            char_output_tags,
            char_aliases,
            character_outfits,
            term_hints_file,
            outfit_templates,
            outfit_library,
            nsfw_tables,
            overrides,
            outfit_style,
            link,
            manifest,
            field_section: HashMap::new(),
            fields: HashMap::new(),
            field_opts: HashMap::new(),
            field_opts_set: HashMap::new(),
            merged_characters: Vec::new(),
            merged_works: Vec::new(),
            char_index: HashMap::new(),
            char_by_trigger: HashMap::new(),
            role_options: Vec::new(),
            role_work_index: HashMap::new(),
            role_name_works: HashMap::new(),
            role_tag_index: HashMap::new(),
            char_feat_index: HashMap::new(),
            hair_style_index: HashMap::new(),
            output_tag_map: HashMap::new(),
            output_tag_set: HashSet::new(),
            outfit_index: HashMap::new(),
            base_outfits: BTreeMap::new(),
            scene_index: HashMap::new(),
            canon: BTreeMap::new(),
            scene_aspects_map: BTreeMap::new(),
            level_floor_tags: HashMap::new(),
            level_ceiling_tags: HashMap::new(),
            pose_l0_tokens: HashSet::new(),
            mutex_groups: Vec::new(),
            demote_map: HashMap::new(),
            raise_map: HashMap::new(),
            term_hints: BTreeMap::new(),
            nsfw_patterns: HashMap::new(),
        };
        data.build_indexes();
        data
    }

    fn build_indexes(&mut self) {
        for section in &self.pools.sections {
            for field in &section.fields {
                self.field_section
                    .insert(field.key.clone(), section.id.clone());
                self.fields.insert(field.key.clone(), field.clone());
                let opts: Vec<String> = field
                    .opts
                    .iter()
                    .map(|(_, en)| en.trim().to_lowercase())
                    .collect();
                self.field_opts_set
                    .insert(field.key.clone(), opts.iter().cloned().collect());
                self.field_opts.insert(field.key.clone(), opts);
            }
        }

        self.build_nsfw_patterns();
        self.build_characters();
        self.build_role_tables();
        self.build_char_extras();
        self.build_scenes();
        self.build_overrides();
        self.build_term_hints();
        self.mutex_groups = self
            .pools
            .mutex_groups
            .iter()
            .map(|group| {
                let ignore_case = group.a.flags.contains('i');
                CompiledMutex {
                    id: group.id.clone(),
                    a: compile_pattern(&group.a.source, ignore_case),
                    b: compile_pattern(&group.b.source, ignore_case),
                }
            })
            .collect();
        self.level_floor_tags = self.compute_level_floor_tags();
        self.level_ceiling_tags = self.compute_level_ceiling_tags();
        self.pose_l0_tokens = self.compute_pose_l0_tokens();
    }

    fn build_characters(&mut self) {
        let edits = &self.user_characters.edits;
        let mut characters: Vec<Character> = self
            .characters
            .characters
            .iter()
            .map(|row| {
                let Some(patch) = edits.get(&row.tag) else {
                    return row.clone();
                };
                let mut merged = row.clone();
                for (key, target) in [
                    ("trigger", &mut merged.trigger),
                    ("zh", &mut merged.zh),
                    ("work", &mut merged.work),
                    ("thumb", &mut merged.thumb),
                    ("hair", &mut merged.hair),
                    ("eyes", &mut merged.eyes),
                ] {
                    if let Some(value) = patch.get(key).and_then(|v| v.as_str()) {
                        let trimmed = value.trim();
                        if !trimmed.is_empty() {
                            *target = trimmed.to_string();
                        }
                    }
                }
                if let Some(tags) = patch.get("tags").and_then(|v| v.as_array()) {
                    if !tags.is_empty() {
                        merged.tags = tags
                            .iter()
                            .filter_map(|t| t.as_str())
                            .map(|t| t.trim().to_lowercase())
                            .filter(|t| !t.is_empty())
                            .collect();
                    }
                }
                merged
            })
            .collect();

        let mut known: HashSet<String> = characters
            .iter()
            .map(|row| row.tag.trim().to_lowercase())
            .collect();
        for row in &self.user_characters.custom {
            let tag = row.tag.trim().to_lowercase();
            if !tag.is_empty() && known.contains(&tag) {
                continue;
            }
            let mut copy = row.clone();
            if copy.src.is_empty() {
                copy.src = "user".to_string();
            }
            known.insert(tag);
            characters.push(copy);
        }

        let mut works: Vec<Work> = self.characters.works.clone();
        let mut id_of_work: HashMap<String, String> = HashMap::new();
        for work in &works {
            id_of_work
                .entry(work.en.clone())
                .or_insert_with(|| work.id.clone());
        }
        for character in &characters {
            let work = character.work.trim();
            if work.is_empty() || id_of_work.contains_key(work) {
                continue;
            }
            let used: HashSet<String> = works.iter().map(|w| w.id.clone()).collect();
            let base = {
                let slug = work_slug(work);
                if slug.is_empty() {
                    "user_work".to_string()
                } else {
                    slug
                }
            };
            let mut id = base.clone();
            let mut n = 2;
            while used.contains(&id) {
                id = format!("{base}_{n}");
                n += 1;
            }
            let zh = WORK_ZH_HINT
                .iter()
                .find(|(k, _)| *k == work.to_lowercase())
                .map(|(_, v)| (*v).to_string())
                .unwrap_or_else(|| work.to_string());
            works.push(Work {
                id: id.clone(),
                en: work.to_string(),
                zh,
                count: 0,
                pop: 0,
                target: false,
            });
            id_of_work.insert(work.to_string(), id);
        }
        let mut counts: HashMap<String, i64> = HashMap::new();
        for character in &characters {
            if let Some(id) = id_of_work.get(character.work.trim()) {
                *counts.entry(id.clone()).or_insert(0) += 1;
            }
        }
        for work in &mut works {
            work.count = counts.get(&work.id).copied().unwrap_or(0);
        }
        works.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.en.cmp(&b.en)));

        self.char_index = characters
            .iter()
            .enumerate()
            .map(|(i, c)| (c.tag.clone(), i))
            .collect();
        self.char_by_trigger.clear();
        for (i, c) in characters.iter().enumerate() {
            let key = c.trigger.trim().to_lowercase();
            if !key.is_empty() {
                self.char_by_trigger.entry(key).or_insert(i);
            }
        }
        self.merged_characters = characters;
        self.merged_works = works;
    }

    fn build_role_tables(&mut self) {
        let mut out: Vec<RoleOption> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        if let Some(role_field) = self.fields.get("role") {
            for (zh, raw_en) in &role_field.opts {
                let en = raw_en.trim();
                if en.is_empty() {
                    continue;
                }
                let key = en.to_lowercase();
                if !seen.insert(key) {
                    continue;
                }
                let tags: Vec<String> = en
                    .split(',')
                    .map(|t| t.trim().to_string())
                    .filter(|t| !t.is_empty())
                    .collect();
                let level = nsfw::grade_nsfw(self, &tags).num;
                out.push((zh.trim().to_string(), en.to_string(), level));
            }
        }
        for character in &self.merged_characters {
            let trigger = if character.trigger.is_empty() {
                character.tag.trim().to_string()
            } else {
                character.trigger.trim().to_string()
            };
            if trigger.is_empty() || !seen.insert(trigger.to_lowercase()) {
                continue;
            }
            let zh = if !character.zh.is_empty() {
                character.zh.clone()
            } else if !character.name.is_empty() {
                character.name.clone()
            } else {
                trigger.clone()
            };
            let tags: Vec<String> = trigger
                .split(',')
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .collect();
            let level = nsfw::grade_nsfw(self, &tags).num;
            out.push((zh, trigger, level));
        }
        self.role_options = out;

        for character in &self.merged_characters {
            let trigger = if character.trigger.is_empty() {
                character.tag.trim().to_string()
            } else {
                character.trigger.trim().to_string()
            };
            let key = trigger.to_lowercase();
            if !key.is_empty() {
                self.role_work_index.insert(key, work_slug(&character.work));
            }
            if !trigger.is_empty() {
                let name = trigger
                    .split(',')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_lowercase();
                let mut work = character.work.trim().to_lowercase();
                if work.is_empty() {
                    let parts: Vec<String> = trigger
                        .split(',')
                        .map(|t| t.trim().to_lowercase())
                        .collect();
                    work = parts.get(1).cloned().unwrap_or_default();
                }
                let entry = self.role_name_works.entry(name).or_default();
                if !work.is_empty() {
                    entry.insert(work);
                }
            }
        }

        for character in &self.merged_characters {
            let tag = character.tag.clone();
            if tag.is_empty() {
                continue;
            }
            self.role_tag_index
                .entry(tag.to_lowercase())
                .or_insert_with(|| tag.clone());
            let trg = character.trigger.trim().to_lowercase();
            if !trg.is_empty() {
                self.role_tag_index
                    .entry(trg)
                    .or_insert_with(|| tag.clone());
            }
            let nm = character.name.trim().to_lowercase();
            if !nm.is_empty() {
                self.role_tag_index.entry(nm).or_insert_with(|| tag.clone());
            }
        }
    }

    fn build_char_extras(&mut self) {
        for (tag, rec) in &self.char_feat.feats {
            self.char_feat_index
                .insert(tag.trim().to_lowercase(), rec.clone());
        }
        for row in &self.merged_characters {
            let tag = row.tag.trim().to_lowercase();
            let trigger = row.trigger.trim().to_lowercase();
            if !trigger.is_empty() && self.char_feat_index.contains_key(&tag) {
                if let Some(rec) = self.char_feat_index.get(&tag).cloned() {
                    self.char_feat_index.entry(trigger).or_insert(rec);
                }
            }
        }
        for (tag, rec) in &self.hair_style.styles {
            self.hair_style_index
                .insert(tag.trim().to_lowercase(), rec.clone());
        }
        for row in &self.merged_characters {
            let tag = row.tag.trim().to_lowercase();
            let trigger = row.trigger.trim().to_lowercase();
            if !trigger.is_empty() && self.hair_style_index.contains_key(&tag) {
                if let Some(rec) = self.hair_style_index.get(&tag).cloned() {
                    self.hair_style_index.entry(trigger).or_insert(rec);
                }
            }
        }
        for (trigger, rec) in &self.char_output_tags.tags {
            let out = rec.out.trim();
            if !trigger.is_empty() && !out.is_empty() {
                self.output_tag_map.insert(trigger.clone(), out.to_string());
            }
        }
        for value in self.output_tag_map.values() {
            for part in value.split(',') {
                let tag = part.trim().to_lowercase();
                if !tag.is_empty() {
                    self.output_tag_set.insert(tag);
                }
            }
        }
        self.base_outfits = self.character_outfits.outfits.clone();
        for (role, rec) in &self.character_outfits.outfits {
            self.outfit_index.insert(role.clone(), rec.clone());
        }
    }

    /// 用户服装预设覆盖层（`comfyui_wardrobe_outfits`）：按角色整条替换内置表。
    pub fn apply_outfit_overlay(&mut self, roles: &BTreeMap<String, OutfitRecord>) {
        let mut merged = self.base_outfits.clone();
        for (role, rec) in roles {
            merged.insert(role.clone(), rec.clone());
        }
        self.character_outfits.outfits = merged;
        self.outfit_index.clear();
        for (role, rec) in &self.character_outfits.outfits {
            self.outfit_index.insert(role.clone(), rec.clone());
        }
    }

    /// 全局服装库覆盖层（`outfitLibrary` 状态 → 引擎 `_meta`）。
    pub fn apply_library_overlay(
        &mut self,
        active: &str,
        socks: &str,
        shoes: &str,
        scene_override: bool,
        pool: &outfit_library::OutfitPoolState,
    ) {
        let meta = &mut self.outfit_library.meta;
        meta.active = active.trim().to_lowercase();
        meta.overrides
            .insert("socks".to_string(), socks.trim().to_lowercase());
        meta.overrides
            .insert("shoes".to_string(), shoes.trim().to_lowercase());
        meta.scene_override = scene_override;
        meta.pool = Some(serde_json::to_value(pool).unwrap_or(serde_json::Value::Null));
    }

    fn build_scenes(&mut self) {
        self.scene_index = self
            .scenes
            .scenes
            .iter()
            .enumerate()
            .map(|(i, s)| (s.id.clone(), i))
            .collect();
        self.canon = self.pools.canon.clone();
        for scene in &self.scenes.scenes {
            let preset = self.scene_preset(&scene.id);
            if !preset.is_empty() {
                self.canon.insert(scene.id.clone(), preset);
            }
        }
        for (id, rec) in &self.scene_aspects.aspects {
            let aspect = rec.a.trim().to_lowercase();
            let a = if matches!(aspect.as_str(), "portrait" | "landscape" | "both") {
                aspect
            } else {
                "both".to_string()
            };
            self.scene_aspects_map.insert(
                id.clone(),
                SceneAspectRec {
                    a,
                    why: rec.why.clone(),
                },
            );
        }
    }

    fn build_overrides(&mut self) {
        for row in &self.overrides.level_demote {
            self.demote_map
                .insert((row.field.clone(), row.en.clone()), row.level);
        }
        for row in &self.overrides.level_raise {
            self.raise_map.insert(
                (row.field.clone(), row.en.clone()),
                (row.level, row.why.clone()),
            );
        }
    }

    fn build_term_hints(&mut self) {
        for (field, sub) in &self.term_hints_file {
            if field.starts_with('_') {
                continue;
            }
            let Some(obj) = sub.as_object() else {
                continue;
            };
            let mut bag: BTreeMap<String, String> = BTreeMap::new();
            for (key, value) in obj {
                let text = match value {
                    serde_json::Value::String(s) => s.trim().to_string(),
                    serde_json::Value::Null => String::new(),
                    other => other.to_string().trim().to_string(),
                };
                if !text.is_empty() {
                    bag.insert(key.trim().to_lowercase(), text);
                }
            }
            self.term_hints.insert(field.clone(), bag);
        }
    }

    fn build_nsfw_patterns(&mut self) {
        let mut sources: Vec<String> = self.nsfw_tables.explicit_patterns.clone();
        for table in self.nsfw_tables.tables.values() {
            sources.extend(table.patterns.iter().cloned());
        }
        for source in sources {
            if self.nsfw_patterns.contains_key(&source) {
                continue;
            }
            let pattern = compile_pattern(&source, false);
            self.nsfw_patterns.insert(source, pattern);
        }
    }

    fn compute_level_floor_tags(&self) -> HashMap<String, i64> {
        let mut map: HashMap<String, i64> = HashMap::new();
        let l0 = self.compute_pose_l0_tokens();
        for row in &self.overrides.level_raise {
            for raw in row.en.split(',') {
                let tag = raw.trim().to_lowercase();
                if tag.is_empty() || l0.contains(&tag) {
                    continue;
                }
                let entry = map.entry(tag).or_insert(0);
                *entry = (*entry).max(row.level);
            }
        }
        map
    }

    fn compute_level_ceiling_tags(&self) -> HashMap<String, i64> {
        let mut map: HashMap<String, i64> = HashMap::new();
        for row in &self.overrides.level_demote {
            for raw in row.en.split(',') {
                let tag = raw.trim().to_lowercase();
                if tag.is_empty() {
                    continue;
                }
                let entry = map.entry(tag).or_insert(99);
                *entry = (*entry).min(row.level);
            }
        }
        map
    }

    fn compute_pose_l0_tokens(&self) -> HashSet<String> {
        let mut set: HashSet<String> = HashSet::new();
        for key in ["pose_base", "arms_hands", "action", "pose_risque"] {
            if let Some(field) = self.fields.get(key) {
                for (_, en) in &field.opts {
                    if levels::option_level(self, key, en) == 0 {
                        set.insert(en.trim().to_lowercase());
                    }
                }
            }
        }
        set
    }

    pub fn field(&self, key: &str) -> Option<&Field> {
        self.fields.get(key)
    }

    pub fn field_opts(&self, key: &str) -> &[String] {
        self.field_opts
            .get(key)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    pub fn field_opts_set(&self, key: &str) -> Option<&HashSet<String>> {
        self.field_opts_set.get(key)
    }

    pub fn scene(&self, id: &str) -> Option<&Scene> {
        self.scene_index.get(id).map(|i| &self.scenes.scenes[*i])
    }

    pub fn character_by_trigger(&self, trigger: &str) -> Option<&Character> {
        let key = trigger.trim().to_lowercase();
        self.char_by_trigger
            .get(&key)
            .map(|i| &self.merged_characters[*i])
    }

    pub fn character_by_tag(&self, tag: &str) -> Option<&Character> {
        self.char_index
            .get(tag)
            .map(|i| &self.merged_characters[*i])
    }

    /// 场景 id → `{字段: 值}` + `n_extra`（与法典预设同形状）。
    pub fn scene_preset(&self, id: &str) -> PresetMap {
        let mut out = PresetMap::new();
        let Some(scene) = self.scene(id) else {
            return out;
        };
        for (key, value) in scene.tags.iter() {
            if key == "count" || key == "role" || value.is_empty() {
                continue;
            }
            out.insert(key.clone(), value.clone());
        }
        let extra = scene.extra.trim();
        if !extra.is_empty() {
            out.insert("n_extra".to_string(), extra.to_string());
        }
        let nl = scene.scene_nl.trim();
        if !nl.is_empty() {
            out.insert("scene_nl".to_string(), nl.to_string());
        }
        out
    }
}

#[derive(Debug, Clone, Default)]
pub struct StateMap {
    entries: Vec<(String, serde_json::Value)>,
    index: HashMap<String, usize>,
}

impl StateMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<&serde_json::Value> {
        self.index.get(key).map(|i| &self.entries[*i].1)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut serde_json::Value> {
        self.index.get(key).copied().map(|i| &mut self.entries[i].1)
    }

    pub fn insert(&mut self, key: String, value: serde_json::Value) {
        if let Some(i) = self.index.get(&key) {
            self.entries[*i].1 = value;
        } else {
            self.index.insert(key.clone(), self.entries.len());
            self.entries.push((key, value));
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<serde_json::Value> {
        let i = self.index.remove(key)?;
        let (_, value) = self.entries.remove(i);
        for idx in self.index.values_mut() {
            if *idx > i {
                *idx -= 1;
            }
        }
        Some(value)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    pub fn keys(&self) -> impl Iterator<Item = &String> {
        self.entries.iter().map(|(k, _)| k)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &serde_json::Value)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn to_value(&self) -> serde_json::Value {
        let mut map = serde_json::Map::new();
        for (k, v) in &self.entries {
            map.insert(k.clone(), v.clone());
        }
        serde_json::Value::Object(map)
    }
}

impl serde::Serialize for StateMap {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(self.entries.len()))?;
        for (k, v) in &self.entries {
            map.serialize_entry(k, v)?;
        }
        map.end()
    }
}

pub fn state_str(state: &StateMap, key: &str) -> String {
    match state.get(key) {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Bool(b)) => b.to_string(),
        Some(other) => other.to_string(),
    }
}

pub fn state_tags(state: &StateMap, key: &str) -> HashSet<String> {
    state_str(state, key)
        .split(',')
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect()
}

pub fn state_str_list(state: &StateMap, key: &str) -> Vec<String> {
    state
        .get(key)
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

pub fn state_set(state: &mut StateMap, key: &str, value: &str) {
    state.insert(
        key.to_string(),
        serde_json::Value::String(value.to_string()),
    );
}

pub fn state_set_list(state: &mut StateMap, key: &str, values: Vec<String>) {
    state.insert(
        key.to_string(),
        serde_json::Value::Array(values.into_iter().map(serde_json::Value::String).collect()),
    );
}

pub fn state_set_bool(state: &mut StateMap, key: &str, value: bool) {
    state.insert(key.to_string(), serde_json::Value::Bool(value));
}

pub fn state_set_num(state: &mut StateMap, key: &str, value: i64) {
    state.insert(key.to_string(), serde_json::Value::from(value));
}

pub fn state_num(state: &StateMap, key: &str, default: i64) -> i64 {
    match state.get(key) {
        Some(serde_json::Value::Number(n)) => n.as_i64().unwrap_or(default),
        Some(serde_json::Value::String(s)) => s.trim().parse::<i64>().unwrap_or(default),
        Some(serde_json::Value::Bool(b)) => i64::from(*b),
        _ => default,
    }
}

pub fn state_truthy(state: &StateMap, key: &str) -> bool {
    match state.get(key) {
        None | Some(serde_json::Value::Null) => false,
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(s)) => !s.is_empty(),
        Some(serde_json::Value::Number(n)) => n.as_f64().map(|v| v != 0.0).unwrap_or(false),
        Some(_) => true,
    }
}

/// `_forced_tags` 的键集合（`[key, zh, en]` 三元组的第 0 项）。
pub fn state_forced_keys(state: &StateMap) -> HashSet<String> {
    state
        .get("_forced_tags")
        .and_then(|v| v.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row.as_array())
                .filter_map(|row| row.first())
                .filter_map(|v| v.as_str())
                .map(|s| s.to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// `_forced_tags` 的完整三元组。
pub fn state_forced_rows(state: &StateMap) -> Vec<(String, String, String)> {
    state
        .get("_forced_tags")
        .and_then(|v| v.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row.as_array())
                .map(|row| {
                    let get = |i: usize| {
                        row.get(i)
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string()
                    };
                    (get(0), get(1), get(2))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn state_push_forced(state: &mut StateMap, key: &str, zh: &str, en: &str) {
    let mut rows: Vec<serde_json::Value> = state
        .get("_forced_tags")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    rows.push(serde_json::Value::Array(vec![
        serde_json::Value::String(key.to_string()),
        serde_json::Value::String(zh.to_string()),
        serde_json::Value::String(en.to_string()),
    ]));
    state.insert("_forced_tags".to_string(), serde_json::Value::Array(rows));
}

/// `_nl_dynamic` 列表（小写句子，去重）。
pub fn state_dynamic_list(state: &StateMap) -> Vec<String> {
    state_str_list(state, "_nl_dynamic")
}

pub fn state_add_dynamic(state: &mut StateMap, text: &str) {
    let value = text.trim().to_lowercase();
    if value.is_empty() {
        return;
    }
    let mut list = state_dynamic_list(state);
    if !list.contains(&value) {
        list.push(value);
        state_set_list(state, "_nl_dynamic", list);
    }
}

pub fn add_dynamic_list(list: &mut Vec<String>, text: &str) {
    let value = text.trim().to_lowercase();
    if !value.is_empty() && !list.contains(&value) {
        list.push(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/dist/data/wardrobe")
    }

    #[test]
    fn loads_all_tables() {
        let data = WardrobeData::load(&data_dir()).expect("load wardrobe data");
        assert!(data.pools.sections.len() >= 10);
        assert!(data.merged_characters.len() > 1000);
        assert!(data.merged_works.len() > 100);
        assert!(data.scenes.scenes.len() > 200);
        assert!(data.role_options.len() > 1000);
        assert!(data.canon.len() > 200);
        assert!(!data.mutex_groups.is_empty());
        assert!(!data.nsfw_patterns.is_empty());
        assert!(data.field("count").is_some());
        assert!(data
            .field_opts("count")
            .contains(&"1girl, solo".to_string()));
        assert!(data.scene("sc_rain_street_lookback").is_some());
        assert!(data
            .character_by_trigger("hatsune miku, vocaloid")
            .is_some());
        assert!(!data.term_hints.is_empty());
        assert!(!data.level_floor_tags.is_empty());
        assert!(!data.pose_l0_tokens.is_empty());
    }
}
