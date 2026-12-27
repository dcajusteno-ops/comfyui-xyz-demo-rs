//! 干爽过滤（`skinMoisture.ts`）。

use std::collections::HashSet;

pub const SKIN_MOISTURE_GROUPS: [(&str, &str, &[&str]); 5] = [
    (
        "skin",
        "皮肤",
        &[
            "glistening skin",
            "damp skin",
            "wet skin",
            "oily skin",
            "raindrops on face",
        ],
    ),
    (
        "weather",
        "天气与水",
        &[
            "rain",
            "puddle",
            "water drop",
            "steam",
            "splashing water",
            "wet floor",
            "water surface",
        ],
    ),
    ("hair", "头发", &["wet hair", "damp hair"]),
    (
        "cloth",
        "衣物与体液",
        &["wet clothes", "wet cotton", "wet t-shirt", "sweat"],
    ),
    ("light", "光效", &["caustics"]),
];

pub const SKIN_MOISTURE_ZH: [(&str, &str); 19] = [
    ("glistening skin", "湿润光泽肌"),
    ("damp skin", "潮湿皮肤"),
    ("wet skin", "湿皮"),
    ("oily skin", "油皮"),
    ("raindrops on face", "脸上雨滴"),
    ("rain", "雨天"),
    ("puddle", "水洼"),
    ("water drop", "水珠"),
    ("steam", "蒸汽氤氲"),
    ("splashing water", "溅水"),
    ("wet floor", "湿地面"),
    ("water surface", "水面"),
    ("wet hair", "湿发"),
    ("damp hair", "潮湿头发"),
    ("wet clothes", "湿透衣物"),
    ("wet cotton", "湿棉布"),
    ("wet t-shirt", "湿T恤"),
    ("sweat", "香汗淋漓"),
    ("caustics", "水面焦散"),
];

pub const SKIN_TEAR_MARKERS: [&str; 7] = [
    "tears",
    "crying",
    "tear streak",
    "damp cheek",
    "glistening eyes",
    "watery eyes",
    "catchlight",
];

pub const SKIN_TEAR_KEEP: [&str; 1] = ["glistening skin"];

pub fn skin_moisture_all_tags() -> HashSet<String> {
    let mut out: HashSet<String> = HashSet::new();
    for (_, _, tags) in SKIN_MOISTURE_GROUPS {
        for tag in tags {
            out.insert((*tag).to_string());
        }
    }
    out
}

pub fn skin_moisture_items(gid: &str) -> Vec<(String, String)> {
    let Some((_, _, tags)) = SKIN_MOISTURE_GROUPS.iter().find(|(id, _, _)| *id == gid) else {
        return Vec::new();
    };
    tags.iter()
        .map(|tag| {
            let zh = SKIN_MOISTURE_ZH
                .iter()
                .find(|(k, _)| k == tag)
                .map(|(_, v)| (*v).to_string())
                .unwrap_or_else(|| (*tag).to_string());
            ((*tag).to_string(), zh)
        })
        .collect()
}

pub fn skin_moisture_group_options() -> Vec<(String, String, Vec<String>)> {
    SKIN_MOISTURE_GROUPS
        .iter()
        .map(|(id, zh, tags)| {
            (
                (*id).to_string(),
                (*zh).to_string(),
                tags.iter().map(|t| (*t).to_string()).collect(),
            )
        })
        .collect()
}

/// 反向：把「要剔除的 tag 集合」写回 `onlyTags`（`none` / `all` / 逗号串）。
pub fn skin_moisture_only_tags_from_set(active: &HashSet<String>) -> String {
    let all = skin_moisture_all_tags();
    let mut set: HashSet<String> = HashSet::new();
    for raw in active {
        let tag = raw.trim().to_lowercase();
        if all.contains(&tag) {
            set.insert(tag);
        }
    }
    if set.is_empty() {
        return "none".to_string();
    }
    if set.len() == all.len() {
        return "all".to_string();
    }
    let mut out: Vec<String> = Vec::new();
    for (_, _, tags) in SKIN_MOISTURE_GROUPS {
        for tag in tags {
            if set.contains(*tag) {
                out.push((*tag).to_string());
            }
        }
    }
    out.join(",")
}

pub fn skin_moisture_ban_set(groups: Option<&str>, only_tags: Option<&str>) -> HashSet<String> {
    let all = skin_moisture_all_tags();
    let raw = only_tags.unwrap_or("").trim().to_lowercase();
    if raw == "all" {
        return all;
    }
    if raw == "none" {
        return HashSet::new();
    }
    if !raw.is_empty() {
        return raw
            .split(',')
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty() && all.contains(s))
            .collect();
    }
    let mut ids: HashSet<String> = groups
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if ids.is_empty() || ids.contains("all") {
        ids = SKIN_MOISTURE_GROUPS
            .iter()
            .map(|(id, _, _)| (*id).to_string())
            .collect();
    }
    let mut ban: HashSet<String> = HashSet::new();
    for id in ids {
        if let Some((_, _, tags)) = SKIN_MOISTURE_GROUPS.iter().find(|(gid, _, _)| *gid == id) {
            for tag in *tags {
                ban.insert(tag.trim().to_lowercase());
            }
        }
    }
    ban
}

pub fn strip_skin_moisture(
    tags: &[String],
    groups: Option<&str>,
    only_tags: Option<&str>,
) -> (Vec<String>, Vec<String>) {
    let ban = skin_moisture_ban_set(groups, only_tags);
    if ban.is_empty() {
        return (tags.to_vec(), Vec::new());
    }
    let has_tears = tags
        .iter()
        .any(|tag| SKIN_TEAR_MARKERS.contains(&tag.trim().to_lowercase().as_str()));
    let mut out: Vec<String> = Vec::new();
    let mut removed: Vec<String> = Vec::new();
    for tag in tags {
        let key = tag.trim().to_lowercase();
        if ban.contains(&key) && !(has_tears && SKIN_TEAR_KEEP.contains(&key.as_str())) {
            removed.push(tag.clone());
            continue;
        }
        out.push(tag.clone());
    }
    (out, removed)
}
