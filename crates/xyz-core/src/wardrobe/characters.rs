//! 角色库 / 发型 / 外貌 / 特征 / 服装预设（`characters.ts`）。

use std::collections::{BTreeMap, HashSet};

use super::levels::option_level;
use super::outfit_triplet::outfit_triplet;
use super::rng::{derive_seed, WardrobeRandom};
use super::weights::{field_weight, option_weight, section_weight, WardrobeWeights, WEIGHT_MAX};
use super::{
    state_set, state_set_bool, state_set_list, state_str, state_str_list, Character, OutfitRecord,
    OutfitSet, PresetMap, RoleOption, StateMap, WardrobeData,
};

pub const GIRL_COUNT_BY_TAG: [(&str, i64); 3] = [("multiple girls", 3), ("orgy", 3), ("2girls", 2)];
pub const MULTI_CLEAR_FIELDS: [&str; 3] = ["n_act", "n_pos", "n_cum"];
pub const MULTI_CLEAR_OPTIONS: [(&str, [&str; 3]); 1] =
    [("n_theme", ["threesome", "foursome", "gangbang"])];
pub const SOLO_OK_POS_OPTS: [&str; 4] = ["spread legs", "bound wrists", "bound arms", "head down"];
pub const SOLO_OK_PARTNER_OPTS: [&str; 3] = ["masturbation", "fingering", "dildo riding"];
pub const PARTNER_GATED_FIELDS: [&str; 2] = ["n_act", "n_cum"];
pub const COUNT_PARTNER: &str = "1girl, 1boy, hetero";
pub const COUNT_YURI: &str = "2girls, yuri";
pub const COUNT_DUO_NEUTRAL: &str = "2girls";
pub const COUNT_LOCK_EXTRA: [(&str, i64); 1] = [("2girls", 0)];
pub const COUNT_GROUP_SEX: &str = "1girl, multiple boys, group sex";
pub const YURI_TOY_TAGS: [&str; 2] = ["strap-on", "futanari"];
pub const TOY_THEME_OPTS: [&str; 3] = ["strap-on", "dildo", "sex toys"];
pub const TOY_YURI: &str = "strap-on";
pub const SEX_CONTENT_FIELDS: [&str; 4] = ["n_act", "n_pos", "n_cum", "n_theme"];
pub const GROUP_ONLY_TAGS: [&str; 6] = [
    "threesome",
    "foursome",
    "gangbang",
    "bukkake",
    "excessive cum",
    "multiple creampie",
];
pub const HAIR_STYLE_FIELDS: [&str; 4] = ["hair_len", "hair_tie", "hair_curl", "hair_acc"];
pub const EXPRESSION_FIELDS: [&str; 3] = ["emotion", "mouth", "eye_gaze"];
pub const CHAR_APPEAR_FIELDS: [&str; 9] = [
    "hair_color",
    "eyes_color",
    "figure",
    "skin",
    "face_shape",
    "hair_len",
    "hair_tie",
    "hair_curl",
    "hair_acc",
];

pub fn is_char_appear_field(key: &str) -> bool {
    CHAR_APPEAR_FIELDS.contains(&key)
}
pub const HAIR_PICK_AUTO: &str = "角色标签发型";
pub const HAIR_PICK_ALIASES: [&str; 3] = ["角色官方", "官方发型", "auto"];
pub const HAIR_PICK_RANDOM: &str = "随机";
pub const HAIR_PICK_SEP: &str = "｜";
pub const HAIR_LONG_TIES: [&str; 12] = [
    "twintails",
    "low ponytail",
    "high ponytail",
    "side ponytail",
    "braid",
    "single braid",
    "twin braids",
    "hair bun",
    "double bun",
    "drill hair",
    "half updo",
    "ponytail",
];
pub const HAIR_SHORT_LENS: [&str; 2] = ["short hair", "bob cut"];
pub const HAIR_LEN_TAGS: [&str; 6] = [
    "short hair",
    "long hair",
    "very long hair",
    "medium hair",
    "shoulder-length hair",
    "bob cut",
];
pub const HAIR_TIE_TAGS: [&str; 12] = [
    "twintails",
    "ponytail",
    "low ponytail",
    "high ponytail",
    "side ponytail",
    "braid",
    "single braid",
    "twin braids",
    "hair bun",
    "double bun",
    "drill hair",
    "half updo",
];

const CUSTOM_CHAR_SKIP: [&str; 11] = [
    "1girl",
    "1boy",
    "2girls",
    "multiple girls",
    "no humans",
    "solo",
    "huge breasts",
    "large breasts",
    "medium breasts",
    "small breasts",
    "flat chest",
];

fn tag_set(count_en: &str) -> HashSet<String> {
    count_en
        .split(',')
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect()
}

pub fn girl_count_for(count_en: &str) -> i64 {
    let tags = tag_set(count_en);
    for (tag, n) in GIRL_COUNT_BY_TAG {
        if tags.contains(tag) {
            return n;
        }
    }
    1
}

pub fn count_has_partner(count_en: &str) -> bool {
    let tags = tag_set(count_en);
    if tags.contains("solo") {
        return false;
    }
    [
        "1boy",
        "2boys",
        "multiple boys",
        "hetero",
        "group sex",
        "orgy",
    ]
    .iter()
    .any(|t| tags.contains(*t))
}

pub fn count_is_group(count_en: &str) -> bool {
    let tags = tag_set(count_en);
    ["multiple boys", "multiple girls", "orgy", "group sex"]
        .iter()
        .any(|t| tags.contains(*t))
}

pub fn is_yuri_count(count_en: &str) -> bool {
    let tags = tag_set(count_en);
    if count_is_group(count_en) || count_has_partner(count_en) {
        return false;
    }
    tags.contains("2girls") || tags.contains("yuri")
}

