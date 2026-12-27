//! 互斥消解（`sanitize.ts`）：抽完后的字段冲突清理。

use std::collections::{HashMap, HashSet};

use super::characters::{
    count_has_partner, count_is_group, GROUP_ONLY_TAGS, PARTNER_GATED_FIELDS, SOLO_OK_PARTNER_OPTS,
};
use super::link::{bans_for, hand_all, hand_order, hand_slot, hand_slot_state};
use super::weights::{option_weight, WardrobeWeights};
use super::{
    state_forced_keys, state_set, state_str, state_str_list, state_truthy, StateMap, WardrobeData,
};

const NUDE_STATES: [&str; 4] = [
    "completely nude",
    "topless",
    "bottomless",
    "nude with accessories only",
];
const TRUE_NUDE: [&str; 2] = ["completely nude", "nude with accessories only"];
const LOFI_DEVICES: [&str; 3] = ["selfie", "webcam footage", "security camera footage"];
const PRO_DOF: [&str; 2] = ["focus on face", "depth of field, blurry background"];

fn sorted_by_order(keys: &[String], order: &[String]) -> Vec<String> {
    let mut out = keys.to_vec();
    out.sort_by_key(|k| {
        order
            .iter()
            .position(|o| o == k)
            .map(|i| i as i64)
            .unwrap_or(-1)
    });
    out
}

fn clear_field(state: &mut StateMap, cleared: &mut Vec<String>, key: &str) {
    if state_truthy(state, key) {
        state_set(state, key, "");
        cleared.push(key.to_string());
    }
}

