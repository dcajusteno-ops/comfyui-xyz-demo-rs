//! 服装风格（`outfitStyle.ts`）：锚点 / 风格偏置 / 风格禁项 / 颜色合成。

use std::collections::HashSet;

use super::{state_set, state_str, RoleOption, StateMap, StyleInfo, WardrobeData};

fn constant(data: &WardrobeData, key: &str, fallback: f64) -> f64 {
    data.outfit_style
        .constants
        .get(key)
        .copied()
        .unwrap_or(fallback)
}

pub fn style_choices(data: &WardrobeData) -> &[String] {
    &data.outfit_style.style_choices
}

pub fn styles(data: &WardrobeData) -> &[StyleInfo] {
    &data.outfit_style.styles
}

pub fn styles_of(data: &WardrobeData, field_key: &str, en: &str) -> HashSet<String> {
    data.outfit_style
        .style_of
        .get(field_key)
        .and_then(|table| table.get(en.trim().to_lowercase().as_str()))
        .map(|raw| raw.split_whitespace().map(|s| s.to_string()).collect())
        .unwrap_or_default()
}

pub fn resolve_choice(data: &WardrobeData, choice: &str) -> String {
    let c = choice.trim();
    if c.is_empty() || c == "不限" || c == "随机" {
        return if c == "不限" {
            String::new()
        } else {
            "auto".to_string()
        };
    }
    data.outfit_style
        .styles
        .iter()
        .find(|row| row.zh == c)
        .map(|row| row.key.clone())
        .unwrap_or_else(|| "auto".to_string())
}

fn anchor_label(key: &str) -> &'static str {
    match key {
        "outfit" => "整套服装",
        "top" => "上装",
        "bottom" => "下装",
        _ => "",
    }
}

pub fn anchor_of(data: &WardrobeData, state: &StateMap, choice: &str) -> (String, String) {
    let picked = resolve_choice(data, choice);
    if !picked.is_empty() && picked != "auto" {
        return (picked, "控件指定".to_string());
    }
    if picked.is_empty() {
        return (String::new(), String::new());
    }
    let place = state_str(state, "place").trim().to_lowercase();
    if let Some(place_style) = data.outfit_style.place_style.get(&place) {
        return (place_style.clone(), "场景".to_string());
    }
    for key in ["outfit", "top", "bottom"] {
        let found = styles_of(data, key, &state_str(state, key));
        if !found.is_empty() {
            let mut list: Vec<String> = found.into_iter().collect();
            list.sort();
            return (list[0].clone(), anchor_label(key).to_string());
        }
    }
    (String::new(), String::new())
}

pub fn swim_outfits(data: &WardrobeData) -> HashSet<String> {
    let mut out: HashSet<String> = HashSet::new();
    if let Some(table) = data.outfit_style.style_of.get("outfit") {
        for (en, raw) in table {
            if raw.split_whitespace().any(|s| s == "swim") {
                out.insert(en.clone());
            }
        }
    }
    out
}

pub fn style_bans(
    data: &WardrobeData,
    state: &StateMap,
    field_key: &str,
    choice: &str,
) -> HashSet<String> {
    let mut out: HashSet<String> = HashSet::new();
    let (anchor, _) = anchor_of(data, state, choice);
    if anchor.is_empty() {
        return out;
    }
    for row in &data.outfit_style.style_bans {
        if row.style == anchor && row.field == field_key {
            out.extend(row.tags.iter().cloned());
        }
    }
    if field_key == "outfit" && anchor != "swim" {
        out.extend(swim_outfits(data));
    }
    let outfit = state_str(state, "outfit").trim().to_lowercase();
    if !outfit.is_empty() {
        for row in &data.outfit_style.anchor_bans {
            if row.anchor == outfit && row.field == field_key {
                out.extend(row.tags.iter().cloned());
            }
        }
    }
    out
}

pub fn allowed_outfit(data: &WardrobeData, pool: Vec<RoleOption>, choice: &str) -> Vec<RoleOption> {
    let picked = resolve_choice(data, choice);
    if picked.is_empty() || picked == "auto" {
        return pool;
    }
    let same: Vec<RoleOption> = pool
        .iter()
        .filter(|item| styles_of(data, "outfit", &item.1).contains(&picked))
        .cloned()
        .collect();
    if !same.is_empty() {
        return same;
    }
    let neutral: Vec<RoleOption> = pool
        .iter()
        .filter(|item| styles_of(data, "outfit", &item.1).is_empty())
        .cloned()
        .collect();
    if !neutral.is_empty() {
        return neutral;
    }
    pool
}

pub fn layer_bias(data: &WardrobeData, state: &StateMap, field_key: &str, choice: &str) -> f64 {
    if field_key != "top" && field_key != "bottom" {
        return 1.0;
    }
    if resolve_choice(data, choice).is_empty() {
        return 1.0;
    }
    let outfit = state_str(state, "outfit").trim().to_lowercase();
    if !outfit.is_empty() && !data.outfit_style.outfit_partial.contains(&outfit) {
        return constant(data, "layerSuppress", 0.06);
    }
    1.0
}

pub fn outfit_prefer(data: &WardrobeData, anchor: &str, en: &str) -> f64 {
    let key = en.trim().to_lowercase();
    data.outfit_style
        .style_outfit_prefer
        .iter()
        .find(|row| row.a == anchor && row.b == key)
        .map(|row| row.factor)
        .unwrap_or(1.0)
}

