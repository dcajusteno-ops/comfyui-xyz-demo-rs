//! 场景搭配库（`scenes.ts`）：场景预设 / 画幅 / 变体 / 档位分层 / 一键填充 / 密度裁剪。

use std::collections::{BTreeMap, HashSet};

use super::characters::{
    blocked_by_weight, count_satisfies, forced_sex_count_target, EXPRESSION_FIELDS,
    HAIR_STYLE_FIELDS,
};
use super::levels::{canon_level, count_lock_level, option_level};
use super::link::bans_for;
use super::nsfw::grade_nsfw;
use super::rng::{derive_seed, WardrobeRandom};
use super::slots::DROP_ORDER;
use super::weights::{
    empty_weights, field_weight, option_weight, tuned_weight_fields, WardrobeWeights, WEIGHT_MAX,
};
use super::{
    state_set, state_set_list, state_str, state_str_list, state_truthy, PresetMap, RoleOption,
    Scene, SceneAspectRec, SceneGroup, StateMap, WardrobeData,
};

pub const SCENE_FORBIDDEN_FIELDS: [&str; 2] = ["count", "role"];
pub const SCENE_LEVEL_MATCH_P: f64 = 1.0;
pub const SCENE_LEVEL_MATCH_P_SMALL: f64 = 1.0;
pub const SCENE_LEVEL_MIN_POOL: i64 = 15;
pub const SCENE_ALWAYS: bool = false;
pub const SCENE_TARGET_APPEAR: f64 = 0.6;
pub const SCENE_APPEAR_P: f64 = 0.12;

#[derive(Debug, Clone)]
pub struct VariantItem {
    pub zh: String,
    pub extra: String,
    pub nl: Option<String>,
    pub nl_extra: Option<String>,
}

#[derive(Debug, Clone)]
pub struct VariantPool {
    pub key: String,
    pub label: String,
    pub items: Vec<VariantItem>,
}

pub fn scene_list(data: &WardrobeData) -> &[Scene] {
    &data.scenes.scenes
}

pub fn scene_groups(data: &WardrobeData) -> &[SceneGroup] {
    &data.scenes.groups
}

pub fn scene_aspects(data: &WardrobeData) -> &BTreeMap<String, SceneAspectRec> {
    &data.scene_aspects_map
}

pub fn next_scene_aspect(value: &str) -> &'static str {
    if value == "portrait" {
        "landscape"
    } else if value == "landscape" {
        "both"
    } else {
        "portrait"
    }
}

pub fn scene_aspect_with_overlay(
    data: &WardrobeData,
    overlay: &BTreeMap<String, String>,
    preset_id: &str,
) -> String {
    if let Some(user) = overlay.get(preset_id) {
        if matches!(user.as_str(), "portrait" | "landscape" | "both") {
            return user.clone();
        }
    }
    match data.scene_aspects_map.get(preset_id).map(|r| r.a.as_str()) {
        Some("portrait") => "portrait".to_string(),
        Some("landscape") => "landscape".to_string(),
        _ => "both".to_string(),
    }
}

pub fn scene_aspect(data: &WardrobeData, preset_id: &str) -> String {
    match data.scene_aspects_map.get(preset_id).map(|r| r.a.as_str()) {
        Some("portrait") => "portrait".to_string(),
        Some("landscape") => "landscape".to_string(),
        _ => "both".to_string(),
    }
}

pub fn pinned_scene_id(
    data: &WardrobeData,
    weights: Option<&WardrobeWeights>,
    forced: Option<&BTreeMap<String, String>>,
    level: Option<i64>,
) -> String {
    let mut sid = forced
        .and_then(|f| f.get("n_canon"))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if !sid.is_empty() {
        if data.scene(&sid).is_none() {
            sid.clear();
        }
    } else if let Some(weights) = weights {
        if let Some(bag) = weights.options.get("n_canon") {
            let hits: Vec<&String> = bag
                .iter()
                .filter(|(key, value)| **value >= WEIGHT_MAX && data.scene(key).is_some())
                .map(|(key, _)| key)
                .collect();
            if hits.len() == 1 {
                sid = hits[0].clone();
            }
        }
    }
    if sid.is_empty() {
        return String::new();
    }
    if let Some(level) = level {
        if canon_level(data, &sid) > level {
            return String::new();
        }
    }
    sid
}