fn conflict_source(data: &WardrobeData, state: &mut StateMap, field_key: &str) -> Option<String> {
    let keys: Vec<String> = state.keys().cloned().collect();
    for other in keys {
        if other == field_key || other.starts_with('_') || !state_truthy(state, &other) {
            continue;
        }
        let saved = state.get(&other).cloned();
        state_set(state, &other, "");
        let still = bans_for(data, state, field_key).contains(&state_str(state, field_key));
        if let Some(saved) = saved {
            state.insert(other.clone(), saved);
        }
        if !still {
            return Some(other);
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn yield_random(
    state: &mut StateMap,
    protected: &HashSet<String>,
    weight_map: &HashMap<String, f64>,
    cleared: &mut Vec<String>,
    fixed_key: &str,
    random_key: &str,
    convert: Option<&str>,
) -> bool {
    if protected.contains(fixed_key) && !protected.contains(random_key) {
        if let Some(c) = convert {
            state_set(state, random_key, c);
            cleared.push(format!("{random_key}(改为 {c})"));
        } else {
            clear_field(state, cleared, random_key);
        }
        return true;
    }
    if protected.contains(fixed_key) && protected.contains(random_key) {
        let wf = weight_map.get(fixed_key).copied().unwrap_or(1.0);
        let wr = weight_map.get(random_key).copied().unwrap_or(1.0);
        if wf > wr {
            clear_field(state, cleared, random_key);
            cleared.push(format!(
                "{random_key}（让位给权重更高的 {fixed_key} {wf} > {wr}）"
            ));
            return true;
        }
    }
    false
}

pub fn sanitize(
    data: &WardrobeData,
    state: &mut StateMap,
    weights: &WardrobeWeights,
) -> Vec<String> {
    let mut cleared: Vec<String> = Vec::new();
    let forced_keys = state_forced_keys(state);
    let mut protected: HashSet<String> = state_str_list(state, "_preset_fields")
        .into_iter()
        .collect();
    protected.extend(forced_keys.iter().cloned());
    let mut weight_map: HashMap<String, f64> = HashMap::new();
    let tuned_keys: HashSet<String> = weights.options.keys().cloned().collect();
    for key in state.keys() {
        if key.starts_with('_') || !state_truthy(state, key) {
            continue;
        }
        weight_map.insert(
            key.clone(),
            option_weight(weights, key, &state_str(state, key)),
        );
    }

    let mut holders = hand_slot_state(data, state);
    let mut extra: Vec<String> = state_str(state, "n_extra")
        .split(',')
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    let all_hands = hand_all(data);
    let extra_hand: Vec<String> = extra
        .iter()
        .filter(|t| all_hands.contains(*t))
        .cloned()
        .collect();
    let order = hand_order(data).to_vec();
    if !extra_hand.is_empty() && !holders.is_empty() {
        let holder_keys: Vec<String> = holders.keys().cloned().collect();
        for key in sorted_by_order(&holder_keys, &order) {
            if protected.contains(&key) {
                continue;
            }
            state_set(state, &key, "");
            cleared.push(format!(
                "{key}（上肢单槽，让位给 extra 的 {}）",
                extra_hand.join(",")
            ));
        }
        let left: Vec<String> = holder_keys
            .iter()
            .filter(|k| protected.contains(*k))
            .cloned()
            .collect();
        if !left.is_empty() {
            let slot = hand_slot(data);
            let drop: HashSet<String> = extra_hand
                .iter()
                .filter(|tag| {
                    left.iter().any(|key| {
                        slot.get(key)
                            .map(|list| list.contains(*tag))
                            .unwrap_or(false)
                    })
                })
                .cloned()
                .collect();
            if !drop.is_empty() {
                extra.retain(|tag| !drop.contains(tag));
                state_set(state, "n_extra", &extra.join(", "));
                let mut sorted_drop: Vec<String> = drop.into_iter().collect();
                sorted_drop.sort();
                cleared.push(format!(
                    "n_extra（上肢单槽，去掉与 {} 重复的 {}）",
                    left.join("、"),
                    sorted_drop.join(",")
                ));
            }
        }
        holders = hand_slot_state(data, state);
    }
    if holders.len() > 1 {
        let handrank = |key: &str| -> i64 {
            match order.iter().position(|o| o == key) {
                Some(i) => -(i as i64),
                None => -99,
            }
        };
        let mut winner = String::new();
        let mut best: Option<(i64, f64, i64)> = None;
        for key in holders.keys() {
            let score = (
                i64::from(protected.contains(key)),
                weight_map.get(key).copied().unwrap_or(1.0),
                handrank(key),
            );
            let better = match best {
                None => true,
                Some(b) => {
                    score.0 > b.0
                        || (score.0 == b.0 && (score.1 > b.1 || (score.1 == b.1 && score.2 > b.2)))
                }
            };
            if better {
                best = Some(score);
                winner = key.clone();
            }
        }
        let holder_keys: Vec<String> = holders.keys().cloned().collect();
        for key in sorted_by_order(&holder_keys, &order) {
            if key == winner {
                continue;
            }
            state_set(state, &key, "");
            let wb = weight_map.get(&key).copied();
            cleared.push(match wb {
                Some(wb) if wb > 1.0 => {
                    format!("{key}（上肢单槽，权重 {wb} 低于 {winner}，让位）")
                }
                _ => format!("{key}（上肢单槽，让位给 {winner}）"),
            });
        }
    }
    if !count_has_partner(&state_str(state, "count")) {
        for key in PARTNER_GATED_FIELDS {
            let value = state_str(state, key).trim().to_string();
            if !value.is_empty() && !SOLO_OK_PARTNER_OPTS.contains(&value.to_lowercase().as_str()) {
                state_set(state, key, "");
                cleared.push(format!("{key}（`{value}` 需要伴侣，与当前人数不符）"));
            }
        }
    }
    if !count_is_group(&state_str(state, "count")) {
        for key in ["n_theme", "n_cum"] {
            let value = state_str(state, key).trim().to_lowercase();
            if GROUP_ONLY_TAGS.contains(&value.as_str()) {
                state_set(state, key, "");
                cleared.push(format!(
                    "{key}（`{value}` 是三人以上才成立的元素，与当前人数不符）"
                ));
            }
        }
    }
    if NUDE_STATES.contains(&state_str(state, "n_state").as_str())
        && !yield_random(
            state,
            &protected,
            &weight_map,
            &mut cleared,
            "outfit",
            "n_state",
            None,
        )
    {
        clear_field(state, &mut cleared, "outfit");
    }
    if TRUE_NUDE.contains(&state_str(state, "n_state").as_str())
        && !yield_random(
            state,
            &protected,
            &weight_map,
            &mut cleared,
            "n_fabric",
            "n_state",
            None,
        )
    {
        clear_field(state, &mut cleared, "n_fabric");
    }
    if state_str(state, "socks").contains("pantyhose")
        && state_str(state, "shoes") == "bare feet"
        && !yield_random(
            state,
            &protected,
            &weight_map,
            &mut cleared,
            "shoes",
            "socks",
            None,
        )
    {
        state_set(state, "shoes", "high heels");
        cleared.push("shoes(改高跟鞋)".to_string());
    }
    if state_str(state, "n_theme") == "blindfold" {
        if state_str(state, "accessory") == "glasses" {
            clear_field(state, &mut cleared, "accessory");
        }
        let orgasm = state_str(state, "n_orgasm");
        if orgasm.contains("heart-shaped pupils") || orgasm.contains("rolled back eyes") {
            clear_field(state, &mut cleared, "n_orgasm");
        }
    }
    if state_str(state, "pose_base").contains("facing away")
        && state_str(state, "eye_gaze") == "looking at viewer"
    {
        clear_field(state, &mut cleared, "eye_gaze");
    }
    if state_str(state, "viewpoint").contains("pov")
        && state_str(state, "shot_size") == "full body"
        && !yield_random(
            state,
            &protected,
            &weight_map,
            &mut cleared,
            "shot_size",
            "viewpoint",
            None,
        )
    {
        state_set(state, "shot_size", "cowboy shot");
        cleared.push("shot_size(改七分身)".to_string());
    }
    if LOFI_DEVICES.contains(&state_str(state, "device").as_str())
        && PRO_DOF.contains(&state_str(state, "dof").as_str())
        && !yield_random(
            state,
            &protected,
            &weight_map,
            &mut cleared,
            "dof",
            "device",
            None,
        )
    {
        clear_field(state, &mut cleared, "dof");
    }
    if state_str(state, "viewpoint") == "from above" && state_str(state, "eye_gaze") == "looking up"
    {
        state_set(state, "eye_gaze", "looking at viewer");
        cleared.push("eye_gaze(改注视镜头)".to_string());
    }
    if state_str(state, "viewpoint") == "from below"
        && state_str(state, "eye_gaze") == "looking down"
    {
        state_set(state, "eye_gaze", "looking at viewer");
        cleared.push("eye_gaze(改注视镜头)".to_string());
    }
    protected = state_str_list(state, "_preset_fields")
        .into_iter()
        .collect();
    protected.extend(forced_keys.iter().cloned());
    let field_keys: Vec<String> = state
        .keys()
        .filter(|k| !k.starts_with('_'))
        .cloned()
        .collect();
    for field_key in field_keys {
        let value = state_str(state, &field_key);
        if value.is_empty() || !bans_for(data, state, &field_key).contains(&value) {
            continue;
        }
        if !protected.contains(&field_key) {
            let mut rival: Option<String> = None;
            if !tuned_keys.is_empty() {
                rival = conflict_source(data, state, &field_key);
            }
            if let Some(rival) = rival {
                if tuned_keys.contains(&rival)
                    && !protected.contains(&rival)
                    && weight_map.get(&rival).copied().unwrap_or(1.0)
                        < weight_map.get(&field_key).copied().unwrap_or(1.0)
                {
                    state_set(state, &rival, "");
                    cleared.push(format!(
                        "{rival}（让位给权重更高的 {field_key} {} > {}）",
                        weight_map.get(&field_key).copied().unwrap_or(1.0),
                        weight_map.get(&rival).copied().unwrap_or(1.0)
                    ));
                    continue;
                }
            }
            clear_field(state, &mut cleared, &field_key);
            continue;
        }
        let mut moved = false;
        for candidate in ["place", "prop", "weather", "emotion", "n_act", "n_theme"] {
            if candidate == field_key
                || protected.contains(candidate)
                || !state_truthy(state, candidate)
            {
                continue;
            }
            let saved = state.get(candidate).cloned();
            state_set(state, candidate, "");
            if !bans_for(data, state, &field_key).contains(&value) {
                cleared.push(format!("{candidate}（让位给场景固定值 {field_key}）"));
                moved = true;
                break;
            }
            if let Some(saved) = saved {
                state.insert(candidate.to_string(), saved);
            }
        }
        if !moved {
            cleared.push(format!("{field_key}（场景固定值，冲突时保留）"));
        }
    }
    cleared
}