pub fn count_satisfies(count_en: &str, target: &str) -> bool {
    if target == COUNT_GROUP_SEX {
        return count_is_group(count_en);
    }
    if target == COUNT_PARTNER {
        return count_has_partner(count_en);
    }
    if target == COUNT_YURI {
        return is_yuri_count(count_en);
    }
    true
}

pub fn role_options(data: &WardrobeData) -> &[RoleOption] {
    &data.role_options
}

pub fn role_pool(data: &WardrobeData, lv: i64) -> Vec<RoleOption> {
    data.role_options
        .iter()
        .filter(|row| row.2 <= lv)
        .cloned()
        .collect()
}

pub fn find_character<'a>(data: &'a WardrobeData, trigger: &str) -> Option<&'a Character> {
    let key = trigger.trim().to_lowercase();
    if key.is_empty() {
        return None;
    }
    if let Some(c) = data
        .character_by_tag(trigger)
        .or_else(|| data.character_by_tag(&key))
    {
        return Some(c);
    }
    data.character_by_trigger(&key)
}

pub fn role_work_index(data: &WardrobeData) -> &std::collections::HashMap<String, String> {
    &data.role_work_index
}

pub fn works_table(data: &WardrobeData) -> &[super::Work] {
    &data.merged_works
}

fn split_work_chunks(raw: &str) -> Vec<&str> {
    raw.split(['|', ';', '\n', ',', '，']).collect()
}

pub fn resolve_works(data: &WardrobeData, raw: &str) -> Vec<String> {
    if raw.is_empty() {
        return Vec::new();
    }
    let mut by_key: BTreeMap<String, String> = BTreeMap::new();
    for work in works_table(data) {
        for key in [&work.id, &work.en, &work.zh] {
            let k = key.trim().to_lowercase();
            if !k.is_empty() && !by_key.contains_key(&k) {
                by_key.insert(k, work.id.clone());
            }
        }
    }
    let ids: HashSet<&String> = works_table(data).iter().map(|w| &w.id).collect();
    let mut out: Vec<String> = Vec::new();
    for chunk in split_work_chunks(raw) {
        let key = chunk.trim().to_lowercase();
        if key.is_empty() {
            continue;
        }
        let slug = match by_key.get(&key) {
            Some(slug) => slug.clone(),
            None if ids.contains(&key) => key.clone(),
            None => String::new(),
        };
        if !slug.is_empty() && !out.contains(&slug) {
            out.push(slug);
        }
    }
    out
}

pub fn unknown_works(data: &WardrobeData, raw: &str) -> Vec<String> {
    if raw.is_empty() {
        return Vec::new();
    }
    let mut known: HashSet<String> = HashSet::new();
    for work in works_table(data) {
        for key in [&work.id, &work.en, &work.zh] {
            known.insert(key.to_lowercase());
        }
    }
    split_work_chunks(raw)
        .into_iter()
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty() && !known.contains(&c.to_lowercase()))
        .collect()
}

pub fn normalize_role_token(token: &str) -> String {
    let t = token.trim();
    if t.is_empty() {
        return String::new();
    }
    if t.ends_with(')') {
        let bytes = t.as_bytes();
        let mut search = 0usize;
        while let Some(pos) = t[search..].find("_(") {
            let idx = search + pos;
            let name = &t[..idx];
            let work = &t[idx + 2..bytes.len() - 1];
            if !name.is_empty() && !work.is_empty() && !work.contains('(') && !work.contains(')') {
                let name = name.replace('_', " ").trim().to_string();
                let work = work.replace('_', " ").trim().to_string();
                return if !name.is_empty() && !work.is_empty() {
                    format!("{name}, {work}")
                } else {
                    name
                };
            }
            search = idx + 2;
        }
    }
    t.replace('_', " ").trim().to_string()
}

pub fn favorite_role_keys(data: &WardrobeData, favorites: &[String]) -> HashSet<String> {
    let mut keys: HashSet<String> = HashSet::new();
    for raw in favorites {
        let tag = raw.trim();
        if tag.is_empty() {
            continue;
        }
        let rec = data
            .character_by_tag(tag)
            .or_else(|| data.character_by_tag(&tag.to_lowercase()));
        let trigger = match rec {
            Some(c) if !c.trigger.trim().is_empty() => c.trigger.trim().to_string(),
            _ => normalize_role_token(tag),
        };
        let normalized = normalize_role_token(tag);
        let first = trigger.split(',').next().unwrap_or("").to_string();
        let underscored = tag.replace('_', " ");
        for key in [
            trigger.as_str(),
            normalized.as_str(),
            first.as_str(),
            underscored.as_str(),
        ] {
            let k = key.trim().to_lowercase();
            if !k.is_empty() {
                keys.insert(k);
            }
        }
    }
    keys
}

pub fn role_pool_by_works(
    data: &WardrobeData,
    lv: i64,
    works: &[String],
    favorites_only: bool,
    favorites: &[String],
) -> Vec<RoleOption> {
    let mut pool = role_pool(data, lv);
    if favorites_only {
        let fav = favorite_role_keys(data, favorites);
        if fav.is_empty() {
            return Vec::new();
        }
        pool.retain(|row| {
            fav.contains(&row.1.trim().to_lowercase())
                || fav.contains(&row.1.split(',').next().unwrap_or("").trim().to_lowercase())
        });
    }
    let wanted: HashSet<&String> = works.iter().collect();
    if wanted.is_empty() {
        return pool;
    }
    let index = role_work_index(data);
    pool.retain(|row| {
        wanted.contains(
            index
                .get(&row.1.trim().to_lowercase())
                .unwrap_or(&String::new()),
        )
    });
    pool
}