pub fn scene_place(data: &WardrobeData, preset_id: &str) -> String {
    data.scene(preset_id)
        .and_then(|s| s.tags.get("place"))
        .map(|v| v.trim().to_string())
        .unwrap_or_default()
}

pub fn canon(data: &WardrobeData) -> &BTreeMap<String, PresetMap> {
    &data.canon
}

pub fn scene_says_no_role(data: &WardrobeData, id: &str) -> bool {
    data.scene(id).map(|s| s.no_role).unwrap_or(false)
}

fn variant_items(value: &serde_json::Value) -> Vec<VariantItem> {
    let mut out: Vec<VariantItem> = Vec::new();
    let Some(items) = value.as_array() else {
        return out;
    };
    for item in items {
        let Some(rec) = item.as_object() else {
            continue;
        };
        let extra = rec
            .get("extra")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if extra.is_empty() {
            continue;
        }
        let zh = rec
            .get("zh")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let zh = if zh.is_empty() {
            "变体".to_string()
        } else {
            zh
        };
        let nl = rec
            .get("nl")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let nl_extra = rec
            .get("nl_extra")
            .and_then(|v| v.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        out.push(VariantItem {
            zh,
            extra,
            nl,
            nl_extra,
        });
    }
    out
}

pub fn scene_random_variants(data: &WardrobeData, id: &str) -> Vec<VariantPool> {
    let Some(scene) = data.scene(id) else {
        return Vec::new();
    };
    let Some(raw) = scene.random_variants.as_ref() else {
        return Vec::new();
    };
    let mut pools: Vec<VariantPool> = Vec::new();
    if raw.is_array() {
        let items = variant_items(raw);
        if !items.is_empty() {
            pools.push(VariantPool {
                key: "main".to_string(),
                label: String::new(),
                items,
            });
        }
    } else if let Some(obj) = raw.as_object() {
        for (key, value) in obj {
            let mut label = String::new();
            let mut body = value;
            if let Some(rec) = value.as_object() {
                if let Some(items) = rec.get("items") {
                    label = rec
                        .get("label")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    body = items;
                }
            }
            let items = variant_items(body);
            if !items.is_empty() {
                pools.push(VariantPool {
                    key: key.clone(),
                    label,
                    items,
                });
            }
        }
    }
    pools
}

pub fn scene_random_fields(data: &WardrobeData, id: &str) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let Some(scene) = data.scene(id) else {
        return out;
    };
    for (key, cands) in &scene.random_fields {
        if SCENE_FORBIDDEN_FIELDS.contains(&key.as_str()) {
            continue;
        }
        let values: Vec<String> = cands
            .iter()
            .map(|v| v.to_string())
            .filter(|v| !v.trim().is_empty())
            .collect();
        if !values.is_empty() {
            out.insert(key.clone(), values);
        }
    }
    out
}

pub fn scene_options(data: &WardrobeData, lv: i64, include_manual: bool) -> Vec<RoleOption> {
    scene_list(data)
        .iter()
        .filter(|scene| scene.level <= lv && (include_manual || !scene.manual_only))
        .map(|scene| {
            (
                if scene.zh.is_empty() {
                    scene.id.clone()
                } else {
                    scene.zh.clone()
                },
                scene.id.clone(),
                scene.level,
            )
        })
        .collect()
}

pub fn manual_scene_options(data: &WardrobeData, lv: i64) -> Vec<RoleOption> {
    scene_list(data)
        .iter()
        .filter(|scene| scene.manual_only && scene.level <= lv)
        .map(|scene| {
            (
                if scene.zh.is_empty() {
                    scene.id.clone()
                } else {
                    scene.zh.clone()
                },
                scene.id.clone(),
                scene.level,
            )
        })
        .collect()
}

