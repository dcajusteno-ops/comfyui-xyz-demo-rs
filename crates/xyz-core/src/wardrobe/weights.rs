//! 权重表（`weights.ts`）：段 / 字段 / 选项三级权重，范围 0..3，默认 1。

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::rng::{py_round, WardrobeRandom};
use super::{StateMap, WardrobeData};

pub const WEIGHT_MIN: f64 = 0.0;
pub const WEIGHT_MAX: f64 = 3.0;
pub const DEFAULT_WEIGHT: f64 = 1.0;
pub const DEFAULT_BASE_PROB: f64 = 0.65;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WardrobeWeights {
    pub sections: BTreeMap<String, f64>,
    pub fields: BTreeMap<String, f64>,
    pub options: BTreeMap<String, BTreeMap<String, f64>>,
}

pub fn empty_weights() -> WardrobeWeights {
    WardrobeWeights::default()
}

fn as_weight(value: &Value) -> Option<f64> {
    let n = match value {
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        Value::Number(num) => num.as_f64()?,
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return None;
            }
            trimmed.parse::<f64>().ok()?
        }
        _ => return None,
    };
    if n.is_nan() {
        return None;
    }
    Some(n.clamp(WEIGHT_MIN, WEIGHT_MAX))
}

pub fn parse_weights(raw: &Value) -> WardrobeWeights {
    let parsed: Value;
    let data: &Value = match raw {
        Value::String(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return empty_weights();
            }
            match serde_json::from_str::<Value>(trimmed) {
                Ok(v) => {
                    parsed = v;
                    &parsed
                }
                Err(_) => return empty_weights(),
            }
        }
        other => other,
    };
    let Some(source) = data.as_object() else {
        return empty_weights();
    };
    let mut out = empty_weights();
    for scope in ["sections", "fields"] {
        let Some(Value::Object(bag)) = source.get(scope) else {
            continue;
        };
        for (key, value) in bag {
            if let Some(weight) = as_weight(value) {
                if scope == "sections" {
                    out.sections.insert(key.clone(), weight);
                } else {
                    out.fields.insert(key.clone(), weight);
                }
            }
        }
    }
    if let Some(Value::Object(bag)) = source.get("options") {
        for (field, sub) in bag {
            let Value::Object(sub_map) = sub else {
                continue;
            };
            let mut clean: BTreeMap<String, f64> = BTreeMap::new();
            for (key, value) in sub_map {
                if let Some(weight) = as_weight(value) {
                    clean.insert(key.trim().to_lowercase(), weight);
                }
            }
            if !clean.is_empty() {
                out.options.insert(field.clone(), clean);
            }
        }
    }
    out
}

fn js_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e21 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

pub fn dump_weights(weights: &WardrobeWeights) -> String {
    let mut out = serde_json::Map::new();
    for (scope, bag) in [("sections", &weights.sections), ("fields", &weights.fields)] {
        let mut kept = serde_json::Map::new();
        for (key, value) in bag {
            if (value - DEFAULT_WEIGHT).abs() > 1e-9 {
                kept.insert(
                    key.clone(),
                    Value::Number(
                        serde_json::Number::from_f64(py_round(*value, 3))
                            .unwrap_or_else(|| serde_json::Number::from(0)),
                    ),
                );
            }
        }
        if !kept.is_empty() {
            out.insert(scope.to_string(), Value::Object(kept));
        }
    }
    let mut options = serde_json::Map::new();
    for (field, sub) in &weights.options {
        let mut bag = serde_json::Map::new();
        for (key, value) in sub {
            if (value - DEFAULT_WEIGHT).abs() > 1e-9 {
                bag.insert(
                    key.clone(),
                    Value::Number(
                        serde_json::Number::from_f64(py_round(*value, 3))
                            .unwrap_or_else(|| serde_json::Number::from(0)),
                    ),
                );
            }
        }
        if !bag.is_empty() {
            options.insert(field.clone(), Value::Object(bag));
        }
    }
    if !options.is_empty() {
        out.insert("options".to_string(), Value::Object(options));
    }
    if out.is_empty() {
        return String::new();
    }
    // JSON.stringify(out, null, 1)：数字用 JS 风格（整数不带 .0）
    let mut text = String::new();
    write_js_object(&out, 0, &mut text);
    text
}

fn write_js_object(map: &serde_json::Map<String, Value>, indent: usize, out: &mut String) {
    let pad = " ".repeat(indent);
    let pad_inner = " ".repeat(indent + 1);
    if map.is_empty() {
        out.push_str("{}");
        return;
    }
    out.push_str("{\n");
    let mut first = true;
    for (k, v) in map {
        if !first {
            out.push_str(",\n");
        }
        first = false;
        out.push_str(&pad_inner);
        out.push_str(&Value::String(k.clone()).to_string());
        out.push_str(": ");
        match v {
            Value::Object(inner) => write_js_object(inner, indent + 1, out),
            Value::Number(n) => out.push_str(&js_number(n.as_f64().unwrap_or(0.0))),
            other => out.push_str(&other.to_string()),
        }
    }
    out.push('\n');
    out.push_str(&pad);
    out.push('}');
}

