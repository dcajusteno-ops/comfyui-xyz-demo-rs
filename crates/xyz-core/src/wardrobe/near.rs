//! 特写收紧取景（`near.ts`）。

use std::collections::{BTreeMap, HashSet};

use super::weights::{WardrobeWeights, WEIGHT_MAX};
use super::{Scene, WardrobeData};

pub const NEAR_LOCAL_SECTIONS: [&str; 4] = ["hair", "face", "body", "makeup"];

pub fn near_visible(part: &str) -> Option<&'static [&'static str]> {
    Some(match part {
        "面部" => &[
            "hair_len",
            "hair_color",
            "hair_curl",
            "hair_tie",
            "hair_bangs",
            "hair_fx",
            "hair_acc",
            "eyes_color",
            "emotion",
            "eye_gaze",
            "mouth",
            "skin",
            "skin_detail",
            "makeup",
            "accessory",
            "shot_size",
            "viewpoint",
            "dof",
            "place",
            "weather",
            "prop",
            "light_fx",
            "texture_fx",
        ],
        "眼与唇" => &[
            "hair_bangs",
            "hair_fx",
            "eyes_color",
            "emotion",
            "eye_gaze",
            "mouth",
            "skin",
            "makeup",
            "shot_size",
            "dof",
            "place",
            "light_fx",
            "texture_fx",
        ],
        "上半身与胸" => &[
            "hair_len",
            "hair_color",
            "hair_curl",
            "hair_tie",
            "hair_bangs",
            "hair_fx",
            "hair_acc",
            "eyes_color",
            "emotion",
            "eye_gaze",
            "mouth",
            "figure",
            "skin",
            "skin_detail",
            "makeup",
            "outfit",
            "cloth_color",
            "cloth_mat",
            "cloth_state_sfw",
            "top",
            "accessory",
            "arms_hands",
            "pose_base",
            "shot_size",
            "viewpoint",
            "dof",
            "place",
            "prop",
            "weather",
            "comp",
            "light_fx",
            "texture_fx",
        ],
        "手部" => &[
            "skin",
            "arms_hands",
            "pose_base",
            "shot_size",
            "viewpoint",
            "place",
            "prop",
            "weather",
            "light_fx",
        ],
        "手部·有脸" => &[
            "hair_len",
            "hair_color",
            "hair_curl",
            "hair_tie",
            "hair_bangs",
            "hair_fx",
            "hair_acc",
            "eyes_color",
            "emotion",
            "eye_gaze",
            "mouth",
            "skin",
            "skin_detail",
            "makeup",
            "accessory",
            "arms_hands",
            "pose_base",
            "shot_size",
            "viewpoint",
            "dof",
            "place",
            "prop",
            "weather",
            "light_fx",
        ],
        "🔞 成人向" => &[
            "skin",
            "skin_detail",
            "figure",
            "pose_base",
            "shot_size",
            "viewpoint",
            "place",
            "prop",
            "weather",
            "light_fx",
        ],
        "🔞 成人向·有脸" => &[
            "hair_len",
            "hair_color",
            "hair_curl",
            "hair_tie",
            "hair_bangs",
            "hair_fx",
            "hair_acc",
            "eyes_color",
            "emotion",
            "eye_gaze",
            "mouth",
            "skin",
            "skin_detail",
            "makeup",
            "accessory",
            "figure",
            "pose_base",
            "shot_size",
            "viewpoint",
            "place",
            "prop",
            "weather",
            "light_fx",
        ],
        "腿部" | "脚部" | "臀部" => &[
            "skin",
            "cloth_color",
            "sock_color",
            "socks",
            "shoes",
            "pose_base",
            "shot_size",
            "viewpoint",
            "place",
            "prop",
            "weather",
            "light_fx",
        ],
        _ => return None,
    })
}

fn near_drop_sections(part: &str) -> Vec<String> {
    match part {
        "面部" | "眼与唇" => vec!["body".to_string(), "makeup".to_string()],
        "上半身与胸" => Vec::new(),
        "手部" | "腿部" | "脚部" | "臀部" | "🔞 成人向" => {
            NEAR_LOCAL_SECTIONS.iter().map(|s| s.to_string()).collect()
        }
        _ => Vec::new(),
    }
}