pub fn canon_pool_for_draw(
    data: &WardrobeData,
    pool: &[RoleOption],
    lv: i64,
    weights: &WardrobeWeights,
) -> Vec<RoleOption> {
    let have: HashSet<&String> = pool.iter().map(|(_, id, _)| id).collect();
    let mut extra: Vec<RoleOption> = Vec::new();
    for (zh, id, level) in manual_scene_options(data, lv) {
        if have.contains(&id) {
            continue;
        }
        if option_weight(weights, "n_canon", &id) >= WEIGHT_MAX {
            extra.push((zh, id, level));
        }
    }
    if extra.is_empty() {
        return pool.to_vec();
    }
    let mut out = pool.to_vec();
    out.extend(extra);
    out
}

pub fn scene_level_match_p(lv: i64) -> f64 {
    if lv <= 0 {
        return 0.0;
    }
    SCENE_LEVEL_MATCH_P
}

pub fn scene_level_layered(
    data: &WardrobeData,
    pool: &[RoleOption],
    lv: i64,
    weights: &WardrobeWeights,
    coin: f64,
) -> (Vec<RoleOption>, Option<String>) {
    if lv <= 0 || pool.len() <= 1 {
        return (pool.to_vec(), None);
    }
    for (_, en, _) in pool {
        if option_weight(weights, "n_canon", en) >= WEIGHT_MAX {
            return (pool.to_vec(), None);
        }
    }
    let exact: Vec<RoleOption> = pool.iter().filter(|it| it.2 == lv).cloned().collect();
    let lower: Vec<RoleOption> = pool.iter().filter(|it| it.2 < lv).cloned().collect();
    if exact.is_empty() || lower.is_empty() {
        return (pool.to_vec(), None);
    }
    let p = scene_level_match_p(lv);
    if coin < p {
        let note = format!(
            "场景档位匹配：本轮只在 L{lv} 的 {} 条里抽（命中率 {}%）",
            exact.len(),
            (p * 100.0).round() as i64
        );
        return (exact, Some(note));
    }
    let note = format!(
        "场景档位匹配：本轮走低档兜底（L0–L{} 共 {} 条，{}%）",
        lv - 1,
        lower.len(),
        ((1.0 - p) * 100.0).round() as i64
    );
    let _ = data;
    (lower, Some(note))
}

fn field_ok_under(data: &WardrobeData, field_key: &str, en: &str, lv: i64) -> bool {
    if field_key == "n_canon" {
        return true;
    }
    option_level(data, field_key, en) <= lv
}

pub fn split_by_level(data: &WardrobeData, text: &str, lv: i64) -> (String, Vec<String>) {
    let mut keep: Vec<String> = Vec::new();
    let mut removed: Vec<String> = Vec::new();
    for raw in text.split(',') {
        let tag = raw.trim();
        if tag.is_empty() {
            continue;
        }
        if grade_nsfw(data, &[tag.to_string()]).num <= lv {
            keep.push(tag.to_string());
        } else {
            removed.push(tag.to_string());
        }
    }
    (keep.join(", "), removed)
}

pub fn apply_bans(data: &WardrobeData, state: &mut StateMap, preset_id: &str) -> Vec<String> {
    let Some(scene) = data.scene(preset_id) else {
        return Vec::new();
    };
    let bans: HashSet<&String> = scene.ban_tags.iter().collect();
    if bans.is_empty() {
        return Vec::new();
    }
    let mut hit: Vec<String> = Vec::new();
    let keys: Vec<String> = state.keys().cloned().collect();
    for key in keys {
        if key.starts_with('_') {
            continue;
        }
        let value = state_str(state, &key);
        if value.is_empty() {
            continue;
        }
        if bans.contains(&value.trim().to_string()) {
            state_set(state, &key, "");
            hit.push(key);
        }
    }
    hit
}

