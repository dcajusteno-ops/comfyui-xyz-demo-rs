//! 档位准入层（`levels.ts`）：选项档位 / 段闸门 / 标签档位 / 有效档位。

use std::collections::HashMap;

use super::characters::{
    count_has_partner, role_pool, COUNT_LOCK_EXTRA, PARTNER_GATED_FIELDS, SOLO_OK_PARTNER_OPTS,
};
use super::nsfw::grade_nsfw;
use super::overrides::{raise_level, section_floor_of};
use super::scenes::scene_options;
use super::slots::field_slot;
use super::{state_str, Field, RoleOption, Section, StateMap, WardrobeData};

pub fn section_by_id<'a>(data: &'a WardrobeData, section_id: &str) -> Option<&'a Section> {
    data.pools.sections.iter().find(|s| s.id == section_id)
}

pub fn field_by_key<'a>(data: &'a WardrobeData, field_key: &str) -> Option<(&'a str, &'a Field)> {
    for section in &data.pools.sections {
        if let Some(field) = section.fields.iter().find(|f| f.key == field_key) {
            return Some((section.id.as_str(), field));
        }
    }
    None
}

/// 选项档位 = max(levels.json, 段下限, 逐选项上抬)。n_canon 走场景/法典表。
pub fn option_level(data: &WardrobeData, field_key: &str, en: &str) -> i64 {
    if field_key == "n_canon" {
        return canon_level(data, en);
    }
    let mut base = data
        .levels
        .option_levels
        .get(field_key)
        .and_then(|sub| sub.get(en))
        .copied()
        .unwrap_or(0);
    if let Some(section) = data.field_section.get(field_key) {
        base = base.max(section_floor_of(data, section));
    }
    let (raised, _) = raise_level(data, field_key, en, base);
    raised
}

/// 场景库自带 level 优先；否则查法典 14 组。
pub fn canon_level(data: &WardrobeData, preset_id: &str) -> i64 {
    if let Some(scene) = data.scene(preset_id) {
        return scene.level;
    }
    data.levels
        .canon_levels
        .get(preset_id)
        .copied()
        .unwrap_or(0)
}

pub fn section_max_level(data: &WardrobeData, section_id: &str) -> i64 {
    data.levels
        .section_max
        .get(section_id)
        .copied()
        .unwrap_or(0)
}

pub fn section_floor_level(data: &WardrobeData, section_id: &str) -> i64 {
    data.levels
        .section_floor
        .get(section_id)
        .copied()
        .unwrap_or(0)
}

pub fn section_allowed(data: &WardrobeData, section_id: &str, lv: i64) -> bool {
    section_floor_level(data, section_id) <= lv
}

pub fn section_eligible(data: &WardrobeData, section: &Section, lv: i64) -> bool {
    let mut option_fields = 0;
    for field in &section.fields {
        if field.opts.is_empty() {
            continue;
        }
        option_fields += 1;
        for (_, en) in &field.opts {
            if option_level(data, &field.key, en) <= lv {
                return true;
            }
        }
    }
    if section.id == "canon" {
        for (_, _, level) in scene_options(data, 99, false) {
            if level <= lv {
                return true;
            }
        }
    }
    option_fields == 0
}

pub fn eligible_options(data: &WardrobeData, field_key: &str, lv: i64) -> Vec<RoleOption> {
    if field_key == "role" {
        return role_pool(data, lv);
    }
    let Some((_, field)) = field_by_key(data, field_key) else {
        return Vec::new();
    };
    let mut opts: Vec<(String, String)> = field.opts.clone();
    if field_key == "n_canon" {
        for (zh, id, _) in scene_options(data, 99, false) {
            opts.push((zh, id));
        }
    }
    let mut out: Vec<RoleOption> = Vec::new();
    for (zh, en) in opts {
        let level = if field_key == "n_canon" {
            canon_level(data, &en)
        } else {
            option_level(data, field_key, &en)
        };
        if level <= lv {
            out.push((zh, en, level));
        }
    }
    out
}

pub fn level_floor_tags(data: &WardrobeData) -> &HashMap<String, i64> {
    &data.level_floor_tags
}

pub fn level_ceiling_tags(data: &WardrobeData) -> &HashMap<String, i64> {
    &data.level_ceiling_tags
}