pub fn section_weight(weights: &WardrobeWeights, section_id: &str) -> f64 {
    weights
        .sections
        .get(section_id)
        .copied()
        .unwrap_or(DEFAULT_WEIGHT)
}

pub fn field_weight(weights: &WardrobeWeights, field_key: &str) -> f64 {
    weights
        .fields
        .get(field_key)
        .copied()
        .unwrap_or(DEFAULT_WEIGHT)
}

pub fn option_weight(weights: &WardrobeWeights, field_key: &str, en: &str) -> f64 {
    weights
        .options
        .get(field_key)
        .and_then(|sub| sub.get(&en.trim().to_lowercase()))
        .copied()
        .unwrap_or(DEFAULT_WEIGHT)
}

pub fn enforce_option_mutex(data: &WardrobeData, weights: &mut WardrobeWeights) -> Vec<String> {
    let mut notes: Vec<String> = Vec::new();
    for (field_key, sub) in weights.options.iter_mut() {
        let forced: Vec<String> = sub
            .iter()
            .filter(|(_, value)| **value >= WEIGHT_MAX)
            .map(|(key, _)| key.clone())
            .collect();
        if forced.len() < 2 {
            continue;
        }
        let keep = forced[forced.len() - 1].clone();
        let label = data
            .field(field_key)
            .map(|f| f.lab.clone())
            .filter(|lab| !lab.is_empty())
            .unwrap_or_else(|| field_key.clone());
        for key in &forced[..forced.len() - 1] {
            sub.insert(key.clone(), DEFAULT_WEIGHT);
            notes.push(format!(
                "字段「{label}」同类型互斥，只能有一个必现（权重 3）：「{key}」已自动从 3.0 降为 1.0，保留最后设置的「{keep}」"
            ));
        }
    }
    notes
}

pub fn forced_option_pool<T: Clone>(
    pool: &[T],
    en_of: impl Fn(&T) -> &str,
    field_key: &str,
    weights: &WardrobeWeights,
) -> Vec<T> {
    pool.iter()
        .filter(|item| {
            let en = en_of(item);
            !en.is_empty() && option_weight(weights, field_key, en) >= WEIGHT_MAX
        })
        .cloned()
        .collect()
}

pub fn tuned_weight_fields(weights: &WardrobeWeights) -> HashSet<String> {
    let mut out: HashSet<String> = HashSet::new();
    for (field_key, sub) in &weights.options {
        for value in sub.values() {
            if *value > 0.0 && (*value - DEFAULT_WEIGHT).abs() > 1e-9 {
                out.insert(field_key.clone());
                break;
            }
        }
    }
    out
}