#[allow(clippy::too_many_arguments)]
pub fn apply_preset(
    data: &WardrobeData,
    state: &mut StateMap,
    preset_id: &str,
    lv: i64,
    weights: &WardrobeWeights,
    locks: &HashSet<String>,
    mut rng: Option<&mut WardrobeRandom>,
    variant_pick: Option<f64>,
    variant_seed: Option<i64>,
) -> Vec<String> {
    let Some(preset) = data.canon.get(preset_id) else {
        return Vec::new();
    };
    let mut filled: Vec<String> = Vec::new();
    let mut written: Vec<String> = Vec::new();
    let forced_keys: HashSet<String> = state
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
        .unwrap_or_default();
    let tuned_keys = tuned_weight_fields(weights);

    let scene_nl = preset
        .get("scene_nl")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if !scene_nl.is_empty() {
        state_set(state, "_scene_nl", &scene_nl);
    }

    let scene_lv = canon_level(data, preset_id);
    let expr_scene_wins = scene_lv >= 2;
    let mut overrode: Vec<String> = Vec::new();

    for (key, value) in preset.iter() {
        let Some(field) = data.field(key) else {
            continue;
        };
        if value.is_empty() {
            continue;
        }
        if key == "n_extra" || key == "scene_nl" {
            continue;
        }
        if locks.contains(key) {
            continue;
        }
        if forced_keys.contains(key) {
            if !(EXPRESSION_FIELDS.contains(&key.as_str()) && expr_scene_wins) {
                continue;
            }
            overrode.push(key.clone());
        }
        if blocked_by_weight(data, weights, key) {
            continue;
        }
        let lab = if field.lab.is_empty() {
            key.clone()
        } else {
            field.lab.clone()
        };
        if option_weight(weights, key, value) <= 0.0 {
            filled.push(format!("{lab} 让路（该选项权重 0）"));
            continue;
        }
        if field_ok_under(data, key, value, lv) {
            state_set(state, key, value);
            written.push(key.clone());
            filled.push(lab.clone());
            if tuned_keys.contains(key) {
                filled.push(format!("{lab} 由场景决定（选项权重本次未参与）"));
            }
        }
    }

    let scene = data.scene(preset_id);
    let count_lock = scene
        .map(|s| s.count_lock.trim().to_string())
        .unwrap_or_default();
    let need = forced_sex_count_target(data, weights);
    let lock_conflict = !count_lock.is_empty() && !count_satisfies(&count_lock, &need);
    if !count_lock.is_empty()
        && !locks.contains("count")
        && !forced_keys.contains("count")
        && !lock_conflict
        && !blocked_by_weight(data, weights, "count")
        && count_lock_level(data, &count_lock) <= lv
    {
        state_set(state, "count", &count_lock);
        written.push("count".to_string());
        filled.push(format!("人数·{count_lock}"));
    } else if !count_lock.is_empty() && lock_conflict {
        filled.push(format!(
            "人数让路（点名的性行为需要 `{need}`，未写 {count_lock}）"
        ));
    }

    if let Some(scene) = scene {
        for key in &scene.drop_fields {
            if SCENE_FORBIDDEN_FIELDS.contains(&key.as_str()) || locks.contains(key) {
                continue;
            }
            if forced_keys.contains(key) {
                continue;
            }
            if !state_str(state, key).is_empty() {
                state_set(state, key, "");
                filled.push(format!("闭麦·{key}"));
            }
        }
    }

    let mut picked: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (key, cands) in scene_random_fields(data, preset_id) {
        let Some(field) = data.field(&key) else {
            continue;
        };
        if locks.contains(&key) || blocked_by_weight(data, weights, &key) {
            continue;
        }
        let ok: Vec<String> = cands
            .into_iter()
            .filter(|v| field_ok_under(data, &key, v, lv))
            .collect();
        if ok.is_empty() {
            continue;
        }
        let value = match rng.as_deref_mut() {
            Some(r) => {
                let idx = ((r.random() * ok.len() as f64).trunc() as usize).min(ok.len() - 1);
                ok[idx].clone()
            }
            None => ok[0].clone(),
        };
        state_set(state, &key, &value);
        written.push(key.clone());
        picked.insert(key.clone(), ok);
        let zh = field
            .opts
            .iter()
            .find(|(_, en)| en == &value)
            .map(|(zh, _)| zh.clone())
            .unwrap_or_else(|| value.clone());
        let lab = if field.lab.is_empty() {
            key.clone()
        } else {
            field.lab.clone()
        };
        filled.push(format!("{lab}·{zh}"));
    }

    let picked_keys: Vec<String> = picked.keys().cloned().collect();
    for key in picked_keys {
        let current = state_str(state, &key);
        if current.is_empty() {
            continue;
        }
        let banned = bans_for(data, state, &key);
        if !banned.contains(&current) {
            continue;
        }
        let ok = picked.get(&key).cloned().unwrap_or_default();
        let alt: Vec<String> = ok.into_iter().filter(|c| !banned.contains(c)).collect();
        let field = data.field(&key);
        let lab = field
            .map(|f| {
                if f.lab.is_empty() {
                    key.clone()
                } else {
                    f.lab.clone()
                }
            })
            .unwrap_or_else(|| key.clone());
        if !alt.is_empty() {
            let value = match rng.as_deref_mut() {
                Some(r) => {
                    let idx = ((r.random() * alt.len() as f64).trunc() as usize).min(alt.len() - 1);
                    alt[idx].clone()
                }
                None => alt[0].clone(),
            };
            state_set(state, &key, &value);
            let zh = field
                .and_then(|f| f.opts.iter().find(|(_, en)| en == &value))
                .map(|(zh, _)| zh.clone())
                .unwrap_or_else(|| value.clone());
            filled.push(format!("{lab}→{zh}（避开联动矛盾）"));
        } else {
            state_set(state, &key, "");
            filled.push(format!("{lab}（候选与本轮其它字段全冲突，未写入）"));
        }
    }

    let mut extra = preset.get("n_extra").cloned().unwrap_or_default();
    let mut variant_zh = String::new();
    let variants = scene_random_variants(data, preset_id);
    if !variants.is_empty()
        && !locks.contains("n_extra")
        && !blocked_by_weight(data, weights, "n_extra")
    {
        let mut names: Vec<String> = Vec::new();
        let mut variant_nl = String::new();
        let mut variant_adds: Vec<String> = Vec::new();
        for pool in &variants {
            let x: f64 = if let Some(seed) = variant_seed {
                let key = format!("variant:{}", pool.key);
                let derived = derive_seed(&[&seed.to_string(), &key, "0"]);
                WardrobeRandom::new(derived as i64).random()
            } else if let Some(pick) = variant_pick {
                pick
            } else {
                match rng.as_deref_mut() {
                    Some(r) => r.random(),
                    None => 0.0,
                }
            };
            let index = ((x * pool.items.len() as f64).trunc() as usize).min(pool.items.len() - 1);
            let item = &pool.items[index];
            names.push(item.zh.clone());
            extra = if extra.is_empty() {
                item.extra.clone()
            } else {
                format!("{extra}, {}", item.extra)
            };
            if let Some(nl) = &item.nl {
                variant_nl = nl.clone();
            }
            if let Some(nl_extra) = &item.nl_extra {
                variant_adds.push(nl_extra.clone());
            }
        }
        variant_zh = names.join(" / ");
        if !variant_nl.is_empty() || !variant_adds.is_empty() {
            let base = if !variant_nl.is_empty() {
                variant_nl.clone()
            } else {
                state_str(state, "_scene_nl").trim().to_string()
            };
            let joined = std::iter::once(base)
                .chain(variant_adds)
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            if !joined.is_empty() {
                state_set(state, "_scene_nl", &joined);
            }
        }
    }

    if !extra.is_empty()
        && !locks.contains("n_extra")
        && !blocked_by_weight(data, weights, "n_extra")
    {
        let (kept, removed) = split_by_level(data, &extra, lv);
        if !kept.is_empty() {
            state_set(state, "n_extra", &kept);
            written.push("n_extra".to_string());
            filled.push("场景补充".to_string());
        }
        if !removed.is_empty() {
            state_set_list(state, "_n_extra_removed", removed);
        }
    }
    if !variant_zh.is_empty() {
        state_set(state, "_scene_variant", &variant_zh);
        filled.push(format!("构图·{variant_zh}"));
    }

    for key in apply_bans(data, state, preset_id) {
        filled.push(format!("禁项·{key}"));
    }
    state_set_list(state, "_preset_fields", written);
    state_set(state, "n_canon", preset_id);
    if !overrode.is_empty() {
        state_set_list(state, "_preset_overrode_forced", overrode);
    }
    filled
}

