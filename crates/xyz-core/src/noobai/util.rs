//! 参数辅助与标签工具（对齐 `internal/noobai/{data,engine}.go` 的小工具）。

use serde_json::Value;

use crate::gojson::go_float_string;

use super::dataset::{level_num_key, TAG_CAP_CHOICES};

pub fn norm_tag(tag: &str) -> String {
    let replaced = tag.trim().to_lowercase().replace('_', " ");
    replaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn split_tags(value: &str) -> Vec<String> {
    super::regexes::TAG_SPLIT_RE
        .split(value)
        .map(norm_tag)
        .filter(|tag| !tag.is_empty())
        .collect()
}

pub fn non_empty(values: Vec<String>) -> Vec<String> {
    values.into_iter().filter(|v| !v.is_empty()).collect()
}

pub fn dedupe(tags: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(tags.len());
    for tag in tags {
        let normalized = norm_tag(tag);
        if normalized.is_empty() || !seen.insert(normalized.clone()) {
            continue;
        }
        out.push(normalized);
    }
    out
}

pub fn contains_string(items: &[String], value: &str) -> bool {
    items.iter().any(|item| item == value)
}

pub fn unique_strings(items: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for item in items {
        if seen.insert(item.clone()) {
            out.push(item.clone());
        }
    }
    out
}

pub fn level_num(value: Option<&Value>) -> i32 {
    match value {
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                i.clamp(0, 99) as i32
            } else if let Some(f) = n.as_f64() {
                (f as i64).clamp(0, 99) as i32
            } else {
                0
            }
        }
        Some(Value::String(s)) => level_num_key(s).unwrap_or(0),
        _ => 0,
    }
}

pub fn level_label(num: i32) -> &'static str {
    if num >= 99 {
        return "不限";
    }
    match num.clamp(0, 4) {
        0 => "全年龄",
        1 => "暗示",
        2 => "成人",
        3 => "硬核",
        _ => "极限",
    }
}

pub fn resolve_tag_cap(value: Option<&Value>, tier: i32) -> i32 {
    let mut text = as_string(value, "自动").trim().to_owned();
    if !TAG_CAP_CHOICES.contains(&text.as_str()) {
        text = "自动".to_owned();
    }
    if text == "自动" {
        if tier >= 99 {
            return 60;
        }
        let cap = 44 + tier * 2;
        return cap.min(60);
    }
    let value_int = as_int(Some(&Value::String(text)), 40) as i32;
    value_int.max(8)
}

pub fn as_string(value: Option<&Value>, fallback: &str) -> String {
    match value {
        None | Some(Value::Null) => fallback.to_owned(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else if let Some(f) = n.as_f64() {
                go_float_string(f)
            } else {
                fallback.to_owned()
            }
        }
        _ => fallback.to_owned(),
    }
}

pub fn as_float(value: Option<&Value>, fallback: f64) -> f64 {
    match value {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(fallback),
        Some(Value::String(s)) => serde_json::from_str::<f64>(s).unwrap_or(fallback),
        _ => fallback,
    }
}

pub fn as_int(value: Option<&Value>, fallback: i64) -> i64 {
    match value {
        Some(Value::Number(n)) => {
            if let Some(i) = n.as_i64() {
                i
            } else if let Some(u) = n.as_u64() {
                u as i64
            } else if let Some(f) = n.as_f64() {
                f as i64
            } else {
                fallback
            }
        }
        Some(Value::String(s)) => serde_json::from_str::<f64>(s)
            .map(|f| f as i64)
            .unwrap_or(fallback),
        _ => fallback,
    }
}

pub fn as_bool(value: Option<&Value>, fallback: bool) -> bool {
    match value {
        Some(Value::Bool(v)) => *v,
        _ => fallback,
    }
}

/// 对齐 Go `fmt.Sscanf(value, "%d", &parsed)`：解析前导整数，失败用 fallback。
pub fn atoi_prefix(value: &str, fallback: i64) -> i64 {
    let trimmed = value.trim_start();
    let bytes = trimmed.as_bytes();
    let mut end = 0;
    if end < bytes.len() && (bytes[end] == b'+' || bytes[end] == b'-') {
        end += 1;
    }
    let digits_start = end;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end == digits_start {
        return fallback;
    }
    trimmed[..end].parse::<i64>().unwrap_or(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn norm_and_split_match_go() {
        assert_eq!(norm_tag("  Black_Hair  "), "black hair");
        assert_eq!(split_tags("a, b ,c"), vec!["a", "b", "c"]);
        assert!(split_tags("").is_empty());
        assert_eq!(
            dedupe(&["A".into(), "a".into(), "b".into()]),
            vec!["a", "b"]
        );
    }

    #[test]
    fn param_helpers_match_go() {
        assert_eq!(as_string(Some(&json!(0.6)), ""), "0.6");
        assert_eq!(as_string(Some(&json!(1.0)), ""), "1");
        assert_eq!(as_string(Some(&json!(true)), "x"), "x");
        assert_eq!(as_float(Some(&json!("0.5")), 1.0), 0.5);
        assert_eq!(as_float(Some(&json!("bad")), 1.0), 1.0);
        assert_eq!(as_int(Some(&json!("12.7")), 0), 12);
        assert_eq!(as_int(Some(&json!(3.9)), 0), 3);
        assert!(as_bool(Some(&json!(true)), false));
        assert_eq!(atoi_prefix("12abc", 80), 12);
        assert_eq!(atoi_prefix("abc", 80), 80);
        assert_eq!(atoi_prefix("-3", 80), -3);
    }
}
