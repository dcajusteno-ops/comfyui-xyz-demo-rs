//! 姿势档位内容包（`posePack.ts`）。

use std::collections::{BTreeMap, HashSet};

use super::characters::blocked_by_weight;
use super::levels::option_level;
use super::rng::WardrobeRandom;
use super::weights::WardrobeWeights;
use super::{state_add_dynamic, state_forced_keys, state_set, state_str, StateMap, WardrobeData};

pub const POSE_TRI_REAR: &str = "both of them are inside the frame, the man stands behind her, his body against her back, only his hips and forearms show, she fills most of the frame, faceless male";

pub const POSE_ACT_MAP: [(&str, &str); 8] = [
    ("standing", "standing sex"),
    ("standing on one leg", "standing sex"),
    ("standing split", "standing sex"),
    ("contrapposto", "standing sex"),
    ("against wall", "standing sex"),
    ("all fours", "doggystyle"),
    ("on stomach", "prone bone"),
    ("on side", "sex from behind"),
];

pub fn act_framing(act: &str) -> &'static str {
    match act {
        "standing sex" | "sex from behind" | "doggystyle" | "prone bone" => POSE_TRI_REAR,
        _ => POSE_TRI_REAR,
    }
}

pub const POSE_THEMES_L3: [&str; 3] = ["vibrator", "dildo", "butt plug"];
pub const POSE_THEMES_L4: [&str; 2] = ["nipple clamps", "sex toys"];
pub const POSE_FABRIC_L4: [&str; 3] = ["black silk", "corset", "latex"];

pub const POSE_PACK_NL: [&str; 10] = [
    "the thin fabric over her chest has gone see through and her nipples show through it.",
    "he takes her without changing her pose and her breath catches in her throat.",
    "the toy rests against her thigh without changing her pose.",
    "the last of her clothes is gone and he takes her without changing her pose.",
    "the last of her clothes is gone and the toy stays against her thigh.",
    "the lace is pulled aside and he keeps the collar in his fist.",
    "the lace is pulled aside and the collar sits tight around her throat.",
    "her clothes are shoved aside and he takes her without changing her pose.",
    "her clothes are shoved aside and the toy stays against her thigh.",
    "her back arches a little and her breathing gets shallow.",
];

#[derive(Debug, Clone, Default)]
pub struct PoseLevelPlan {
    pub tags: BTreeMap<String, String>,
    pub extra: String,
    pub nl: String,
    pub alt: String,
    pub duo: bool,
}

fn pose_pick(rng: Option<&mut WardrobeRandom>, seq: &[&str]) -> String {
    match rng {
        None => seq[0].to_string(),
        Some(rng) => {
            let idx = ((rng.random() * seq.len() as f64).trunc() as usize).min(seq.len() - 1);
            seq[idx].to_string()
        }
    }
}

pub fn pose_level_plan(
    lv: i64,
    pose_base: &str,
    mut rng: Option<&mut WardrobeRandom>,
) -> PoseLevelPlan {
    let key = pose_base.trim().to_lowercase();
    let act = POSE_ACT_MAP
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| (*v).to_string());
    if lv <= 1 {
        return PoseLevelPlan {
            tags: BTreeMap::from([("pose_risque".to_string(), "arched back".to_string())]),
            extra: String::new(),
            nl: POSE_PACK_NL[9].to_string(),
            alt: String::new(),
            duo: false,
        };
    }
    if lv == 2 {
        return PoseLevelPlan {
            tags: BTreeMap::from([
                ("n_fabric".to_string(), "lingerie".to_string()),
                ("n_state".to_string(), "see-through".to_string()),
            ]),
            extra: String::new(),
            nl: POSE_PACK_NL[0].to_string(),
            alt: String::new(),
            duo: false,
        };
    }
    if lv == 3 {
        let mut tags: BTreeMap<String, String> = BTreeMap::from([
            ("n_fabric".to_string(), "garter belt".to_string()),
            ("n_state".to_string(), "partially undressed".to_string()),
            (
                "n_theme".to_string(),
                pose_pick(rng.as_deref_mut(), &POSE_THEMES_L3),
            ),
            ("n_orgasm".to_string(), "aroused".to_string()),
        ]);
        if let Some(act) = act {
            tags.insert("n_act".to_string(), act.clone());
            return PoseLevelPlan {
                tags,
                extra: act_framing(&act).to_string(),
                nl: POSE_PACK_NL[1].to_string(),
                alt: String::new(),
                duo: true,
            };
        }
        return PoseLevelPlan {
            tags,
            extra: String::new(),
            nl: POSE_PACK_NL[2].to_string(),
            alt: String::new(),
            duo: false,
        };
    }
    let first_branch = match rng.as_deref_mut() {
        None => true,
        Some(r) => r.random() < 0.5,
    };
    if first_branch {
        let mut tags: BTreeMap<String, String> = BTreeMap::from([
            ("n_state".to_string(), "completely nude".to_string()),
            (
                "n_theme".to_string(),
                pose_pick(rng.as_deref_mut(), &POSE_THEMES_L4),
            ),
            ("n_orgasm".to_string(), "squirting".to_string()),
        ]);
        if let Some(act) = act {
            tags.insert("n_act".to_string(), act.clone());
            return PoseLevelPlan {
                tags,
                extra: act_framing(&act).to_string(),
                nl: POSE_PACK_NL[3].to_string(),
                alt: POSE_PACK_NL[7].to_string(),
                duo: true,
            };
        }
        return PoseLevelPlan {
            tags,
            extra: String::new(),
            nl: POSE_PACK_NL[4].to_string(),
            alt: POSE_PACK_NL[8].to_string(),
            duo: false,
        };
    }
    let mut tags: BTreeMap<String, String> = BTreeMap::from([
        ("n_state".to_string(), "partially undressed".to_string()),
        ("n_fabric".to_string(), pose_pick(rng, &POSE_FABRIC_L4)),
        ("n_theme".to_string(), "collar and leash".to_string()),
        ("n_orgasm".to_string(), "squirting".to_string()),
    ]);
    if let Some(act) = act {
        tags.insert("n_act".to_string(), act.clone());
        return PoseLevelPlan {
            tags,
            extra: act_framing(&act).to_string(),
            nl: POSE_PACK_NL[5].to_string(),
            alt: String::new(),
            duo: true,
        };
    }
    PoseLevelPlan {
        tags,
        extra: String::new(),
        nl: POSE_PACK_NL[6].to_string(),
        alt: String::new(),
        duo: false,
    }
}

