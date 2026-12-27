//! 暴露度分级（`nsfw.ts`）：标签 → 0..4 级 + 分类命中。

use std::collections::{BTreeMap, HashSet};

use super::WardrobeData;

#[derive(Debug, Clone)]
pub struct NsfwCore {
    pub num: i64,
    pub cats: BTreeMap<String, Vec<String>>,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct NsfwGrade {
    pub level: String,
    pub num: i64,
    pub label: String,
    pub categories: BTreeMap<String, Vec<String>>,
    pub hits: Vec<String>,
    pub reason: String,
    pub base: String,
    pub is_extreme: bool,
}

pub fn normalize_tags(tags: &[String]) -> Vec<String> {
    tags.iter()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect()
}

pub fn normalize_tags_str(text: &str) -> Vec<String> {
    text.split(',')
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect()
}

fn has_word(tag: &str, words: &HashSet<&String>, exact_only: &HashSet<&String>) -> bool {
    for word in words {
        if exact_only.contains(word) {
            if tag == word.as_str() {
                return true;
            }
        } else if tag.contains(word.as_str()) {
            return true;
        }
    }
    false
}

fn pattern_matches(data: &WardrobeData, pattern: &str, tag: &str) -> bool {
    data.nsfw_patterns
        .get(pattern)
        .map(|re| re.is_match(tag))
        .unwrap_or(false)
}

fn explicit_hits(data: &WardrobeData, low: &[String]) -> Vec<String> {
    let exact: HashSet<&String> = data.nsfw_tables.explicit_tags.iter().collect();
    let exceptions: HashSet<&String> = data.nsfw_tables.explicit_exceptions.iter().collect();
    let mut hits: Vec<String> = low
        .iter()
        .filter(|t| exact.contains(*t) && !exceptions.contains(*t))
        .cloned()
        .collect();
    if !hits.is_empty() {
        return hits;
    }
    for tag in low {
        if exceptions.contains(tag) {
            continue;
        }
        if data
            .nsfw_tables
            .explicit_patterns
            .iter()
            .any(|p| pattern_matches(data, p, tag))
        {
            hits.push(tag.clone());
        }
    }
    hits
}

fn suggestive_hits(data: &WardrobeData, low: &[String]) -> Vec<String> {
    let suggestive: HashSet<&String> = data.nsfw_tables.suggestive_tags.iter().collect();
    let exact_only: HashSet<&String> = data.nsfw_tables.exact_only.iter().collect();
    low.iter()
        .filter(|t| suggestive.contains(*t) || has_word(t, &suggestive, &exact_only))
        .cloned()
        .collect()
}

pub fn nsfw_categories(data: &WardrobeData, low: &[String]) -> BTreeMap<String, Vec<String>> {
    let mut hits: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (cat, spec) in &data.nsfw_tables.tables {
        let mut found: Vec<String> = Vec::new();
        for tag in low {
            if spec.tags.contains(tag)
                || spec.patterns.iter().any(|p| pattern_matches(data, p, tag))
            {
                found.push(tag.clone());
            }
        }
        if !found.is_empty() {
            hits.insert(cat.clone(), found);
        }
    }
    hits
}

pub fn nsfw_core(data: &WardrobeData, low: &[String]) -> NsfwCore {
    let cats = nsfw_categories(data, low);
    if data
        .nsfw_tables
        .extreme_categories
        .iter()
        .any(|c| cats.contains_key(c))
    {
        return NsfwCore {
            num: data.nsfw_tables.nsfw_max,
            cats,
            reason: "命中极端向内容（第 5 级）".to_string(),
        };
    }
    if data
        .nsfw_tables
        .hardcore_categories
        .iter()
        .any(|c| cats.contains_key(c))
    {
        return NsfwCore {
            num: 3,
            cats,
            reason: "命中过激向内容".to_string(),
        };
    }
    let expl = explicit_hits(data, low);
    let sug = suggestive_hits(data, low);
    let mut num = if !expl.is_empty() {
        2
    } else if !sug.is_empty() {
        1
    } else {
        0
    };
    if !cats.is_empty() {
        for cat in cats.keys() {
            if let Some(spec) = data.nsfw_tables.tables.get(cat) {
                num = num.max(spec.level);
            }
        }
    }
    let reason = if !expl.is_empty() {
        "命中成人裸露词"
    } else if !sug.is_empty() {
        "命中暗示向标签"
    } else {
        "无暴露向标签"
    };
    NsfwCore {
        num,
        cats,
        reason: reason.to_string(),
    }
}

pub fn grade_nsfw(data: &WardrobeData, tags: &[String]) -> NsfwGrade {
    let low = normalize_tags(tags);
    let core = nsfw_core(data, &low);
    let num = core.num;
    let level = data
        .nsfw_tables
        .nsfw_key_of_num
        .get(&num.to_string())
        .cloned()
        .unwrap_or_default();
    let mut categories: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for cat in &data.nsfw_tables.category_order {
        if let Some(found) = core.cats.get(cat) {
            let label = data
                .nsfw_tables
                .tables
                .get(cat)
                .map(|t| t.label.clone())
                .unwrap_or_else(|| cat.clone());
            categories.insert(label, found.clone());
        }
    }
    let mut hits: Vec<String> = Vec::new();
    for cat in &data.nsfw_tables.category_order {
        if let Some(found) = core.cats.get(cat) {
            hits.extend(found.clone());
        }
    }
    let label = data
        .nsfw_tables
        .nsfw_label
        .get(&level)
        .or_else(|| data.nsfw_tables.level_zh.get(&level))
        .cloned()
        .unwrap_or_else(|| level.clone());
    let base = match num {
        0 => "sfw",
        1 => "suggestive",
        _ => "explicit",
    };
    NsfwGrade {
        level,
        num,
        label,
        categories,
        hits,
        reason: core.reason,
        base: base.to_string(),
        is_extreme: num >= data.nsfw_tables.nsfw_max,
    }
}

pub fn levels(data: &WardrobeData) -> &[String] {
    &data.nsfw_tables.levels
}

pub fn level_zh(data: &WardrobeData) -> &BTreeMap<String, String> {
    &data.nsfw_tables.level_zh
}

pub fn target_num(data: &WardrobeData) -> &BTreeMap<String, i64> {
    &data.nsfw_tables.target_num
}

pub fn resolve_level(data: &WardrobeData, value: Option<&str>, fallback: &str) -> String {
    let safe_fallback = if data.nsfw_tables.levels.iter().any(|l| l == fallback) {
        fallback
    } else {
        "suggestive"
    };
    let Some(value) = value else {
        return safe_fallback.to_string();
    };
    if value.is_empty() {
        return safe_fallback.to_string();
    }
    let v = value.trim();
    if data.nsfw_tables.level_rank.contains_key(v) {
        return v.to_string();
    }
    let low = v.to_lowercase();
    if data.nsfw_tables.level_rank.contains_key(&low) {
        return low;
    }
    if let Some(alias) = data.nsfw_tables.level_alias.get(v) {
        return alias.clone();
    }
    if let Some(alias) = data.nsfw_tables.level_alias.get(&low) {
        return alias.clone();
    }
    let mut chars = v.chars();
    if let Some(first) = chars.next() {
        if ('0'..='4').contains(&first) {
            let boundary = match chars.next() {
                None => true,
                Some(next) => !(next.is_alphanumeric() || next == '_'),
            };
            if boundary {
                if let Some(alias) = data.nsfw_tables.level_alias.get(&first.to_string()) {
                    return alias.clone();
                }
            }
        }
    }
    for (zh, key) in [
        ("全年龄", "sfw"),
        ("擦边", "suggestive"),
        ("成人", "explicit"),
        ("过激", "hardcore"),
        ("极端", "extreme"),
        ("不限", "any"),
    ] {
        if v.contains(zh) {
            return key.to_string();
        }
    }
    safe_fallback.to_string()
}

pub fn level_num(data: &WardrobeData, value: Option<&str>, fallback: &str) -> i64 {
    let key = resolve_level(data, value, fallback);
    data.nsfw_tables.target_num.get(&key).copied().unwrap_or(1)
}

pub fn level_label(data: &WardrobeData, value: Option<&str>) -> String {
    let key = resolve_level(data, value, "suggestive");
    if key == "any" {
        return "不限".to_string();
    }
    let num = data.nsfw_tables.target_num.get(&key).copied().unwrap_or(0);
    let zh = data
        .nsfw_tables
        .level_zh
        .get(&key)
        .cloned()
        .unwrap_or_else(|| key.clone());
    format!("{num} · {zh}")
}

pub fn nsfw_scale(data: &WardrobeData) -> &[super::ScaleRow] {
    &data.nsfw_tables.scale
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn data() -> WardrobeData {
        WardrobeData::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/dist/data/wardrobe"),
        )
        .unwrap()
    }