pub fn swept_zero_weight(
    state: &mut StateMap,
    weights: &WardrobeWeights,
    protect: &HashSet<String>,
) -> Vec<String> {
    let tuned: HashSet<&String> = weights.options.keys().collect();
    let mut out: Vec<String> = Vec::new();
    let keys: Vec<String> = state.keys().cloned().collect();
    for key in keys {
        if key.starts_with('_') || !tuned.contains(&key) || protect.contains(&key) {
            continue;
        }
        let value = state.get(&key).cloned().unwrap_or(Value::Null);
        let text = match &value {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        if text.is_empty() {
            continue;
        }
        if option_weight(weights, &key, &text) > 0.0 {
            continue;
        }
        state.insert(key.clone(), Value::String(String::new()));
        out.push(format!("{key}（`{text}` 权重 0，已关闭）"));
    }
    out
}

pub fn weighted_pick<T: Clone>(
    rng: &mut WardrobeRandom,
    items: &[T],
    weight_of: impl Fn(&T) -> f64,
) -> Option<T> {
    if items.is_empty() {
        return None;
    }
    let weights: Vec<f64> = items.iter().map(|item| weight_of(item).max(0.0)).collect();
    let total: f64 = weights.iter().sum();
    if total <= 0.0 {
        return None;
    }
    let r = rng.random() * total;
    let mut acc = 0.0;
    for (i, item) in items.iter().enumerate() {
        acc += weights[i];
        if r <= acc {
            return Some(item.clone());
        }
    }
    items.last().cloned()
}

pub fn weight_stats(weights: &WardrobeWeights) -> (usize, usize, usize, usize) {
    let tuned = |bag: &BTreeMap<String, f64>| {
        bag.values()
            .filter(|v| (**v - DEFAULT_WEIGHT).abs() > 1e-9)
            .count()
    };
    let options: usize = weights.options.values().map(|sub| sub.len()).sum();
    let sections = tuned(&weights.sections);
    let fields = tuned(&weights.fields);
    (sections, fields, options, sections + fields + options)
}

pub fn validate_weights(data: &WardrobeData, weights: &WardrobeWeights) -> Vec<String> {
    let known_sections: HashSet<&String> = data.pools.sections.iter().map(|s| &s.id).collect();
    let known_fields: HashSet<&String> = data.fields.keys().collect();
    let mut bad: Vec<String> = Vec::new();
    for key in weights.sections.keys() {
        if !known_sections.contains(key) {
            bad.push(format!("段权重引用了不存在的段「{key}」"));
        }
    }
    for key in weights.fields.keys() {
        if !known_fields.contains(key) {
            bad.push(format!("字段权重引用了不存在的字段「{key}」"));
        }
    }
    for (field, sub) in &weights.options {
        if !known_fields.contains(field) {
            bad.push(format!("选项权重引用了不存在的字段「{field}」"));
            continue;
        }
        let mut valid: HashSet<String> = data.field_opts(field).iter().cloned().collect();
        if field == "n_canon" {
            for scene in &data.scenes.scenes {
                valid.insert(scene.id.to_lowercase());
            }
        }
        for key in sub.keys() {
            if !valid.contains(key) {
                bad.push(format!("选项权重引用了不存在的选项「{field} / {key}」"));
            }
        }
    }
    bad
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_and_dump_roundtrip() {
        let raw = json!({
            "sections": {"count": 2, "pose": "0.5", "bad": "x"},
            "fields": {"outfit": true},
            "options": {"outfit": {"  Dress ": 3, "skirt": 0}}
        });
        let w = parse_weights(&raw);
        assert_eq!(section_weight(&w, "count"), 2.0);
        assert_eq!(section_weight(&w, "pose"), 0.5);
        assert_eq!(section_weight(&w, "bad"), 1.0);
        assert_eq!(field_weight(&w, "outfit"), 1.0);
        assert_eq!(option_weight(&w, "outfit", "dress"), 3.0);
        assert_eq!(option_weight(&w, "outfit", "skirt"), 0.0);
        assert_eq!(option_weight(&w, "outfit", "other"), 1.0);
        let dumped = dump_weights(&w);
        assert!(dumped.contains("\"count\": 2"));
        assert!(dumped.contains("\"dress\": 3"));
        assert!(!dumped.contains("\"outfit\": 1"));
        assert_eq!(dump_weights(&empty_weights()), "");
        let again = parse_weights(&Value::String(dumped.clone()));
        assert_eq!(dump_weights(&again), dumped);
    }

    #[test]
    fn parse_weights_tolerates_garbage() {
        assert_eq!(parse_weights(&json!("")), empty_weights());
        assert_eq!(parse_weights(&json!("not json")), empty_weights());
        assert_eq!(parse_weights(&json!([1, 2])), empty_weights());
        assert_eq!(parse_weights(&json!(null)), empty_weights());
    }

    #[test]
    fn enforce_option_mutex_keeps_last() {
        let data = WardrobeData::load(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/dist/data/wardrobe"),
        )
        .unwrap();
        let mut w = empty_weights();
        let mut sub = BTreeMap::new();
        sub.insert("a".to_string(), 3.0);
        sub.insert("b".to_string(), 3.0);
        w.options.insert("outfit".to_string(), sub);
        let notes = enforce_option_mutex(&data, &mut w);
        assert_eq!(notes.len(), 1);
        assert_eq!(option_weight(&w, "outfit", "a"), 1.0);
        assert_eq!(option_weight(&w, "outfit", "b"), 3.0);
    }

    #[test]
    fn tuned_and_stats() {
        let mut w = empty_weights();
        w.options.insert(
            "outfit".to_string(),
            BTreeMap::from([("a".to_string(), 0.0), ("b".to_string(), 2.0)]),
        );
        w.fields.insert("count".to_string(), 1.0);
        w.sections.insert("pose".to_string(), 0.0);
        assert!(tuned_weight_fields(&w).contains("outfit"));
        let (sections, fields, options, total) = weight_stats(&w);
        assert_eq!((sections, fields, options, total), (1, 0, 2, 3));
    }

    #[test]
    fn weighted_pick_respects_weights() {
        let mut rng = WardrobeRandom::new(42);
        let items = vec![("a", 0.0), ("b", 1.0)];
        for _ in 0..20 {
            assert_eq!(weighted_pick(&mut rng, &items, |it| it.1), Some(("b", 1.0)));
        }
        assert_eq!(weighted_pick(&mut rng, &items[..1], |it| it.1), None);
    }
}
