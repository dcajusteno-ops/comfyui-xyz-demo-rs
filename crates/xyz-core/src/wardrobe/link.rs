//! 字段联动（`link.ts`）：主题禁项 / 手势槽位 / 权重偏置。

use std::collections::{BTreeMap, HashSet};

use super::{state_str, state_str_list, state_tags, StateMap, WardrobeData};

pub fn tags_of(value: &str) -> HashSet<String> {
    value
        .split(',')
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect()
}

pub fn theme_of(data: &WardrobeData, state: &StateMap) -> String {
    let place = state_str(state, "place").trim().to_lowercase();
    data.link
        .place_theme
        .get(&place)
        .cloned()
        .unwrap_or_default()
}

pub fn hand_tags_of(data: &WardrobeData, state: &StateMap, field_key: &str) -> HashSet<String> {
    let Some(slot) = data.link.hand_slot.get(field_key) else {
        return HashSet::new();
    };
    let allowed: HashSet<&String> = slot.iter().collect();
    let mut out: HashSet<String> = HashSet::new();
    for tag in state_tags(state, field_key) {
        if allowed.contains(&tag) {
            out.insert(tag);
        }
    }
    out
}

pub fn hand_slot_state(data: &WardrobeData, state: &StateMap) -> BTreeMap<String, HashSet<String>> {
    let mut out: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    for key in &data.link.hand_order {
        let got = hand_tags_of(data, state, key);
        if !got.is_empty() {
            out.insert(key.clone(), got);
        }
    }
    out
}

pub fn hand_winner(data: &WardrobeData, state: &StateMap) -> String {
    let holders = hand_slot_state(data, state);
    if holders.is_empty() {
        return String::new();
    }
    let explicit: HashSet<String> = state_str_list(state, "_preset_fields")
        .into_iter()
        .collect();
    let mut keys: Vec<String> = holders.keys().cloned().collect();
    let order_index = |key: &str| {
        data.link
            .hand_order
            .iter()
            .position(|k| k == key)
            .map(|i| i as i64)
            .unwrap_or(-1)
    };
    keys.sort_by(|a, b| {
        let exp_a = i64::from(explicit.contains(a));
        let exp_b = i64::from(explicit.contains(b));
        if exp_a != exp_b {
            return exp_b.cmp(&exp_a);
        }
        let pri_a = data.link.hand_priority.get(a).copied().unwrap_or(0);
        let pri_b = data.link.hand_priority.get(b).copied().unwrap_or(0);
        if pri_a != pri_b {
            return pri_b.cmp(&pri_a);
        }
        order_index(b).cmp(&order_index(a))
    });
    keys.first().cloned().unwrap_or_default()
}

pub fn bans_for(data: &WardrobeData, state: &StateMap, field_key: &str) -> HashSet<String> {
    let mut out: HashSet<String> = HashSet::new();
    if field_key == "n_pos" {
        for tag in state_tags(state, "n_act") {
            if let Some(list) = data.link.act_pos_ban.get(&tag) {
                out.extend(list.iter().cloned());
            }
        }
    } else if field_key == "eye_gaze" || field_key == "mouth" {
        for tag in state_tags(state, "emotion") {
            if let Some(sub) = data.link.emotion_ban.get(&tag) {
                if let Some(list) = sub.get(field_key) {
                    out.extend(list.iter().cloned());
                }
            }
        }
    }
    let theme = theme_of(data, state);
    if !theme.is_empty() {
        if let Some(sub) = data.link.theme_ban.get(&theme) {
            if let Some(list) = sub.get(field_key) {
                out.extend(list.iter().cloned());
            }
        }
    }
    if data.link.hand_slot.contains_key(field_key) {
        let mine = data.link.hand_priority.get(field_key).copied().unwrap_or(0);
        for other in &data.link.hand_order {
            if other == field_key {
                continue;
            }
            if data.link.hand_priority.get(other).copied().unwrap_or(0) <= mine {
                continue;
            }
            for tag in hand_tags_of(data, state, other) {
                out.insert(tag);
            }
        }
    }
    out
}

pub fn bias_for(data: &WardrobeData, state: &StateMap, field_key: &str, en: &str) -> f64 {
    let theme = theme_of(data, state);
    if theme.is_empty() {
        return 1.0;
    }
    data.link
        .theme_weight
        .get(&theme)
        .and_then(|sub| sub.get(field_key))
        .and_then(|sub| sub.get(en))
        .copied()
        .unwrap_or(1.0)
}

pub fn hand_all(data: &WardrobeData) -> HashSet<String> {
    data.link.hand_all.iter().cloned().collect()
}

pub fn hand_order(data: &WardrobeData) -> &[String] {
    &data.link.hand_order
}

pub fn hand_slot(data: &WardrobeData) -> &BTreeMap<String, Vec<String>> {
    &data.link.hand_slot
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::path::Path;

    fn data() -> WardrobeData {
        WardrobeData::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/dist/data/wardrobe"),
        )
        .unwrap()
    }

    #[test]
    fn theme_and_bans() {
        let d = data();
        let mut state: StateMap = BTreeMap::new();
        state.insert("place".to_string(), Value::String("bedroom".to_string()));
        state.insert(
            "outfit".to_string(),
            Value::String("evening gown".to_string()),
        );
        assert_eq!(theme_of(&d, &state), "bed");
        let bans = bans_for(&d, &state, "outfit");
        assert!(bans.contains("evening gown"));
        assert_eq!(bias_for(&d, &state, "outfit", "bath towel"), 4.0);
        assert_eq!(bias_for(&d, &state, "outfit", "unknown"), 1.0);
    }

    #[test]
    fn hand_winner_prefers_explicit_then_priority() {
        let d = data();
        let mut state: StateMap = BTreeMap::new();
        state.insert(
            "arms_hands".to_string(),
            Value::String("arms up".to_string()),
        );
        state.insert(
            "pose_risque".to_string(),
            Value::String("bikini pull".to_string()),
        );
        assert_eq!(hand_winner(&d, &state), "arms_hands");
        state.insert(
            "_preset_fields".to_string(),
            Value::Array(vec![Value::String("pose_risque".to_string())]),
        );
        assert_eq!(hand_winner(&d, &state), "pose_risque");
    }
}