    #[test]
    fn grades_known_tags() {
        let d = data();
        let sfw = grade_nsfw(&d, &["1girl".to_string(), "solo".to_string()]);
        assert_eq!(sfw.num, 0);
        assert_eq!(sfw.level, "sfw");
        assert_eq!(sfw.base, "sfw");
        assert!(!sfw.is_extreme);

        let sug = grade_nsfw(&d, &["babydoll".to_string()]);
        assert_eq!(sug.num, 1);
        assert_eq!(sug.reason, "命中暗示向标签");

        let expl = grade_nsfw(&d, &["pussy".to_string()]);
        assert_eq!(expl.num, 2);
        assert_eq!(expl.reason, "命中成人裸露词");

        let hard = grade_nsfw(&d, &["bondage".to_string()]);
        assert_eq!(hard.num, 3);
        assert_eq!(hard.reason, "命中过激向内容");
        assert!(!hard.categories.is_empty());
    }

    #[test]
    fn resolve_level_variants() {
        let d = data();
        assert_eq!(resolve_level(&d, Some("sfw"), "suggestive"), "sfw");
        assert_eq!(resolve_level(&d, Some("0"), "suggestive"), "sfw");
        assert_eq!(
            resolve_level(&d, Some("2 · 成人"), "suggestive"),
            "explicit"
        );
        assert_eq!(resolve_level(&d, Some("擦边"), "suggestive"), "suggestive");
        assert_eq!(resolve_level(&d, Some("不限"), "suggestive"), "any");
        assert_eq!(
            resolve_level(&d, Some("nonsense"), "suggestive"),
            "suggestive"
        );
        assert_eq!(resolve_level(&d, None, "suggestive"), "suggestive");
        assert_eq!(level_num(&d, Some("sfw"), "suggestive"), 0);
        assert_eq!(level_label(&d, Some("any")), "不限");
        assert!(level_label(&d, Some("sfw")).starts_with("0 · "));
    }
}
