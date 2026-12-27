//! NoobAI 抽取引擎（对齐 `internal/noobai/engine.go`）：
//! 档位/权重/角色核心/服装/场景/互斥/上限/分块/中文摘要/拼接台。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use super::dataset::{
    level_num_key, quality_tags, style_cat, Character, Dataset, Outfit, Scene, Section,
    CORE_FIELD_ORDER, CORE_MULTI_FIELDS, QUALITY_PROFILES, VERSION,
};
use super::regexes::{
    BOTTOMLESS_RE, BOTTOM_WORDS_RE, COUNT_TAG_RE, DRESS_WORDS_RE, EYE_COLOR_RE, FEATURE_RE,
    FOOTWEAR_RE, HAIR_ACC_RE, HAIR_COLOR_RE, HAIR_LENGTH_RE, LEVEL_PATTERNS, NUDE_RE, OPEN_EYES_RE,
    OUTFIT_ANY_RE, OUTFIT_BOTTOM_RE, OUTFIT_STRONG_RE, OUTFIT_TOP_RE, PARENTHETICAL_RE,
    ROLE_SPLIT_RE, STYLEISH_RE, TAG_SPLIT_RE, TOPLESS_RE, TOP_WORDS_RE,
};
use super::rng::GoRand;
use super::state::{clean_list, State, FAV_MAX, RECENT_MAX};
use super::util::{
    as_bool, as_float, as_int, as_string, dedupe, level_label, level_num, norm_tag,
    resolve_tag_cap, split_tags, unique_strings,
};

const TOKEN_LIMIT: usize = 75;

static CORE_SFW_DENY: [&str; 21] = [
    "cleavage",
    "large breasts",
    "huge breasts",
    "gigantic breasts",
    "sideboob",
    "underboob",
    "thighs",
    "bare shoulders",
    "midriff",
    "navel",
    "panties",
    "bra",
    "lingerie",
    "bikini",
    "see-through",
    "wet clothes",
    "no bra",
    "no panties",
    "small breasts",
    "medium breasts",
    "flat chest",
];

fn negative_profiles(profile: &str) -> &'static str {
    match profile {
        "NoobAI 官方" => "nsfw, worst quality, old, early, low quality, lowres, signature, username, logo, bad hands, mutated hands, mammal, anthro, furry, ambiguous form, feral, semi-anthro",
        "NoobAI 官方（不含 nsfw）" => "worst quality, old, early, low quality, lowres, signature, username, logo, bad hands, mutated hands, mammal, anthro, furry, ambiguous form, feral, semi-anthro",
        "WAI 官方" => "bad quality, worst quality, worst detail, sketch, censor",
        "不加负面" | "自定义追加" | "自动（按档位）" => "",
        _ => "",
    }
}

fn rating_for(level_key: &str, quality_name: &str) -> String {
    if level_key == "any" {
        return String::new();
    }
    let wai = quality_name.contains("WAI");
    let value = match level_key {
        "sfw" => {
            if wai {
                "general"
            } else {
                "safe"
            }
        }
        "suggestive" => "sensitive",
        "explicit" => "nsfw",
        "hardcore" => "nsfw",
        "extreme" => "explicit",
        _ => "",
    };
    value.to_owned()
}

fn negative_for(profile: &str, tier: i32, extra: &str) -> String {
    let mut key = profile;
    if key.is_empty() {
        key = "自动（按档位）";
    }
    if key == "自动（按档位）" {
        key = if tier < 2 {
            "NoobAI 官方"
        } else {
            "NoobAI 官方（不含 nsfw）"
        };
    }
    let base = negative_profiles(key);
    let tail = extra.trim().trim_matches(',');
    if !base.is_empty() && !tail.is_empty() {
        return format!("{base}, {tail}");
    }
    if !base.is_empty() {
        return base.to_owned();
    }
    tail.to_owned()
}

fn estimate_tokens(text: &str) -> usize {
    text.chars().count().div_ceil(4).max(1)
}