fn field_ok_under(data: &WardrobeData, field_key: &str, en: &str, lv: i64) -> bool {
    if field_key == "n_canon" {
        return true;
    }
    option_level(data, field_key, en) <= lv
}

#[allow(clippy::too_many_arguments)]
pub fn pose_level_pack(
    data: &WardrobeData,
    state: &mut StateMap,
    lv: i64,
    weights: &WardrobeWeights,
    locks: &HashSet<String>,
    dropped: &HashSet<String>,
    preset_id: &str,
    rng: Option<&mut WardrobeRandom>,
) -> Option<Vec<String>> {
    let scene = data.scene(preset_id)?;
    if scene.group != "pose" {
        return None;
    }
    if scene.level >= lv {
        return None;
    }
    let pose_base = scene.tags.get("pose_base").cloned().unwrap_or_default();
    let plan = pose_level_plan(lv, &pose_base, rng);
    let forced_keys = state_forced_keys(state);
    let scene_keys: HashSet<String> = scene.tags.keys().cloned().collect();
    let mut wrote: Vec<String> = Vec::new();
    for (key, value) in &plan.tags {
        if scene_keys.contains(key) {
            continue;
        }
        if locks.contains(key) || dropped.contains(key) || forced_keys.contains(key) {
            continue;
        }
        if blocked_by_weight(data, weights, key) {
            continue;
        }
        if !field_ok_under(data, key, value, lv) {
            continue;
        }
        state_set(state, key, value);
        wrote.push(key.clone());
    }
    if wrote.is_empty() {
        return None;
    }
    if plan.duo
        && !scene_keys.contains("count")
        && !locks.contains("count")
        && !forced_keys.contains("count")
        && !blocked_by_weight(data, weights, "count")
    {
        state_set(state, "count", "1girl, 1boy, hetero");
        wrote.push("count".to_string());
    }
    if lv >= 2 {
        let mut cleared: Vec<String> = Vec::new();
        for key in [
            "outfit",
            "top",
            "bottom",
            "cloth_color",
            "cloth_mat",
            "cloth_state_sfw",
            "cloth_nsfw",
        ] {
            if scene_keys.contains(key) || locks.contains(key) || forced_keys.contains(key) {
                continue;
            }
            if !state_str(state, key).trim().is_empty() {
                state_set(state, key, "");
                cleared.push(key.to_string());
            }
        }
        if !cleared.is_empty() {
            wrote.push(format!("闭麦·{}", cleared.join("/")));
        }
    }
    if !plan.extra.is_empty() {
        let base = state_str(state, "n_extra");
        let base = base.trim_matches(',');
        let next = if base.is_empty() {
            plan.extra.clone()
        } else {
            format!("{base}, {}", plan.extra)
        };
        state_set(state, "n_extra", next.trim_matches(','));
    }
    let mut nl = plan.nl.clone();
    if !wrote.iter().any(|w| w == "n_state") && !plan.alt.is_empty() {
        nl = plan.alt.clone();
    }
    if !nl.is_empty() {
        let base = state_str(state, "_scene_nl").trim().to_string();
        let full = if base.is_empty() {
            nl.clone()
        } else {
            format!("{base} {nl}")
        };
        state_set(state, "_scene_nl", &full);
        state_add_dynamic(state, &full);
        state.insert(
            "_pose_nl_pack".to_string(),
            serde_json::json!({ "base": base, "nl": nl, "alt": plan.alt }),
        );
    }
    Some(vec![format!(
        "姿势档位适配：L{lv} 内容包补 {}{}",
        wrote.join("、"),
        if !nl.is_empty() {
            "（含文案追加）"
        } else {
            ""
        }
    )])
}

pub fn pose_nl_resync(state: &mut StateMap) -> Option<String> {
    let rec = state.get("_pose_nl_pack")?.as_object()?.clone();
    let cur = rec
        .get("nl")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let alt = rec
        .get("alt")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if cur.is_empty() || alt.is_empty() || cur == alt {
        return None;
    }
    if !state_str(state, "n_state").is_empty() {
        return None;
    }
    let base = rec
        .get("base")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    let full = if base.is_empty() {
        alt.clone()
    } else {
        format!("{base} {alt}")
    };
    state_set(state, "_scene_nl", &full);
    state_add_dynamic(state, &full);
    let mut next = rec;
    next.insert("nl".to_string(), serde_json::Value::String(alt));
    state.insert("_pose_nl_pack".to_string(), serde_json::Value::Object(next));
    Some("姿势档位适配：n_state 让位给服装库，追加句改为「衣物推到一边」版本".to_string())
}
