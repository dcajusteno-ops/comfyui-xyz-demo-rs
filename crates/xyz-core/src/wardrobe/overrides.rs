//! 档位覆盖表（`overrides.ts`）。

use super::WardrobeData;

pub fn section_floor_of(data: &WardrobeData, section_id: &str) -> i64 {
    data.overrides
        .section_floor
        .get(section_id)
        .copied()
        .unwrap_or(0)
}

pub fn demote_level(data: &WardrobeData, field: &str, en: &str, level: i64) -> i64 {
    match data.demote_map.get(&(field.to_string(), en.to_string())) {
        Some(target) => level.min(*target),
        None => level,
    }
}

pub fn raise_level(data: &WardrobeData, field: &str, en: &str, level: i64) -> (i64, String) {
    match data.raise_map.get(&(field.to_string(), en.to_string())) {
        Some((row_level, why)) => (level.max(*row_level), why.clone()),
        None => (level, String::new()),
    }
}

pub fn level_demote_rows(data: &WardrobeData) -> &[super::OverrideRow] {
    &data.overrides.level_demote
}

pub fn level_raise_rows(data: &WardrobeData) -> &[super::OverrideRow] {
    &data.overrides.level_raise
}