pub fn work_pool_sizes(data: &WardrobeData, lv: i64) -> BTreeMap<String, i64> {
    let mut out: BTreeMap<String, i64> = BTreeMap::new();
    let index = role_work_index(data);
    for (_, trigger, _) in role_pool(data, lv) {
        if let Some(slug) = index.get(&trigger.trim().to_lowercase()) {
            *out.entry(slug.clone()).or_insert(0) += 1;
        }
    }
    out
}

pub fn pick_random_roles(
    data: &WardrobeData,
    rng: &mut WardrobeRandom,
    lv: i64,
    n: i64,
    works: &[String],
    favorites_only: bool,
    favorites: &[String],
) -> Vec<String> {
    let pool = role_pool_by_works(data, lv, works, favorites_only, favorites);
    if pool.is_empty() || n <= 0 {
        return Vec::new();
    }
    let take = (n as usize).min(pool.len());
    let indices: Vec<usize> = (0..pool.len()).collect();
    rng.sample(&indices, take)
        .into_iter()
        .map(|i| pool[i].1.clone())
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn pick_duo_partner(
    data: &WardrobeData,
    rng: &mut WardrobeRandom,
    lv: i64,
    base_trigger: &str,
    exclude: &[String],
    favorites_only: bool,
    works: &[String],
    favorites: &[String],
) -> (String, String) {
    let base = base_trigger.trim().to_string();
    let mut excl: HashSet<String> = exclude
        .iter()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    if !base.is_empty() {
        excl.insert(base.to_lowercase());
    }
    let mut pool: Vec<RoleOption> = role_pool(data, lv)
        .into_iter()
        .filter(|o| !excl.contains(&o.1.trim().to_lowercase()))
        .collect();
    if pool.is_empty() {
        return (String::new(), String::new());
    }
    if favorites_only {
        let fav = favorite_role_keys(data, favorites);
        if !fav.is_empty() {
            let fav_pool: Vec<RoleOption> = pool
                .iter()
                .filter(|o| {
                    fav.contains(&o.1.trim().to_lowercase())
                        || fav.contains(&o.1.split(',').next().unwrap_or("").trim().to_lowercase())
                })
                .cloned()
                .collect();
            if !fav_pool.is_empty() {
                pool = fav_pool;
            }
        }
    }
    let work_index = role_work_index(data);
    if !works.is_empty() {
        let wanted: HashSet<&String> = works.iter().collect();
        let in_pool: Vec<RoleOption> = pool
            .iter()
            .filter(|o| {
                wanted.contains(
                    work_index
                        .get(&o.1.trim().to_lowercase())
                        .unwrap_or(&String::new()),
                )
            })
            .cloned()
            .collect();
        if !in_pool.is_empty() {
            pool = in_pool;
        }
    }
    let slug = if base.is_empty() {
        String::new()
    } else {
        work_index
            .get(&base.to_lowercase())
            .cloned()
            .unwrap_or_default()
    };
    let same: Vec<RoleOption> = pool
        .iter()
        .filter(|o| {
            !slug.is_empty()
                && work_index
                    .get(&o.1.trim().to_lowercase())
                    .map(|s| s == &slug)
                    .unwrap_or(false)
        })
        .cloned()
        .collect();
    let pick_from: Vec<RoleOption> = if same.is_empty() {
        pool.clone()
    } else {
        same.clone()
    };
    let indices: Vec<usize> = (0..pick_from.len()).collect();
    let index = rng.sample(&indices, 1)[0];
    let picked = pick_from[index].1.clone();
    if !same.is_empty() {
        return (picked, "same_work".to_string());
    }
    (
        picked,
        if slug.is_empty() {
            "unknown_work".to_string()
        } else {
            "cross_work".to_string()
        },
    )
}

pub fn role_short(trigger: &str) -> String {
    trigger.split(',').next().unwrap_or("").trim().to_string()
}

pub fn parse_selected_roles(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for chunk in raw.split(['|', ';', '\n']) {
        let token = chunk.trim();
        if !token.is_empty() && !out.contains(&token.to_string()) {
            out.push(token.to_string());
        }
    }
    out
}

pub fn expand_roles(data: &WardrobeData, tokens: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in tokens {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        let mut rec = data
            .character_by_tag(token)
            .or_else(|| data.character_by_tag(&token.to_lowercase()));
        if rec.is_none() {
            let alt = data
                .char_aliases
                .aliases
                .get(token)
                .or_else(|| data.char_aliases.aliases.get(&token.to_lowercase()));
            if let Some(alt) = alt {
                rec = data
                    .character_by_tag(alt)
                    .or_else(|| data.character_by_tag(&alt.to_lowercase()));
            }
        }
        let trigger = match rec {
            Some(c) if !c.trigger.trim().is_empty() => c.trigger.trim().to_string(),
            _ => normalize_role_token(token),
        };
        if !trigger.is_empty() && !out.contains(&trigger) {
            out.push(trigger);
        }
    }
    out
}

pub fn headcount_tags(n: usize, lv: i64, current: &str) -> String {
    if n == 0 {
        return String::new();
    }
    if n == 1 {
        let cur = current.to_lowercase();
        let single_ok = cur.contains("1girl")
            && !cur.contains("multiple")
            && !cur.contains("2girls")
            && !cur.contains("1boy");
        return if single_ok {
            String::new()
        } else {
            "1girl, solo".to_string()
        };
    }
    if n == 2 {
        return if lv <= 0 {
            COUNT_DUO_NEUTRAL.to_string()
        } else {
            COUNT_YURI.to_string()
        };
    }
    "multiple girls".to_string()
}

pub fn role_needs_work(data: &WardrobeData, trigger: &str) -> bool {
    let trig = trigger.trim();
    if trig.is_empty() {
        return false;
    }
    let name = trig.split(',').next().unwrap_or("").trim().to_lowercase();
    data.role_name_works
        .get(&name)
        .map(|s| s.len() > 1)
        .unwrap_or(false)
}

pub fn role_output_name(data: &WardrobeData, trigger: &str) -> String {
    let trig = trigger.trim();
    if trig.is_empty() {
        return String::new();
    }
    if role_needs_work(data, trig) {
        return trig.to_string();
    }
    trig.split(',').next().unwrap_or("").trim().to_string()
}

pub fn role_output_text(data: &WardrobeData, state: &StateMap) -> String {
    let triggers = state_str_list(state, "_role_triggers");
    if triggers.is_empty() {
        return state_str(state, "role");
    }
    triggers
        .iter()
        .map(|t| role_output_name(data, t))
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn role_output_tag(data: &WardrobeData, trigger: &str) -> String {
    let trig = trigger.trim();
    if trig.is_empty() {
        return String::new();
    }
    if let Some(out) = data.output_tag_map.get(trig) {
        return out.clone();
    }
    if let Some(out) = data.output_tag_map.get(&trig.to_lowercase()) {
        return out.clone();
    }
    role_output_name(data, trig)
}

pub fn role_output_tags(data: &WardrobeData, state: &StateMap) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for trigger in state_str_list(state, "_role_triggers") {
        let tag = role_output_tag(data, &trigger);
        if !tag.is_empty() && !out.contains(&tag) {
            out.push(tag);
        }
    }
    out
}

pub fn char_output_tag_set(data: &WardrobeData) -> &HashSet<String> {
    &data.output_tag_set
}

pub fn strip_role_works(tags: &[String]) -> Vec<String> {
    tags.to_vec()
}

pub fn apply_selected_roles(
    _data: &WardrobeData,
    state: &mut StateMap,
    triggers: &[String],
    lv: i64,
    rewrite_count: bool,
) -> Vec<String> {
    let list: Vec<String> = triggers.iter().filter(|t| !t.is_empty()).cloned().collect();
    let n = list.len();
    if n == 0 {
        return Vec::new();
    }
    let mut notes: Vec<String> = Vec::new();
    state_set(state, "role", &list.join(", "));
    state_set_list(state, "_role_triggers", list.clone());

    if rewrite_count {
        let head = headcount_tags(n, lv, &state_str(state, "count"));
        if !head.is_empty() {
            state_set(state, "count", &head);
            notes.push(format!("按选中角色数（{n} 位）改写人数标签 → `{head}`"));
        }
        if n >= 3 {
            notes.push("多人群像模式：已写 `multiple girls`，不再使用双人关系标签".to_string());
        } else if n == 2 && lv <= 0 {
            notes.push(format!(
                "当前档位是全年龄：双人关系用中性的 `{COUNT_DUO_NEUTRAL}`（`yuri` 自 v4.5.0 起属擦边档）"
            ));
        }
    } else {
        notes.push(format!(
            "人数组合由「人数构成」决定，已填入 {n} 位角色（未改写人数标签）"
        ));
    }

    let people = (n as i64).max(girl_count_for(&state_str(state, "count")));
    if people >= 2 {
        let forced_keys: HashSet<String> = state
            .get("_forced_tags")
            .and_then(|v| v.as_array())
            .map(|rows| {
                rows.iter()
                    .filter_map(|row| row.as_array())
                    .filter_map(|row| row.first())
                    .filter_map(|v| v.as_str())
                    .map(|s| s.to_string())
                    .collect()
            })
            .unwrap_or_default();
        let mut kept: Vec<String> = Vec::new();
        for key in MULTI_CLEAR_FIELDS {
            if state_str(state, key).is_empty() {
                continue;
            }
            if forced_keys.contains(key) {
                kept.push(key.to_string());
                continue;
            }
            state_set(state, key, "");
        }
        let mut kept_options: Vec<String> = Vec::new();
        for (key, values) in MULTI_CLEAR_OPTIONS {
            let current = state_str(state, key).trim().to_lowercase();
            if !values.contains(&current.as_str()) {
                continue;
            }
            if forced_keys.contains(key) {
                kept_options.push(state_str(state, key));
                continue;
            }
            state_set(state, key, "");
        }
        if (!kept.is_empty() || !kept_options.is_empty())
            && !super::state_truthy(state, "_multi_conflict_noticed")
        {
            state_set_bool(state, "_multi_conflict_noticed", true);
            let labels = [
                ("n_act", "性行为"),
                ("n_pos", "受方动作"),
                ("n_cum", "精液表现"),
            ];
            let mut bits: Vec<String> = kept
                .iter()
                .map(|key| {
                    labels
                        .iter()
                        .find(|(k, _)| k == key)
                        .map(|(_, label)| (*label).to_string())
                        .unwrap_or_else(|| key.clone())
                })
                .collect();
            bits.extend(kept_options.clone());
            notes.push(format!(
                "⚠️ 多人（{n} 位角色 / 画面 {people} 人）与点名项冲突，但按「显式优先」保留：{} —— 画面可能画不出这一项，要严格成立请改成单人场景",
                bits.join("、")
            ));
        }
        if !super::state_truthy(state, "_cleared_for_multi") {
            state_set_bool(state, "_cleared_for_multi", true);
            if kept.is_empty() && kept_options.is_empty() {
                notes.push("多人模式：已清空一对一正戏字段（体位 / 受方动作 / 精液）".to_string());
            }
        }
    }
    notes
}

pub fn hair_pick_strip(value: &str) -> String {
    let v = value.trim();
    if !v.contains(HAIR_PICK_SEP) {
        return v.to_string();
    }
    let parts: Vec<&str> = v
        .split(HAIR_PICK_SEP)
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        return String::new();
    }
    for part in &parts {
        if part.chars().all(|ch| (ch as u32) < 128) {
            return (*part).to_string();
        }
    }
    parts[parts.len() - 1].to_string()
}