pub fn pose_l0_tokens(data: &WardrobeData) -> &std::collections::HashSet<String> {
    &data.pose_l0_tokens
}

pub fn tag_level(data: &WardrobeData, tag: &str) -> i64 {
    let key = tag.trim().to_lowercase();
    let mut base = grade_nsfw(data, std::slice::from_ref(&key)).num;
    if let Some(ceiling) = data.level_ceiling_tags.get(&key) {
        base = base.min(*ceiling);
    }
    base.max(data.level_floor_tags.get(&key).copied().unwrap_or(0))
}

pub fn field_value_num(data: &WardrobeData, field_key: &str, value: &str) -> i64 {
    if field_key == "nl" || field_key == "n_extra" {
        let tags: Vec<String> = value
            .split(',')
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        return grade_nsfw(data, &tags).num;
    }
    option_level(data, field_key, value)
}

pub fn level_key_for_num(data: &WardrobeData, num: i64) -> String {
    for (key, value) in &data.nsfw_tables.target_num {
        if *value == num {
            return key.clone();
        }
    }
    String::new()
}

pub fn count_lock_level(data: &WardrobeData, lock: &str) -> i64 {
    let value = lock.trim();
    if value.is_empty() {
        return 0;
    }
    if let Some(level) = COUNT_LOCK_EXTRA.iter().find(|(k, _)| *k == value) {
        return level.1;
    }
    option_level(data, "count", value)
}

pub fn effective_level(data: &WardrobeData, state: &StateMap) -> i64 {
    let count = state_str(state, "count");
    let solo = !count_has_partner(&count);
    let mut best = 0;
    for key in state.keys() {
        if key.starts_with('_') {
            continue;
        }
        let raw = state_str(state, key).trim().to_string();
        if raw.is_empty() {
            continue;
        }
        if solo
            && PARTNER_GATED_FIELDS.contains(&key.as_str())
            && !SOLO_OK_PARTNER_OPTS.contains(&raw.to_lowercase().as_str())
        {
            continue;
        }
        if key == "n_extra" || key == "nl" {
            for tag in raw.split(',') {
                let t = tag.trim();
                if !t.is_empty() {
                    best = best.max(tag_level(data, t));
                }
            }
            continue;
        }
        if field_slot(key).is_none() {
            continue;
        }
        for tag in raw.split(',') {
            let t = tag.trim();
            if !t.is_empty() {
                best = best.max(tag_level(data, t));
            }
        }
    }
    best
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
    fn option_levels_respect_overrides() {
        let d = data();
        assert_eq!(option_level(&d, "count", "1girl, solo"), 0);
        assert!(option_level(&d, "count", "multiple girls, orgy") >= 3);
        assert_eq!(option_level(&d, "n_canon", "sc_rain_street_lookback"), 0);
        assert_eq!(canon_level(&d, "sc_rain_street_lookback"), 0);
        assert_eq!(section_floor_level(&d, "canon"), 2);
        assert!(!section_allowed(&d, "canon", 1));
        assert!(section_allowed(&d, "canon", 2));
    }

    #[test]
    fn eligible_options_filter_by_level() {
        let d = data();
        let pool = eligible_options(&d, "count", 0);
        assert!(pool.iter().any(|(_, en, _)| en == "1girl, solo"));
        assert!(!pool.iter().any(|(_, en, _)| en == "multiple girls, orgy"));
        let roles = eligible_options(&d, "role", 0);
        assert!(!roles.is_empty());
        assert!(roles.iter().all(|(_, _, lv)| *lv <= 0));
    }

    #[test]
    fn tag_level_uses_floor_and_ceiling() {
        let d = data();
        assert_eq!(tag_level(&d, "1girl"), 0);
        assert!(tag_level(&d, "pussy") >= 2);
        assert!(tag_level(&d, "bondage") >= 3);
    }

    #[test]
    fn effective_level_reads_state() {
        let d = data();
        let mut state: StateMap = Default::default();
        state.insert("count".into(), "1girl, solo".into());
        state.insert("outfit".into(), "dress".into());
        assert_eq!(effective_level(&d, &state), 0);
        state.insert("n_act".into(), "vaginal".into());
        state.insert("n_exposure".into(), "nude".into());
        assert!(effective_level(&d, &state) >= 2);
    }
}