pub fn style_bias(
    data: &WardrobeData,
    state: &StateMap,
    field_key: &str,
    en: &str,
    choice: &str,
) -> f64 {
    let layer = layer_bias(data, state, field_key, choice);
    let (anchor, _) = anchor_of(data, state, choice);
    if anchor.is_empty() {
        return layer;
    }
    let found = styles_of(data, field_key, en);
    if found.is_empty() {
        return layer;
    }
    if found.contains(&anchor) {
        let mut base = layer * constant(data, "sameStyleBoost", 2.2);
        if field_key == "outfit" {
            base *= outfit_prefer(data, &anchor, en);
        }
        return base;
    }
    let mut best = 0.0f64;
    for style in &found {
        let direct = data
            .outfit_style
            .style_compat
            .iter()
            .find(|row| row.a == anchor && row.b == *style)
            .map(|row| row.factor);
        let factor = direct.or_else(|| {
            data.outfit_style
                .style_compat
                .iter()
                .find(|row| row.a == *style && row.b == anchor)
                .map(|row| row.factor)
        });
        best = best.max(factor.unwrap_or_else(|| constant(data, "farStyleFactor", 0.35)));
    }
    layer * best
}

pub fn field_option_bias(data: &WardrobeData, field_key: &str, choice: &str, en: &str) -> f64 {
    let picked = resolve_choice(data, choice);
    if picked.is_empty() || picked == "auto" {
        return 1.0;
    }
    let key = en.trim().to_lowercase();
    let mut boost = constant(data, "styleMakeupBoost", 6.0);
    let mut far = constant(data, "styleMakeupFar", 0.02);
    let want: Vec<String>;
    if field_key == "makeup" {
        let Some(table) = data.outfit_style.style_makeup.get(&picked) else {
            return 1.0;
        };
        if let Some(obj) = table.as_object() {
            return obj
                .get(&key)
                .and_then(|v| v.as_f64())
                .unwrap_or_else(|| constant(data, "styleMakeupFar", 0.02));
        }
        want = table
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
    } else if ["place", "light_fx", "weather"].contains(&field_key) {
        let Some(table) = data
            .outfit_style
            .style_scene_bias
            .get(field_key)
            .and_then(|sub| sub.get(&picked))
        else {
            return 1.0;
        };
        return if table.iter().any(|t| t == &key) {
            constant(data, "styleSceneBoost", 4.0)
        } else {
            constant(data, "styleSceneFar", 0.06)
        };
    } else if field_key == "cloth_color" || field_key == "sock_color" {
        want = data
            .outfit_style
            .style_color
            .get(&picked)
            .cloned()
            .unwrap_or_default();
        boost = 8.0;
        far = 0.08;
    } else {
        return 1.0;
    }
    if want.is_empty() {
        return 1.0;
    }
    if want.iter().any(|t| t == &key) {
        boost
    } else {
        far
    }
}

pub fn combo_ok(data: &WardrobeData, color: &str, garment: &str) -> bool {
    let Some(row) = data
        .color_matrix
        .matrix
        .get(color.trim().to_lowercase().as_str())
    else {
        return false;
    };
    row.get(garment.trim().to_lowercase().as_str())
        .map(|cell| cell.ok)
        .unwrap_or(false)
}

pub fn has_color_tag(data: &WardrobeData, value: &str) -> bool {
    for raw in value.split(',') {
        let tag = raw.trim().to_lowercase();
        if tag.is_empty() {
            continue;
        }
        for color in &data.outfit_style.color_tags {
            if tag == *color || tag.starts_with(&format!("{color} ")) {
                return true;
            }
        }
    }
    false
}

fn apply_color(
    data: &WardrobeData,
    state: &mut StateMap,
    field_key: &str,
    targets: &[String],
    notes: &mut Vec<String>,
) {
    let color = state_str(state, field_key).trim().to_lowercase();
    if color.is_empty() {
        return;
    }
    state.remove(field_key);
    let color_zh = data
        .outfit_style
        .color_zh
        .get(&color)
        .cloned()
        .unwrap_or_else(|| color.clone());
    let mut target = String::new();
    let mut first = String::new();
    let mut why = String::new();
    for key in targets {
        let value = state_str(state, key).trim().to_string();
        if value.is_empty() {
            continue;
        }
        let head = value.split(',').next().unwrap_or("").trim().to_string();
        if has_color_tag(data, &head) {
            if why.is_empty() {
                why = format!("颜色「{color_zh}」跳过：{key} 已自带颜色（{head}）");
            }
            continue;
        }
        if !combo_ok(data, &color, &head) {
            if why.is_empty() {
                why = format!(
                    "颜色「{color_zh}」跳过：`{color} {head}` 不是有效组合 tag（矩阵未收录）"
                );
            }
            continue;
        }
        target = key.clone();
        first = head;
        break;
    }
    if target.is_empty() {
        notes.push(if !why.is_empty() {
            why
        } else {
            format!(
                "颜色「{color_zh}」无落点（{} 没有可着色的单品），已跳过",
                targets.join("/")
            )
        });
        return;
    }
    let mut parts: Vec<String> = state_str(state, &target)
        .split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return;
    }
    parts[0] = format!("{color} {first}");
    let joined = parts.join(", ");
    state_set(state, &target, &joined);
    notes.push(format!("颜色合成：{color_zh} → {joined}（{target}）"));
}

pub fn colorize(data: &WardrobeData, state: &mut StateMap) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    let sock_targets = data.outfit_style.sock_color_targets.clone();
    apply_color(data, state, "sock_color", &sock_targets, &mut notes);
    let body_targets = data.outfit_style.body_color_targets.clone();
    apply_color(data, state, "cloth_color", &body_targets, &mut notes);
    notes
}
