//! 服装三元组（`outfitTriplet.ts`）：角色预设与全局服装库共用。

use std::collections::BTreeMap;

use super::{OutfitSet, WardrobeData};

pub const GARMENT_FIELDS: [&str; 6] = ["outfit", "top", "bottom", "socks", "shoes", "accessory"];

pub const OUTFIT_FIELDS: [&str; 13] = [
    "outfit",
    "top",
    "bottom",
    "socks",
    "sock_color",
    "shoes",
    "accessory",
    "cloth_color",
    "cloth_mat",
    "cloth_state_sfw",
    "cloth_nsfw",
    "n_fabric",
    "n_shoes_keep",
];

pub fn covered_by_tags(val: &str, extras: &[String]) -> bool {
    let v = val.trim().to_lowercase();
    if v.is_empty() {
        return false;
    }
    for raw in extras {
        let t = raw.trim().to_lowercase();
        if t.is_empty() {
            continue;
        }
        if t == v || t.ends_with(&format!(" {v}")) || t.starts_with(&format!("{v} ")) {
            return true;
        }
    }
    false
}

pub fn outfit_triplet(
    data: &WardrobeData,
    item: Option<&OutfitSet>,
    lv: i64,
) -> (Vec<String>, Vec<String>, BTreeMap<String, String>) {
    let Some(item) = item else {
        return (Vec::new(), Vec::new(), BTreeMap::new());
    };
    let level = item.level.unwrap_or(0);
    if lv < level {
        return (Vec::new(), Vec::new(), BTreeMap::new());
    }
    let mut extras: Vec<String> = Vec::new();
    for raw in &item.tags {
        let tag = raw.trim().to_lowercase();
        if !tag.is_empty() && !extras.contains(&tag) {
            extras.push(tag);
        }
    }
    let mut drops: Vec<String> = Vec::new();
    let drop_source: Vec<String> = if !item.drop.is_empty() {
        item.drop.clone()
    } else {
        OUTFIT_FIELDS.iter().map(|s| (*s).to_string()).collect()
    };
    for raw in &drop_source {
        let key = raw.trim().to_string();
        if !key.is_empty() && !drops.contains(&key) {
            drops.push(key);
        }
    }
    let mut sets: BTreeMap<String, String> = BTreeMap::new();
    for (raw_key, raw_value) in &item.fields {
        let key = raw_key.trim().to_string();
        let value = raw_value.trim().to_lowercase();
        if key.is_empty() || value.is_empty() {
            continue;
        }
        let Some(allowed) = data.field_opts_set(&key) else {
            continue;
        };
        if !allowed.contains(&value) {
            continue;
        }
        if GARMENT_FIELDS.contains(&key.as_str()) && covered_by_tags(&value, &extras) {
            if !drops.contains(&key) {
                drops.push(key);
            }
            continue;
        }
        sets.insert(key.clone(), value);
        if !drops.contains(&key) {
            drops.push(key);
        }
    }
    (extras, drops, sets)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covered_by_tags_respects_word_boundaries() {
        let extras = vec!["black skirt".to_string(), "t-shirt".to_string()];
        assert!(covered_by_tags("skirt", &extras));
        assert!(covered_by_tags("black skirt", &extras));
        assert!(!covered_by_tags("shirt", &extras));
        assert!(!covered_by_tags("", &extras));
    }
}