pub fn hair_pick_options(data: &WardrobeData, field_key: &str) -> Vec<String> {
    let mut out = vec![HAIR_PICK_AUTO.to_string(), HAIR_PICK_RANDOM.to_string()];
    if let Some(field) = data.field(field_key) {
        for (zh_raw, en_raw) in &field.opts {
            let zh = zh_raw.trim();
            let en = en_raw.as_str();
            let label = if !zh.is_empty() && zh != en {
                format!("{zh}{HAIR_PICK_SEP}{en}")
            } else {
                en.to_string()
            };
            if !out.contains(&label) {
                out.push(label);
            }
        }
    }
    out
}

pub fn hair_style_for(data: &WardrobeData, role_trigger: &str) -> PresetMap {
    let trig = role_trigger.trim().to_lowercase();
    if trig.is_empty() {
        return PresetMap::new();
    }
    let Some(rec) = data.hair_style_index.get(&trig) else {
        return PresetMap::new();
    };
    let mut out = PresetMap::new();
    for key in HAIR_STYLE_FIELDS {
        let value = rec
            .get(key)
            .map(|v| v.trim().to_lowercase())
            .unwrap_or_default();
        if value.is_empty() {
            continue;
        }
        if ["none", "散开", "不束发", "loose"].contains(&value.as_str()) {
            out.insert(key.to_string(), "none".to_string());
            continue;
        }
        if data
            .field_opts_set(key)
            .map(|set| set.contains(&value))
            .unwrap_or(false)
        {
            out.insert(key.to_string(), value);
        }
    }
    out
}

