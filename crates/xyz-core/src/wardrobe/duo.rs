//! 多人「按人绑定」整句（`duo.ts`）。

use super::characters::{appearance_for, char_feat_for, role_output_name};
use super::outfit_library::{effective_outfit, LibraryPick, LibraryState};
use super::WardrobeData;

pub fn duo_name(data: &WardrobeData, trigger: &str) -> String {
    let name = {
        let out = role_output_name(data, trigger);
        if out.is_empty() {
            trigger.split(',').next().unwrap_or("").trim().to_string()
        } else {
            out
        }
    };
    let mut cleaned = String::new();
    let mut last_space = false;
    for ch in name.chars() {
        if ch == '_' || ch == ',' || ch == ';' || ch.is_whitespace() {
            if !last_space {
                cleaned.push(' ');
                last_space = true;
            }
        } else {
            cleaned.push(ch);
            last_space = false;
        }
    }
    cleaned.trim().to_string()
}

pub fn duo_join(parts: &[String], need: usize) -> String {
    if parts.len() < need.max(1) {
        return String::new();
    }
    let joined = format!("{}.", parts.join(". "));
    let mut out = String::new();
    let mut last_space = false;
    for ch in joined.chars() {
        if ch == ',' || ch == '\n' || ch == ';' {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(ch);
            last_space = ch.is_whitespace();
        }
    }
    out.trim().to_string()
}

pub fn duo_appearance_text(data: &WardrobeData, triggers: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for raw in triggers.iter().take(3) {
        let trigger = raw.trim();
        if trigger.is_empty() {
            continue;
        }
        let appearance = appearance_for(data, trigger);
        if appearance.is_empty() {
            continue;
        }
        let bits: Vec<String> = ["hair", "eyes"]
            .iter()
            .filter_map(|k| appearance.get(*k).map(|v| v.trim().to_string()))
            .filter(|v| !v.is_empty())
            .collect();
        if bits.is_empty() {
            continue;
        }
        parts.push(format!(
            "{} has {}",
            duo_name(data, trigger),
            bits.join(" and ")
        ));
    }
    duo_join(&parts, 2)
}

pub fn duo_outfit_text(
    data: &WardrobeData,
    lib: &LibraryState,
    triggers: &[String],
    lv: i64,
    scene_has_outfit: bool,
    pick: Option<&LibraryPick>,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    for raw in triggers.iter().take(3) {
        let trigger = raw.trim();
        if trigger.is_empty() {
            continue;
        }
        let (extras, _, _) = effective_outfit(data, lib, trigger, lv, scene_has_outfit, pick);
        let bits: Vec<String> = extras
            .iter()
            .take(5)
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect();
        if bits.is_empty() {
            continue;
        }
        parts.push(format!(
            "{} wears {}",
            duo_name(data, trigger),
            bits.join(" and ")
        ));
    }
    duo_join(&parts, 1)
}

pub fn duo_feat_text(
    data: &WardrobeData,
    lib: &LibraryState,
    triggers: &[String],
    seed: Option<i64>,
    lv: i64,
    scene_has_outfit: bool,
    pick: Option<&LibraryPick>,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    for raw in triggers.iter().take(3) {
        let trigger = raw.trim();
        if trigger.is_empty() {
            continue;
        }
        let (extras, _, _) = char_feat_for(data, trigger, seed);
        let outfit_tags: std::collections::HashSet<String> =
            effective_outfit(data, lib, trigger, lv, scene_has_outfit, pick)
                .0
                .iter()
                .map(|x| x.trim().to_lowercase())
                .collect();
        let bits: Vec<String> = extras
            .iter()
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty() && !outfit_tags.contains(&x.to_lowercase()))
            .take(6)
            .collect();
        if bits.is_empty() {
            continue;
        }
        parts.push(format!(
            "{} has {}",
            duo_name(data, trigger),
            bits.iter()
                .take(5)
                .cloned()
                .collect::<Vec<_>>()
                .join(" and ")
        ));
    }
    duo_join(&parts, 1)
}