fn split_token_chunks(tags: &[String], limit: usize) -> Vec<Vec<String>> {
    let mut chunks: Vec<Vec<String>> = Vec::new();
    let mut current: Vec<String> = Vec::new();
    let mut used = 0usize;
    for tag in tags {
        let mut cost = tag.chars().count().div_ceil(4);
        if cost < 1 {
            cost = 1;
        }
        if !current.is_empty() {
            cost += 1;
        }
        if !current.is_empty() && used + cost > limit {
            chunks.push(std::mem::take(&mut current));
            current.push(tag.clone());
            used = tag.chars().count().div_ceil(4);
            if used < 1 {
                used = 1;
            }
        } else {
            current.push(tag.clone());
            used += cost;
        }
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    if chunks.is_empty() {
        return vec![Vec::new()];
    }
    chunks
}

fn is_outfit_tag(tag: &str) -> bool {
    OUTFIT_ANY_RE.is_match(tag)
}

#[derive(Clone)]
struct PickedField {
    key: String,
    zh: Vec<String>,
    tags: Vec<String>,
    level: i32,
    slot: String,
}

#[derive(Clone)]
struct Chunk {
    id: String,
    zh: Vec<String>,
    tags: Vec<String>,
    level: i32,
    required: bool,
    keep: bool,
    no_cap: bool,
    fields: Option<Vec<String>>,
}

#[derive(Clone)]
struct SlotValue {
    zh: String,
    tags: String,
    level: i32,
}

#[derive(Default)]
struct Weights {
    sections: HashMap<String, f64>,
    fields: HashMap<String, f64>,
    options: HashMap<String, f64>,
    tags: HashMap<String, f64>,
}

impl Weights {
    fn field_weight(&self, key: &str) -> f64 {
        match self.fields.get(key) {
            Some(value) if *value < 0.0 => 0.0,
            Some(value) => *value,
            None => 1.0,
        }
    }

    fn option_weight(&self, key: &str, tags: &str) -> f64 {
        if let Some(value) = self.options.get(&format!("{key}|{tags}")) {
            return if *value < 0.0 { 0.0 } else { *value };
        }
        if let Some(value) = self.options.get(&format!("{key}|{}", norm_tag(tags))) {
            return if *value < 0.0 { 0.0 } else { *value };
        }
        1.0
    }

    fn tag_weight(&self, tag: &str) -> f64 {
        match self.tags.get(tag) {
            Some(value) if *value < 0.0 => 0.0,
            Some(value) => *value,
            None => 1.0,
        }
    }
}

fn parse_weights(raw: Option<&Value>) -> Weights {
    let mut out = Weights::default();
    let data: Option<Map<String, Value>> = match raw {
        Some(Value::Object(map)) => Some(map.clone()),
        Some(Value::String(text)) => {
            if text.trim().is_empty() {
                None
            } else {
                serde_json::from_str::<Map<String, Value>>(text).ok()
            }
        }
        _ => None,
    };
    let Some(data) = data else {
        return out;
    };
    let read = |key: &str, target: &mut HashMap<String, f64>| {
        if let Some(Value::Object(table)) = data.get(key) {
            for (name, value) in table {
                target.insert(name.clone(), as_float(Some(value), 1.0));
            }
        }
    };
    read("sections", &mut out.sections);
    read("fields", &mut out.fields);
    read("options", &mut out.options);
    read("tags", &mut out.tags);
    out
}

#[derive(Clone)]
struct WeightedItem {
    option: super::dataset::PoolOption,
    weight: f64,
}

fn weighted_pick(rng: &mut GoRand, items: &[WeightedItem]) -> Option<super::dataset::PoolOption> {
    let pool: Vec<&WeightedItem> = items.iter().filter(|item| item.weight > 0.0).collect();
    if pool.is_empty() {
        return None;
    }
    let total: f64 = pool.iter().map(|item| item.weight).sum();
    if total <= 0.0 {
        return Some(pool[rng.intn(pool.len())].option.clone());
    }
    let mut value = rng.float64() * total;
    for item in &pool {
        value -= item.weight;
        if value <= 0.0 {
            return Some(item.option.clone());
        }
    }
    Some(pool[pool.len() - 1].option.clone())
}

fn apply_mutex(tags: &[String]) -> Vec<String> {
    let norm = dedupe(tags);
    let lower = norm.join(" ");
    let mut drop: HashSet<String> = HashSet::new();
    if NUDE_RE.is_match(&lower) {
        for tag in &norm {
            if TOP_WORDS_RE.is_match(tag)
                || BOTTOM_WORDS_RE.is_match(tag)
                || DRESS_WORDS_RE.is_match(tag)
            {
                drop.insert(tag.clone());
            }
        }
    }
    if TOPLESS_RE.is_match(&lower) {
        for tag in &norm {
            if TOP_WORDS_RE.is_match(tag) || DRESS_WORDS_RE.is_match(tag) {
                drop.insert(tag.clone());
            }
        }
    }
    if BOTTOMLESS_RE.is_match(&lower) {
        for tag in &norm {
            if BOTTOM_WORDS_RE.is_match(tag) || DRESS_WORDS_RE.is_match(tag) {
                drop.insert(tag.clone());
            }
        }
    }
    let has = |value: &str| norm.iter().any(|tag| tag == value);
    if has("towel") || has("apron only") || has("naked apron") {
        for tag in &norm {
            if tag.contains("apron") {
                continue;
            }
            if TOP_WORDS_RE.is_match(tag)
                || BOTTOM_WORDS_RE.is_match(tag)
                || DRESS_WORDS_RE.is_match(tag)
            {
                drop.insert(tag.clone());
            }
        }
    }
    if has("barefoot") {
        for tag in &norm {
            if FOOTWEAR_RE.is_match(tag) {
                drop.insert(tag.clone());
            }
        }
    }
    if has("closed eyes") {
        for tag in &norm {
            if OPEN_EYES_RE.is_match(tag) {
                drop.insert(tag.clone());
            }
        }
    }
    if has("short hair") {
        for tag in &norm {
            if tag == "long hair" || tag == "very long hair" || tag == "hair down to floor" {
                drop.insert(tag.clone());
            }
        }
    }
    let framing = ["full body", "cowboy shot", "upper body", "portrait"];
    let mut kept = Vec::new();
    let mut seen_framing = false;
    for tag in &norm {
        if drop.contains(tag) {
            continue;
        }
        if framing.contains(&tag.as_str()) {
            if seen_framing {
                continue;
            }
            seen_framing = true;
        }
        kept.push(tag.clone());
    }
    kept
}

fn chunk_tokens(chunks: &[Chunk]) -> Vec<String> {
    let mut out = Vec::new();
    for item in chunks {
        out.extend(item.tags.iter().cloned());
    }
    out
}

fn any_no_cap(chunks: &[Chunk]) -> bool {
    chunks.iter().any(|item| item.no_cap)
}

fn apply_cap(chunks: &mut Vec<Chunk>, cap: i32, dropped: &mut Vec<String>) {
    let count = |chunks: &[Chunk]| -> i32 {
        chunks
            .iter()
            .filter(|item| !item.no_cap)
            .map(|item| item.tags.len() as i32)
            .sum()
    };
    while count(chunks) > cap {
        let Some(target_idx) = chunks.iter().rposition(|item| {
            !item.required && !item.no_cap && !item.keep && !item.tags.is_empty()
        }) else {
            break;
        };
        let tag = chunks[target_idx].tags.pop().expect("non-empty tags");
        dropped.push(tag);
        if chunks[target_idx].tags.is_empty() {
            chunks.remove(target_idx);
        }
    }
    while count(chunks) > cap {
        let mut trimmed = false;
        for index in (0..chunks.len()).rev() {
            if chunks[index].no_cap || chunks[index].keep {
                continue;
            }
            if chunks[index].tags.len() > 1 {
                let tag = chunks[index].tags.pop().expect("non-empty tags");
                dropped.push(tag);
                trimmed = true;
                break;
            }
            if !chunks[index].required && !chunks[index].tags.is_empty() {
                dropped.append(&mut chunks[index].tags);
                chunks.remove(index);
                trimmed = true;
                break;
            }
        }
        if !trimmed {
            break;
        }
    }
}

pub type StateSaver = Box<dyn Fn(&State) -> Result<(), String> + Send + Sync>;

pub struct Engine {
    pub ds: Arc<Dataset>,
    state: State,
    last_outfit: String,
    last_scene: String,
    on_save: Option<StateSaver>,
}

impl Engine {
    pub fn new(ds: Arc<Dataset>, state: State, on_save: Option<StateSaver>) -> Self {
        let mut state = state;
        state.overrides.entry("top".to_owned()).or_default();
        state.overrides.entry("bottom".to_owned()).or_default();
        Self {
            ds,
            state,
            last_outfit: String::new(),
            last_scene: String::new(),
            on_save,
        }
    }

    pub fn state(&self) -> State {
        self.state.clone_state()
    }

    /// 合并白名单字段并持久化（对齐 Go `UpdateState`）。
    pub fn update_state(&mut self, patch: &Map<String, Value>) -> Result<State, String> {
        let mut current = self.state.clone_state();
        if let Some(value) = patch.get("active_outfit") {
            current.active_outfit = as_string(Some(value), "");
        }
        if let Some(Value::Object(overrides)) = patch.get("overrides") {
            for key in ["top", "bottom"] {
                if let Some(value) = overrides.get(key) {
                    current
                        .overrides
                        .insert(key.to_owned(), as_string(Some(value), ""));
                }
            }
        }
        let apply_list = |key: &str, target: &mut Vec<String>, limit: usize| {
            if let Some(Value::Array(items)) = patch.get(key) {
                *target = clean_list(items, limit);
            }
        };
        apply_list("char_favorites", &mut current.char_favorites, FAV_MAX);
        apply_list("outfit_favorites", &mut current.outfit_favorites, FAV_MAX);
        apply_list("scene_favorites", &mut current.scene_favorites, FAV_MAX);
        apply_list("recent_chars", &mut current.recent_chars, RECENT_MAX);
        apply_list("recent_outfits", &mut current.recent_outfits, RECENT_MAX);
        apply_list("recent_scenes", &mut current.recent_scenes, RECENT_MAX);
        if let Some(Value::Object(ui)) = patch.get("ui") {
            current.ui = ui.clone();
        }
        current = current.clone_state();
        self.state = current.clone();
        if let Some(on_save) = &self.on_save {
            on_save(&current.clone_state())?;
        }
        Ok(current.clone_state())
    }

    pub fn tag_level(&self, tag: &str) -> i32 {
        let normalized = norm_tag(tag);
        if normalized.is_empty() {
            return 0;
        }
        let base = self.ds.tag_levels.get(&normalized).copied().unwrap_or(0);
        for (level, re) in LEVEL_PATTERNS.iter() {
            if re.is_match(&normalized) {
                if *level > base {
                    return *level;
                }
                return base;
            }
        }
        base
    }

    fn tag_is_hair_color(&self, tag: &str) -> bool {
        self.ds.hair_colors.contains(&norm_tag(tag))
    }

    fn tag_is_eye_color(&self, tag: &str) -> bool {
        norm_tag(tag).ends_with(" eyes")
    }

    fn split_roles(&self, value: &str) -> Vec<String> {
        ROLE_SPLIT_RE
            .split(value)
            .filter(|part| !part.trim().is_empty())
            .map(str::to_owned)
            .collect()
    }

    fn match_characters<'a>(&'a self, values: &[String]) -> (Vec<&'a Character>, Vec<String>) {
        let mut index: HashMap<String, usize> = HashMap::new();
        let mut base_hits: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, character) in self.ds.characters.iter().enumerate() {
            for key in [
                &character.tag,
                &character.zh,
                &character.work,
                &character.work_zh,
            ] {
                let normalized = norm_tag(key);
                if !normalized.is_empty() {
                    index.entry(normalized).or_insert(i);
                }
            }
            let base = norm_tag(&PARENTHETICAL_RE.replace_all(&character.tag, " "));
            if !base.is_empty() {
                base_hits.entry(base).or_default().push(i);
            }
        }
        let mut base_index: HashMap<String, usize> = HashMap::new();
        for (base, hits) in base_hits {
            if hits.len() == 1 {
                base_index.insert(base, hits[0]);
            }
        }
        let mut found: Vec<&Character> = Vec::new();
        let mut unknown: Vec<String> = Vec::new();
        for raw in values {
            let key = norm_tag(raw);
            let mut hit: Option<&Character> = index.get(&key).map(|&i| &self.ds.characters[i]);
            if hit.is_none() {
                hit = base_index.get(&key).map(|&i| &self.ds.characters[i]);
            }
            if hit.is_none() && !key.is_empty() {
                let ci = self.ds.character_index();
                if let Some(&i) = ci.by_tag.get(&key) {
                    hit = Some(&ci.all[i]);
                } else if let Some(&i) = ci.base.get(&key) {
                    hit = Some(&ci.all[i]);
                }
            }
            if let Some(hit) = hit {
                if !found.iter().any(|existing| existing.tag == hit.tag) {
                    found.push(hit);
                }
            } else if !key.is_empty() && !unknown.contains(&key) {
                unknown.push(key);
            }
        }
        (found, unknown)
    }

    fn count_subject_labels(&self) -> HashSet<String> {
        let mut out = HashSet::new();
        for section in &self.ds.sections {
            if section.id != "count" {
                continue;
            }
            for field in &section.fields {
                if field.key == "count.subject" {
                    for option in &field.opts {
                        out.insert(option.zh.clone());
                    }
                }
            }
        }
        out
    }

    fn count_subject_tags(&self) -> HashSet<String> {
        let mut out = HashSet::new();
        for section in &self.ds.sections {
            if section.id != "count" {
                continue;
            }
            for field in &section.fields {
                if field.key == "count.subject" {
                    for option in &field.opts {
                        for tag in split_tags(&option.tags) {
                            out.insert(tag);
                        }
                    }
                }
            }
        }
        out
    }

    fn resolve_scene<'a>(
        &self,
        ds: &'a Dataset,
        rng: &mut GoRand,
        tier: i32,
        scene_pick: bool,
        pick_pool_ids: &str,
        avoid_id: &str,
    ) -> Option<&'a Scene> {
        let ids: Vec<String> = ROLE_SPLIT_RE
            .split(pick_pool_ids)
            .map(|part| part.trim())
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect();
        let mut candidates: Vec<&Scene> = Vec::new();
        if !ids.is_empty() {
            let wanted: HashSet<&str> = ids.iter().map(String::as_str).collect();
            for scene in &ds.scenes {
                if wanted.contains(scene.id.as_str()) && scene.level <= tier {
                    candidates.push(scene);
                }
            }
        } else if scene_pick {
            for scene in &ds.scenes {
                if scene.level <= tier && scene.group != "near" && scene.group != "art" {
                    candidates.push(scene);
                }
            }
        }
        if !avoid_id.is_empty() && candidates.len() > 1 {
            let filtered: Vec<&Scene> = candidates
                .iter()
                .copied()
                .filter(|scene| scene.id != avoid_id)
                .collect();
            if !filtered.is_empty() {
                candidates = filtered;
            }
        }
        if candidates.is_empty() {
            return None;
        }
        Some(candidates[rng.intn(candidates.len())])
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve_outfit<'a>(
        &self,
        ds: &'a Dataset,
        rng: &mut GoRand,
        tier: i32,
        outfit_style: &str,
        state: &State,
        prob: f64,
        avoid_id: &str,
    ) -> Option<&'a Outfit> {
        if !state.active_outfit.is_empty() {
            for outfit in &ds.outfits {
                if outfit.id == state.active_outfit && outfit.level <= tier {
                    return Some(outfit);
                }
            }
        }
        let style = if outfit_style.is_empty() {
            "随机"
        } else {
            outfit_style
        };
        if style == "不限" {
            return None;
        }
        let eligible: Vec<&Outfit> = ds
            .outfits
            .iter()
            .filter(|outfit| outfit.level <= tier)
            .collect();
        if eligible.is_empty() {
            return None;
        }
        if style == "随机" {
            if prob <= 0.0 {
                return None;
            }
            if prob < 1.0 && rng.float64() >= prob {
                return None;
            }
            let mut pool = eligible;
            if !avoid_id.is_empty() {
                let filtered: Vec<&Outfit> = pool
                    .iter()
                    .copied()
                    .filter(|outfit| outfit.id != avoid_id)
                    .collect();
                if !filtered.is_empty() {
                    pool = filtered;
                }
            }
            return Some(pool[rng.intn(pool.len())]);
        }
        let cat = style_cat(style)?;
        let mut pool: Vec<&Outfit> = eligible
            .iter()
            .copied()
            .filter(|outfit| outfit.cat == cat)
            .collect();
        if pool.is_empty() {
            pool = eligible;
        }
        if !avoid_id.is_empty() && pool.len() > 1 {
            let filtered: Vec<&Outfit> = pool
                .iter()
                .copied()
                .filter(|outfit| outfit.id != avoid_id)
                .collect();
            if !filtered.is_empty() {
                pool = filtered;
            }
        }
        Some(pool[rng.intn(pool.len())])
    }

    #[allow(clippy::too_many_arguments)]
    fn pick_field(
        &self,
        rng: &mut GoRand,
        field: &super::dataset::Field,
        tier: i32,
        w: &Weights,
        forced_slots: &HashMap<String, SlotValue>,
        suppressed_slots: &HashSet<String>,
        base_prob: f64,
        section_weight: f64,
        suppressed_fields: &HashSet<String>,
    ) -> Option<PickedField> {
        let slot = field.slot.clone();
        if !slot.is_empty() {
            if let Some(value) = forced_slots.get(&slot) {
                let tags = split_tags(&value.tags);
                if tags.is_empty() {
                    return None;
                }
                return Some(PickedField {
                    key: field.key.clone(),
                    zh: vec![value.zh.clone()],
                    tags,
                    level: value.level,
                    slot,
                });
            }
            if suppressed_slots.contains(&slot) {
                return None;
            }
        }
        if suppressed_fields.contains(&field.key) {
            return None;
        }
        let key = field.key.clone();
        let field_weight = w.field_weight(&key);
        if !field.req {
            if field_weight <= 0.0 {
                return None;
            }
            if field_weight < 3.0 {
                let mut effective_base = base_prob;
                if tier >= 1
                    && (key.contains("_nsfw")
                        || key.starts_with("outfit_nsfw")
                        || key.starts_with("pose_nsfw"))
                    && effective_base < 0.9
                {
                    effective_base = 0.9;
                }
                let limit = section_weight.min(3.0);
                let p = (effective_base * limit * field_weight).clamp(0.0, 1.0);
                if rng.float64() > p {
                    return None;
                }
            }
        }
        let mut candidates: Vec<WeightedItem> = Vec::new();
        for option in &field.opts {
            if option.level > tier {
                continue;
            }
            let option_weight = w.option_weight(&key, &option.tags);
            if option_weight <= 0.0 {
                continue;
            }
            candidates.push(WeightedItem {
                option: option.clone(),
                weight: option_weight,
            });
        }
        if candidates.is_empty() {
            return None;
        }
        let forced: Vec<WeightedItem> = candidates
            .iter()
            .filter(|candidate| candidate.weight >= 3.0)
            .cloned()
            .collect();
        let mut chosen: Vec<super::dataset::PoolOption> = Vec::new();
        if field.kind == "multi" {
            let mut max_count = field.max.max(1) as usize;
            if max_count > candidates.len() {
                max_count = candidates.len();
            }
            let mut min_count = field.min.max(0) as usize;
            if min_count > max_count {
                min_count = max_count;
            }
            if !forced.is_empty() {
                let limit = max_count.min(forced.len());
                for item in &forced[..limit] {
                    chosen.push(item.option.clone());
                }
            }
            let mut rest: Vec<WeightedItem> = candidates
                .iter()
                .filter(|candidate| {
                    !chosen.iter().any(|picked| {
                        picked.tags == candidate.option.tags && picked.zh == candidate.option.zh
                    })
                })
                .cloned()
                .collect();
            let mut target = min_count;
            if max_count > min_count {
                target = min_count + rng.intn(max_count - min_count + 1);
            }
            if target < chosen.len() {
                target = chosen.len();
            }
            while chosen.len() < target && !rest.is_empty() {
                let Some(pick) = weighted_pick(rng, &rest) else {
                    break;
                };
                rest.retain(|item| !(item.option.tags == pick.tags && item.option.zh == pick.zh));
                chosen.push(pick);
            }
        } else {
            let pool: &[WeightedItem] = if !forced.is_empty() {
                &forced
            } else {
                &candidates
            };
            let pick = weighted_pick(rng, pool)?;
            chosen.push(pick);
        }
        let mut tags: Vec<String> = Vec::new();
        let mut zh: Vec<String> = Vec::new();
        let mut level = 0;
        for option in &chosen {
            tags.extend(split_tags(&option.tags));
            if !option.zh.is_empty() {
                zh.push(option.zh.clone());
            }
            if option.level > level {
                level = option.level;
            }
        }
        if tags.is_empty() {
            return None;
        }
        Some(PickedField {
            key,
            zh,
            tags,
            level,
            slot,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn process_section(
        &self,
        rng: &mut GoRand,
        section: &Section,
        tier: i32,
        w: &Weights,
        forced_slots: &HashMap<String, SlotValue>,
        suppressed_slots: &HashSet<String>,
        base_prob: f64,
        disabled: &HashSet<String>,
        suppressed_fields: &HashSet<String>,
    ) -> Option<Chunk> {
        if disabled.contains(&section.id) {
            return None;
        }
        if section.floor > tier {
            return None;
        }
        let has_required = section.fields.iter().any(|field| field.req);
        let section_weight = match w.sections.get(&section.id) {
            Some(value) if *value < 0.0 => 0.0,
            Some(value) => *value,
            None => section.weight,
        };
        if section_weight <= 0.0 && !has_required {
            return None;
        }
        let mut tags: Vec<String> = Vec::new();
        let mut zh: Vec<String> = Vec::new();
        let mut level = 0;
        let mut used_fields: Vec<String> = Vec::new();
        let mut local_suppressed = suppressed_slots.clone();
        for field in &section.fields {
            let Some(result) = self.pick_field(
                rng,
                field,
                tier,
                w,
                forced_slots,
                &local_suppressed,
                base_prob,
                section_weight,
                suppressed_fields,
            ) else {
                continue;
            };
            tags.extend(result.tags);
            for item in result.zh {
                if !item.is_empty() {
                    zh.push(item);
                }
            }
            if result.level > level {
                level = result.level;
            }
            used_fields.push(result.key);
            if result.slot == "dress" {
                local_suppressed.insert("top".to_owned());
                local_suppressed.insert("bottom".to_owned());
            }
        }
        if tags.is_empty() && zh.is_empty() {
            return None;
        }
        Some(Chunk {
            id: section.id.clone(),
            zh,
            tags,
            level,
            required: has_required,
            keep: false,
            no_cap: false,
            fields: Some(used_fields),
        })
    }

    fn filter_by_tier(&self, tags: &[String], tier: i32) -> (Vec<String>, Vec<String>) {
        let mut kept = Vec::new();
        let mut dropped = Vec::new();
        for tag in tags {
            if tier >= 99 || self.tag_level(tag) <= tier {
                kept.push(tag.clone());
            } else {
                dropped.push(tag.clone());
            }
        }
        (kept, dropped)
    }

    fn core_field_of(&self, tag: &str) -> String {
        let normalized = norm_tag(tag);
        if let Some(fields) = self.ds.tag_fields.get(&normalized) {
            if !fields.is_empty() {
                let mut best = String::new();
                let mut best_index = 99usize;
                for field in fields {
                    let index = CORE_FIELD_ORDER
                        .iter()
                        .position(|name| name == field)
                        .unwrap_or(99);
                    if index < best_index {
                        best_index = index;
                        best = field.clone();
                    }
                }
                return best;
            }
        }
        if HAIR_LENGTH_RE.is_match(&normalized) {
            return "hair.length".to_owned();
        }
        if HAIR_COLOR_RE.is_match(&normalized) {
            return "hair.color".to_owned();
        }
        if EYE_COLOR_RE.is_match(&normalized) {
            return "face.eye_color".to_owned();
        }
        if STYLEISH_RE.is_match(&normalized) {
            return "hair.style".to_owned();
        }
        if HAIR_ACC_RE.is_match(&normalized) {
            return "hair.acc".to_owned();
        }
        if FEATURE_RE.is_match(&normalized) {
            return "face.feature".to_owned();
        }
        String::new()
    }

    fn core_candidates(&self, character: &Character, tier: i32) -> Vec<String> {
        let mut raw: Vec<String> = Vec::new();
        for piece in TAG_SPLIT_RE.split(&character.core) {
            let tag = norm_tag(piece);
            if !tag.is_empty() && !COUNT_TAG_RE.is_match(&tag) {
                raw.push(tag);
            }
        }
        let (mut kept, _) = self.filter_by_tier(&raw, tier);
        if tier <= 0 {
            kept.retain(|tag| !CORE_SFW_DENY.contains(&tag.as_str()));
        }
        dedupe(&kept)
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_core(
        &self,
        role_chars: &[&Character],
        tier: i32,
        mode: &str,
        state: &State,
        suppressed_fields: &mut HashSet<String>,
        disabled: &mut HashSet<String>,
        notes: &mut Vec<String>,
        locked: &HashSet<String>,
        outfit_style: &str,
        w: &Weights,
    ) -> Option<Chunk> {
        if mode != "完整核心" || role_chars.is_empty() {
            return None;
        }
        let mut chosen_char: Option<&Character> = None;
        let mut chosen_tags: Vec<String> = Vec::new();
        for character in role_chars {
            let tags = self.core_candidates(character, tier);
            if !tags.is_empty() {
                chosen_char = Some(character);
                chosen_tags = tags;
                break;
            }
        }
        let Some(chosen_char) = chosen_char else {
            notes.push("角色没有 core_tags，回退到发色/瞳色外观".to_owned());
            return None;
        };
        let explicit_style = !outfit_style.is_empty() && outfit_style != "随机";
        let override_top = state.overrides.get("top").map(String::as_str).unwrap_or("");
        let override_bottom = state
            .overrides
            .get("bottom")
            .map(String::as_str)
            .unwrap_or("");
        let user_outfit = !state.active_outfit.is_empty()
            || !override_top.is_empty()
            || !override_bottom.is_empty()
            || explicit_style;
        let full_outfits: Vec<&String> = chosen_tags
            .iter()
            .filter(|tag| OUTFIT_STRONG_RE.is_match(tag))
            .collect();
        let mut has_char_outfit = !full_outfits.is_empty();
        for tag in &chosen_tags {
            if is_outfit_tag(tag) {
                has_char_outfit = true;
                break;
            }
        }
        let use_outfit = has_char_outfit && !user_outfit;
        let chosen_full: &str = full_outfits.first().map(|s| s.as_str()).unwrap_or("");
        let mut buckets: HashMap<String, Vec<String>> = HashMap::new();
        let mut outfit_tags: Vec<String> = Vec::new();
        let mut extra: Vec<String> = Vec::new();
        for tag in &chosen_tags {
            let field = self.core_field_of(tag);
            if !field.is_empty() && locked.contains(&field) {
                continue;
            }
            if w.tag_weight(tag) <= 0.0 {
                continue;
            }
            if !field.is_empty() && w.field_weight(&field) <= 0.0 {
                continue;
            }
            if user_outfit && is_outfit_tag(tag) {
                continue;
            }
            if !override_top.is_empty() && OUTFIT_TOP_RE.is_match(tag) {
                continue;
            }
            if !override_bottom.is_empty() && OUTFIT_BOTTOM_RE.is_match(tag) {
                continue;
            }
            if !field.is_empty() {
                let limit = if CORE_MULTI_FIELDS.contains(&field.as_str()) {
                    2
                } else {
                    1
                };
                let bucket = buckets.entry(field).or_default();
                if bucket.len() < limit {
                    bucket.push(tag.clone());
                } else {
                    extra.push(tag.clone());
                }
                continue;
            }
            if is_outfit_tag(tag) {
                if use_outfit {
                    if !chosen_full.is_empty()
                        && OUTFIT_STRONG_RE.is_match(tag)
                        && tag != chosen_full
                    {
                        continue;
                    }
                    outfit_tags.push(tag.clone());
                }
            } else {
                extra.push(tag.clone());
            }
        }
        for other in role_chars {
            if std::ptr::eq(*other, chosen_char) {
                continue;
            }
            for tag in self.core_candidates(other, tier) {
                if !self.core_field_of(&tag).is_empty() || is_outfit_tag(&tag) {
                    continue;
                }
                if w.tag_weight(&tag) <= 0.0 {
                    continue;
                }
                if !extra.contains(&tag) {
                    extra.push(tag);
                }
            }
        }
        let mut ordered: Vec<String> = Vec::new();
        for field in CORE_FIELD_ORDER {
            if let Some(tags) = buckets.get(field) {
                ordered.extend(tags.iter().cloned());
            }
        }
        ordered.extend(outfit_tags.iter().cloned());
        ordered.extend(extra);
        let ordered = dedupe(&ordered);
        if ordered.is_empty() {
            return None;
        }
        for field in buckets.keys() {
            if !locked.contains(field) && w.field_weight(field) > 0.0 {
                suppressed_fields.insert(field.clone());
            }
        }
        if use_outfit && !outfit_tags.is_empty() {
            disabled.insert("outfit".to_owned());
            disabled.insert("outfit_nsfw".to_owned());
            notes.push("角色官方服饰接管，服装库已跳过".to_owned());
        } else if user_outfit && has_char_outfit {
            notes.push("已启用服装库覆盖，跳过角色官方服饰".to_owned());
        }
        let mut level = 0;
        for tag in &ordered {
            let value = self.tag_level(tag);
            if value > level {
                level = value;
            }
        }
        let zh_name = if chosen_char.zh.is_empty() {
            chosen_char.tag.clone()
        } else {
            chosen_char.zh.clone()
        };
        Some(Chunk {
            id: "__character_core__".to_owned(),
            zh: vec![zh_name],
            tags: ordered,
            level,
            required: true,
            keep: true,
            no_cap: false,
            fields: None,
        })
    }

    fn trim_core_to_cap(
        &self,
        chunks: &mut Vec<Chunk>,
        cap: i32,
        suppressed_fields: &mut HashSet<String>,
        dropped: &mut Vec<String>,
    ) {
        let Some(core_idx) = chunks
            .iter()
            .position(|item| item.id == "__character_core__")
        else {
            return;
        };
        let prefix_ids = [
            "__quality__",
            "__rating__",
            "count",
            "__character__",
            "__artist__",
            "__character_core__",
        ];
        let total = |chunks: &[Chunk]| -> i32 {
            chunks
                .iter()
                .filter(|item| prefix_ids.contains(&item.id.as_str()) || item.keep)
                .map(|item| item.tags.len() as i32)
                .sum()
        };
        while total(chunks) > cap && !chunks[core_idx].tags.is_empty() {
            let tag = chunks[core_idx].tags.pop().expect("non-empty tags");
            dropped.push(tag.clone());
            let field = self.core_field_of(&tag);
            if !field.is_empty() {
                let still = chunks[core_idx]
                    .tags
                    .iter()
                    .any(|rest| self.core_field_of(rest) == field);
                if !still {
                    suppressed_fields.remove(&field);
                }
            }
        }
        if chunks[core_idx].tags.is_empty() {
            chunks.remove(core_idx);
        }
        while total(chunks) > cap {
            let Some(target_idx) = chunks
                .iter()
                .rposition(|item| item.id == "outfit" && !item.tags.is_empty())
            else {
                break;
            };
            let tag = chunks[target_idx].tags.pop().expect("non-empty tags");
            dropped.push(tag);
            if chunks[target_idx].tags.is_empty() {
                chunks.remove(target_idx);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn summary(
        &self,
        chunks: &[Chunk],
        role_zh: &[String],
        scene_zh: &str,
        outfit_zh: &str,
        scene_tags: &HashSet<String>,
        outfit_tags: &HashSet<String>,
        final_tags: &[String],
    ) -> String {
        let final_set: HashSet<&String> = final_tags.iter().collect();
        let mut outfit_zh = outfit_zh.to_owned();
        let mut scene_zh = scene_zh.to_owned();
        if !outfit_zh.is_empty()
            && !outfit_tags.is_empty()
            && !outfit_tags.iter().any(|tag| final_set.contains(tag))
        {
            outfit_zh.clear();
        }
        if !scene_zh.is_empty()
            && !scene_tags.is_empty()
            && !scene_tags.iter().any(|tag| final_set.contains(tag))
        {
            scene_zh.clear();
        }
        let mut items: Vec<String> = Vec::new();
        for value in role_zh {
            if !value.is_empty() {
                items.push(value.clone());
            }
        }
        if !outfit_zh.is_empty() {
            items.push(outfit_zh);
        }
        if !scene_zh.is_empty() {
            items.push(scene_zh);
        }
        for item in chunks {
            for zh in &item.zh {
                if !zh.is_empty() && !items.contains(zh) {
                    items.push(zh.clone());
                }
            }
        }
        let mut seen: HashSet<String> = HashSet::new();
        let mut out: Vec<String> = Vec::new();
        for item in items {
            if seen.insert(item.clone()) {
                out.push(item);
            }
        }
        if out.len() > 14 {
            out.truncate(14);
        }
        out.join(" · ")
    }

    /// 按档位抽取一段提示词（对齐 Go `Engine.Roll`）。
    pub fn roll(&mut self, params: &Map<String, Value>) -> Value {
        let ds = Arc::clone(&self.ds);
        let mut level_key = as_string(params.get("nsfw_level"), "sfw");
        if level_num_key(&level_key).is_none() {
            level_key = "sfw".to_owned();
        }
        let tier = level_num_key(&level_key).unwrap_or(0);

        let raw_seed = as_int(params.get("seed"), -1);
        let (seed, mut rng, seed_auto) = if raw_seed < 0 {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos() as i64)
                .unwrap_or(0);
            let seed = (nanos % 2147483645) + 1;
            (seed, GoRand::new(seed), true)
        } else {
            (raw_seed, GoRand::new(raw_seed), false)
        };

        let base_prob = as_float(params.get("base_prob"), 0.6).clamp(0.0, 1.0);
        let mut appearance_mode = as_string(params.get("appearance_mode"), "完整核心");
        if appearance_mode != "完整核心"
            && appearance_mode != "仅发色瞳色"
            && appearance_mode != "关闭"
        {
            appearance_mode = "完整核心".to_owned();
        }
        if !as_bool(params.get("appearance_follow"), true) {
            appearance_mode = "关闭".to_owned();
        }
        let outfit_prob = (as_int(params.get("outfit_prob"), 60) as f64 / 100.0).clamp(0.0, 1.0);
        let avoid_repeat = as_bool(params.get("avoid_repeat"), false);
        let negative_profile = as_string(params.get("negative_profile"), "自动（按档位）");
        let negative_extra = as_string(params.get("negative_extra"), "");
        let rating_on = as_bool(params.get("rating_tag"), true);
        let avoid_outfit = if avoid_repeat {
            self.last_outfit.clone()
        } else {
            String::new()
        };
        let avoid_scene = if avoid_repeat {
            self.last_scene.clone()
        } else {
            String::new()
        };
        let tag_cap = resolve_tag_cap(params.get("tag_cap"), tier);
        let mut w = parse_weights(params.get("weights_json"));

        let mut disabled: HashSet<String> = HashSet::new();
        for item in as_string(params.get("disabled_sections"), "").split(',') {
            let trimmed = item.trim();
            if !trimmed.is_empty() {
                disabled.insert(trimmed.to_owned());
            }
        }
        let mut lock_fields: HashSet<String> = HashSet::new();
        for item in as_string(params.get("lock_fields"), "").split(',') {
            let trimmed = item.trim();
            if !trimmed.is_empty() {
                lock_fields.insert(trimmed.to_owned());
                w.fields.entry(trimmed.to_owned()).or_insert(3.0);
            }
        }

        let mut notes: Vec<String> = Vec::new();
        let mut dropped: Vec<String> = Vec::new();
        let mut forced_slots: HashMap<String, SlotValue> = HashMap::new();
        let mut suppressed_slots: HashSet<String> = HashSet::new();
        let mut suppressed_fields: HashSet<String> = HashSet::new();
        let mut chunk_map: HashMap<String, Chunk> = HashMap::new();

        let mut role_inputs = self.split_roles(&as_string(params.get("selected_roles"), ""));
        if role_inputs.is_empty() {
            role_inputs = self.split_roles(&as_string(params.get("force_role"), ""));
        }
        let mut role_chars: Vec<&Character> = Vec::new();
        let mut unknown_roles: Vec<String> = Vec::new();
        if !role_inputs.is_empty() {
            let (found, unknown) = self.match_characters(&role_inputs);
            role_chars = found;
            unknown_roles = unknown;
        }
        if role_chars.is_empty()
            && unknown_roles.is_empty()
            && as_bool(params.get("role_pick"), false)
        {
            let works: HashSet<String> = self
                .split_roles(&as_string(params.get("role_works"), ""))
                .iter()
                .map(|item| norm_tag(item))
                .collect();
            let mut pool: Vec<&Character> = Vec::new();
            for character in &ds.characters {
                if !works.is_empty()
                    && !works.contains(&norm_tag(&character.work))
                    && !works.contains(&norm_tag(&character.work_zh))
                {
                    continue;
                }
                if character.level <= tier {
                    pool.push(character);
                }
            }
            if !pool.is_empty() {
                role_chars = vec![pool[rng.intn(pool.len())]];
            }
        }
        if role_chars.len() > 2 {
            role_chars.truncate(2);
            notes.push("角色超过 2 位，已截断".to_owned());
        }

        let mut role_tags: Vec<String> = Vec::new();
        let mut role_zh: Vec<String> = Vec::new();
        let mut appearance_tags: Vec<String> = Vec::new();
        for character in &role_chars {
            role_tags.extend(split_tags(&character.tag));
            if !character.work.is_empty() {
                role_tags.extend(split_tags(&character.work));
            }
            let name = if character.zh.is_empty() {
                character.tag.clone()
            } else {
                character.zh.clone()
            };
            role_zh.push(name);
        }
        for raw in &unknown_roles {
            role_tags.extend(split_tags(raw));
            role_zh.push(raw.clone());
        }

        let mut state = self.state.clone_state();
        if let Some(value) = params.get("active_outfit") {
            state.active_outfit = as_string(Some(value), "");
        }
        if let Some(Value::Object(overrides)) = params.get("overrides") {
            for key in ["top", "bottom"] {
                if let Some(value) = overrides.get(key) {
                    state
                        .overrides
                        .insert(key.to_owned(), as_string(Some(value), ""));
                }
            }
        }

        for character in &role_chars {
            if character.core.contains("1boy") {
                suppressed_fields.insert("body.breasts".to_owned());
                suppressed_fields.insert("makeup.lips".to_owned());
                suppressed_fields.insert("makeup.eyes".to_owned());
                suppressed_fields.insert("makeup.detail".to_owned());
                break;
            }
        }
        let mut core_chunk: Option<Chunk> = None;
        if !role_chars.is_empty() && appearance_mode == "完整核心" {
            core_chunk = self.apply_core(
                &role_chars,
                tier,
                &appearance_mode,
                &state,
                &mut suppressed_fields,
                &mut disabled,
                &mut notes,
                &lock_fields,
                &as_string(params.get("outfit_style"), "随机"),
                &w,
            );
        }
        if !role_chars.is_empty() && core_chunk.is_none() && appearance_mode != "关闭" {
            for character in &role_chars {
                for tag in character.appearance_tags() {
                    let normalized = norm_tag(tag);
                    if normalized.is_empty() {
                        continue;
                    }
                    if self.tag_is_hair_color(&normalized) {
                        forced_slots
                            .entry("hair.color".to_owned())
                            .or_insert_with(|| SlotValue {
                                zh: character.zh.clone(),
                                tags: normalized.clone(),
                                level: character.level,
                            });
                    } else if self.tag_is_eye_color(&normalized) {
                        forced_slots
                            .entry("face.eye_color".to_owned())
                            .or_insert_with(|| SlotValue {
                                zh: character.zh.clone(),
                                tags: normalized.clone(),
                                level: character.level,
                            });
                    } else {
                        appearance_tags.extend(split_tags(&normalized));
                    }
                }
                for tag in character.outfit_tags() {
                    appearance_tags.extend(split_tags(tag));
                }
            }
        }

        let scene = self.resolve_scene(
            &ds,
            &mut rng,
            tier,
            as_bool(params.get("scene_pick"), false),
            &as_string(params.get("pick_pool_ids"), ""),
            &avoid_scene,
        );
        let mut scene_zh = String::new();
        let mut scene_extra: Vec<String> = Vec::new();
        let mut scene_tag_set: HashSet<String> = HashSet::new();
        if let Some(scene) = scene {
            scene_zh = if scene.zh.is_empty() {
                scene.id.clone()
            } else {
                scene.zh.clone()
            };
            for (slot, value) in &scene.tags {
                if slot == "extra" {
                    scene_extra.extend(split_tags(value));
                    continue;
                }
                forced_slots.insert(
                    slot.clone(),
                    SlotValue {
                        zh: scene_zh.clone(),
                        tags: value.clone(),
                        level: scene.level,
                    },
                );
                for tag in split_tags(value) {
                    scene_tag_set.insert(tag);
                }
            }
            scene_extra.extend(split_tags(&scene.extra));
            for tag in &scene_extra {
                scene_tag_set.insert(tag.clone());
            }
        }

        let mut outfit: Option<&Outfit> = None;
        if !disabled.contains("outfit") {
            outfit = self.resolve_outfit(
                &ds,
                &mut rng,
                tier,
                &as_string(params.get("outfit_style"), "随机"),
                &state,
                outfit_prob,
                &avoid_outfit,
            );
        }
        let mut outfit_zh = String::new();
        let mut outfit_tag_set: HashSet<String> = HashSet::new();
        let mut outfit_core_set: HashSet<String> = HashSet::new();
        if let Some(outfit) = outfit {
            outfit_zh = if outfit.zh.is_empty() {
                outfit.id.clone()
            } else {
                outfit.zh.clone()
            };
            for (slot, value) in &outfit.tags {
                forced_slots.insert(
                    slot.clone(),
                    SlotValue {
                        zh: outfit_zh.clone(),
                        tags: value.clone(),
                        level: outfit.level,
                    },
                );
                for tag in split_tags(value) {
                    outfit_tag_set.insert(tag.clone());
                    if slot == "top" || slot == "bottom" || slot == "dress" || slot == "outer" {
                        outfit_core_set.insert(tag);
                    }
                }
            }
            if outfit.tags.contains_key("dress") {
                suppressed_slots.insert("top".to_owned());
                suppressed_slots.insert("bottom".to_owned());
            } else if outfit.tags.contains_key("top") || outfit.tags.contains_key("bottom") {
                suppressed_slots.insert("dress".to_owned());
            }
        }
        let override_top = state.overrides.get("top").cloned().unwrap_or_default();
        if !override_top.is_empty() {
            let level = self.tag_level(&override_top);
            forced_slots.insert(
                "top".to_owned(),
                SlotValue {
                    zh: "上装覆盖".to_owned(),
                    tags: override_top,
                    level,
                },
            );
            suppressed_slots.insert("dress".to_owned());
        }
        let override_bottom = state.overrides.get("bottom").cloned().unwrap_or_default();
        if !override_bottom.is_empty() {
            let level = self.tag_level(&override_bottom);
            forced_slots.insert(
                "bottom".to_owned(),
                SlotValue {
                    zh: "下装覆盖".to_owned(),
                    tags: override_bottom,
                    level,
                },
            );
            suppressed_slots.insert("dress".to_owned());
        }

        chunk_map.insert(
            "__lazypos__".to_owned(),
            Chunk {
                id: "__lazypos__".to_owned(),
                zh: vec!["lazypos 必加".to_owned()],
                tags: vec!["lazypos".to_owned()],
                level: 0,
                required: true,
                keep: true,
                no_cap: true,
                fields: None,
            },
        );

        let quality_name = as_string(params.get("quality_profile"), "NoobAI 标准");
        let quality_text = quality_tags(&quality_name).unwrap_or(QUALITY_PROFILES[0].tags);
        let quality_tags_list = split_tags(quality_text);
        if !quality_tags_list.is_empty() {
            let zh = if quality_name != "不加画质串" {
                vec![quality_name.clone()]
            } else {
                Vec::new()
            };
            chunk_map.insert(
                "__quality__".to_owned(),
                Chunk {
                    id: "__quality__".to_owned(),
                    zh,
                    tags: quality_tags_list,
                    level: 0,
                    required: true,
                    keep: true,
                    no_cap: false,
                    fields: None,
                },
            );
        }

        let rating_tag = if rating_on {
            rating_for(&level_key, &quality_name)
        } else {
            String::new()
        };
        if !rating_tag.is_empty() {
            let level = self.tag_level(&rating_tag);
            chunk_map.insert(
                "__rating__".to_owned(),
                Chunk {
                    id: "__rating__".to_owned(),
                    zh: Vec::new(),
                    tags: vec![rating_tag.clone()],
                    level,
                    required: true,
                    keep: true,
                    no_cap: false,
                    fields: None,
                },
            );
        }

        let mut count_override: Option<SlotValue> = None;
        if role_chars.len() >= 2 {
            let males = role_chars
                .iter()
                .filter(|character| character.core.contains("1boy"))
                .count();
            if males == role_chars.len() {
                count_override = Some(SlotValue {
                    zh: "双男".to_owned(),
                    tags: "2boys".to_owned(),
                    level: 0,
                });
            } else if males > 0 {
                count_override = Some(SlotValue {
                    zh: "一男一女".to_owned(),
                    tags: "1boy, 1girl".to_owned(),
                    level: 0,
                });
            } else {
                count_override = Some(SlotValue {
                    zh: "双女".to_owned(),
                    tags: "2girls".to_owned(),
                    level: 0,
                });
            }
        }

        for section in &ds.sections {
            let Some(mut result) = self.process_section(
                &mut rng,
                section,
                tier,
                &w,
                &forced_slots,
                &suppressed_slots,
                base_prob,
                &disabled,
                &suppressed_fields,
            ) else {
                continue;
            };
            if section.id == "outfit" {
                result.keep = true;
            }
            chunk_map.insert(section.id.clone(), result);
        }

        let subject_zh = self.count_subject_labels();
        let subject_tags = self.count_subject_tags();
        if let Some(override_value) = &count_override {
            let base = chunk_map.get("count").cloned().unwrap_or(Chunk {
                id: "count".to_owned(),
                zh: Vec::new(),
                tags: Vec::new(),
                level: 0,
                required: true,
                keep: false,
                no_cap: false,
                fields: None,
            });
            let keep: Vec<String> = base
                .tags
                .iter()
                .filter(|tag| !subject_tags.contains(*tag))
                .cloned()
                .collect();
            let zh_keep: Vec<String> = base
                .zh
                .iter()
                .filter(|zh| !subject_zh.contains(*zh))
                .cloned()
                .collect();
            let mut tags = split_tags(&override_value.tags);
            tags.extend(keep);
            let mut zh = vec![override_value.zh.clone()];
            zh.extend(zh_keep);
            chunk_map.insert(
                "count".to_owned(),
                Chunk {
                    id: "count".to_owned(),
                    zh,
                    tags,
                    level: 0,
                    required: true,
                    keep: true,
                    no_cap: base.no_cap,
                    fields: base.fields,
                },
            );
        } else if !role_chars.is_empty() {
            if let Some(base) = chunk_map.get("count").cloned() {
                let is_male = role_chars
                    .iter()
                    .any(|character| character.core.contains("1boy"));
                let (count_tag, count_zh) = if is_male {
                    ("1boy", "单人男主")
                } else {
                    ("1girl", "单人少女")
                };
                let keep: Vec<String> = base
                    .tags
                    .iter()
                    .filter(|tag| !subject_tags.contains(*tag))
                    .cloned()
                    .collect();
                let zh_keep: Vec<String> = base
                    .zh
                    .iter()
                    .filter(|zh| !subject_zh.contains(*zh))
                    .cloned()
                    .collect();
                let mut tags = vec![count_tag.to_owned(), "solo".to_owned()];
                tags.extend(keep);
                let mut zh = vec![count_zh.to_owned()];
                zh.extend(zh_keep);
                chunk_map.insert(
                    "count".to_owned(),
                    Chunk {
                        id: "count".to_owned(),
                        zh,
                        tags,
                        level: 0,
                        required: true,
                        keep: true,
                        no_cap: base.no_cap,
                        fields: base.fields,
                    },
                );
            }
        }

        if !role_tags.is_empty() {
            chunk_map.insert(
                "__character__".to_owned(),
                Chunk {
                    id: "__character__".to_owned(),
                    zh: role_zh.clone(),
                    tags: dedupe(&role_tags),
                    level: 0,
                    required: true,
                    keep: true,
                    no_cap: false,
                    fields: None,
                },
            );
        }

        let mut artist_inputs = self.split_roles(&as_string(params.get("selected_artists"), ""));
        if artist_inputs.is_empty() {
            artist_inputs = self.split_roles(&as_string(params.get("force_artist"), ""));
        }
        let mut artist_items: Vec<(String, String)> = Vec::new();
        if !artist_inputs.is_empty() {
            for raw in &artist_inputs {
                let raw_l = norm_tag(raw).to_lowercase();
                if let Some(hit) = ds.artist_by_tag(&raw_l) {
                    artist_items.push((hit.tag.clone(), hit.zh.clone()));
                } else {
                    artist_items.push((raw.clone(), raw.clone()));
                }
            }
        } else if as_bool(params.get("artist_pick"), false) {
            let artist_scope = as_string(params.get("artist_scope"), "curated").to_lowercase();
            let mut artist_pool: Vec<&super::dataset::Artist> = Vec::new();
            if artist_scope == "all" {
                let index = ds.artist_index();
                artist_pool.extend(index.rows.iter().map(|&idx| &index.all[idx]));
            } else {
                artist_pool.extend(ds.artists.iter());
            }
            let art_style = as_string(params.get("artist_style"), "随机");
            if !art_style.is_empty()
                && art_style != "随机"
                && art_style != "不限"
                && art_style != "全部"
            {
                let filtered: Vec<&super::dataset::Artist> = artist_pool
                    .iter()
                    .copied()
                    .filter(|artist| artist.style == art_style)
                    .collect();
                if !filtered.is_empty() {
                    artist_pool = filtered;
                }
            }
            if !artist_pool.is_empty() {
                let chosen = artist_pool[rng.intn(artist_pool.len())];
                artist_items.push((chosen.tag.clone(), chosen.zh.clone()));
            }
        }
        let mut artist_tags: Vec<String> = Vec::new();
        let mut artist_zh: Vec<String> = Vec::new();
        for (tag, zh) in &artist_items {
            artist_tags.extend(split_tags(tag));
            let zh = if zh.is_empty() {
                tag.clone()
            } else {
                zh.clone()
            };
            artist_zh.push(zh);
        }
        if !artist_tags.is_empty() {
            let zh_list: Vec<String> = artist_zh.iter().map(|z| format!("画师: {z}")).collect();
            chunk_map.insert(
                "__artist__".to_owned(),
                Chunk {
                    id: "__artist__".to_owned(),
                    zh: zh_list,
                    tags: dedupe(&artist_tags),
                    level: 0,
                    required: true,
                    keep: true,
                    no_cap: false,
                    fields: Some(Vec::new()),
                },
            );
            chunk_map.remove("artist");
        }

        if let Some(core_chunk) = core_chunk {
            chunk_map.insert("__character_core__".to_owned(), core_chunk);
        }
        if !appearance_tags.is_empty() {
            let appearance_tags = dedupe(&appearance_tags);
            let mut level = 0;
            for tag in &appearance_tags {
                let value = self.tag_level(tag);
                if value > level {
                    level = value;
                }
            }
            chunk_map.insert(
                "__appearance__".to_owned(),
                Chunk {
                    id: "__appearance__".to_owned(),
                    zh: Vec::new(),
                    tags: appearance_tags,
                    level,
                    required: true,
                    keep: false,
                    no_cap: false,
                    fields: None,
                },
            );
        }
        if !scene_extra.is_empty() {
            let level = scene.map(|s| s.level).unwrap_or(0);
            let zh = if !scene_zh.is_empty() {
                vec![scene_zh.clone()]
            } else {
                Vec::new()
            };
            chunk_map.insert(
                "__scene_extra__".to_owned(),
                Chunk {
                    id: "__scene_extra__".to_owned(),
                    zh,
                    tags: dedupe(&scene_extra),
                    level,
                    required: false,
                    keep: false,
                    no_cap: false,
                    fields: None,
                },
            );
        }
        let extra_tags = split_tags(&as_string(params.get("extra_body"), ""));
        if !extra_tags.is_empty() {
            let (kept, removed) = self.filter_by_tier(&extra_tags, tier);
            if !removed.is_empty() {
                notes.push(format!(
                    "extra_body 有 {} 个标签超出档位，已剔除",
                    removed.len()
                ));
                dropped.extend(removed);
            }
            if !kept.is_empty() {
                let mut level = 0;
                for tag in &kept {
                    let value = self.tag_level(tag);
                    if value > level {
                        level = value;
                    }
                }
                chunk_map.insert(
                    "__extra__".to_owned(),
                    Chunk {
                        id: "__extra__".to_owned(),
                        zh: Vec::new(),
                        tags: kept,
                        level,
                        required: true,
                        keep: false,
                        no_cap: true,
                        fields: None,
                    },
                );
            }
        }

        let order = [
            "__lazypos__",
            "__quality__",
            "__rating__",
            "quality",
            "count",
            "__character__",
            "__artist__",
            "artist",
            "__character_core__",
            "hair",
            "face",
            "body",
            "makeup",
            "outfit",
            "outfit_nsfw",
            "pose",
            "__appearance__",
            "pose_nsfw",
            "scene",
            "__scene_extra__",
            "lighting",
            "camera",
            "style",
            "__extra__",
        ];
        let mut chunks: Vec<Chunk> = Vec::new();
        let mut used: HashSet<String> = HashSet::new();
        for key in order {
            if let Some(item) = chunk_map.get(key) {
                chunks.push(item.clone());
                used.insert(key.to_owned());
            }
        }
        let mut leftovers: Vec<String> = chunk_map
            .keys()
            .filter(|key| !used.contains(*key))
            .cloned()
            .collect();
        leftovers.sort();
        for key in leftovers {
            if let Some(item) = chunk_map.get(&key) {
                chunks.push(item.clone());
            }
        }

        self.trim_core_to_cap(&mut chunks, tag_cap, &mut suppressed_fields, &mut dropped);

        let mut clean_chunks: Vec<Chunk> = Vec::new();
        for mut item in chunks {
            let (kept, removed) = self.filter_by_tier(&item.tags, tier);
            if !removed.is_empty() {
                if item.required {
                    notes.push(format!(
                        "{} 含 {} 个超档标签，已剔除",
                        item.id,
                        removed.len()
                    ));
                }
                dropped.extend(removed);
            }
            if !kept.is_empty() {
                item.tags = kept;
                clean_chunks.push(item);
            }
        }

        let flat = apply_mutex(&chunk_tokens(&clean_chunks));
        let mut remaining = flat;
        for item in &mut clean_chunks {
            let mut new_tags: Vec<String> = Vec::new();
            for tag in &item.tags {
                let normalized = norm_tag(tag);
                if let Some(index) = remaining.iter().position(|rest| *rest == normalized) {
                    new_tags.push(normalized);
                    remaining.remove(index);
                }
            }
            item.tags = dedupe(&new_tags);
        }
        clean_chunks.retain(|item| !item.tags.is_empty());

        apply_cap(&mut clean_chunks, tag_cap, &mut dropped);

        let tags = dedupe(&chunk_tokens(&clean_chunks));
        let text = tags.join(", ");

        let tokens_est = estimate_tokens(&text);
        let token_chunks = split_token_chunks(&tags, TOKEN_LIMIT);
        let token_warn = tokens_est > TOKEN_LIMIT;
        if token_warn {
            notes.push(format!(
                "提示词约 {tokens_est} token，超过 75，已分 {} 段",
                token_chunks.len()
            ));
        }
        let negative = negative_for(&negative_profile, tier, &negative_extra);
        if avoid_repeat {
            self.last_outfit = outfit.map(|o| o.id.clone()).unwrap_or_default();
            self.last_scene = scene.map(|s| s.id.clone()).unwrap_or_default();
        }

        let mut real_level = 0;
        for item in &clean_chunks {
            if item.level > real_level {
                real_level = item.level;
            }
        }
        for tag in &tags {
            let value = self.tag_level(tag);
            if value > real_level {
                real_level = value;
            }
        }
        if real_level > tier && tier < 99 {
            notes.push(format!(
                "成品档位 {} 高于目标 {}",
                level_label(real_level),
                level_label(tier)
            ));
        }

        let checks = vec![
            json!({"id": "quality", "ok": chunk_map.contains_key("__quality__"), "msg": "画质串"}),
            json!({"id": "count", "ok": chunk_map.contains_key("count"), "msg": "人数与取景"}),
            json!({"id": "dedupe", "ok": tags.len() == unique_strings(&tags).len(), "msg": "重复标签"}),
            json!({"id": "level", "ok": real_level <= tier || tier >= 99, "msg": format!("落档 {} / 目标 {}", level_label(real_level), level_label(tier))}),
            json!({"id": "cap", "ok": tags.len() <= tag_cap as usize || any_no_cap(&clean_chunks), "msg": format!("标签 {} / 上限 {}", tags.len(), tag_cap)}),
            json!({"id": "conflict", "ok": true, "msg": "互斥"}),
        ];
        let ok_count = checks
            .iter()
            .filter(|check| check["ok"].as_bool() == Some(true))
            .count();

        let sections_used: Vec<String> = clean_chunks
            .iter()
            .filter(|item| !item.id.starts_with("__"))
            .map(|item| item.id.clone())
            .collect();
        let core_used = clean_chunks
            .iter()
            .any(|item| item.id == "__character_core__");
        let core_dropped = dropped
            .iter()
            .filter(|tag| !self.core_field_of(tag).is_empty())
            .count();

        let report = json!({
            "target_level": level_key,
            "target_num": tier,
            "real_level": real_level,
            "level_label": level_label(real_level),
            "n": tags.len(),
            "sections_used": sections_used,
            "checks": checks,
            "ok_f": ok_count,
            "total_f": checks.len(),
            "seed": seed,
            "seed_auto": seed_auto,
            "tag_cap": tag_cap,
            "dropped": dedupe(&dropped),
            "notes": notes,
            "core_mode": appearance_mode,
            "core_used": core_used,
            "core_dropped": core_dropped,
            "rating": rating_tag,
            "negative_profile": negative_profile,
            "tokens_est": tokens_est,
            "token_warn": token_warn,
            "chunks_n": token_chunks.len(),
            "outfit_prob": (outfit_prob * 100.0 + 0.5) as i64,
            "outfit_id": outfit.map(|o| o.id.clone()).unwrap_or_default(),
            "scene_id": scene.map(|s| s.id.clone()).unwrap_or_default(),
            "avoid_repeat": avoid_repeat,
            "avoid_hit": avoid_repeat && (!avoid_outfit.is_empty() || !avoid_scene.is_empty()),
            "version": VERSION,
        });

        let mut picked: Map<String, Value> = Map::new();
        for item in &clean_chunks {
            let value = match &item.fields {
                Some(fields) => json!(fields),
                None => Value::Null,
            };
            picked.insert(item.id.clone(), value);
        }

        let mut cn_summary = self.summary(
            &clean_chunks,
            &role_zh,
            &scene_zh,
            &outfit_zh,
            &scene_tag_set,
            &outfit_tag_set,
            &tags,
        );
        if !outfit_zh.is_empty() && !outfit_core_set.is_empty() {
            let hit = outfit_core_set.iter().any(|tag| tags.contains(tag));
            if !hit {
                cn_summary = cn_summary.replacen(&format!("{outfit_zh} · "), "", 1);
                cn_summary = cn_summary.replacen(&format!(" · {outfit_zh}"), "", 1);
            }
        }

        let chunks_text: Vec<String> = token_chunks.iter().map(|chunk| chunk.join(", ")).collect();

        json!({
            "text": text,
            "report": report,
            "level": level_key,
            "cn_summary": cn_summary,
            "tags": tags,
            "picked": picked,
            "negative": negative,
            "chunks": token_chunks,
            "chunks_text": chunks_text.join("\n"),
        })
    }

    /// 拼接台：随机正文 + 手写补充按槽位序合并（对齐 Go `Engine.Assemble`）。
    pub fn assemble(&self, main: &str, supplement: &str, mode: &str, max_level: &str) -> String {
        let main_text = main.trim().trim_end_matches(',').to_owned();
        let sup_text = supplement.trim().trim_end_matches(',').to_owned();
        if mode == "仅透传 main" || sup_text.is_empty() {
            return main_text;
        }
        if mode == "追加到末尾" || mode.is_empty() {
            if main_text.is_empty() {
                return sup_text;
            }
            return format!("{main_text}, {sup_text}");
        }
        let mut tags = split_tags(&main_text);
        tags.extend(split_tags(&sup_text));
        let mut tags = apply_mutex(&dedupe(&tags));
        if max_level != "不限" && !max_level.is_empty() {
            let level = level_num(Some(&Value::String(max_level.to_owned())));
            tags.retain(|tag| self.tag_level(tag) <= level);
        }
        tags.join(", ")
    }
}