pub fn blocked_by_weight(data: &WardrobeData, weights: &WardrobeWeights, field_key: &str) -> bool {
    if let Some(section) = data.field_section.get(field_key) {
        if section_weight(weights, section) <= 0.0 {
            return true;
        }
    }
    field_weight(weights, field_key) <= 0.0
}

pub fn apply_hair_style(
    data: &WardrobeData,
    state: &mut StateMap,
    weights: &WardrobeWeights,
    picks: Option<&BTreeMap<String, String>>,
) -> Vec<String> {
    let hs = hair_style_for(data, &state_str(state, "role"));
    let mut resolved: BTreeMap<String, String> = BTreeMap::new();
    for key in HAIR_STYLE_FIELDS {
        let raw_pick = picks
            .and_then(|p| p.get(key))
            .cloned()
            .unwrap_or_else(|| HAIR_PICK_AUTO.to_string());
        let raw = hair_pick_strip(&raw_pick);
        let value = if HAIR_PICK_ALIASES.contains(&raw.as_str()) {
            HAIR_PICK_AUTO.to_string()
        } else {
            raw
        };
        resolved.insert(key.to_string(), value);
    }
    let explicit = resolved
        .values()
        .any(|v| v != HAIR_PICK_AUTO && !v.is_empty());

    if explicit {
        let tie_pick = resolved.get("hair_tie").cloned().unwrap_or_default();
        let len_pick = resolved.get("hair_len").cloned().unwrap_or_default();
        let len_fix = ![HAIR_PICK_AUTO, HAIR_PICK_RANDOM, ""].contains(&tie_pick.as_str())
            && len_pick == HAIR_PICK_AUTO
            && HAIR_LONG_TIES.contains(&tie_pick.as_str());

        let mut explicit_fields: Vec<String> = HAIR_STYLE_FIELDS
            .iter()
            .filter(|k| {
                let v = resolved.get(**k).map(|s| s.as_str()).unwrap_or("");
                v != HAIR_PICK_AUTO && !v.is_empty()
            })
            .map(|k| (*k).to_string())
            .collect();
        if len_fix
            && HAIR_SHORT_LENS.contains(&hs.get("hair_len").map(|s| s.as_str()).unwrap_or(""))
            && !explicit_fields.contains(&"hair_len".to_string())
        {
            explicit_fields.push("hair_len".to_string());
        }
        state_set_list(state, "_hair_picks_explicit", explicit_fields);

        let mut changed: Vec<String> = Vec::new();
        for key in HAIR_STYLE_FIELDS {
            let pick = resolved.get(key).cloned().unwrap_or_default();
            if pick == HAIR_PICK_RANDOM {
                if !state_str(state, key).is_empty() {
                    state_set(state, key, "");
                }
                changed.push(key.to_string());
                continue;
            }
            let value: Option<String> = if pick == HAIR_PICK_AUTO || pick.is_empty() {
                let mut v = hs.get(key).cloned();
                if key == "hair_len"
                    && len_fix
                    && HAIR_SHORT_LENS.contains(&v.as_deref().unwrap_or(""))
                {
                    v = Some("long hair".to_string());
                }
                v
            } else {
                Some(pick.clone())
            };
            let Some(value) = value else {
                continue;
            };
            if blocked_by_weight(data, weights, key) {
                continue;
            }
            state_set(state, key, if value == "none" { "" } else { &value });
            changed.push(key.to_string());
        }
        if !changed.is_empty() {
            state_set_bool(state, "_hair_style_applied", true);
        }
        return changed;
    }

    if hs.is_empty() {
        return Vec::new();
    }
    let mut changed: Vec<String> = Vec::new();
    for (key, value) in hs.iter() {
        if blocked_by_weight(data, weights, key) {
            continue;
        }
        state_set(state, key, if value == "none" { "" } else { value });
        changed.push(key.clone());
    }
    if !changed.is_empty() {
        state_set_bool(state, "_hair_style_applied", true);
    }
    changed
}