pub fn tag_cap_for(count_en: &str) -> usize {
    let count = count_en;
    let solo = count.contains("solo") && !count.contains("multiple");
    let duo = count.contains("hetero") || count.contains("yuri") || count.contains("1boy");
    if solo {
        29
    } else if duo {
        37
    } else {
        45
    }
}

pub fn tag_window(count_en: &str) -> (usize, usize) {
    let count = count_en;
    let solo = count.contains("solo") && !count.contains("multiple");
    let duo = count.contains("hetero") || count.contains("yuri") || count.contains("1boy");
    let multi = count.contains("multiple") || count.contains("orgy") || count.contains("group sex");
    if solo {
        (16, 30)
    } else if duo {
        (22, 38)
    } else if multi {
        (30, 48)
    } else {
        (16, 42)
    }
}

pub fn count_of(value: &str) -> usize {
    value.split(',').filter(|t| !t.trim().is_empty()).count()
}

pub fn trim_to_cap(
    data: &WardrobeData,
    state: &mut StateMap,
    cap: usize,
    weights: &WardrobeWeights,
) -> Vec<String> {
    let uniq_est = |state: &StateMap| -> usize {
        let mut seen: HashSet<String> = HashSet::new();
        for key in state.keys() {
            if key.starts_with('_') {
                continue;
            }
            for raw in state_str(state, key).split(',') {
                let tag = raw.trim().to_lowercase();
                if !tag.is_empty() {
                    seen.insert(tag);
                }
            }
        }
        seen.len()
    };

    let mut est = uniq_est(state);
    if est <= cap {
        return Vec::new();
    }

    let mut protected: HashSet<String> = ["count", "role", "n_canon", "nl", "n_extra"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let preset_id = state_str(state, "n_canon");
    if !preset_id.is_empty() {
        if let Some(preset) = data.canon.get(&preset_id) {
            for key in preset.keys() {
                protected.insert(key.clone());
            }
        }
    }
    for key in state_str_list(state, "_preset_fields") {
        protected.insert(key);
    }
    if state_truthy(state, "_breast_size") || state_truthy(state, "_big_breasts") {
        protected.insert("figure".to_string());
    }
    if state_truthy(state, "_hair_style_applied") {
        for key in HAIR_STYLE_FIELDS {
            protected.insert(key.to_string());
        }
    }
    if !state_str(state, "role").is_empty() {
        protected.insert("hair_color".to_string());
        protected.insert("eyes_color".to_string());
    }
    if let Some(rows) = state.get("_forced_tags").and_then(|v| v.as_array()) {
        for row in rows {
            if let Some(key) = row
                .as_array()
                .and_then(|r| r.first())
                .and_then(|v| v.as_str())
            {
                protected.insert(key.to_string());
            }
        }
    }
    if state_truthy(state, "_toy_rule") {
        protected.insert("n_theme".to_string());
    }

    let mut candidates: Vec<String> = state
        .iter()
        .filter(|(key, _)| {
            !key.starts_with('_') && !protected.contains(*key) && !state_str(state, key).is_empty()
        })
        .map(|(key, _)| key.clone())
        .collect();
    let softness = |key: &str| -> i64 {
        if DROP_ORDER.contains(&key) {
            0
        } else {
            1
        }
    };
    candidates.sort_by(|a, b| {
        let wa = field_weight(weights, a);
        let wb = field_weight(weights, b);
        if wa != wb {
            return wa.partial_cmp(&wb).unwrap_or(std::cmp::Ordering::Equal);
        }
        softness(a).cmp(&softness(b))
    });

    let mut dropped: Vec<String> = Vec::new();
    for key in candidates {
        if est <= cap {
            break;
        }
        dropped.push(key.clone());
        state_set(state, &key, "");
        est = uniq_est(state);
    }
    dropped
}

/// 供测试 / 报告：默认权重（空表）。
pub fn default_weights() -> WardrobeWeights {
    empty_weights()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn data() -> WardrobeData {
        WardrobeData::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/dist/data/wardrobe"),
        )
        .unwrap()
    }

    #[test]
    fn scene_preset_and_canon() {
        let d = data();
        let preset = d.scene_preset("sc_rain_street_lookback");
        assert_eq!(preset.get("place").map(|s| s.as_str()), Some("street"));
        assert!(preset.contains_key("n_extra"));
        assert!(preset.contains_key("scene_nl"));
        assert!(canon(&d).contains_key("sc_rain_street_lookback"));
        assert!(canon(&d).contains_key("c1"));
        assert_eq!(scene_place(&d, "sc_rain_street_lookback"), "street");
        assert_eq!(next_scene_aspect("portrait"), "landscape");
        assert_eq!(next_scene_aspect("landscape"), "both");
        assert_eq!(next_scene_aspect("both"), "portrait");
    }

    #[test]
    fn variants_and_fields() {
        let d = data();
        let variants = scene_random_variants(&d, "sc_rain_street_lookback");
        assert_eq!(variants.len(), 1);
        assert_eq!(variants[0].key, "atmos");
        assert_eq!(variants[0].items.len(), 3);
        let fields = scene_random_fields(&d, "sc_rain_street_lookback");
        assert!(fields.contains_key("emotion"));
    }

    #[test]
    fn apply_preset_fills_state() {
        let d = data();
        let mut state: StateMap = Default::default();
        let mut rng = WardrobeRandom::new(42);
        let filled = apply_preset(
            &d,
            &mut state,
            "sc_rain_street_lookback",
            0,
            &default_weights(),
            &HashSet::new(),
            Some(&mut rng),
            None,
            None,
        );
        assert!(!filled.is_empty());
        assert_eq!(state_str(&state, "place"), "street");
        assert_eq!(state_str(&state, "count"), "1girl, solo");
        assert_eq!(state_str(&state, "n_canon"), "sc_rain_street_lookback");
        assert!(!state_str(&state, "n_extra").is_empty());
        assert!(!state_str(&state, "_scene_variant").is_empty());
        assert!(state_str_list(&state, "_preset_fields").contains(&"place".to_string()));
    }

    #[test]
    fn tag_caps_and_windows() {
        assert_eq!(tag_cap_for("1girl, solo"), 29);
        assert_eq!(tag_cap_for("2girls, yuri"), 37);
        assert_eq!(tag_cap_for("multiple girls"), 45);
        assert_eq!(tag_window("1girl, solo"), (16, 30));
        assert_eq!(tag_window("2girls, yuri"), (22, 38));
        assert_eq!(tag_window("multiple girls"), (30, 48));
        assert_eq!(tag_window("1girl"), (16, 42));
        assert_eq!(count_of("a, b, ,c"), 3);
    }

    #[test]
    fn trim_to_cap_drops_low_priority_fields() {
        let d = data();
        let mut state: StateMap = Default::default();
        state.insert("count".into(), "1girl, solo".into());
        state.insert("place".into(), "street".into());
        state.insert("weather".into(), "rain".into());
        state.insert("texture_fx".into(), "motion blur".into());
        let dropped = trim_to_cap(&d, &mut state, 3, &default_weights());
        assert_eq!(
            dropped,
            vec!["weather".to_string(), "texture_fx".to_string()]
        );
        assert_eq!(state_str(&state, "place"), "street");
    }

    #[test]
    fn pinned_scene_id_rules() {
        let d = data();
        let mut forced: BTreeMap<String, String> = BTreeMap::new();
        forced.insert("n_canon".into(), "sc_rain_street_lookback".into());
        assert_eq!(
            pinned_scene_id(&d, None, Some(&forced), Some(0)),
            "sc_rain_street_lookback"
        );
        assert_eq!(pinned_scene_id(&d, None, Some(&forced), Some(-1)), "");
        let mut w = default_weights();
        w.options.insert(
            "n_canon".into(),
            BTreeMap::from([("sc_rain_street_lookback".to_string(), 3.0)]),
        );
        assert_eq!(
            pinned_scene_id(&d, Some(&w), None, None),
            "sc_rain_street_lookback"
        );
    }
}
