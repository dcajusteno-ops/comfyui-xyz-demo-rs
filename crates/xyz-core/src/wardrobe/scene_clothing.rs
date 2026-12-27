//! 场景服装主体判定（`sceneClothing.ts`）。

use super::{state_add_dynamic, state_set, state_str, StateMap, WardrobeData};

pub const NUDE_STATES: [&str; 4] = [
    "completely nude",
    "topless",
    "bottomless",
    "nude with accessories only",
];

pub const CLOTHING_WORDS: [&str; 58] = [
    "dress",
    "skirt",
    "shirt",
    "blouse",
    "jacket",
    "coat",
    "cape",
    "cloak",
    "kimono",
    "yukata",
    "hanfu",
    "qipao",
    "china dress",
    "swimsuit",
    "bikini",
    "uniform",
    "towel",
    "veil",
    "apron",
    "leotard",
    "bodysuit",
    "lingerie",
    "pantyhose",
    "thighhighs",
    "stockings",
    "socks",
    "boots",
    "heels",
    "shoes",
    "sneakers",
    "sandals",
    "sarong",
    "robe",
    "gown",
    "clothes",
    "clothing",
    "outfit",
    "attire",
    "undress",
    "stripped",
    "half off",
    "sweater",
    "cardigan",
    "hoodie",
    "jersey",
    "tracksuit",
    "pajamas",
    "nightgown",
    "shorts",
    "pants",
    "jeans",
    "gloves",
    "scarf",
    "necktie",
    "armor",
    "corset",
    "negligee",
    "babydoll",
];

pub const GARMENT_SUBJECT_SCENES: [&str; 17] = [
    "sc_changing_room",
    "sc_changing_room_peek",
    "sc_fitting_room",
    "sc_n2_fitting_undressing",
    "sc_sock_change_legup",
    "sc_msb_clothed",
    "sc_ccc_clothed_sex",
    "sc_msb_office_night",
    "sc_rain_wetshirt",
    "sc_kitchen_apron",
    "sc_balcony_laundry",
    "sc_nurse_rounds",
    "sc_bedroom_sleepshirt",
    "sc_ccc_footjob",
    "sc_sock_hallway_nopanty",
    "sc_pose_skirt_lift_disdain",
    "sc_pose_sole_stomp_disdain",
];

pub fn state_is_nude(state: &StateMap) -> bool {
    let value = state_str(state, "n_state").trim().to_lowercase();
    NUDE_STATES.contains(&value.as_str())
}

pub fn scene_clothing_is_subject(data: &WardrobeData, preset_id: &str) -> bool {
    let sid = preset_id.trim();
    if sid.is_empty() {
        return false;
    }
    if GARMENT_SUBJECT_SCENES.contains(&sid) {
        return true;
    }
    if sid.starts_with("sc_sock_") {
        return true;
    }
    data.scene(sid)
        .map(|s| s.group.trim() == "near")
        .unwrap_or(false)
}

pub fn mentions_clothing(text: &str) -> bool {
    let t = format!(" {} ", text.to_lowercase());
    for word in CLOTHING_WORDS {
        if t.contains(&format!(" {word}")) || t.contains(&format!("({word}")) {
            return true;
        }
    }
    false
}

fn split_sentences(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        cur.push(ch);
        if (ch == '.' || ch == '!' || ch == '?')
            && i + 1 < chars.len()
            && chars[i + 1].is_whitespace()
        {
            let part = cur.trim().to_string();
            if !part.is_empty() {
                out.push(part);
            }
            cur.clear();
            while i + 1 < chars.len() && chars[i + 1].is_whitespace() {
                i += 1;
            }
        }
        i += 1;
    }
    let part = cur.trim().to_string();
    if !part.is_empty() {
        out.push(part);
    }
    out
}

pub fn strip_scene_clothing(state: &mut StateMap) -> Vec<String> {
    let mut removed: Vec<String> = Vec::new();
    let extra = state_str(state, "n_extra");
    if !extra.is_empty() {
        let items: Vec<String> = extra
            .split(',')
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect();
        let keep: Vec<String> = items
            .iter()
            .filter(|t| !mentions_clothing(t))
            .cloned()
            .collect();
        let drop: Vec<String> = items
            .iter()
            .filter(|t| mentions_clothing(t))
            .cloned()
            .collect();
        if !drop.is_empty() {
            state_set(state, "n_extra", &keep.join(", "));
            removed.extend(drop);
        }
    }
    let nl = state_str(state, "_scene_nl").trim().to_string();
    if !nl.is_empty() && mentions_clothing(&nl) {
        let parts = split_sentences(&nl);
        let keep: Vec<String> = parts
            .iter()
            .filter(|p| !mentions_clothing(p))
            .cloned()
            .collect();
        if keep.len() != parts.len() {
            let next = keep.join(" ").trim().to_string();
            state_set(state, "_scene_nl", &next);
            removed.push(if next.is_empty() {
                "场景整句".to_string()
            } else {
                "场景句".to_string()
            });
            if !next.is_empty() {
                state_add_dynamic(state, &next);
            }
        }
    }
    removed
}