pub fn appearance_for(data: &WardrobeData, role_trigger: &str) -> BTreeMap<String, String> {
    let trig = role_trigger.trim().to_lowercase();
    if trig.is_empty() {
        return BTreeMap::new();
    }
    if let Some(direct) = data
        .pools
        .appear
        .get(role_trigger)
        .or_else(|| data.pools.appear.get(&trig))
    {
        return direct.clone();
    }
    let Some(c) = data.character_by_trigger(&trig) else {
        return BTreeMap::new();
    };
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let hair = c.hair.trim().to_lowercase();
    let eyes = c.eyes.trim().to_lowercase();
    if !hair.is_empty() {
        out.insert(
            "hair".to_string(),
            if hair.ends_with("hair") {
                hair
            } else {
                format!("{hair} hair")
            },
        );
    }
    if !eyes.is_empty() {
        out.insert(
            "eyes".to_string(),
            if eyes.ends_with("eyes") {
                eyes
            } else {
                format!("{eyes} eyes")
            },
        );
    }
    for raw in &c.tags {
        let tag = raw.trim().to_lowercase();
        if tag.is_empty() || tag.len() > 40 {
            continue;
        }
        if tag.contains("hair") && !out.contains_key("hair") {
            out.insert("hair".to_string(), tag);
        } else if tag.contains("eyes") && !out.contains_key("eyes") {
            out.insert("eyes".to_string(), tag);
        } else if [
            "huge breasts",
            "large breasts",
            "medium breasts",
            "small breasts",
            "flat chest",
        ]
        .contains(&tag.as_str())
            && !out.contains_key("figure")
        {
            out.insert("figure".to_string(), tag);
        }
    }
    out
}

pub fn apply_appearance(
    data: &WardrobeData,
    state: &mut StateMap,
    weights: &WardrobeWeights,
) -> Vec<String> {
    let appearance = appearance_for(data, &state_str(state, "role"));
    if appearance.is_empty() {
        return Vec::new();
    }
    let mut changed: Vec<String> = Vec::new();
    let pairs = [
        ("hair", "hair_color"),
        ("eyes", "eyes_color"),
        ("figure", "figure"),
        ("skin", "skin"),
        ("face", "face_shape"),
    ];
    for (src, dst) in pairs {
        let Some(value) = appearance.get(src) else {
            continue;
        };
        if value.is_empty() {
            continue;
        }
        if blocked_by_weight(data, weights, dst) {
            continue;
        }
        state_set(state, dst, value);
        changed.push(dst.to_string());
    }
    changed
}

pub fn is_custom_role(data: &WardrobeData, role_trigger: &str) -> bool {
    data.character_by_trigger(role_trigger)
        .map(|row| row.src == "user")
        .unwrap_or(false)
}

pub fn custom_tags_extra(
    data: &WardrobeData,
    role_trigger: &str,
) -> (Vec<String>, Vec<String>, BTreeMap<String, String>) {
    let Some(row) = data.character_by_trigger(role_trigger) else {
        return (Vec::new(), Vec::new(), BTreeMap::new());
    };
    if row.src != "user" {
        return (Vec::new(), Vec::new(), BTreeMap::new());
    }
    let slot: HashSet<String> = appearance_for(data, role_trigger)
        .values()
        .map(|v| v.trim().to_lowercase())
        .collect();
    let mut out: Vec<String> = Vec::new();
    for raw in &row.tags {
        let tag = raw.trim().to_lowercase();
        if tag.is_empty() || tag.len() > 40 {
            continue;
        }
        if slot.contains(&tag) || CUSTOM_CHAR_SKIP.contains(&tag.as_str()) {
            continue;
        }
        if !out.contains(&tag) {
            out.push(tag);
        }
    }
    (out, Vec::new(), BTreeMap::new())
}

pub fn feat_goes_body(data: &WardrobeData, role_trigger: &str) -> bool {
    if is_custom_role(data, role_trigger) {
        return true;
    }
    data.char_feat_index
        .get(&role_trigger.trim().to_lowercase())
        .map(|rec| rec.body)
        .unwrap_or(false)
}

pub fn char_feat_for(
    data: &WardrobeData,
    role_trigger: &str,
    seed: Option<i64>,
) -> (Vec<String>, Vec<String>, BTreeMap<String, String>) {
    let trig = role_trigger.trim().to_lowercase();
    if trig.is_empty() {
        return (Vec::new(), Vec::new(), BTreeMap::new());
    }
    let Some(rec) = data.char_feat_index.get(&trig) else {
        return custom_tags_extra(data, &trig);
    };
    let mut extras: Vec<String> = Vec::new();
    for raw in &rec.extras {
        let tag = raw.trim().to_lowercase();
        if !tag.is_empty() && !extras.contains(&tag) {
            extras.push(tag);
        }
    }
    for (name, pool) in &rec.pick {
        let candidates: Vec<String> = pool
            .iter()
            .map(|x| x.trim().to_lowercase())
            .filter(|x| !x.is_empty())
            .collect();
        if candidates.is_empty() {
            continue;
        }
        let pick = match seed {
            None | Some(..0) => {
                let mut rng = WardrobeRandom::unseeded();
                let idx = rng.randrange(candidates.len() as i64, None, 1) as usize;
                candidates[idx].clone()
            }
            Some(s) => {
                let key = format!("charfeat:{name}");
                let seed_value = derive_seed(&[&s.to_string(), &key, "0"]) as usize;
                candidates[seed_value % candidates.len()].clone()
            }
        };
        if !extras.contains(&pick) {
            extras.push(pick);
        }
    }
    let mut drops: Vec<String> = Vec::new();
    for raw in &rec.drop {
        let key = raw.trim().to_string();
        if !key.is_empty() && !drops.contains(&key) {
            drops.push(key);
        }
    }
    let mut sets: BTreeMap<String, String> = BTreeMap::new();
    for (key, raw) in &rec.set {
        let field_key = key.trim();
        let Some(field) = data.field(field_key) else {
            continue;
        };
        let value = raw.trim().to_lowercase();
        if field
            .opts
            .iter()
            .any(|(_, en)| en.trim().to_lowercase() == value)
        {
            sets.insert(field_key.to_string(), value);
        }
    }
    (extras, drops, sets)
}