fn near_drop_role(part: &str) -> bool {
    matches!(part, "手部" | "腿部" | "脚部" | "臀部" | "🔞 成人向")
}

#[derive(Debug, Clone)]
pub struct NearSlimProfile {
    pub part: String,
    pub sections: Vec<String>,
    pub fields: Vec<String>,
    pub drop_role: bool,
    pub role_ok: bool,
}

pub fn all_field_keys(data: &WardrobeData) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for section in &data.pools.sections {
        for field in &section.fields {
            if !field.key.is_empty() && !out.contains(&field.key) {
                out.push(field.key.clone());
            }
        }
    }
    out
}

pub fn near_part_of(scene: Option<&Scene>) -> String {
    scene
        .map(|s| s.theme.trim().to_string())
        .unwrap_or_default()
}

pub fn near_slim_fields(data: &WardrobeData, scene: Option<&Scene>, vis_key: &str) -> Vec<String> {
    let key = if vis_key.is_empty() {
        near_part_of(scene)
    } else {
        vis_key.to_string()
    };
    let mut keep: HashSet<String> = near_visible(&key)
        .map(|list| list.iter().map(|s| s.to_string()).collect())
        .unwrap_or_default();
    if let Some(scene) = scene {
        for field in scene.tags.keys() {
            keep.insert(field.clone());
        }
    }
    for field in ["n_canon", "n_extra", "count", "role"] {
        keep.insert(field.to_string());
    }
    if let Some(scene) = scene {
        for field in &scene.drop_fields {
            keep.remove(field);
        }
        for field in scene.random_fields.keys() {
            keep.insert(field.clone());
        }
    }
    all_field_keys(data)
        .into_iter()
        .filter(|field| !keep.contains(field))
        .collect()
}

pub fn near_slim_profile(data: &WardrobeData, scene: Option<&Scene>) -> Option<NearSlimProfile> {
    let scene = scene?;
    let part = near_part_of(Some(scene));
    near_visible(&part)?;
    if scene.role_ok {
        let face_key = format!("{part}·有脸");
        let key = if near_visible(&face_key).is_some() {
            face_key
        } else {
            "🔞 成人向·有脸".to_string()
        };
        return Some(NearSlimProfile {
            part,
            sections: vec!["body".to_string(), "makeup".to_string()],
            fields: near_slim_fields(data, Some(scene), &key),
            drop_role: false,
            role_ok: true,
        });
    }
    Some(NearSlimProfile {
        part: part.clone(),
        sections: near_drop_sections(&part),
        fields: near_slim_fields(data, Some(scene), ""),
        drop_role: near_drop_role(&part),
        role_ok: false,
    })
}

pub fn near_count_bag(data: &WardrobeData, count_lock: &str) -> BTreeMap<String, f64> {
    let want = if count_lock.trim().is_empty() {
        "1girl, solo".to_string()
    } else {
        count_lock.trim().to_string()
    };
    let mut bag: BTreeMap<String, f64> = BTreeMap::new();
    if let Some(field) = data.field("count") {
        for (_, en) in &field.opts {
            bag.insert(en.clone(), if *en == want { WEIGHT_MAX } else { 0.0 });
        }
    }
    bag
}

pub fn slim_weights_for_near(
    data: &WardrobeData,
    weights: &WardrobeWeights,
    scene: Option<&Scene>,
) -> WardrobeWeights {
    let Some(profile) = near_slim_profile(data, scene) else {
        return weights.clone();
    };
    let mut next = weights.clone();
    for key in &profile.sections {
        next.sections.insert(key.clone(), 0.0);
    }
    for key in &profile.fields {
        next.fields.insert(key.clone(), 0.0);
    }
    let count_lock = scene.map(|s| s.count_lock.clone()).unwrap_or_default();
    next.options
        .insert("count".to_string(), near_count_bag(data, &count_lock));
    next
}