pub fn term_hint_text(data: &WardrobeData, state: &StateMap) -> String {
    let mut out: Vec<String> = Vec::new();
    if let Some(rows) = state.get("_forced_tags").and_then(|v| v.as_array()) {
        for row in rows {
            let Some(arr) = row.as_array() else { continue };
            let key = arr.first().and_then(|v| v.as_str()).unwrap_or("");
            let en = arr.get(2).and_then(|v| v.as_str()).unwrap_or("");
            if let Some(text) = data
                .term_hints
                .get(key)
                .and_then(|bag| bag.get(&en.trim().to_lowercase()))
            {
                out.push(text.clone());
            }
        }
    }
    out.join(" ")
}

pub fn role_tag_of(data: &WardrobeData, trigger: &str) -> String {
    let t = trigger.trim().to_lowercase();
    if t.is_empty() {
        return String::new();
    }
    data.role_tag_index.get(&t).cloned().unwrap_or_default()
}

pub fn outfit_rec<'a>(data: &'a WardrobeData, role_trigger: &str) -> Option<&'a OutfitRecord> {
    let trig = role_trigger.trim().to_lowercase();
    if trig.is_empty() {
        return None;
    }
    let head = trig.split(',').next().unwrap_or("").trim().to_string();
    let mut cands: Vec<String> = vec![trig.clone()];
    if !head.is_empty() && head != trig {
        cands.push(head);
    }
    let snapshot = cands.clone();
    for c in snapshot {
        let u = c.replace(' ', "_");
        if !cands.contains(&u) {
            cands.push(u);
        }
    }
    let snapshot = cands.clone();
    for c in snapshot {
        let u = format!("user_{}", c.replace(' ', "_"));
        if !cands.contains(&u) {
            cands.push(u);
        }
    }
    let role_tag = role_tag_of(data, &trig);
    if !role_tag.is_empty() && !cands.contains(&role_tag) {
        cands.insert(0, role_tag);
    }
    for c in &cands {
        if let Some(rec) = data.outfit_index.get(c) {
            return Some(rec);
        }
    }
    for c in &cands {
        for suffix in ["_(", " ("] {
            let prefix = format!("{c}{suffix}");
            let mut hits: Vec<&String> = data
                .outfit_index
                .keys()
                .filter(|key| key.starts_with(&prefix))
                .collect();
            if hits.is_empty() {
                continue;
            }
            hits.sort_by(|x, y| {
                let cx = x.matches("_(").count();
                let cy = y.matches("_(").count();
                cx.cmp(&cy).then_with(|| x.len().cmp(&y.len()))
            });
            if let Some(rec) = data.outfit_index.get(hits[0]) {
                return Some(rec);
            }
        }
    }
    None
}

pub fn outfit_item<'a>(data: &'a WardrobeData, role_trigger: &str) -> Option<&'a OutfitSet> {
    let rec = outfit_rec(data, role_trigger)?;
    let eid = rec.enabled.trim();
    if eid.is_empty() {
        return None;
    }
    rec.list.iter().find(|item| item.id == eid)
}

pub fn outfit_for(
    data: &WardrobeData,
    role_trigger: &str,
    lv: i64,
) -> (Vec<String>, Vec<String>, BTreeMap<String, String>) {
    outfit_triplet(data, outfit_item(data, role_trigger), lv)
}

pub fn forced_sex_count_target(data: &WardrobeData, weights: &WardrobeWeights) -> String {
    let mut need = "";
    let mut yuri = false;
    for key in SEX_CONTENT_FIELDS {
        let Some(field) = data.field(key) else {
            continue;
        };
        for (_, en) in &field.opts {
            if option_weight(weights, key, en) < WEIGHT_MAX {
                continue;
            }
            let e = en.trim().to_lowercase();
            if GROUP_ONLY_TAGS.contains(&e.as_str()) {
                return COUNT_GROUP_SEX.to_string();
            }
            if key == "n_theme" && YURI_TOY_TAGS.contains(&e.as_str()) {
                yuri = true;
                continue;
            }
            if (PARTNER_GATED_FIELDS.contains(&key) && !SOLO_OK_PARTNER_OPTS.contains(&e.as_str()))
                || (key == "n_pos" && !SOLO_OK_POS_OPTS.contains(&e.as_str()))
            {
                need = "partner";
            }
        }
    }
    if need == "partner" {
        return COUNT_PARTNER.to_string();
    }
    if yuri {
        return COUNT_YURI.to_string();
    }
    String::new()
}

pub fn has_forced_sex_content(data: &WardrobeData, weights: &WardrobeWeights) -> bool {
    for key in SEX_CONTENT_FIELDS {
        let Some(field) = data.field(key) else {
            continue;
        };
        for (_, en) in &field.opts {
            if option_weight(weights, key, en) >= WEIGHT_MAX {
                return true;
            }
        }
    }
    false
}

/// 供 `levels.rs` 复用的选项档位（避免循环引用时的薄封装）。
pub fn option_level_of(data: &WardrobeData, field_key: &str, en: &str) -> i64 {
    option_level(data, field_key, en)
}

/// 供报告 / 测试使用：角色池里某档位的数量。
pub fn role_pool_len(data: &WardrobeData, lv: i64) -> usize {
    role_pool(data, lv).len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wardrobe::state_truthy;
    use std::path::Path;

    fn data() -> WardrobeData {
        WardrobeData::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/dist/data/wardrobe"),
        )
        .unwrap()
    }

    #[test]
    fn count_helpers() {
        assert_eq!(girl_count_for("1girl, solo"), 1);
        assert_eq!(girl_count_for("2girls, yuri"), 2);
        assert_eq!(girl_count_for("multiple girls, orgy"), 3);
        assert!(!count_has_partner("1girl, solo"));
        assert!(count_has_partner("1girl, 1boy, hetero"));
        assert!(count_is_group("multiple girls, orgy"));
        assert!(is_yuri_count("2girls, yuri"));
        assert!(!is_yuri_count("2girls, yuri, 1boy"));
        assert!(count_satisfies("1girl, 1boy, hetero", COUNT_PARTNER));
        assert!(count_satisfies(
            "1girl, multiple boys, group sex",
            COUNT_GROUP_SEX
        ));
        assert!(count_satisfies("2girls, yuri", COUNT_YURI));
    }

    #[test]
    fn role_tokens_and_works() {
        let d = data();
        assert_eq!(
            normalize_role_token("ellen_joe_(zenless_zone_zero)"),
            "ellen joe, zenless zone zero"
        );
        assert_eq!(normalize_role_token("hatsune_miku"), "hatsune miku");
        assert_eq!(
            parse_selected_roles("a | b; c\na"),
            vec!["a".to_string(), "b".to_string(), "c".to_string()]
        );
        let works = resolve_works(&d, "vocaloid");
        assert_eq!(works, vec!["vocaloid".to_string()]);
        assert!(unknown_works(&d, "not a work").contains(&"not a work".to_string()));
        let expanded = expand_roles(&d, &["hatsune_miku".to_string()]);
        assert_eq!(expanded, vec!["hatsune miku, vocaloid".to_string()]);
    }

    #[test]
    fn headcount_tags_rules() {
        assert_eq!(headcount_tags(1, 0, ""), "1girl, solo");
        assert_eq!(headcount_tags(1, 0, "1girl, solo"), "");
        assert_eq!(headcount_tags(2, 0, ""), "2girls");
        assert_eq!(headcount_tags(2, 1, ""), "2girls, yuri");
        assert_eq!(headcount_tags(3, 0, ""), "multiple girls");
    }

    #[test]
    fn apply_selected_roles_clears_multi_fields() {
        let d = data();
        let mut state: StateMap = Default::default();
        state.insert("count".into(), "1girl, solo".into());
        state.insert("n_act".into(), "vaginal".into());
        state.insert("n_theme".into(), "threesome".into());
        let notes = apply_selected_roles(
            &d,
            &mut state,
            &["a, x".to_string(), "b, y".to_string()],
            1,
            true,
        );
        assert_eq!(state_str(&state, "count"), "2girls, yuri");
        assert_eq!(state_str(&state, "n_act"), "");
        assert_eq!(state_str(&state, "n_theme"), "");
        assert!(notes.iter().any(|n| n.contains("多人模式")));
        assert!(state_truthy(&state, "_cleared_for_multi"));
    }

    #[test]
    fn hair_and_appearance() {
        let d = data();
        let hs = hair_style_for(&d, "2b, nier:automata");
        assert_eq!(hs.get("hair_len").map(|s| s.as_str()), Some("short hair"));
        let app = appearance_for(&d, "hatsune miku, vocaloid");
        assert_eq!(app.get("hair").map(|s| s.as_str()), Some("aqua hair"));
        assert_eq!(app.get("eyes").map(|s| s.as_str()), Some("aqua eyes"));
        assert_eq!(hair_pick_strip("角色标签发型｜short hair"), "short hair");
        assert_eq!(hair_pick_strip("中文｜中文2"), "中文2");
    }

    #[test]
    fn char_feat_and_outfit() {
        let d = data();
        let (extras, drops, _) = char_feat_for(&d, "emilia_(re:zero)", Some(42));
        assert!(extras.contains(&"pointy ears".to_string()));
        assert!(drops.contains(&"hair_acc".to_string()));
        let rec = outfit_rec(&d, "tifa lockhart, final fantasy vii");
        assert!(rec.is_some());
        let item = outfit_item(&d, "tifa lockhart, final fantasy vii");
        assert!(item.is_none(), "enabled 为空时没有启用中的服装");
        let (extras, drops, sets) = outfit_for(&d, "tifa lockhart, final fantasy vii", 99);
        assert!(extras.is_empty() && drops.is_empty() && sets.is_empty());
    }

    #[test]
    fn forced_sex_targets() {
        let d = data();
        let mut w = super::super::weights::empty_weights();
        assert_eq!(forced_sex_count_target(&d, &w), "");
        w.options.insert(
            "n_act".into(),
            BTreeMap::from([("vaginal".to_string(), 3.0)]),
        );
        assert_eq!(forced_sex_count_target(&d, &w), COUNT_PARTNER);
        assert!(has_forced_sex_content(&d, &w));
        let mut w2 = super::super::weights::empty_weights();
        w2.options.insert(
            "n_theme".into(),
            BTreeMap::from([("threesome".to_string(), 3.0)]),
        );
        assert_eq!(forced_sex_count_target(&d, &w2), COUNT_GROUP_SEX);
    }
}
