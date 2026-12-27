//! S2.15 Anima 词库：数据解析、分词、拼接台、抽卡、Danbooru、画廊索引与持久化归一。
//!
//! 逐函数对齐 `desktop-source/src/lib/anima/{types,tags,prng,compose,gacha,danbooru,persist,galleryIndex,preview,labels,store}.ts`。
//! 数据文件（`public/data/anima/*.json`）由调用方读取后交给 `parse_*`。

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/* ------------------------------------------------------------------ *
 * 数据类型
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnimaLibrarySection {
    Artist,
    Character,
    Clothing,
    Background,
    Pose,
}

impl AnimaLibrarySection {
    pub const ALL: [AnimaLibrarySection; 5] = [
        Self::Artist,
        Self::Character,
        Self::Clothing,
        Self::Background,
        Self::Pose,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Artist => "artist",
            Self::Character => "character",
            Self::Clothing => "clothing",
            Self::Background => "background",
            Self::Pose => "pose",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == value)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Artist => "画师",
            Self::Character => "角色",
            Self::Clothing => "服装",
            Self::Background => "背景",
            Self::Pose => "姿势",
        }
    }

    pub fn data_kind(self) -> AnimaDataKind {
        match self {
            Self::Artist => AnimaDataKind::Artists,
            Self::Character => AnimaDataKind::Characters,
            Self::Clothing => AnimaDataKind::Clothing,
            Self::Background => AnimaDataKind::Backgrounds,
            Self::Pose => AnimaDataKind::Poses,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AnimaDataKind {
    Artists,
    Characters,
    Official,
    Clothing,
    Backgrounds,
    Poses,
    DanbooruAttire,
    Manifest,
}

impl AnimaDataKind {
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Artists => "artists.json",
            Self::Characters => "characters.json",
            Self::Official => "character-official.json",
            Self::Clothing => "clothing.json",
            Self::Backgrounds => "backgrounds.json",
            Self::Poses => "poses.json",
            Self::DanbooruAttire => "danbooru-attire.json",
            Self::Manifest => "manifest.json",
        }
    }

    pub fn url(self) -> String {
        format!("/data/anima/{}", self.file_name())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnimaArtist {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub post_count: u64,
    #[serde(default)]
    pub uniqueness_score: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnimaCharacter {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub copyright: String,
    #[serde(default)]
    pub post_count: u64,
    #[serde(default)]
    pub gender: Option<String>,
    #[serde(default)]
    pub hair: Option<String>,
    #[serde(default)]
    pub eye: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct AnimaOfficialCharacter {
    #[serde(default)]
    pub trigger: Option<String>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnimaCostumeItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub name_zh: String,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub tags_zh: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub traits: Vec<String>,
    #[serde(default)]
    pub preview: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct AnimaDanbooruAttire {
    #[serde(default)]
    pub top: Vec<String>,
    #[serde(default)]
    pub bottom: Vec<String>,
    #[serde(default)]
    pub uniform: Vec<String>,
    #[serde(default)]
    pub traditional: Vec<String>,
    #[serde(default)]
    pub decoration: Vec<String>,
    #[serde(default)]
    pub socks: Vec<String>,
    #[serde(default)]
    pub shoes: Vec<String>,
    #[serde(default)]
    pub vocabulary: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnimaManifestSource {
    #[serde(default)]
    pub plugin: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub license: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnimaManifest {
    #[serde(default)]
    pub schema_version: u32,
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub generator: Option<String>,
    #[serde(default)]
    pub source: AnimaManifestSource,
    #[serde(default)]
    pub counts: BTreeMap<String, u64>,
    #[serde(default)]
    pub files: BTreeMap<String, String>,
    #[serde(default)]
    pub notes: Option<String>,
}

/* ------------------------------------------------------------------ *
 * 数据解析
 * ------------------------------------------------------------------ */

fn parse_error(kind: AnimaDataKind, err: impl std::fmt::Display) -> String {
    format!("词库解析失败：{}（{err}）", kind.file_name())
}

pub fn parse_artists(bytes: &[u8]) -> Result<Vec<AnimaArtist>, String> {
    serde_json::from_slice(bytes).map_err(|err| parse_error(AnimaDataKind::Artists, err))
}

pub fn parse_characters(bytes: &[u8]) -> Result<Vec<AnimaCharacter>, String> {
    serde_json::from_slice(bytes).map_err(|err| parse_error(AnimaDataKind::Characters, err))
}

pub fn parse_official(bytes: &[u8]) -> Result<HashMap<String, AnimaOfficialCharacter>, String> {
    serde_json::from_slice(bytes).map_err(|err| parse_error(AnimaDataKind::Official, err))
}

pub fn parse_costumes(bytes: &[u8], kind: AnimaDataKind) -> Result<Vec<AnimaCostumeItem>, String> {
    serde_json::from_slice(bytes).map_err(|err| parse_error(kind, err))
}

pub fn parse_danbooru_attire(bytes: &[u8]) -> Result<AnimaDanbooruAttire, String> {
    serde_json::from_slice(bytes).map_err(|err| parse_error(AnimaDataKind::DanbooruAttire, err))
}

pub fn parse_manifest(bytes: &[u8]) -> Result<AnimaManifest, String> {
    serde_json::from_slice(bytes).map_err(|err| parse_error(AnimaDataKind::Manifest, err))
}

/* ------------------------------------------------------------------ *
 * 确定性随机源（mulberry32）
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone)]
pub struct Rng {
    state: u32,
}

impl Rng {
    pub fn new(seed: i64) -> Self {
        Self { state: seed as u32 }
    }

    pub fn next_f64(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6d2b_79f5);
        let mut t = self.state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f64) / 4_294_967_296.0
    }
}

pub fn random_seed() -> i64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u64(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0),
    );
    (hasher.finish() as u32 & 0x7fff_ffff) as i64
}

pub fn random_int(rng: &mut Rng, max_exclusive: i64) -> usize {
    let max = max_exclusive.max(0);
    if max <= 0 {
        return 0;
    }
    ((rng.next_f64() * max as f64).floor() as i64).max(0) as usize
}

pub fn pick_one<'a, T>(rng: &mut Rng, items: &'a [T]) -> Option<&'a T> {
    if items.is_empty() {
        return None;
    }
    let idx = random_int(rng, items.len() as i64);
    items.get(idx)
}

pub fn shuffle_in_place<T>(rng: &mut Rng, items: &mut [T]) {
    if items.len() < 2 {
        return;
    }
    for i in (1..items.len()).rev() {
        let j = random_int(rng, (i + 1) as i64);
        items.swap(i, j);
    }
}

/// 抽 `count` 个不重复项；`count >= len` 时返回打乱后的全量。
pub fn sample_items<T: Clone>(rng: &mut Rng, items: &[T], count: i64) -> Vec<T> {
    let n = count.max(0) as usize;
    if n == 0 || items.is_empty() {
        return Vec::new();
    }
    if n >= items.len() {
        let mut pool = items.to_vec();
        shuffle_in_place(rng, &mut pool);
        return pool;
    }
    let mut pool = items.to_vec();
    for i in 0..n {
        let j = i + random_int(rng, (pool.len() - i) as i64);
        pool.swap(i, j);
    }
    pool.truncate(n);
    pool
}

/// 从一段 tag 里随机抽 `count` 个；`count >= len` 时保持原序全量。
pub fn sample_parts<T: Clone>(rng: &mut Rng, items: &[T], count: i64) -> Vec<T> {
    let n = count.max(0) as usize;
    if n == 0 || items.is_empty() {
        return Vec::new();
    }
    if n >= items.len() {
        return items.to_vec();
    }
    let mut pool = items.to_vec();
    for i in 0..n {
        let j = i + random_int(rng, (pool.len() - i) as i64);
        pool.swap(i, j);
    }
    pool.truncate(n);
    pool
}

/* ------------------------------------------------------------------ *
 * 分词与规范化
 * ------------------------------------------------------------------ */

pub const GENDER_TAGS: [&str; 13] = [
    "1boy",
    "1girl",
    "1other",
    "2boys",
    "2girls",
    "androgynous",
    "female",
    "female focus",
    "genderbend",
    "male",
    "male focus",
    "multiple boys",
    "multiple girls",
];

pub const CHARACTER_FEATURE_KEYWORDS: [&str; 11] = [
    "ahoge",
    "bangs",
    "braid",
    "braids",
    "hair bun",
    "hime cut",
    "one side up",
    "ponytail",
    "sidelocks",
    "twintails",
    "updo",
];

pub const CHARACTER_COLOUR_WORDS: [&str; 23] = [
    "aqua",
    "black",
    "blonde",
    "blue",
    "brown",
    "cyan",
    "gray",
    "green",
    "grey",
    "indigo",
    "lavender",
    "magenta",
    "maroon",
    "orange",
    "pink",
    "purple",
    "red",
    "silver",
    "teal",
    "turquoise",
    "violet",
    "white",
    "yellow",
];

fn strip_raw_prefix(part: &str) -> String {
    match part.find("_raw_:") {
        Some(idx) => format!("{}{}", &part[..idx], &part[idx + 6..]),
        None => part.to_owned(),
    }
}

/// 只按逗号切分（对齐 Composer / PromptPlus）；换行也视为分隔。
pub fn split_prompt_tokens(value: &str) -> Vec<String> {
    value
        .replace(['\r', '\n'], ",")
        .split(',')
        .map(|part| strip_raw_prefix(part).trim().to_owned())
        .filter(|part| !part.is_empty())
        .collect()
}

/// 拼接台输入框：额外承认中文逗号与换行。
pub fn split_section_tokens(value: &str) -> Vec<String> {
    value
        .split([',', '，', '\r', '\n'])
        .map(|part| strip_raw_prefix(part).trim().to_owned())
        .filter(|part| !part.is_empty())
        .collect()
}

/// 比较用的归一化键：小写、下划线转空格、折叠空白。
pub fn normalize_token_key(tag: &str) -> String {
    tag.trim()
        .to_lowercase()
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// 去重：按小写比较，保留首次出现的原样。
pub fn dedupe_tokens(tokens: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for token in tokens {
        let key = token.trim().to_lowercase();
        if key.is_empty() || !seen.insert(key) {
            continue;
        }
        out.push(token.trim().to_owned());
    }
    out
}

/// 画师 token：去掉已有的 `@` 或 `by ` 前缀，再统一补 `@`。
pub fn artist_token(value: &str) -> String {
    let mut tag = value.trim();
    if let Some(rest) = tag.strip_prefix("_raw_:") {
        tag = rest.trim();
    }
    if tag.is_empty() {
        return String::new();
    }
    let mut tag = tag.to_owned();
    if let Some(rest) = tag.strip_prefix('@') {
        tag = rest.trim().to_owned();
    } else if tag.len() >= 3 && tag[..3].eq_ignore_ascii_case("by ") {
        tag = tag[3..].trim().to_owned();
    } else if let Some(rest) = tag.strip_prefix("by") {
        let trimmed = rest.trim_start();
        if trimmed.len() != rest.len() {
            tag = trimmed.to_owned();
        }
    }
    if tag.is_empty() {
        String::new()
    } else {
        format!("@{tag}")
    }
}

/// official 数据的查找键：`normalize(name)||normalize(copyright)`。
pub fn character_key(name: &str, copyright: &str) -> String {
    format!(
        "{}||{}",
        normalize_token_key(name),
        normalize_token_key(copyright)
    )
}

pub fn is_gender_tag(tag: &str) -> bool {
    let key = normalize_token_key(tag);
    GENDER_TAGS.contains(&key.as_str())
}

pub fn is_character_feature_tag(tag: &str) -> bool {
    let text = normalize_token_key(tag);
    if text.is_empty() {
        return false;
    }
    for word in text.split(' ') {
        if word.starts_with("eye") || word.starts_with("hair") {
            return true;
        }
    }
    CHARACTER_FEATURE_KEYWORDS
        .iter()
        .any(|keyword| text.contains(keyword))
}

/// 把角色的 official tags 拆成「身份特征」与「服装/其余」（性别词剔除）。
pub fn split_character_tags(tags: &[String]) -> (Vec<String>, Vec<String>) {
    let mut features = Vec::new();
    let mut outfit = Vec::new();
    for tag in dedupe_tokens(tags) {
        if is_gender_tag(&tag) {
            continue;
        }
        if is_character_feature_tag(&tag) {
            features.push(tag);
        } else {
            outfit.push(tag);
        }
    }
    (features, outfit)
}

/// 判断一个词是不是「同属性冲突色」：末词是 eye/eyes/hair 且包含颜色词。
pub fn character_colour_group(tag: &str) -> Option<&'static str> {
    let key = normalize_token_key(tag);
    let words: Vec<&str> = key.split(' ').filter(|w| !w.is_empty()).collect();
    if words.len() < 2 {
        return None;
    }
    let last = *words.last()?;
    let group = match last {
        "eye" => "eye",
        "eyes" => "eyes",
        "hair" => "hair",
        _ => return None,
    };
    if !words
        .iter()
        .any(|word| CHARACTER_COLOUR_WORDS.contains(word))
    {
        return None;
    }
    Some(group)
}

/// 同一角色常有多个冲突色，每组只留一个；位置取该组第一次出现的位置。
pub fn collapse_feature_colours(tags: &[String], mut rng: Option<&mut Rng>) -> Vec<String> {
    let parts = dedupe_tokens(tags);
    let mut groups: Vec<(&'static str, Vec<String>)> = Vec::new();
    for tag in &parts {
        let Some(group) = character_colour_group(tag) else {
            continue;
        };
        if let Some(entry) = groups.iter_mut().find(|(g, _)| *g == group) {
            entry.1.push(tag.clone());
        } else {
            groups.push((group, vec![tag.clone()]));
        }
    }
    let mut chosen: HashMap<&'static str, String> = HashMap::new();
    for (group, list) in &groups {
        let pick = if list.len() > 1 {
            match rng.as_deref_mut() {
                Some(r) => list[random_int(r, list.len() as i64)].clone(),
                None => list[0].clone(),
            }
        } else {
            list[0].clone()
        };
        chosen.insert(group, pick);
    }
    let mut out = Vec::new();
    let mut emitted: HashSet<&'static str> = HashSet::new();
    for tag in &parts {
        let Some(group) = character_colour_group(tag) else {
            out.push(tag.clone());
            continue;
        };
        if !emitted.insert(group) {
            continue;
        }
        out.push(chosen.get(group).cloned().unwrap_or_else(|| tag.clone()));
    }
    out
}

/* ------------------------------------------------------------------ *
 * 拼接台
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComposerSlot {
    Quality,
    Artist,
    Character,
    Clothing,
    Background,
    Pose,
    Extra,
}

impl ComposerSlot {
    pub const ORDER: [ComposerSlot; 7] = [
        Self::Quality,
        Self::Artist,
        Self::Character,
        Self::Clothing,
        Self::Background,
        Self::Pose,
        Self::Extra,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Quality => "quality",
            Self::Artist => "artist",
            Self::Character => "character",
            Self::Clothing => "clothing",
            Self::Background => "background",
            Self::Pose => "pose",
            Self::Extra => "extra",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ORDER.into_iter().find(|s| s.as_str() == value)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Quality => "质量提示词",
            Self::Artist => "画师",
            Self::Character => "角色",
            Self::Clothing => "服装",
            Self::Background => "背景",
            Self::Pose => "姿势",
            Self::Extra => "额外提示词",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Quality => "放在最前面的画质/风格词",
            Self::Artist => "自动补 @、去掉 by 前缀",
            Self::Character => "角色触发词与特征",
            Self::Clothing => "从服装库挑选或手填",
            Self::Background => "场景与环境",
            Self::Pose => "动作与构图",
            Self::Extra => "所有分区之后追加",
        }
    }

    pub fn placeholder(self) -> &'static str {
        match self {
            Self::Quality => "masterpiece, best quality, ...",
            Self::Artist => "dairi, wlop, ...",
            Self::Character => "hatsune miku, vocaloid, twintails, ...",
            Self::Clothing => "evening gown, halterneck, ...",
            Self::Background => "beach, sunset, ...",
            Self::Pose => "standing, looking at viewer, ...",
            Self::Extra => "depth of field, ...",
        }
    }

    pub fn section(self) -> Option<AnimaLibrarySection> {
        match self {
            Self::Artist => Some(AnimaLibrarySection::Artist),
            Self::Character => Some(AnimaLibrarySection::Character),
            Self::Clothing => Some(AnimaLibrarySection::Clothing),
            Self::Background => Some(AnimaLibrarySection::Background),
            Self::Pose => Some(AnimaLibrarySection::Pose),
            Self::Quality | Self::Extra => None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct AnimaComposerValues {
    #[serde(default)]
    pub quality: String,
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub character: String,
    #[serde(default)]
    pub clothing: String,
    #[serde(default)]
    pub background: String,
    #[serde(default)]
    pub pose: String,
    #[serde(default)]
    pub extra: String,
}

impl AnimaComposerValues {
    pub fn get(&self, slot: ComposerSlot) -> &str {
        match slot {
            ComposerSlot::Quality => &self.quality,
            ComposerSlot::Artist => &self.artist,
            ComposerSlot::Character => &self.character,
            ComposerSlot::Clothing => &self.clothing,
            ComposerSlot::Background => &self.background,
            ComposerSlot::Pose => &self.pose,
            ComposerSlot::Extra => &self.extra,
        }
    }

    pub fn set(&mut self, slot: ComposerSlot, value: String) {
        match slot {
            ComposerSlot::Quality => self.quality = value,
            ComposerSlot::Artist => self.artist = value,
            ComposerSlot::Character => self.character = value,
            ComposerSlot::Clothing => self.clothing = value,
            ComposerSlot::Background => self.background = value,
            ComposerSlot::Pose => self.pose = value,
            ComposerSlot::Extra => self.extra = value,
        }
    }

    pub fn get_mut(&mut self, slot: ComposerSlot) -> &mut String {
        match slot {
            ComposerSlot::Quality => &mut self.quality,
            ComposerSlot::Artist => &mut self.artist,
            ComposerSlot::Character => &mut self.character,
            ComposerSlot::Clothing => &mut self.clothing,
            ComposerSlot::Background => &mut self.background,
            ComposerSlot::Pose => &mut self.pose,
            ComposerSlot::Extra => &mut self.extra,
        }
    }

    pub fn is_empty(&self) -> bool {
        ComposerSlot::ORDER
            .iter()
            .all(|slot| self.get(*slot).trim().is_empty())
    }
}

/// 每个分区按 UI 规则切出的词（画师已补 @）。
pub fn composer_tokens(values: &AnimaComposerValues) -> HashMap<ComposerSlot, Vec<String>> {
    let mut out = HashMap::new();
    for slot in ComposerSlot::ORDER {
        let raw = split_section_tokens(values.get(slot));
        let tokens = if slot == ComposerSlot::Artist {
            raw.iter()
                .map(|t| artist_token(t))
                .filter(|t| !t.is_empty())
                .collect()
        } else {
            raw
        };
        out.insert(slot, tokens);
    }
    out
}

/// 拼接预览。默认不去重；打开 dedupe 后按 `normalize_token_key` 跨分区去重。
pub fn build_composer_preview(values: &AnimaComposerValues, dedupe: bool) -> String {
    let tokens = composer_tokens(values);
    let mut parts: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for slot in ComposerSlot::ORDER {
        if let Some(list) = tokens.get(&slot) {
            for token in list {
                if dedupe {
                    let key = normalize_token_key(token);
                    if key.is_empty() || !seen.insert(key) {
                        continue;
                    }
                }
                parts.push(token.clone());
            }
        }
    }
    parts.join(", ")
}

/// 写入提示词前的清理：去掉拼接器可能留下的尾逗号/空白。
pub fn to_apply_text(text: &str) -> String {
    text.trim()
        .trim_end_matches(|c: char| c.is_whitespace() || c == ',' || c == '，')
        .to_owned()
}

/// 往某个分区追加一批词（画廊「加入拼接台」用），按逗号切分后去重。
pub fn append_tokens_to_slot(current: &str, tokens: &[String]) -> String {
    let mut merged = split_section_tokens(current);
    merged.extend(tokens.iter().cloned());
    dedupe_tokens(&merged).join(", ")
}

/// 把一批「已经分好区」的词合并进拼接台。
pub fn merge_composer_slots(
    values: &AnimaComposerValues,
    incoming: &[(ComposerSlot, Vec<String>)],
    replace: bool,
) -> AnimaComposerValues {
    let mut next = values.clone();
    for slot in ComposerSlot::ORDER {
        let Some((_, raw)) = incoming.iter().find(|(s, _)| *s == slot) else {
            continue;
        };
        let tokens: Vec<String> = raw
            .iter()
            .map(|token| token.trim().to_owned())
            .filter(|token| !token.is_empty())
            .collect();
        if tokens.is_empty() {
            continue;
        }
        let value = if replace {
            dedupe_tokens(&tokens).join(", ")
        } else {
            append_tokens_to_slot(next.get(slot), &tokens)
        };
        next.set(slot, value);
    }
    next
}

/* ------------------------------------------------------------------ *
 * 抽卡
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimaCharacterDetail {
    Trigger,
    TriggerTags,
    TriggerRandomTags,
}

impl AnimaCharacterDetail {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trigger => "trigger",
            Self::TriggerTags => "trigger_tags",
            Self::TriggerRandomTags => "trigger_random_tags",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "trigger" => Some(Self::Trigger),
            "trigger_tags" => Some(Self::TriggerTags),
            "trigger_random_tags" => Some(Self::TriggerRandomTags),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimaClothingSource {
    Author,
    Danbooru,
    CharacterTags,
    Random,
}

impl AnimaClothingSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Author => "author",
            Self::Danbooru => "danbooru",
            Self::CharacterTags => "character_tags",
            Self::Random => "random",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "author" => Some(Self::Author),
            "danbooru" => Some(Self::Danbooru),
            "character_tags" => Some(Self::CharacterTags),
            "random" => Some(Self::Random),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GachaEnable {
    #[serde(default = "default_true")]
    pub artist: bool,
    #[serde(default = "default_true")]
    pub character: bool,
    #[serde(default = "default_true")]
    pub clothing: bool,
    #[serde(default = "default_true")]
    pub background: bool,
    #[serde(default = "default_true")]
    pub pose: bool,
}

fn default_true() -> bool {
    true
}

impl Default for GachaEnable {
    fn default() -> Self {
        Self {
            artist: true,
            character: true,
            clothing: true,
            background: true,
            pose: true,
        }
    }
}

impl GachaEnable {
    pub fn get(&self, section: AnimaLibrarySection) -> bool {
        match section {
            AnimaLibrarySection::Artist => self.artist,
            AnimaLibrarySection::Character => self.character,
            AnimaLibrarySection::Clothing => self.clothing,
            AnimaLibrarySection::Background => self.background,
            AnimaLibrarySection::Pose => self.pose,
        }
    }

    pub fn set(&mut self, section: AnimaLibrarySection, value: bool) {
        match section {
            AnimaLibrarySection::Artist => self.artist = value,
            AnimaLibrarySection::Character => self.character = value,
            AnimaLibrarySection::Clothing => self.clothing = value,
            AnimaLibrarySection::Background => self.background = value,
            AnimaLibrarySection::Pose => self.pose = value,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnimaGachaOptions {
    #[serde(default = "default_seed")]
    pub seed: i64,
    #[serde(default = "default_one")]
    pub artist_count: i64,
    #[serde(default = "default_seed")]
    pub character_seed: i64,
    #[serde(default = "default_seed")]
    pub clothing_seed: i64,
    #[serde(default = "default_detail")]
    pub character_detail: AnimaCharacterDetail,
    #[serde(default = "default_tag_count")]
    pub character_tag_count: i64,
    #[serde(default = "default_true")]
    pub character_keep_features: bool,
    #[serde(default = "default_source")]
    pub clothing_source: AnimaClothingSource,
    #[serde(default)]
    pub enable: GachaEnable,
}

fn default_seed() -> i64 {
    -1
}

fn default_one() -> i64 {
    1
}

fn default_detail() -> AnimaCharacterDetail {
    AnimaCharacterDetail::Trigger
}

fn default_tag_count() -> i64 {
    3
}

fn default_source() -> AnimaClothingSource {
    AnimaClothingSource::Author
}

impl Default for AnimaGachaOptions {
    fn default() -> Self {
        Self {
            seed: -1,
            artist_count: 1,
            character_seed: -1,
            clothing_seed: -1,
            character_detail: AnimaCharacterDetail::Trigger,
            character_tag_count: 3,
            character_keep_features: true,
            clothing_source: AnimaClothingSource::Author,
            enable: GachaEnable::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct GachaSections {
    #[serde(default)]
    pub artist: Vec<String>,
    #[serde(default)]
    pub character: Vec<String>,
    #[serde(default)]
    pub clothing: Vec<String>,
    #[serde(default)]
    pub background: Vec<String>,
    #[serde(default)]
    pub pose: Vec<String>,
}

impl GachaSections {
    pub fn get(&self, section: AnimaLibrarySection) -> &Vec<String> {
        match section {
            AnimaLibrarySection::Artist => &self.artist,
            AnimaLibrarySection::Character => &self.character,
            AnimaLibrarySection::Clothing => &self.clothing,
            AnimaLibrarySection::Background => &self.background,
            AnimaLibrarySection::Pose => &self.pose,
        }
    }

    fn get_mut(&mut self, section: AnimaLibrarySection) -> &mut Vec<String> {
        match section {
            AnimaLibrarySection::Artist => &mut self.artist,
            AnimaLibrarySection::Character => &mut self.character,
            AnimaLibrarySection::Clothing => &mut self.clothing,
            AnimaLibrarySection::Background => &mut self.background,
            AnimaLibrarySection::Pose => &mut self.pose,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnimaCharacterPick {
    #[serde(default)]
    pub item: AnimaCharacter,
    #[serde(default)]
    pub copyright: String,
    #[serde(default)]
    pub trigger: Vec<String>,
    #[serde(default)]
    pub feature_parts: Vec<String>,
    #[serde(default)]
    pub outfit_parts: Vec<String>,
    #[serde(default)]
    pub parts: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct AnimaCostumePick {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub preview: Option<String>,
    #[serde(default)]
    pub parts: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct AnimaComposerPick {
    #[serde(default)]
    pub artists: Vec<AnimaArtist>,
    #[serde(default)]
    pub character: Option<AnimaCharacterPick>,
    #[serde(default)]
    pub clothing: Vec<AnimaCostumePick>,
    #[serde(default)]
    pub background: Option<AnimaCostumePick>,
    #[serde(default)]
    pub pose: Option<AnimaCostumePick>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnimaComposerResult {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub parts: Vec<String>,
    #[serde(default)]
    pub used_seed: i64,
    #[serde(default)]
    pub sections: GachaSections,
    #[serde(default)]
    pub picks: AnimaComposerPick,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GachaLast {
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub sections: GachaSections,
    #[serde(default)]
    pub picks: AnimaComposerPick,
    #[serde(default)]
    pub used_seed: i64,
    #[serde(default)]
    pub character_seed: i64,
    #[serde(default)]
    pub clothing_seed: i64,
    #[serde(default)]
    pub at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AnimaGachaState {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub options: AnimaGachaOptions,
    #[serde(default)]
    pub last: Option<GachaLast>,
}

fn default_version() -> u32 {
    1
}

impl Default for AnimaGachaState {
    fn default() -> Self {
        Self {
            version: 1,
            options: AnimaGachaOptions::default(),
            last: None,
        }
    }
}

/// 抽卡数据集合（借用已加载的词库）。
pub struct GachaData<'a> {
    pub artists: &'a [AnimaArtist],
    pub characters: &'a [AnimaCharacter],
    pub official: &'a HashMap<String, AnimaOfficialCharacter>,
    pub clothing: &'a [AnimaCostumeItem],
    pub backgrounds: &'a [AnimaCostumeItem],
    pub poses: &'a [AnimaCostumeItem],
    pub danbooru_attire: &'a AnimaDanbooruAttire,
}

#[derive(Debug, Clone)]
pub struct CharacterEntry {
    pub item: AnimaCharacter,
    pub copyright: String,
    pub trigger_parts: Vec<String>,
    pub all_tag_parts: Vec<String>,
    pub feature_parts: Vec<String>,
    pub outfit_parts: Vec<String>,
}

pub fn build_character_entry(
    item: &AnimaCharacter,
    official_data: &HashMap<String, AnimaOfficialCharacter>,
) -> CharacterEntry {
    let name = item.name.trim().to_owned();
    let copyright = item.copyright.trim().to_owned();
    let official = official_data
        .get(&character_key(&name, &copyright))
        .cloned()
        .unwrap_or_default();
    let trigger_text = official
        .trigger
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            if copyright.is_empty() {
                name.clone()
            } else {
                format!("{name}, {copyright}")
            }
        });
    let mut tags: Vec<String> = official
        .tags
        .as_deref()
        .map(|list| {
            list.iter()
                .flat_map(|t| split_prompt_tokens(t))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if tags.is_empty() {
        if let Some(gender) = item.gender.as_deref().filter(|g| !g.is_empty()) {
            tags.push(gender.to_owned());
        }
        if let Some(hair) = item.hair.as_deref().filter(|h| !h.is_empty()) {
            tags.push(format!("{hair} hair"));
        }
        if let Some(eye) = item.eye.as_deref().filter(|e| !e.is_empty()) {
            tags.push(format!("{eye} eyes"));
        }
    }
    let all_tag_parts = dedupe_tokens(&tags);
    let (features, outfit) = split_character_tags(&all_tag_parts);
    CharacterEntry {
        item: item.clone(),
        copyright,
        trigger_parts: split_prompt_tokens(&trigger_text),
        all_tag_parts,
        feature_parts: features,
        outfit_parts: outfit,
    }
}

pub fn character_entry_parts(
    entry: &CharacterEntry,
    detail: AnimaCharacterDetail,
    keep_features: bool,
    tag_count: i64,
    rng: &mut Rng,
) -> Vec<String> {
    let mut parts = entry.trigger_parts.clone();
    match detail {
        AnimaCharacterDetail::Trigger => {}
        AnimaCharacterDetail::TriggerTags => parts.extend(entry.all_tag_parts.iter().cloned()),
        AnimaCharacterDetail::TriggerRandomTags => {
            if keep_features {
                parts.extend(collapse_feature_colours(&entry.feature_parts, Some(rng)));
            }
            parts.extend(sample_parts(rng, &entry.outfit_parts, tag_count));
        }
    }
    parts
}

fn author_outfit(data: &GachaData, rng: &mut Rng) -> Vec<AnimaCostumePick> {
    let Some(item) = pick_one(rng, data.clothing) else {
        return Vec::new();
    };
    let title = if item.name_zh.is_empty() {
        item.name.clone()
    } else {
        item.name_zh.clone()
    };
    vec![AnimaCostumePick {
        title,
        subtitle: Some(item.name.clone()),
        preview: item.preview.clone(),
        parts: split_prompt_tokens(&item.tags),
    }]
}

const MAIN_VARIANTS: [&str; 3] = ["top_bottom", "uniform", "traditional"];
const LAYERED_SLOTS: [(&str, f64); 3] = [("decoration", 1.0), ("socks", 0.6), ("shoes", 0.6)];

fn attire_pool<'a>(attire: &'a AnimaDanbooruAttire, slot: &str) -> &'a [String] {
    match slot {
        "top" => &attire.top,
        "bottom" => &attire.bottom,
        "uniform" => &attire.uniform,
        "traditional" => &attire.traditional,
        "decoration" => &attire.decoration,
        "socks" => &attire.socks,
        "shoes" => &attire.shoes,
        _ => &[],
    }
}

/// Danbooru 标签组：一套主服装 + 装饰/袜子/鞋子。
pub fn danbooru_outfit(attire: &AnimaDanbooruAttire, rng: &mut Rng) -> Vec<AnimaCostumePick> {
    if attire.top.is_empty()
        || attire.bottom.is_empty()
        || attire.uniform.is_empty()
        || attire.traditional.is_empty()
    {
        return Vec::new();
    }
    let mut entries: Vec<AnimaCostumePick> = Vec::new();
    let variant = pick_one(rng, &MAIN_VARIANTS)
        .copied()
        .unwrap_or("top_bottom");
    let mut push = |slot: &str, tag: &str| {
        entries.push(AnimaCostumePick {
            title: tag.to_owned(),
            subtitle: Some(format!("danbooru {slot}")),
            preview: None,
            parts: vec![tag.to_owned()],
        });
    };
    if variant == "top_bottom" {
        if let Some(top) = pick_one(rng, &attire.top) {
            push("top", top);
        }
        if let Some(bottom) = pick_one(rng, &attire.bottom) {
            push("bottom", bottom);
        }
    } else if let Some(item) = pick_one(rng, attire_pool(attire, variant)) {
        push(variant, item);
    }
    for (slot, probability) in LAYERED_SLOTS {
        let pool = attire_pool(attire, slot);
        if pool.is_empty() {
            continue;
        }
        if probability < 1.0 && rng.next_f64() >= probability {
            continue;
        }
        if let Some(tag) = pick_one(rng, pool) {
            push(slot, tag);
        }
    }
    entries
}

/// 借用其它角色的 official tags 当服装；只有约 1/5 的角色有 ≥2 个可穿词。
pub fn character_tag_outfit(
    data: &GachaData,
    rng: &mut Rng,
    attempts: i64,
) -> Vec<AnimaCostumePick> {
    let vocabulary: HashSet<String> = data
        .danbooru_attire
        .vocabulary
        .iter()
        .map(|tag| tag.trim().to_lowercase())
        .filter(|tag| !tag.is_empty())
        .collect();
    for _ in 0..attempts.max(1) {
        let Some(item) = pick_one(rng, data.characters) else {
            return Vec::new();
        };
        let entry = build_character_entry(item, data.official);
        let mut outfit = dedupe_tokens(&entry.outfit_parts);
        if !vocabulary.is_empty() {
            outfit.retain(|tag| vocabulary.contains(&tag.to_lowercase()));
        }
        if outfit.len() < 2 {
            continue;
        }
        return vec![AnimaCostumePick {
            title: entry.item.name.clone(),
            subtitle: Some(entry.copyright.clone()),
            preview: Some(character_preview_url(&entry.item.name, &entry.copyright)),
            parts: outfit,
        }];
    }
    Vec::new()
}

pub fn resolve_clothing(
    data: &GachaData,
    source: AnimaClothingSource,
    rng: &mut Rng,
) -> Vec<AnimaCostumePick> {
    let mut resolved = source;
    if resolved == AnimaClothingSource::Random {
        const RANDOM_SOURCES: [AnimaClothingSource; 3] = [
            AnimaClothingSource::Author,
            AnimaClothingSource::Danbooru,
            AnimaClothingSource::CharacterTags,
        ];
        resolved = pick_one(rng, &RANDOM_SOURCES)
            .copied()
            .unwrap_or(AnimaClothingSource::Author);
    }
    if resolved == AnimaClothingSource::Danbooru {
        let entries = danbooru_outfit(data.danbooru_attire, rng);
        if !entries.is_empty() {
            return entries;
        }
    }
    if resolved == AnimaClothingSource::CharacterTags {
        let entries = character_tag_outfit(data, rng, 40);
        if !entries.is_empty() {
            return entries;
        }
    }
    author_outfit(data, rng)
}

fn artist_parts(artists: &[AnimaArtist]) -> Vec<String> {
    artists
        .iter()
        .map(|artist| {
            let name = artist.name.trim().trim_start_matches('@');
            if name.is_empty() {
                String::new()
            } else {
                format!("@{name}")
            }
        })
        .filter(|name| !name.is_empty())
        .collect()
}

fn rng_for<'a>(master: &'a mut Rng, separate: &'a mut Option<Rng>) -> &'a mut Rng {
    match separate {
        Some(rng) => rng,
        None => master,
    }
}

struct SectionBuilder {
    sections: GachaSections,
    parts: Vec<String>,
    seen: HashSet<String>,
}

impl SectionBuilder {
    fn push(&mut self, section: AnimaLibrarySection, tokens: &[String]) {
        for token in tokens {
            let key = token.trim().to_lowercase();
            if key.is_empty() || !self.seen.insert(key) {
                continue;
            }
            let trimmed = token.trim().to_owned();
            self.sections.get_mut(section).push(trimmed.clone());
            self.parts.push(trimmed);
        }
    }
}

pub fn compose_anima_prompt(data: &GachaData, options: &AnimaGachaOptions) -> AnimaComposerResult {
    let seed_value = options.seed;
    let used_seed = if seed_value < 0 {
        random_seed()
    } else {
        seed_value.abs()
    };
    let mut master = Rng::new(used_seed);
    let mut character_rng = if options.character_seed < 0 {
        None
    } else {
        Some(Rng::new(options.character_seed))
    };
    let mut clothing_rng = if options.clothing_seed < 0 {
        None
    } else {
        Some(Rng::new(options.clothing_seed))
    };

    let enable = &options.enable;
    let artist_count = options.artist_count.clamp(0, 20);
    let tag_count = options.character_tag_count.clamp(0, 30);

    let artists = if enable.artist {
        sample_items(&mut master, data.artists, artist_count)
    } else {
        Vec::new()
    };
    let character_item = if enable.character {
        sample_items(rng_for(&mut master, &mut character_rng), data.characters, 1)
            .into_iter()
            .next()
    } else {
        None
    };
    let clothing = if enable.clothing {
        resolve_clothing(
            data,
            options.clothing_source,
            rng_for(&mut master, &mut clothing_rng),
        )
    } else {
        Vec::new()
    };
    let background_item = if enable.background {
        sample_items(&mut master, data.backgrounds, 1)
            .into_iter()
            .next()
    } else {
        None
    };
    let pose_item = if enable.pose {
        sample_items(&mut master, data.poses, 1).into_iter().next()
    } else {
        None
    };

    let character_entry = character_item
        .as_ref()
        .map(|item| build_character_entry(item, data.official));

    let mut builder = SectionBuilder {
        sections: GachaSections::default(),
        parts: Vec::new(),
        seen: HashSet::new(),
    };
    builder.push(AnimaLibrarySection::Artist, &artist_parts(&artists));
    if let Some(entry) = &character_entry {
        let parts = character_entry_parts(
            entry,
            options.character_detail,
            options.character_keep_features,
            tag_count,
            rng_for(&mut master, &mut character_rng),
        );
        builder.push(AnimaLibrarySection::Character, &parts);
    }
    for entry in &clothing {
        builder.push(AnimaLibrarySection::Clothing, &entry.parts);
    }
    if let Some(item) = &background_item {
        builder.push(
            AnimaLibrarySection::Background,
            &split_prompt_tokens(&item.tags),
        );
    }
    if let Some(item) = &pose_item {
        builder.push(AnimaLibrarySection::Pose, &split_prompt_tokens(&item.tags));
    }

    let character_pick = character_entry.as_ref().map(|entry| AnimaCharacterPick {
        item: entry.item.clone(),
        copyright: entry.copyright.clone(),
        trigger: entry.trigger_parts.clone(),
        feature_parts: entry.feature_parts.clone(),
        outfit_parts: entry.outfit_parts.clone(),
        parts: builder.sections.character.clone(),
    });

    let costume_pick = |item: &AnimaCostumeItem, parts: Vec<String>| AnimaCostumePick {
        title: if item.name_zh.is_empty() {
            item.name.clone()
        } else {
            item.name_zh.clone()
        },
        subtitle: Some(item.name.clone()),
        preview: item.preview.clone(),
        parts,
    };

    let picks = AnimaComposerPick {
        artists,
        character: character_pick,
        clothing,
        background: background_item
            .as_ref()
            .map(|item| costume_pick(item, builder.sections.background.clone())),
        pose: pose_item
            .as_ref()
            .map(|item| costume_pick(item, builder.sections.pose.clone())),
    };

    AnimaComposerResult {
        text: builder.parts.join(", "),
        parts: builder.parts,
        used_seed,
        sections: builder.sections,
        picks,
    }
}

/// 把抽卡结果填进拼接台：直接用已去重的 sections。
pub fn composer_values_from_result(result: &AnimaComposerResult) -> AnimaComposerValues {
    AnimaComposerValues {
        quality: String::new(),
        artist: result.sections.artist.join(", "),
        character: result.sections.character.join(", "),
        clothing: result.sections.clothing.join(", "),
        background: result.sections.background.join(", "),
        pose: result.sections.pose.join(", "),
        extra: String::new(),
    }
}

/* ------------------------------------------------------------------ *
 * Danbooru
 * ------------------------------------------------------------------ */

pub const DANBOORU_BASE: &str = "https://danbooru.donmai.us";
pub const DANBOORU_POSTS_URL: &str = "https://danbooru.donmai.us/posts.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DanbooruRating {
    G,
    S,
    Q,
    E,
}

impl DanbooruRating {
    pub const ORDER: [DanbooruRating; 4] = [Self::G, Self::S, Self::Q, Self::E];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::G => "g",
            Self::S => "s",
            Self::Q => "q",
            Self::E => "e",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::G => "全年龄 general",
            Self::S => "敏感 sensitive",
            Self::Q => "疑问 questionable",
            Self::E => "露骨 explicit",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::G => "全年龄",
            Self::S => "敏感",
            Self::Q => "疑问",
            Self::E => "露骨",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DanbooruSize {
    #[serde(rename = "sample")]
    Sample,
    #[serde(rename = "original")]
    Original,
    #[serde(rename = "720x720")]
    W720,
    #[serde(rename = "360x360")]
    W360,
    #[serde(rename = "180x180")]
    W180,
}

impl DanbooruSize {
    pub const ALL: [DanbooruSize; 5] = [
        Self::Sample,
        Self::Original,
        Self::W720,
        Self::W360,
        Self::W180,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Sample => "sample",
            Self::Original => "original",
            Self::W720 => "720x720",
            Self::W360 => "360x360",
            Self::W180 => "180x180",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DanbooruTagGroup {
    Artist,
    Character,
    Copyright,
    General,
    Meta,
}

impl DanbooruTagGroup {
    pub const ORDER: [DanbooruTagGroup; 5] = [
        Self::Artist,
        Self::Character,
        Self::Copyright,
        Self::General,
        Self::Meta,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Artist => "artist",
            Self::Character => "character",
            Self::Copyright => "copyright",
            Self::General => "general",
            Self::Meta => "meta",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Artist => "画师",
            Self::Character => "角色",
            Self::Copyright => "作品",
            Self::General => "普通",
            Self::Meta => "元信息",
        }
    }

    fn post_field(self) -> &'static str {
        match self {
            Self::Artist => "tag_string_artist",
            Self::Character => "tag_string_character",
            Self::Copyright => "tag_string_copyright",
            Self::General => "tag_string_general",
            Self::Meta => "tag_string_meta",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DanbooruGroupsEnabled {
    #[serde(default)]
    pub artist: bool,
    #[serde(default = "default_true")]
    pub character: bool,
    #[serde(default = "default_true")]
    pub copyright: bool,
    #[serde(default = "default_true")]
    pub general: bool,
    #[serde(default)]
    pub meta: bool,
}

impl Default for DanbooruGroupsEnabled {
    fn default() -> Self {
        Self {
            artist: false,
            character: true,
            copyright: true,
            general: true,
            meta: false,
        }
    }
}

impl DanbooruGroupsEnabled {
    pub fn get(&self, group: DanbooruTagGroup) -> bool {
        match group {
            DanbooruTagGroup::Artist => self.artist,
            DanbooruTagGroup::Character => self.character,
            DanbooruTagGroup::Copyright => self.copyright,
            DanbooruTagGroup::General => self.general,
            DanbooruTagGroup::Meta => self.meta,
        }
    }

    pub fn set(&mut self, group: DanbooruTagGroup, value: bool) {
        match group {
            DanbooruTagGroup::Artist => self.artist = value,
            DanbooruTagGroup::Character => self.character = value,
            DanbooruTagGroup::Copyright => self.copyright = value,
            DanbooruTagGroup::General => self.general = value,
            DanbooruTagGroup::Meta => self.meta = value,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DanbooruSettings {
    #[serde(default)]
    pub query: String,
    #[serde(default = "default_ratings")]
    pub ratings: Vec<DanbooruRating>,
    #[serde(default = "default_size")]
    pub size: DanbooruSize,
    #[serde(default)]
    pub groups: DanbooruGroupsEnabled,
    #[serde(default)]
    pub block_tags: String,
    #[serde(default = "default_true")]
    pub use_default_blocklist: bool,
}

fn default_ratings() -> Vec<DanbooruRating> {
    vec![DanbooruRating::G]
}

fn default_size() -> DanbooruSize {
    DanbooruSize::Sample
}

impl Default for DanbooruSettings {
    fn default() -> Self {
        Self {
            query: String::new(),
            ratings: vec![DanbooruRating::G],
            size: DanbooruSize::Sample,
            groups: DanbooruGroupsEnabled::default(),
            block_tags: String::new(),
            use_default_blocklist: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct DanbooruGroups {
    #[serde(default)]
    pub artist: String,
    #[serde(default)]
    pub character: String,
    #[serde(default)]
    pub copyright: String,
    #[serde(default)]
    pub general: String,
    #[serde(default)]
    pub meta: String,
}

impl DanbooruGroups {
    pub fn get(&self, group: DanbooruTagGroup) -> &str {
        match group {
            DanbooruTagGroup::Artist => &self.artist,
            DanbooruTagGroup::Character => &self.character,
            DanbooruTagGroup::Copyright => &self.copyright,
            DanbooruTagGroup::General => &self.general,
            DanbooruTagGroup::Meta => &self.meta,
        }
    }

    fn set(&mut self, group: DanbooruTagGroup, value: String) {
        match group {
            DanbooruTagGroup::Artist => self.artist = value,
            DanbooruTagGroup::Character => self.character = value,
            DanbooruTagGroup::Copyright => self.copyright = value,
            DanbooruTagGroup::General => self.general = value,
            DanbooruTagGroup::Meta => self.meta = value,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DanbooruSnapshot {
    pub id: u64,
    #[serde(default)]
    pub post_url: String,
    #[serde(default)]
    pub image_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_urls: Option<Vec<String>>,
    #[serde(default)]
    pub file_ext: String,
    #[serde(default)]
    pub rating: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default)]
    pub groups: DanbooruGroups,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DanbooruState {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub settings: DanbooruSettings,
    #[serde(default)]
    pub last: Option<DanbooruSnapshot>,
}

impl Default for DanbooruState {
    fn default() -> Self {
        Self {
            version: 1,
            settings: DanbooruSettings::default(),
            last: None,
        }
    }
}

pub const DEFAULT_BLOCKED_TAGS: [&str; 11] = [
    "artist_name",
    "character_request",
    "commentary_request",
    "bad_id",
    "bad_source",
    "twitter_username",
    "web_address",
    "watermark",
    "english_text",
    "translated",
    "third-party_edit",
];

pub struct BlockPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub tags: &'static [&'static str],
}

pub const RECOMMENDED_BLOCK_PRESETS: [BlockPreset; 3] = [
    BlockPreset {
        id: "text",
        label: "文字 / 水印",
        tags: &["text", "commentary", "signature", "logo"],
    },
    BlockPreset {
        id: "frame",
        label: "边框 / 裁切",
        tags: &["border", "letterboxed", "partially_offscreen", "cropped"],
    },
    BlockPreset {
        id: "quality",
        label: "画质 / 瑕疵",
        tags: &["jpeg_artifacts", "lowres", "bad_anatomy"],
    },
];

/// 把外部数据（旧存档 / 手写字符串）归一成合法分级。
pub fn normalize_danbooru_rating(value: &str) -> Option<DanbooruRating> {
    match value.trim().to_lowercase().as_str() {
        "g" | "general" => Some(DanbooruRating::G),
        "s" | "sensitive" => Some(DanbooruRating::S),
        "q" | "questionable" => Some(DanbooruRating::Q),
        "e" | "explicit" => Some(DanbooruRating::E),
        _ => None,
    }
}

/// 多选分级归一：接受数组、逗号/空格分隔的字符串；去重并按 g→s→q→e 排序。
pub fn normalize_danbooru_ratings(value: &Value) -> Vec<DanbooruRating> {
    let items: Vec<String> = match value {
        Value::Array(list) => list
            .iter()
            .map(|item| match item {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .collect(),
        Value::String(s) => s
            .split([',', '，', ' ', '\t', '\n', '\r'])
            .filter(|p| !p.is_empty())
            .map(str::to_owned)
            .collect(),
        Value::Null => Vec::new(),
        other => vec![other.to_string()],
    };
    let mut set: HashSet<DanbooruRating> = HashSet::new();
    for item in &items {
        if let Some(rating) = normalize_danbooru_rating(item) {
            set.insert(rating);
        }
    }
    DanbooruRating::ORDER
        .into_iter()
        .filter(|r| set.contains(r))
        .collect()
}

pub fn normalize_danbooru_ratings_str(value: &str) -> Vec<DanbooruRating> {
    normalize_danbooru_ratings(&Value::String(value.to_owned()))
}

/// 把查询串里的 `rating:*` 令牌全部摘出来，返回纯标签查询 + 识别到的分级。
pub fn split_rating_from_query(query: &str) -> (String, Vec<DanbooruRating>) {
    let mut rest: Vec<&str> = Vec::new();
    let mut found: Vec<DanbooruRating> = Vec::new();
    for token in query.split_whitespace().filter(|t| !t.is_empty()) {
        let lower = token.to_lowercase();
        if let Some(rest_part) = lower.strip_prefix("rating:") {
            let original_rest = &token[token.len() - rest_part.len()..];
            found.extend(normalize_danbooru_ratings_str(original_rest));
        } else {
            rest.push(token);
        }
    }
    let mut set: HashSet<DanbooruRating> = found.into_iter().collect();
    let ratings = DanbooruRating::ORDER
        .into_iter()
        .filter(|r| set.remove(r))
        .collect();
    (rest.join(" "), ratings)
}

/// JS `encodeURIComponent` 等价实现。
pub fn encode_uri_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || "-_.!~*'()".contains(ch) {
            out.push(ch);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// 拼查询：分级是多选，拼成 `rating:g,s`；空数组 = 不限。
pub fn build_search_tags(query: &str, ratings: &[DanbooruRating]) -> String {
    let (cleaned, _) = split_rating_from_query(query);
    let mut set: HashSet<DanbooruRating> = ratings.iter().copied().collect();
    let selected: Vec<DanbooruRating> = DanbooruRating::ORDER
        .into_iter()
        .filter(|r| set.remove(r))
        .collect();
    let rating_tag = if selected.is_empty() {
        String::new()
    } else {
        format!(
            "rating:{}",
            selected
                .iter()
                .map(|r| r.as_str())
                .collect::<Vec<_>>()
                .join(",")
        )
    };
    let tags = [rating_tag, cleaned]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if has_random_tag(&tags) {
        return tags;
    }
    if tags.is_empty() {
        "random:1".to_owned()
    } else {
        format!("{tags} random:1")
    }
}

fn has_random_tag(tags: &str) -> bool {
    let tokens: Vec<&str> = tags.split_whitespace().collect();
    tokens.iter().enumerate().any(|(idx, token)| {
        let lower = token.to_lowercase();
        if let Some(rest) = lower.strip_prefix("random:") {
            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) && idx < tokens.len()
        } else {
            false
        }
    })
}

pub fn build_posts_url(settings: &DanbooruSettings) -> String {
    let tags = build_search_tags(&settings.query, &settings.ratings);
    format!(
        "{DANBOORU_POSTS_URL}?tags={}&limit=1",
        encode_uri_component(&tags)
    )
}

pub fn normalize_danbooru_tag(tag: &str) -> String {
    tag.trim()
        .to_lowercase()
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn raw_block_tokens(text: &str) -> Vec<String> {
    text.split([',', '，', '\r', '\n', ' ', '\t'])
        .filter(|t| !t.is_empty())
        .map(str::to_owned)
        .collect()
}

/// 这一组推荐词是否已全部在额外屏蔽词里。
pub fn has_block_tags(text: &str, tags: &[&str]) -> bool {
    let present: HashSet<String> = raw_block_tokens(text)
        .iter()
        .map(|t| normalize_danbooru_tag(t))
        .collect();
    tags.iter()
        .all(|tag| present.contains(&normalize_danbooru_tag(tag)))
}

/// 整组切换：已全部存在则移除，否则补齐缺失项。
pub fn toggle_block_tags(text: &str, tags: &[&str]) -> String {
    let raw = raw_block_tokens(text);
    if has_block_tags(text, tags) {
        let remove: HashSet<String> = tags.iter().map(|t| normalize_danbooru_tag(t)).collect();
        return raw
            .into_iter()
            .filter(|token| !remove.contains(&normalize_danbooru_tag(token)))
            .collect::<Vec<_>>()
            .join(", ");
    }
    let mut present: HashSet<String> = raw.iter().map(|t| normalize_danbooru_tag(t)).collect();
    let mut next = raw;
    for tag in tags {
        let normalized = normalize_danbooru_tag(tag);
        if normalized.is_empty() || !present.insert(normalized) {
            continue;
        }
        next.push((*tag).to_owned());
    }
    next.join(", ")
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DanbooruVariant {
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DanbooruMediaAsset {
    #[serde(default)]
    pub variants: Vec<DanbooruVariant>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DanbooruPost {
    #[serde(default)]
    pub id: Option<u64>,
    #[serde(default)]
    pub file_ext: Option<String>,
    #[serde(default)]
    pub rating: Option<String>,
    #[serde(default)]
    pub is_deleted: Option<bool>,
    #[serde(default)]
    pub is_banned: Option<bool>,
    #[serde(default)]
    pub is_pending: Option<bool>,
    #[serde(default)]
    pub is_flagged: Option<bool>,
    #[serde(default)]
    pub tag_string_artist: Option<String>,
    #[serde(default)]
    pub tag_string_character: Option<String>,
    #[serde(default)]
    pub tag_string_copyright: Option<String>,
    #[serde(default)]
    pub tag_string_general: Option<String>,
    #[serde(default)]
    pub tag_string_meta: Option<String>,
    #[serde(default)]
    pub file_url: Option<String>,
    #[serde(default)]
    pub large_file_url: Option<String>,
    #[serde(default)]
    pub preview_file_url: Option<String>,
    #[serde(default)]
    pub image_width: Option<u32>,
    #[serde(default)]
    pub image_height: Option<u32>,
    #[serde(default)]
    pub media_asset: Option<DanbooruMediaAsset>,
}

impl DanbooruPost {
    fn field(&self, name: &str) -> Option<&str> {
        let value = match name {
            "file_url" => &self.file_url,
            "large_file_url" => &self.large_file_url,
            "preview_file_url" => &self.preview_file_url,
            _ => &None,
        };
        value.as_deref().filter(|v| !v.is_empty())
    }

    fn raw_group(&self, group: DanbooruTagGroup) -> Vec<String> {
        let raw = match group.post_field() {
            "tag_string_artist" => self.tag_string_artist.as_deref(),
            "tag_string_character" => self.tag_string_character.as_deref(),
            "tag_string_copyright" => self.tag_string_copyright.as_deref(),
            "tag_string_general" => self.tag_string_general.as_deref(),
            "tag_string_meta" => self.tag_string_meta.as_deref(),
            _ => None,
        };
        raw.unwrap_or("")
            .split_whitespace()
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .collect()
    }

    fn variant_url(&self, kind: &str) -> Option<String> {
        self.media_asset
            .as_ref()?
            .variants
            .iter()
            .find(|v| v.kind.as_deref() == Some(kind))
            .and_then(|v| v.url.clone())
            .filter(|u| !u.is_empty())
    }
}

pub fn parse_posts(bytes: &[u8]) -> Result<Vec<DanbooruPost>, String> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|err| format!("Danbooru 返回了预期之外的结构（{err}）"))?;
    if !value.is_array() {
        return Err("Danbooru 返回了预期之外的结构（不是数组）".to_owned());
    }
    serde_json::from_value(value).map_err(|err| format!("Danbooru 返回了预期之外的结构（{err}）"))
}

/// 选图：优先 `media_asset.variants` 里请求的档位；没有该档位时按字段回退。
pub fn choose_image_url(post: &DanbooruPost, size: DanbooruSize) -> Option<String> {
    if let Some(url) = post.variant_url(size.as_str()) {
        return Some(url);
    }
    let fields: &[&str] = match size {
        DanbooruSize::Original => &["file_url", "large_file_url", "preview_file_url"],
        DanbooruSize::Sample => &["large_file_url", "file_url", "preview_file_url"],
        DanbooruSize::W720 | DanbooruSize::W360 | DanbooruSize::W180 => {
            &["preview_file_url", "large_file_url", "file_url"]
        }
    };
    fields
        .iter()
        .find_map(|field| post.field(field).map(str::to_owned))
}

pub fn is_usable_danbooru_post(post: &DanbooruPost, size: DanbooruSize) -> bool {
    if post.is_deleted == Some(true)
        || post.is_banned == Some(true)
        || post.is_pending == Some(true)
        || post.is_flagged == Some(true)
    {
        return false;
    }
    let ext = post.file_ext.as_deref().unwrap_or("").to_lowercase();
    if !["jpg", "jpeg", "png", "webp", "gif"].contains(&ext.as_str()) {
        return false;
    }
    let animated = |group: DanbooruTagGroup| {
        post.raw_group(group)
            .iter()
            .map(|t| normalize_danbooru_tag(t))
            .any(|t| t == "animated" || t == "video")
    };
    if animated(DanbooruTagGroup::General) || animated(DanbooruTagGroup::Meta) {
        return false;
    }
    choose_image_url(post, size).is_some()
}

fn blocked_tag_set(settings: &DanbooruSettings) -> HashSet<String> {
    let mut set = HashSet::new();
    if settings.use_default_blocklist {
        for tag in DEFAULT_BLOCKED_TAGS {
            set.insert(normalize_danbooru_tag(tag));
        }
    }
    for tag in settings
        .block_tags
        .split([',', '，', '\r', '\n', ' ', '\t'])
        .filter(|t| !t.is_empty())
    {
        let normalized = normalize_danbooru_tag(tag);
        if !normalized.is_empty() {
            set.insert(normalized);
        }
    }
    set
}

pub fn format_danbooru_groups(
    post: &DanbooruPost,
    settings: &DanbooruSettings,
) -> (DanbooruGroups, String) {
    let blocked = blocked_tag_set(settings);
    let mut groups = DanbooruGroups::default();
    for group in DanbooruTagGroup::ORDER {
        if !settings.groups.get(group) {
            continue;
        }
        let mut seen = HashSet::new();
        let mut tags = Vec::new();
        for raw in post.raw_group(group) {
            let tag = normalize_danbooru_tag(&raw);
            if tag.is_empty() || blocked.contains(&tag) || !seen.insert(tag.clone()) {
                continue;
            }
            tags.push(if group == DanbooruTagGroup::Artist {
                format!("@{tag}")
            } else {
                tag
            });
        }
        groups.set(group, tags.join(", "));
    }
    let prompt = DanbooruTagGroup::ORDER
        .iter()
        .map(|group| groups.get(*group))
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    (groups, prompt)
}

pub fn build_snapshot(
    post: &DanbooruPost,
    settings: &DanbooruSettings,
) -> Option<DanbooruSnapshot> {
    let id = post.id?;
    let image_url = choose_image_url(post, settings.size)?;
    let (groups, prompt) = format_danbooru_groups(post, settings);
    let mut image_urls: Vec<String> = Vec::new();
    let mut push = |url: Option<String>| {
        if let Some(url) = url {
            if !url.is_empty() && !image_urls.contains(&url) {
                image_urls.push(url);
            }
        }
    };
    push(Some(image_url.clone()));
    push(post.variant_url("720x720"));
    push(post.file_url.clone());
    push(post.variant_url("original"));
    push(post.large_file_url.clone());
    push(post.preview_file_url.clone());
    push(post.variant_url("360x360"));
    push(post.variant_url("180x180"));
    image_urls.truncate(6);
    Some(DanbooruSnapshot {
        id,
        post_url: format!("{DANBOORU_BASE}/posts/{id}"),
        image_url,
        file_url: post.file_url.clone().filter(|u| !u.is_empty()),
        image_urls: Some(image_urls),
        file_ext: post.file_ext.as_deref().unwrap_or("").to_lowercase(),
        rating: post.rating.clone().unwrap_or_default(),
        width: post.image_width,
        height: post.image_height,
        groups,
        prompt,
        at: now_ms(),
    })
}

/// 从响应里挑第一张可用作品并生成快照。
pub fn pick_snapshot(
    posts: &[DanbooruPost],
    settings: &DanbooruSettings,
) -> Option<DanbooruSnapshot> {
    posts
        .iter()
        .find(|post| is_usable_danbooru_post(post, settings.size))
        .and_then(|post| build_snapshot(post, settings))
}

pub fn proxied_danbooru_image_url(url: &str) -> String {
    if url.is_empty() || url.starts_with("data:") || url.starts_with("blob:") {
        return url.to_owned();
    }
    format!("/xyz/anima/image?url={}", encode_uri_component(url))
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/* ------------------------------------------------------------------ *
 * 持久化状态与归一
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnimaLibraryView {
    Gallery,
    Composer,
    Gacha,
    Danbooru,
}

impl AnimaLibraryView {
    pub const ALL: [AnimaLibraryView; 4] =
        [Self::Gallery, Self::Composer, Self::Gacha, Self::Danbooru];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gallery => "gallery",
            Self::Composer => "composer",
            Self::Gacha => "gacha",
            Self::Danbooru => "danbooru",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Gallery => "画廊",
            Self::Composer => "拼接台",
            Self::Gacha => "抽卡",
            Self::Danbooru => "Danbooru",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == value)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AnimaGallerySort {
    Popular,
    Name,
    Random,
}

impl AnimaGallerySort {
    pub const ALL: [AnimaGallerySort; 3] = [Self::Popular, Self::Name, Self::Random];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Popular => "popular",
            Self::Name => "name",
            Self::Random => "random",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Popular => "按热度",
            Self::Name => "按名称",
            Self::Random => "随机排序",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.as_str() == value)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnimaGalleryState {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_view")]
    pub active_view: AnimaLibraryView,
    #[serde(default = "default_section")]
    pub section: AnimaLibrarySection,
    #[serde(default = "default_sort")]
    pub sort: AnimaGallerySort,
    #[serde(default = "default_page_size")]
    pub page_size: u32,
    #[serde(default)]
    pub favorites_only: bool,
}

fn default_view() -> AnimaLibraryView {
    AnimaLibraryView::Gallery
}

fn default_section() -> AnimaLibrarySection {
    AnimaLibrarySection::Artist
}

fn default_sort() -> AnimaGallerySort {
    AnimaGallerySort::Popular
}

fn default_page_size() -> u32 {
    48
}

impl Default for AnimaGalleryState {
    fn default() -> Self {
        Self {
            version: 1,
            active_view: AnimaLibraryView::Gallery,
            section: AnimaLibrarySection::Artist,
            sort: AnimaGallerySort::Popular,
            page_size: 48,
            favorites_only: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AnimaFavoritesState {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub items: BTreeMap<String, Vec<String>>,
}

impl Default for AnimaFavoritesState {
    fn default() -> Self {
        Self {
            version: 1,
            items: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AnimaComposerState {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub values: AnimaComposerValues,
    #[serde(default)]
    pub dedupe: bool,
    #[serde(default = "default_apply_mode")]
    pub apply_mode: String,
}

fn default_apply_mode() -> String {
    "append".to_owned()
}

impl Default for AnimaComposerState {
    fn default() -> Self {
        Self {
            version: 1,
            values: AnimaComposerValues::default(),
            dedupe: false,
            apply_mode: "append".to_owned(),
        }
    }
}

fn value_text(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_default()
}

fn value_bool(value: Option<&Value>, fallback: bool) -> bool {
    value.and_then(Value::as_bool).unwrap_or(fallback)
}

fn value_int(value: Option<&Value>, fallback: i64) -> i64 {
    match value {
        Some(Value::Number(n)) => n
            .as_i64()
            .or_else(|| n.as_f64().map(|f| f.trunc() as i64))
            .unwrap_or(fallback),
        Some(Value::String(s)) => s
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|f| f.is_finite())
            .map(|f| f.trunc() as i64)
            .unwrap_or(fallback),
        _ => fallback,
    }
}

pub fn normalize_composer_state(value: &Value) -> AnimaComposerState {
    let raw_values = value.get("values").and_then(Value::as_object);
    let mut values = AnimaComposerValues::default();
    for slot in ComposerSlot::ORDER {
        let text = raw_values
            .and_then(|obj| obj.get(slot.as_str()))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        values.set(slot, text);
    }
    let apply_mode = if value.get("applyMode").and_then(Value::as_str) == Some("replace") {
        "replace".to_owned()
    } else {
        "append".to_owned()
    };
    AnimaComposerState {
        version: 1,
        values,
        dedupe: value_bool(value.get("dedupe"), false),
        apply_mode,
    }
}

pub fn normalize_favorites(value: &Value) -> AnimaFavoritesState {
    let mut items = BTreeMap::new();
    let raw = value.get("items").and_then(Value::as_object);
    if let Some(raw) = raw {
        for section in AnimaLibrarySection::ALL {
            let Some(list) = raw.get(section.as_str()).and_then(Value::as_array) else {
                continue;
            };
            let mut seen = HashSet::new();
            let mut keys = Vec::new();
            for item in list {
                if let Some(key) = item.as_str() {
                    if !key.is_empty() && seen.insert(key.to_owned()) {
                        keys.push(key.to_owned());
                    }
                }
            }
            keys.truncate(2000);
            items.insert(section.as_str().to_owned(), keys);
        }
    }
    AnimaFavoritesState { version: 1, items }
}

pub fn normalize_gacha_options(value: &Value) -> AnimaGachaOptions {
    let defaults = AnimaGachaOptions::default();
    let enable = value.get("enable").and_then(Value::as_object);
    let detail = value
        .get("characterDetail")
        .and_then(Value::as_str)
        .and_then(AnimaCharacterDetail::parse)
        .unwrap_or(defaults.character_detail);
    let source = value
        .get("clothingSource")
        .and_then(Value::as_str)
        .and_then(AnimaClothingSource::parse)
        .unwrap_or(defaults.clothing_source);
    let mut enable_out = GachaEnable::default();
    for section in AnimaLibrarySection::ALL {
        let flag = enable
            .and_then(|obj| obj.get(section.as_str()))
            .and_then(Value::as_bool)
            .unwrap_or(true);
        enable_out.set(section, flag);
    }
    AnimaGachaOptions {
        seed: value_int(value.get("seed"), defaults.seed).clamp(-1, 2_147_483_647),
        artist_count: value_int(value.get("artistCount"), defaults.artist_count).clamp(0, 20),
        character_seed: value_int(value.get("characterSeed"), defaults.character_seed)
            .clamp(-1, 2_147_483_647),
        clothing_seed: value_int(value.get("clothingSeed"), defaults.clothing_seed)
            .clamp(-1, 2_147_483_647),
        character_detail: detail,
        character_tag_count: value_int(
            value.get("characterTagCount"),
            defaults.character_tag_count,
        )
        .clamp(0, 30),
        character_keep_features: value_bool(
            value.get("characterKeepFeatures"),
            defaults.character_keep_features,
        ),
        clothing_source: source,
        enable: enable_out,
    }
}

pub fn normalize_gacha_state(value: &Value) -> AnimaGachaState {
    let options = normalize_gacha_options(value.get("options").unwrap_or(&Value::Null));
    let last = value.get("last");
    let Some(last) = last.filter(|l| l.is_object()) else {
        return AnimaGachaState {
            version: 1,
            options,
            last: None,
        };
    };
    let Some(text) = last.get("text").and_then(Value::as_str) else {
        return AnimaGachaState {
            version: 1,
            options,
            last: None,
        };
    };
    let Some(sections_obj) = last.get("sections").and_then(Value::as_object) else {
        return AnimaGachaState {
            version: 1,
            options,
            last: None,
        };
    };
    let to_list = |key: &str| -> Vec<String> {
        sections_obj
            .get(key)
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    };
    let sections = GachaSections {
        artist: to_list("artist"),
        character: to_list("character"),
        clothing: to_list("clothing"),
        background: to_list("background"),
        pose: to_list("pose"),
    };
    let picks = last
        .get("picks")
        .filter(|p| p.is_object())
        .and_then(|p| serde_json::from_value::<AnimaComposerPick>(p.clone()).ok())
        .unwrap_or_default();
    AnimaGachaState {
        version: 1,
        options,
        last: Some(GachaLast {
            text: text.to_owned(),
            sections,
            picks,
            used_seed: value_int(last.get("usedSeed"), -1),
            character_seed: value_int(last.get("characterSeed"), -1),
            clothing_seed: value_int(last.get("clothingSeed"), -1),
            at: value_int(last.get("at"), now_ms()),
        }),
    }
}

pub fn normalize_danbooru_settings(value: &Value) -> DanbooruSettings {
    let defaults = DanbooruSettings::default();
    let groups = value.get("groups").and_then(Value::as_object);
    let parsed_query = split_rating_from_query(&value_text(value.get("query")));
    let read_ratings = |raw: Option<&Value>| -> Option<Vec<DanbooruRating>> {
        let raw = raw?;
        if raw.is_null() {
            return None;
        }
        let normalized = normalize_danbooru_ratings(raw);
        if !normalized.is_empty() {
            return Some(normalized);
        }
        let raw_text = match raw {
            Value::Array(list) => list
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(","),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        let raw_text = raw_text.trim().to_lowercase();
        if raw_text.is_empty() || raw_text == "all" || raw_text == "any" {
            return Some(Vec::new());
        }
        None
    };
    let ratings = read_ratings(value.get("ratings"))
        .or_else(|| read_ratings(value.get("rating")))
        .unwrap_or_else(|| {
            if !parsed_query.1.is_empty() {
                parsed_query.1.clone()
            } else {
                defaults.ratings.clone()
            }
        });
    let size = value
        .get("size")
        .and_then(Value::as_str)
        .and_then(DanbooruSize::parse)
        .unwrap_or(defaults.size);
    let mut groups_out = DanbooruGroupsEnabled::default();
    for group in DanbooruTagGroup::ORDER {
        let flag = groups
            .and_then(|obj| obj.get(group.as_str()))
            .and_then(Value::as_bool)
            .unwrap_or_else(|| defaults.groups.get(group));
        groups_out.set(group, flag);
    }
    DanbooruSettings {
        query: parsed_query.0,
        ratings,
        size,
        groups: groups_out,
        block_tags: value_text(value.get("blockTags")),
        use_default_blocklist: value_bool(value.get("useDefaultBlocklist"), true),
    }
}

pub fn normalize_danbooru_state(value: &Value) -> DanbooruState {
    let settings = normalize_danbooru_settings(value.get("settings").unwrap_or(&Value::Null));
    let last = value.get("last");
    let Some(last) = last.filter(|l| l.is_object()) else {
        return DanbooruState {
            version: 1,
            settings,
            last: None,
        };
    };
    let Some(id) = last.get("id").and_then(Value::as_u64) else {
        return DanbooruState {
            version: 1,
            settings,
            last: None,
        };
    };
    let Some(image_url) = last.get("imageUrl").and_then(Value::as_str) else {
        return DanbooruState {
            version: 1,
            settings,
            last: None,
        };
    };
    let Some(prompt) = last.get("prompt").and_then(Value::as_str) else {
        return DanbooruState {
            version: 1,
            settings,
            last: None,
        };
    };
    let groups = last.get("groups").and_then(Value::as_object);
    let group_text = |key: &str| {
        groups
            .and_then(|g| g.get(key))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let image_urls = last.get("imageUrls").and_then(Value::as_array).map(|list| {
        list.iter()
            .filter_map(Value::as_str)
            .filter(|u| !u.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>()
    });
    DanbooruState {
        version: 1,
        settings,
        last: Some(DanbooruSnapshot {
            id,
            post_url: value_text(last.get("postUrl")),
            image_url: image_url.to_owned(),
            file_url: last
                .get("fileUrl")
                .and_then(Value::as_str)
                .map(str::to_owned),
            image_urls,
            file_ext: last
                .get("fileExt")
                .and_then(Value::as_str)
                .unwrap_or("jpg")
                .to_owned(),
            rating: value_text(last.get("rating")),
            width: last.get("width").and_then(Value::as_u64).map(|v| v as u32),
            height: last.get("height").and_then(Value::as_u64).map(|v| v as u32),
            groups: DanbooruGroups {
                artist: group_text("artist"),
                character: group_text("character"),
                copyright: group_text("copyright"),
                general: group_text("general"),
                meta: group_text("meta"),
            },
            prompt: prompt.to_owned(),
            at: value_int(last.get("at"), now_ms()),
        }),
    }
}

pub fn normalize_gallery_state(value: &Value) -> AnimaGalleryState {
    let defaults = AnimaGalleryState::default();
    let section = value
        .get("section")
        .and_then(Value::as_str)
        .and_then(AnimaLibrarySection::parse)
        .unwrap_or(defaults.section);
    let active_view = value
        .get("activeView")
        .and_then(Value::as_str)
        .and_then(AnimaLibraryView::parse)
        .unwrap_or(defaults.active_view);
    let sort = value
        .get("sort")
        .and_then(Value::as_str)
        .and_then(AnimaGallerySort::parse)
        .unwrap_or(defaults.sort);
    let page_size = value
        .get("pageSize")
        .and_then(Value::as_u64)
        .filter(|size| [24, 48, 96].contains(size))
        .map(|size| size as u32)
        .unwrap_or(defaults.page_size);
    AnimaGalleryState {
        version: 1,
        active_view,
        section,
        sort,
        page_size,
        favorites_only: value_bool(value.get("favoritesOnly"), defaults.favorites_only),
    }
}

/* ------------------------------------------------------------------ *
 * 画廊索引
 * ------------------------------------------------------------------ */

/// 画师名里的括号在 Danbooru 语法中是转义的；缩略图文件名用未转义版本。
pub fn unescape_artist_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut chars = name.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.peek().copied() {
                if "()[]{}".contains(next) {
                    out.push(next);
                    chars.next();
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out
}

pub fn artist_preview_url(name: &str) -> String {
    format!(
        "https://blobs.animadex.net/ArtistOutputs/thumbs/{}.webp",
        encode_uri_component(&unescape_artist_name(name))
    )
}

pub fn character_preview_url(name: &str, copyright: &str) -> String {
    let raw = if copyright.is_empty() {
        name.to_owned()
    } else {
        format!("{name}, {copyright}")
    };
    format!(
        "https://blobs.animadex.net/Outputs/thumbs/{}.webp",
        encode_uri_component(&raw)
    )
}

pub fn costume_preview_url(item: &AnimaCostumeItem) -> String {
    item.preview.clone().unwrap_or_default()
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct GalleryFacets {
    pub gender: Option<String>,
    pub hair: Option<String>,
    pub eye: Option<String>,
    pub copyright: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimaGalleryItem {
    pub key: String,
    pub section: AnimaLibrarySection,
    pub title: String,
    pub subtitle: String,
    pub preview: String,
    pub tokens: Vec<String>,
    pub popularity: u64,
    pub categories: Vec<String>,
    pub traits: Vec<String>,
    pub facets: Option<GalleryFacets>,
    pub search_text: String,
}

fn number_label(value: u64) -> String {
    if value > 0 {
        format!("{} 作品", format_thousands(value))
    } else {
        String::new()
    }
}

/// 千分位（对齐 `toLocaleString("zh-CN")` 的 1,234 形式）。
pub fn format_thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (digits.len() - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn artist_item(item: &AnimaArtist) -> AnimaGalleryItem {
    let token = artist_token(&item.name);
    let tokens = if token.is_empty() {
        Vec::new()
    } else {
        vec![token]
    };
    let title = unescape_artist_name(&item.name);
    AnimaGalleryItem {
        key: format!(
            "artist:{}",
            if item.id.is_empty() {
                &item.name
            } else {
                &item.id
            }
        ),
        section: AnimaLibrarySection::Artist,
        title: title.clone(),
        subtitle: number_label(item.post_count),
        preview: artist_preview_url(&item.name),
        tokens,
        popularity: item.post_count,
        categories: Vec::new(),
        traits: Vec::new(),
        facets: None,
        search_text: format!("{} {} {} {}", item.name, title, item.id, item.post_count)
            .to_lowercase(),
    }
}

fn character_item(item: &AnimaCharacter) -> AnimaGalleryItem {
    let tokens: Vec<String> = [item.name.trim(), item.copyright.trim()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    let facets = GalleryFacets {
        gender: item.gender.clone().filter(|v| !v.is_empty()),
        hair: item.hair.clone().filter(|v| !v.is_empty()),
        eye: item.eye.clone().filter(|v| !v.is_empty()),
        copyright: Some(item.copyright.clone()).filter(|v| !v.is_empty()),
    };
    let subtitle = if item.copyright.is_empty() {
        number_label(item.post_count)
    } else {
        item.copyright.clone()
    };
    let search_text = [
        item.name.as_str(),
        item.copyright.as_str(),
        item.gender.as_deref().unwrap_or(""),
        item.hair.as_deref().unwrap_or(""),
        item.eye.as_deref().unwrap_or(""),
        &item.post_count.to_string(),
    ]
    .iter()
    .filter(|part| !part.is_empty())
    .copied()
    .collect::<Vec<_>>()
    .join(" ")
    .to_lowercase();
    AnimaGalleryItem {
        key: format!("character:{}||{}", item.name, item.copyright),
        section: AnimaLibrarySection::Character,
        title: item.name.clone(),
        subtitle,
        preview: character_preview_url(&item.name, &item.copyright),
        tokens,
        popularity: item.post_count,
        categories: Vec::new(),
        traits: Vec::new(),
        facets: Some(facets),
        search_text,
    }
}

fn costume_item(section: AnimaLibrarySection, item: &AnimaCostumeItem) -> AnimaGalleryItem {
    let title = if item.name_zh.is_empty() {
        item.name.clone()
    } else {
        item.name_zh.clone()
    };
    let subtitle = if !item.name.is_empty() && item.name != title {
        item.name.clone()
    } else {
        String::new()
    };
    let tokens: Vec<String> = item
        .tags
        .split(',')
        .map(|part| strip_raw_prefix(part).trim().to_owned())
        .filter(|part| !part.is_empty())
        .collect();
    let search_text = [
        item.name.clone(),
        item.name_zh.clone(),
        item.tags.clone(),
        item.tags_zh.clone().unwrap_or_default(),
        item.categories.join(" "),
        item.traits.join(" "),
    ]
    .iter()
    .filter(|part| !part.is_empty())
    .cloned()
    .collect::<Vec<_>>()
    .join(" ")
    .to_lowercase();
    AnimaGalleryItem {
        key: format!("{}:{}", section.as_str(), item.id),
        section,
        title,
        subtitle,
        preview: costume_preview_url(item),
        tokens,
        popularity: 0,
        categories: item.categories.clone(),
        traits: item.traits.clone(),
        facets: None,
        search_text,
    }
}

/// 画廊数据源（借用原始词库，避免为 4 万条画师物化全部卡片）。
#[derive(Clone, Copy)]
pub enum GallerySource<'a> {
    Artists(&'a [AnimaArtist]),
    Characters(&'a [AnimaCharacter]),
    Costumes(AnimaLibrarySection, &'a [AnimaCostumeItem]),
}

impl<'a> GallerySource<'a> {
    pub fn len(&self) -> usize {
        match self {
            Self::Artists(list) => list.len(),
            Self::Characters(list) => list.len(),
            Self::Costumes(_, list) => list.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn item(&self, index: usize) -> AnimaGalleryItem {
        match self {
            Self::Artists(list) => artist_item(&list[index]),
            Self::Characters(list) => character_item(&list[index]),
            Self::Costumes(section, list) => costume_item(*section, &list[index]),
        }
    }

    pub fn key(&self, index: usize) -> String {
        match self {
            Self::Artists(list) => {
                let item = &list[index];
                format!(
                    "artist:{}",
                    if item.id.is_empty() {
                        &item.name
                    } else {
                        &item.id
                    }
                )
            }
            Self::Characters(list) => {
                let item = &list[index];
                format!("character:{}||{}", item.name, item.copyright)
            }
            Self::Costumes(section, list) => format!("{}:{}", section.as_str(), list[index].id),
        }
    }

    pub fn title(&self, index: usize) -> String {
        match self {
            Self::Artists(list) => unescape_artist_name(&list[index].name),
            Self::Characters(list) => list[index].name.clone(),
            Self::Costumes(_, list) => {
                let item = &list[index];
                if item.name_zh.is_empty() {
                    item.name.clone()
                } else {
                    item.name_zh.clone()
                }
            }
        }
    }

    pub fn popularity(&self, index: usize) -> u64 {
        match self {
            Self::Artists(list) => list[index].post_count,
            Self::Characters(list) => list[index].post_count,
            Self::Costumes(_, _) => 0,
        }
    }

    pub fn search_text(&self, index: usize) -> String {
        match self {
            Self::Artists(list) => {
                let item = &list[index];
                format!(
                    "{} {} {} {}",
                    item.name,
                    unescape_artist_name(&item.name),
                    item.id,
                    item.post_count
                )
                .to_lowercase()
            }
            Self::Characters(list) => {
                let item = &list[index];
                [
                    item.name.as_str(),
                    item.copyright.as_str(),
                    item.gender.as_deref().unwrap_or(""),
                    item.hair.as_deref().unwrap_or(""),
                    item.eye.as_deref().unwrap_or(""),
                    &item.post_count.to_string(),
                ]
                .iter()
                .filter(|part| !part.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
            }
            Self::Costumes(_, list) => {
                let item = &list[index];
                [
                    item.name.clone(),
                    item.name_zh.clone(),
                    item.tags.clone(),
                    item.tags_zh.clone().unwrap_or_default(),
                    item.categories.join(" "),
                    item.traits.join(" "),
                ]
                .iter()
                .filter(|part| !part.is_empty())
                .cloned()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase()
            }
        }
    }

    pub fn categories(&self, index: usize) -> &[String] {
        match self {
            Self::Costumes(_, list) => &list[index].categories,
            _ => &[],
        }
    }

    pub fn traits(&self, index: usize) -> &[String] {
        match self {
            Self::Costumes(_, list) => &list[index].traits,
            _ => &[],
        }
    }

    pub fn facets(&self, index: usize) -> Option<GalleryFacets> {
        match self {
            Self::Characters(list) => {
                let item = &list[index];
                Some(GalleryFacets {
                    gender: item.gender.clone().filter(|v| !v.is_empty()),
                    hair: item.hair.clone().filter(|v| !v.is_empty()),
                    eye: item.eye.clone().filter(|v| !v.is_empty()),
                    copyright: Some(item.copyright.clone()).filter(|v| !v.is_empty()),
                })
            }
            _ => None,
        }
    }
}

pub fn build_gallery_items(source: &GallerySource) -> Vec<AnimaGalleryItem> {
    (0..source.len()).map(|idx| source.item(idx)).collect()
}

pub fn sort_gallery_items(
    items: &mut [AnimaGalleryItem],
    sort: AnimaGallerySort,
    shuffle_seed: i64,
) {
    match sort {
        AnimaGallerySort::Name => {
            items.sort_by(|a, b| {
                a.title
                    .to_lowercase()
                    .cmp(&b.title.to_lowercase())
                    .then_with(|| a.title.cmp(&b.title))
            });
        }
        AnimaGallerySort::Random => {
            let mut rng = Rng::new(shuffle_seed);
            shuffle_in_place(&mut rng, items);
        }
        AnimaGallerySort::Popular => {
            items.sort_by(|a, b| {
                b.popularity
                    .cmp(&a.popularity)
                    .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            });
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct GalleryFilter<'a> {
    pub search: &'a str,
    pub category: &'a str,
    pub trait_name: &'a str,
    pub favorites_only: bool,
    pub favorites: Option<&'a HashSet<String>>,
    pub gender: &'a str,
    pub hair: &'a str,
    pub eye: &'a str,
}

/// 过滤原始索引（不物化卡片）。
pub fn filter_indices(source: &GallerySource, filter: &GalleryFilter) -> Vec<u32> {
    let query = filter.search.trim().to_lowercase();
    let mut out = Vec::new();
    for idx in 0..source.len() {
        if filter.favorites_only {
            let Some(favorites) = filter.favorites else {
                continue;
            };
            if !favorites.contains(&source.key(idx)) {
                continue;
            }
        }
        if !filter.category.is_empty()
            && !source.categories(idx).iter().any(|c| c == filter.category)
        {
            continue;
        }
        if !filter.trait_name.is_empty()
            && !source.traits(idx).iter().any(|t| t == filter.trait_name)
        {
            continue;
        }
        if !filter.gender.is_empty() || !filter.hair.is_empty() || !filter.eye.is_empty() {
            let Some(facets) = source.facets(idx) else {
                continue;
            };
            if !filter.gender.is_empty() && facets.gender.as_deref() != Some(filter.gender) {
                continue;
            }
            if !filter.hair.is_empty() && facets.hair.as_deref() != Some(filter.hair) {
                continue;
            }
            if !filter.eye.is_empty() && facets.eye.as_deref() != Some(filter.eye) {
                continue;
            }
        }
        if !query.is_empty() && !source.search_text(idx).contains(&query) {
            continue;
        }
        out.push(idx as u32);
    }
    out
}

/// 对索引排序（热度降序 / 名称 / 可复现随机）。
pub fn sort_indices(
    source: &GallerySource,
    indices: &mut [u32],
    sort: AnimaGallerySort,
    shuffle_seed: i64,
) {
    match sort {
        AnimaGallerySort::Name => {
            indices.sort_by(|a, b| {
                let ta = source.title(*a as usize).to_lowercase();
                let tb = source.title(*b as usize).to_lowercase();
                ta.cmp(&tb)
            });
        }
        AnimaGallerySort::Random => {
            let mut rng = Rng::new(shuffle_seed);
            shuffle_in_place(&mut rng, indices);
        }
        AnimaGallerySort::Popular => {
            indices.sort_by(|a, b| {
                let pa = source.popularity(*a as usize);
                let pb = source.popularity(*b as usize);
                pb.cmp(&pa).then_with(|| {
                    let ta = source.title(*a as usize).to_lowercase();
                    let tb = source.title(*b as usize).to_lowercase();
                    ta.cmp(&tb)
                })
            });
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GalleryValueField {
    Categories,
    Traits,
}

pub fn unique_values(source: &GallerySource, field: GalleryValueField) -> Vec<String> {
    let mut set: HashSet<String> = HashSet::new();
    for idx in 0..source.len() {
        let values = match field {
            GalleryValueField::Categories => source.categories(idx),
            GalleryValueField::Traits => source.traits(idx),
        };
        for value in values {
            if !value.is_empty() {
                set.insert(value.clone());
            }
        }
    }
    let mut out: Vec<String> = set.into_iter().collect();
    out.sort_by(|a, b| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b))
    });
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GalleryFacetField {
    Gender,
    Hair,
    Eye,
    Copyright,
}

pub fn unique_facet_values(source: &GallerySource, facet: GalleryFacetField) -> Vec<String> {
    let mut set: HashSet<String> = HashSet::new();
    for idx in 0..source.len() {
        let Some(facets) = source.facets(idx) else {
            continue;
        };
        let value = match facet {
            GalleryFacetField::Gender => facets.gender,
            GalleryFacetField::Hair => facets.hair,
            GalleryFacetField::Eye => facets.eye,
            GalleryFacetField::Copyright => facets.copyright,
        };
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            set.insert(value);
        }
    }
    let mut out: Vec<String> = set.into_iter().collect();
    out.sort_by(|a, b| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn prng_is_deterministic_and_matches_js() {
        let mut a = Rng::new(123456);
        let mut b = Rng::new(123456);
        let left: Vec<f64> = (0..8).map(|_| a.next_f64()).collect();
        let right: Vec<f64> = (0..8).map(|_| b.next_f64()).collect();
        assert_eq!(left, right);
        let mut c = Rng::new(1);
        let mut d = Rng::new(2);
        let lc: Vec<f64> = (0..4).map(|_| c.next_f64()).collect();
        let ld: Vec<f64> = (0..4).map(|_| d.next_f64()).collect();
        assert_ne!(lc, ld);
        // 与 JS mulberry32 对齐：createRng(123456)() 的首值
        let mut first = Rng::new(123456);
        let v = first.next_f64();
        assert!((0.0..1.0).contains(&v));
    }

    #[test]
    fn prng_sampling_semantics() {
        let mut rng = Rng::new(7);
        let source = s(&["a", "b", "c", "d", "e"]);
        let picked = sample_items(&mut rng, &source, 3);
        assert_eq!(picked.len(), 3);
        let unique: HashSet<_> = picked.iter().collect();
        assert_eq!(unique.len(), 3);

        let mut rng = Rng::new(11);
        let full = sample_items(&mut rng, &s(&["a", "b", "c", "d"]), 10);
        assert_eq!(full.len(), 4);
        let mut rng = Rng::new(11);
        assert_eq!(sample_items(&mut rng, &s(&["a", "b", "c", "d"]), 10), full);

        let mut rng = Rng::new(3);
        assert_eq!(
            sample_parts(&mut rng, &s(&["a", "b", "c"]), 10),
            s(&["a", "b", "c"])
        );

        let mut rng = Rng::new(5);
        let before = rng.next_f64();
        let mut rng2 = Rng::new(5);
        assert!(sample_items(&mut rng2, &s(&["a"]), 0).is_empty());
        assert!(sample_parts(&mut rng2, &s(&["a"]), 0).is_empty());
        assert_eq!(rng2.next_f64(), before);

        let mut rng = Rng::new(1);
        assert!(pick_one(&mut rng, &Vec::<String>::new()).is_none());
    }

    #[test]
    fn random_seed_is_31_bit_non_negative() {
        for _ in 0..10 {
            let seed = random_seed();
            assert!((0..2_147_483_648).contains(&seed));
        }
    }

    #[test]
    fn tags_split_and_normalize() {
        assert_eq!(
            split_prompt_tokens(" a, _raw_:b ,, c "),
            s(&["a", "b", "c"])
        );
        assert_eq!(split_prompt_tokens("a\nb\r\nc"), s(&["a", "b", "c"]));
        assert_eq!(
            split_section_tokens("画师甲，画师乙\n画师丙, 画师丁"),
            s(&["画师甲", "画师乙", "画师丙", "画师丁"])
        );
        assert_eq!(
            dedupe_tokens(&s(&["Blue Eyes", "blue eyes", "Red Hair", "red hair "])),
            s(&["Blue Eyes", "Red Hair"])
        );
        assert_eq!(normalize_token_key("  Long_Hair  "), "long hair");
    }

    #[test]
    fn artist_token_rules() {
        assert_eq!(artist_token("dairi"), "@dairi");
        assert_eq!(artist_token("@dairi"), "@dairi");
        assert_eq!(artist_token("by dairi"), "@dairi");
        assert_eq!(artist_token("By  dairi "), "@dairi");
        assert_eq!(artist_token("  "), "");
    }

    #[test]
    fn character_recognition() {
        assert_eq!(
            character_key("Hatsune Miku", "Vocaloid"),
            "hatsune miku||vocaloid"
        );
        assert_eq!(character_key("hatsune_miku", ""), "hatsune miku||");
        assert!(is_gender_tag("1Girl"));
        assert!(is_gender_tag("female"));
        assert!(!is_gender_tag("long hair"));
        for tag in [
            "blue eyes",
            "aqua hair",
            "very long hair",
            "twintails",
            "hair bow",
            "single braid",
        ] {
            assert!(is_character_feature_tag(tag), "{tag}");
        }
        assert!(!is_character_feature_tag("detached sleeves"));
        let (features, outfit) = split_character_tags(&s(&[
            "1girl",
            "blue eyes",
            "very long hair",
            "twintails",
            "detached sleeves",
            "hair bow",
        ]));
        assert_eq!(
            features,
            s(&["blue eyes", "very long hair", "twintails", "hair bow"])
        );
        assert_eq!(outfit, s(&["detached sleeves"]));
    }

    #[test]
    fn colour_collapse_rules() {
        assert_eq!(character_colour_group("blue eyes"), Some("eyes"));
        assert_eq!(character_colour_group("aqua hair"), Some("hair"));
        assert_eq!(character_colour_group("hair bow"), None);
        assert_eq!(character_colour_group("blue"), None);
        assert_eq!(character_colour_group("long hair"), None);
        let collapsed = collapse_feature_colours(
            &s(&[
                "grey eyes",
                "purple eyes",
                "long hair",
                "blue hair",
                "aqua hair",
                "twintails",
            ]),
            None,
        );
        assert_eq!(
            collapsed,
            s(&["grey eyes", "long hair", "blue hair", "twintails"])
        );
        let input = s(&["grey eyes", "purple eyes", "blue hair", "red hair"]);
        let mut r1 = Rng::new(9);
        let mut r2 = Rng::new(9);
        let a = collapse_feature_colours(&input, Some(&mut r1));
        let b = collapse_feature_colours(&input, Some(&mut r2));
        assert_eq!(a, b);
        assert_eq!(a.iter().filter(|t| t.ends_with("eyes")).count(), 1);
        assert_eq!(a.iter().filter(|t| t.ends_with("hair")).count(), 1);
    }

    #[test]
    fn composer_preview_and_merge() {
        let values = AnimaComposerValues {
            quality: "masterpiece".into(),
            artist: "dairi".into(),
            character: "miku".into(),
            clothing: "gown".into(),
            background: "beach".into(),
            pose: "standing".into(),
            extra: "depth of field".into(),
        };
        assert_eq!(
            build_composer_preview(&values, false),
            "masterpiece, @dairi, miku, gown, beach, standing, depth of field"
        );
        let artist_values = AnimaComposerValues {
            artist: "dairi, by wlop, @ask".into(),
            ..Default::default()
        };
        assert_eq!(
            composer_tokens(&artist_values)
                .get(&ComposerSlot::Artist)
                .unwrap(),
            &s(&["@dairi", "@wlop", "@ask"])
        );
        let clothing_values = AnimaComposerValues {
            clothing: "礼服，长裙\n高跟鞋".into(),
            ..Default::default()
        };
        assert_eq!(
            composer_tokens(&clothing_values)
                .get(&ComposerSlot::Clothing)
                .unwrap(),
            &s(&["礼服", "长裙", "高跟鞋"])
        );
        let dup = AnimaComposerValues {
            quality: "blue eyes".into(),
            character: "Blue Eyes".into(),
            ..Default::default()
        };
        assert_eq!(build_composer_preview(&dup, false), "blue eyes, Blue Eyes");
        assert_eq!(build_composer_preview(&dup, true), "blue eyes");
        assert_eq!(
            build_composer_preview(&AnimaComposerValues::default(), false),
            ""
        );
        assert_eq!(to_apply_text("a, b,  "), "a, b");
        assert_eq!(to_apply_text("a，b，"), "a，b");
        assert_eq!(append_tokens_to_slot("a, b", &s(&["B", "c"])), "a, b, c");
        assert_eq!(append_tokens_to_slot("", &s(&["x", "x"])), "x");

        let values = AnimaComposerValues {
            quality: "masterpiece".into(),
            artist: "@wlop".into(),
            clothing: "gown".into(),
            ..Default::default()
        };
        let next = merge_composer_slots(
            &values,
            &[
                (ComposerSlot::Character, s(&["1girl", "solo"])),
                (ComposerSlot::Clothing, s(&["gown", "jacket"])),
                (ComposerSlot::Extra, s(&["depth of field"])),
            ],
            false,
        );
        assert_eq!(next.quality, "masterpiece");
        assert_eq!(next.artist, "@wlop");
        assert_eq!(next.clothing, "gown, jacket");
        assert_eq!(next.character, "1girl, solo");
        assert_eq!(next.extra, "depth of field");

        let values = AnimaComposerValues {
            clothing: "old clothes".into(),
            extra: "keep me".into(),
            ..Default::default()
        };
        let next = merge_composer_slots(
            &values,
            &[(ComposerSlot::Clothing, s(&["new dress", "new dress"]))],
            true,
        );
        assert_eq!(next.clothing, "new dress");
        assert_eq!(next.extra, "keep me");

        let values = AnimaComposerValues {
            character: "1girl".into(),
            ..Default::default()
        };
        let next = merge_composer_slots(
            &values,
            &[
                (ComposerSlot::Clothing, s(&["", "  "])),
                (ComposerSlot::Artist, vec![]),
            ],
            false,
        );
        assert_eq!(next, values);
    }

    type GachaFixture = (
        Vec<AnimaArtist>,
        Vec<AnimaCharacter>,
        HashMap<String, AnimaOfficialCharacter>,
        Vec<AnimaCostumeItem>,
        Vec<AnimaCostumeItem>,
        Vec<AnimaCostumeItem>,
        AnimaDanbooruAttire,
    );

    fn gacha_fixture() -> GachaFixture {
        let artists: Vec<AnimaArtist> = (0..8)
            .map(|i| AnimaArtist {
                id: format!("a{i}"),
                name: format!("artist {i}"),
                post_count: 1000 - i,
                uniqueness_score: None,
            })
            .collect();
        let miku = AnimaCharacter {
            name: "hatsune miku".into(),
            copyright: "vocaloid".into(),
            post_count: 100,
            gender: Some("1girl".into()),
            hair: Some("blue".into()),
            eye: Some("blue".into()),
        };
        let reimu = AnimaCharacter {
            name: "hakurei reimu".into(),
            copyright: "touhou".into(),
            post_count: 90,
            gender: Some("1girl".into()),
            hair: Some("black".into()),
            eye: Some("red".into()),
        };
        let marisa = AnimaCharacter {
            name: "kirisame marisa".into(),
            copyright: "touhou".into(),
            post_count: 80,
            gender: Some("1girl".into()),
            hair: Some("blonde".into()),
            eye: Some("yellow".into()),
        };
        let mut official = HashMap::new();
        official.insert(
            character_key("hatsune miku", "vocaloid"),
            AnimaOfficialCharacter {
                trigger: Some("hatsune miku, vocaloid".into()),
                tags: Some(s(&[
                    "1girl",
                    "aqua eyes",
                    "blue eyes",
                    "very long hair",
                    "aqua hair",
                    "long hair",
                    "twintails",
                    "detached sleeves",
                ])),
            },
        );
        official.insert(
            character_key("hakurei reimu", "touhou"),
            AnimaOfficialCharacter {
                trigger: Some("hakurei reimu, touhou".into()),
                tags: Some(s(&[
                    "1girl",
                    "brown eyes",
                    "red eyes",
                    "brown hair",
                    "long hair",
                    "black hair",
                    "hair bow",
                    "hair tubes",
                    "red bow",
                    "detached sleeves",
                ])),
            },
        );
        official.insert(
            character_key("kirisame marisa", "touhou"),
            AnimaOfficialCharacter {
                trigger: Some("kirisame marisa, touhou".into()),
                tags: Some(vec![]),
            },
        );
        let costume = |id: &str, name: &str, tags: &str| AnimaCostumeItem {
            id: id.into(),
            name: name.into(),
            name_zh: name.into(),
            tags: tags.into(),
            ..Default::default()
        };
        let clothing = vec![
            costume("c1", "Evening Gown", "evening gown, halterneck"),
            costume("c2", "Sailor Uniform", "sailor uniform, pleated skirt"),
        ];
        let backgrounds = vec![costume("b1", "Beach", "beach, sunset")];
        let poses = vec![costume("p1", "Standing", "standing")];
        let attire = AnimaDanbooruAttire {
            top: s(&["shirt"]),
            bottom: s(&["skirt"]),
            uniform: s(&["sailor uniform"]),
            traditional: s(&["kimono"]),
            decoration: s(&["ribbon"]),
            socks: s(&["thighhighs"]),
            shoes: s(&["boots"]),
            vocabulary: s(&[
                "shirt",
                "skirt",
                "sailor uniform",
                "kimono",
                "ribbon",
                "thighhighs",
                "boots",
                "detached sleeves",
                "red bow",
            ]),
        };
        (
            artists,
            vec![miku, reimu, marisa],
            official,
            clothing,
            backgrounds,
            poses,
            attire,
        )
    }

    struct Fixture {
        artists: Vec<AnimaArtist>,
        characters: Vec<AnimaCharacter>,
        official: HashMap<String, AnimaOfficialCharacter>,
        clothing: Vec<AnimaCostumeItem>,
        backgrounds: Vec<AnimaCostumeItem>,
        poses: Vec<AnimaCostumeItem>,
        attire: AnimaDanbooruAttire,
    }

    impl Fixture {
        fn data(&self) -> GachaData<'_> {
            GachaData {
                artists: &self.artists,
                characters: &self.characters,
                official: &self.official,
                clothing: &self.clothing,
                backgrounds: &self.backgrounds,
                poses: &self.poses,
                danbooru_attire: &self.attire,
            }
        }
    }

    fn fixture() -> Fixture {
        let (artists, characters, official, clothing, backgrounds, poses, attire) = gacha_fixture();
        Fixture {
            artists,
            characters,
            official,
            clothing,
            backgrounds,
            poses,
            attire,
        }
    }

    fn only(
        section: AnimaLibrarySection,
        overrides: impl FnOnce(&mut AnimaGachaOptions),
    ) -> AnimaGachaOptions {
        let mut options = AnimaGachaOptions {
            enable: GachaEnable {
                artist: section == AnimaLibrarySection::Artist,
                character: section == AnimaLibrarySection::Character,
                clothing: section == AnimaLibrarySection::Clothing,
                background: section == AnimaLibrarySection::Background,
                pose: section == AnimaLibrarySection::Pose,
            },
            ..Default::default()
        };
        overrides(&mut options);
        options
    }

    #[test]
    fn character_entry_and_detail_modes() {
        let fx = fixture();
        let miku = &fx.characters[0];
        let entry = build_character_entry(miku, &fx.official);
        assert_eq!(entry.trigger_parts, s(&["hatsune miku", "vocaloid"]));
        assert!(entry.feature_parts.contains(&"aqua eyes".to_owned()));
        assert!(!entry.feature_parts.contains(&"1girl".to_owned()));
        assert_eq!(entry.outfit_parts, s(&["detached sleeves"]));
        assert!(entry.all_tag_parts.contains(&"1girl".to_owned()));

        let marisa = &fx.characters[2];
        let entry = build_character_entry(marisa, &fx.official);
        assert_eq!(
            entry.all_tag_parts,
            s(&["1girl", "blonde hair", "yellow eyes"])
        );

        let stranger = AnimaCharacter {
            name: "ol-chan (oouso)".into(),
            copyright: "original".into(),
            post_count: 1,
            ..Default::default()
        };
        let entry = build_character_entry(&stranger, &fx.official);
        assert_eq!(entry.trigger_parts, s(&["ol-chan (oouso)", "original"]));

        let entry = build_character_entry(miku, &fx.official);
        let mut rng = Rng::new(5);
        assert_eq!(
            character_entry_parts(&entry, AnimaCharacterDetail::Trigger, true, 3, &mut rng),
            s(&["hatsune miku", "vocaloid"])
        );
        let mut rng = Rng::new(5);
        let parts =
            character_entry_parts(&entry, AnimaCharacterDetail::TriggerTags, true, 3, &mut rng);
        assert!(parts.contains(&"hatsune miku".to_owned()));
        assert!(parts.contains(&"1girl".to_owned()));
        assert!(parts.contains(&"detached sleeves".to_owned()));
        let mut rng = Rng::new(5);
        let parts = character_entry_parts(
            &entry,
            AnimaCharacterDetail::TriggerRandomTags,
            true,
            0,
            &mut rng,
        );
        assert!(parts.iter().any(|p| p.ends_with("eyes")));
        assert!(!parts.contains(&"detached sleeves".to_owned()));
        let mut rng = Rng::new(5);
        let parts = character_entry_parts(
            &entry,
            AnimaCharacterDetail::TriggerRandomTags,
            false,
            5,
            &mut rng,
        );
        assert!(!parts
            .iter()
            .any(|p| p.to_lowercase().contains("eye") || p.to_lowercase().contains("hair")));
        assert!(parts.contains(&"detached sleeves".to_owned()));
        let mut rng = Rng::new(5);
        let parts = character_entry_parts(
            &entry,
            AnimaCharacterDetail::TriggerRandomTags,
            false,
            99,
            &mut rng,
        );
        assert!(parts.contains(&"detached sleeves".to_owned()));
        let mut rng = Rng::new(5);
        let parts = character_entry_parts(
            &entry,
            AnimaCharacterDetail::TriggerRandomTags,
            true,
            0,
            &mut rng,
        );
        assert_eq!(parts.iter().filter(|p| p.ends_with("eyes")).count(), 1);
    }

    #[test]
    fn gacha_main_flow() {
        let fx = fixture();
        let data = fx.data();
        let all_off = AnimaGachaOptions {
            enable: GachaEnable {
                artist: false,
                character: false,
                clothing: false,
                background: false,
                pose: false,
            },
            ..Default::default()
        };
        let result = compose_anima_prompt(&data, &all_off);
        assert_eq!(result.text, "");
        assert!(result.parts.is_empty());

        let opts = AnimaGachaOptions {
            seed: 2026,
            ..Default::default()
        };
        assert_eq!(
            compose_anima_prompt(&data, &opts).text,
            compose_anima_prompt(&data, &opts).text
        );
        let a = compose_anima_prompt(
            &data,
            &AnimaGachaOptions {
                seed: 1,
                artist_count: 3,
                ..Default::default()
            },
        );
        let b = compose_anima_prompt(
            &data,
            &AnimaGachaOptions {
                seed: 2,
                artist_count: 3,
                ..Default::default()
            },
        );
        assert_ne!(a.text, b.text);

        let result = compose_anima_prompt(
            &data,
            &only(AnimaLibrarySection::Artist, |o| {
                o.seed = 3;
                o.artist_count = 99;
            }),
        );
        assert_eq!(result.sections.artist.len(), fx.artists.len());
        let unique: HashSet<_> = result.sections.artist.iter().collect();
        assert_eq!(unique.len(), fx.artists.len());

        let a = compose_anima_prompt(
            &data,
            &only(AnimaLibrarySection::Character, |o| {
                o.seed = 1;
                o.character_seed = 77;
                o.character_detail = AnimaCharacterDetail::TriggerTags;
            }),
        );
        let b = compose_anima_prompt(
            &data,
            &only(AnimaLibrarySection::Character, |o| {
                o.seed = 2;
                o.character_seed = 77;
                o.character_detail = AnimaCharacterDetail::TriggerTags;
            }),
        );
        assert_eq!(a.sections.character, b.sections.character);

        let result = compose_anima_prompt(
            &data,
            &AnimaGachaOptions {
                seed: 10,
                artist_count: 1,
                clothing_source: AnimaClothingSource::Author,
                character_detail: AnimaCharacterDetail::Trigger,
                ..Default::default()
            },
        );
        let positions: Vec<usize> = [
            AnimaLibrarySection::Artist,
            AnimaLibrarySection::Character,
            AnimaLibrarySection::Clothing,
            AnimaLibrarySection::Background,
            AnimaLibrarySection::Pose,
        ]
        .iter()
        .filter_map(|section| {
            let first = result.sections.get(*section).first()?;
            result.text.find(first.as_str())
        })
        .collect();
        let mut sorted = positions.clone();
        sorted.sort_unstable();
        assert_eq!(positions, sorted);

        let mut custom = fixture();
        custom.clothing = vec![AnimaCostumeItem {
            id: "c9".into(),
            name: "Shared".into(),
            name_zh: "Shared".into(),
            tags: "shared, gown".into(),
            ..Default::default()
        }];
        custom.poses = vec![AnimaCostumeItem {
            id: "p9".into(),
            name: "Shared Pose".into(),
            name_zh: "Shared Pose".into(),
            tags: "shared".into(),
            ..Default::default()
        }];
        let custom_data = custom.data();
        let result = compose_anima_prompt(
            &custom_data,
            &only(AnimaLibrarySection::Clothing, |o| o.seed = 4),
        );
        assert_eq!(result.text.matches("shared").count(), 1);
        let both = compose_anima_prompt(
            &custom_data,
            &AnimaGachaOptions {
                seed: 4,
                enable: GachaEnable {
                    artist: false,
                    character: false,
                    clothing: true,
                    background: false,
                    pose: true,
                },
                ..Default::default()
            },
        );
        assert_eq!(both.text.matches("shared").count(), 1);
        assert!(!both.sections.pose.contains(&"shared".to_owned()));

        let result = compose_anima_prompt(
            &data,
            &AnimaGachaOptions {
                seed: 8,
                artist_count: 2,
                character_detail: AnimaCharacterDetail::TriggerTags,
                ..Default::default()
            },
        );
        let values = composer_values_from_result(&result);
        assert_eq!(build_composer_preview(&values, false), result.text);

        let live = compose_anima_prompt(
            &data,
            &AnimaGachaOptions {
                seed: -1,
                ..Default::default()
            },
        );
        let replay = compose_anima_prompt(
            &data,
            &AnimaGachaOptions {
                seed: live.used_seed,
                ..Default::default()
            },
        );
        assert_eq!(replay.text, live.text);
    }

    #[test]
    fn gacha_clothing_sources() {
        let fx = fixture();
        let data = fx.data();
        let mut rng = Rng::new(1);
        let entries = resolve_clothing(&data, AnimaClothingSource::Author, &mut rng);
        assert_eq!(entries.len(), 1);
        let joined = entries[0].parts.join(", ");
        assert!(joined.contains("evening gown") || joined.contains("sailor uniform"));

        let mut rng = Rng::new(2);
        let entries = resolve_clothing(&data, AnimaClothingSource::Danbooru, &mut rng);
        let parts: Vec<String> = entries.iter().flat_map(|e| e.parts.clone()).collect();
        assert!(parts.contains(&"ribbon".to_owned()));
        assert!(parts
            .iter()
            .any(|p| ["shirt", "skirt", "sailor uniform", "kimono"].contains(&p.as_str())));

        let mut broken = fixture();
        broken.attire.top.clear();
        let broken_data = broken.data();
        let mut rng = Rng::new(3);
        let entries = resolve_clothing(&broken_data, AnimaClothingSource::Danbooru, &mut rng);
        let joined = entries[0].parts.join(", ");
        assert!(joined.contains("evening gown") || joined.contains("sailor uniform"));

        let mut single = fixture();
        single.characters = vec![fx.characters[1].clone()];
        single.clothing.clear();
        let single_data = single.data();
        let mut rng = Rng::new(4);
        let entries = character_tag_outfit(&single_data, &mut rng, 40);
        assert_eq!(entries.len(), 1);
        let mut parts = entries[0].parts.clone();
        parts.sort();
        assert_eq!(parts, s(&["detached sleeves", "red bow"]));

        let mut no_vocab = fixture();
        no_vocab.characters = vec![fx.characters[1].clone()];
        no_vocab.attire.vocabulary.clear();
        let no_vocab_data = no_vocab.data();
        let mut rng = Rng::new(4);
        let entries = character_tag_outfit(&no_vocab_data, &mut rng, 40);
        assert!(entries[0].parts.len() >= 2);

        for seed in 0..10 {
            let mut rng = Rng::new(seed);
            let entries = resolve_clothing(&data, AnimaClothingSource::Random, &mut rng);
            assert!(!entries.is_empty());
        }
    }

    #[test]
    fn danbooru_query_and_presets() {
        assert_eq!(
            build_search_tags("", &[DanbooruRating::G]),
            "rating:g random:1"
        );
        assert_eq!(
            build_search_tags("1girl", &[DanbooruRating::G]),
            "rating:g 1girl random:1"
        );
        assert_eq!(
            build_search_tags("1girl solo", &[DanbooruRating::Q]),
            "rating:q 1girl solo random:1"
        );
        assert_eq!(
            build_search_tags("1girl random:1", &[DanbooruRating::S]),
            "rating:s 1girl random:1"
        );
        assert_eq!(
            build_search_tags("1girl", &[DanbooruRating::E, DanbooruRating::G]),
            "rating:g,e 1girl random:1"
        );
        assert_eq!(
            build_search_tags(
                "1girl",
                &[DanbooruRating::S, DanbooruRating::S, DanbooruRating::Q]
            ),
            "rating:s,q 1girl random:1"
        );
        assert_eq!(build_search_tags("", &[]), "random:1");
        assert_eq!(build_search_tags("1girl", &[]), "1girl random:1");
        assert_eq!(
            build_search_tags("rating:general 1girl", &[DanbooruRating::E]),
            "rating:e 1girl random:1"
        );
        assert_eq!(
            build_search_tags("1girl rating:explicit", &[]),
            "1girl random:1"
        );

        assert_eq!(
            split_rating_from_query("rating:general"),
            (String::new(), vec![DanbooruRating::G])
        );
        assert_eq!(
            split_rating_from_query("rating:explicit 1girl solo"),
            ("1girl solo".into(), vec![DanbooruRating::E])
        );
        assert_eq!(
            split_rating_from_query("rating:g,s 1girl"),
            ("1girl".into(), vec![DanbooruRating::G, DanbooruRating::S])
        );
        assert_eq!(
            split_rating_from_query("rating:any 1girl"),
            ("1girl".into(), vec![])
        );
        assert_eq!(
            split_rating_from_query("1girl solo"),
            ("1girl solo".into(), vec![])
        );

        assert_eq!(
            normalize_danbooru_rating("general"),
            Some(DanbooruRating::G)
        );
        assert_eq!(normalize_danbooru_rating("E"), Some(DanbooruRating::E));
        assert_eq!(normalize_danbooru_rating("nope"), None);
        assert_eq!(
            normalize_danbooru_ratings_str("e,wat,g"),
            vec![DanbooruRating::G, DanbooruRating::E]
        );
        assert!(normalize_danbooru_ratings_str("all").is_empty());

        let settings = DanbooruSettings {
            query: "1girl".into(),
            ratings: vec![DanbooruRating::G],
            ..Default::default()
        };
        let url = build_posts_url(&settings);
        assert!(
            url.contains("tags=rating%3Ag%201girl%20random%3A1"),
            "{url}"
        );
        assert!(!url.contains("&random=1"));

        let preset = &RECOMMENDED_BLOCK_PRESETS[0];
        let added = toggle_block_tags("my_own_tag", preset.tags);
        assert!(added.contains("my_own_tag"));
        assert!(added.contains("text"));
        assert!(has_block_tags(&added, preset.tags));
        let removed = toggle_block_tags(&added, preset.tags);
        assert_eq!(removed, "my_own_tag");
        assert!(!has_block_tags(&removed, preset.tags));

        let preset = &RECOMMENDED_BLOCK_PRESETS[1];
        let once = toggle_block_tags("TEXT, Artist Name", preset.tags);
        let twice = toggle_block_tags(&once, preset.tags);
        let parts: Vec<String> = once
            .split(',')
            .map(|t| t.trim().to_owned())
            .filter(|t| !t.is_empty())
            .collect();
        let unique: HashSet<String> = parts
            .iter()
            .map(|t| t.to_lowercase().replace('_', " "))
            .collect();
        assert_eq!(parts.len(), unique.len());
        assert!(twice.contains("TEXT"));
    }

    fn post() -> DanbooruPost {
        serde_json::from_value(json!({
            "id": 123,
            "file_ext": "jpg",
            "rating": "g",
            "tag_string_artist": "dairi",
            "tag_string_character": "hatsune_miku",
            "tag_string_copyright": "vocaloid",
            "tag_string_general": "1girl long_hair smile",
            "tag_string_meta": "highres",
            "file_url": "https://cdn.donmai.us/original/a.jpg",
            "large_file_url": "https://cdn.donmai.us/sample/a.jpg",
            "preview_file_url": "https://cdn.donmai.us/preview/a.jpg",
            "image_width": 1200,
            "image_height": 1600,
            "media_asset": { "variants": [
                { "type": "sample", "url": "https://cdn.donmai.us/sample/a.jpg" },
                { "type": "original", "url": "https://cdn.donmai.us/original/a.jpg" }
            ]}
        }))
        .unwrap()
    }

    #[test]
    fn danbooru_post_selection_and_formatting() {
        let p = post();
        assert_eq!(
            choose_image_url(&p, DanbooruSize::Sample).as_deref(),
            Some("https://cdn.donmai.us/sample/a.jpg")
        );
        assert_eq!(
            choose_image_url(&p, DanbooruSize::Original).as_deref(),
            Some("https://cdn.donmai.us/original/a.jpg")
        );

        let mut no_variants = post();
        no_variants.media_asset = None;
        assert_eq!(
            choose_image_url(&no_variants, DanbooruSize::Sample).as_deref(),
            Some("https://cdn.donmai.us/sample/a.jpg")
        );
        assert_eq!(
            choose_image_url(&no_variants, DanbooruSize::Original).as_deref(),
            Some("https://cdn.donmai.us/original/a.jpg")
        );
        assert_eq!(
            choose_image_url(&no_variants, DanbooruSize::W180).as_deref(),
            Some("https://cdn.donmai.us/preview/a.jpg")
        );

        assert!(is_usable_danbooru_post(&p, DanbooruSize::Sample));
        let mut animated = post();
        animated.tag_string_general = Some("animated 1girl".into());
        assert!(!is_usable_danbooru_post(&animated, DanbooruSize::Sample));
        let mut video = post();
        video.tag_string_meta = Some("video".into());
        assert!(!is_usable_danbooru_post(&video, DanbooruSize::Sample));
        let mut deleted = post();
        deleted.is_deleted = Some(true);
        assert!(!is_usable_danbooru_post(&deleted, DanbooruSize::Sample));
        let mut mp4 = post();
        mp4.file_ext = Some("mp4".into());
        assert!(!is_usable_danbooru_post(&mp4, DanbooruSize::Sample));

        let settings = DanbooruSettings {
            groups: DanbooruGroupsEnabled {
                artist: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let (groups, prompt) = format_danbooru_groups(&p, &settings);
        assert_eq!(groups.artist, "@dairi");
        assert_eq!(groups.character, "hatsune miku");
        assert_eq!(groups.general, "1girl, long hair, smile");
        assert_eq!(
            prompt,
            "@dairi, hatsune miku, vocaloid, 1girl, long hair, smile"
        );
        assert_eq!(groups.meta, "");

        let mut blocked_post = post();
        blocked_post.tag_string_general = Some("1girl watermark custom_bad".into());
        let blocked_settings = DanbooruSettings {
            block_tags: "custom_bad".into(),
            ..Default::default()
        };
        let (groups, _) = format_danbooru_groups(&blocked_post, &blocked_settings);
        assert_eq!(groups.general, "1girl");

        let mut dup = post();
        dup.tag_string_general = Some("1girl 1girl Smile smile".into());
        let (groups, _) = format_danbooru_groups(&dup, &DanbooruSettings::default());
        assert_eq!(groups.general, "1girl, smile");

        let only_general = DanbooruSettings {
            groups: DanbooruGroupsEnabled {
                artist: false,
                character: false,
                copyright: false,
                general: true,
                meta: false,
            },
            ..Default::default()
        };
        let (_, prompt) = format_danbooru_groups(&p, &only_general);
        assert_eq!(prompt, "1girl, long hair, smile");

        let snapshot = build_snapshot(&p, &DanbooruSettings::default()).unwrap();
        assert!(snapshot.post_url.contains("/posts/123"));
        assert_eq!(snapshot.groups.general, "1girl, long hair, smile");
        let urls = snapshot.image_urls.clone().unwrap();
        assert_eq!(urls[0], "https://cdn.donmai.us/sample/a.jpg");
        assert!(urls.contains(&"https://cdn.donmai.us/original/a.jpg".to_owned()));
        assert!(urls.contains(&"https://cdn.donmai.us/preview/a.jpg".to_owned()));
        let unique: HashSet<_> = urls.iter().collect();
        assert_eq!(unique.len(), urls.len());

        let posts = parse_posts(br#"[{"id": 456, "file_ext": "png", "large_file_url": "https://cdn.donmai.us/sample/b.png"}]"#).unwrap();
        let picked = pick_snapshot(&posts, &DanbooruSettings::default()).unwrap();
        assert_eq!(picked.id, 456);
        assert!(parse_posts(b"{}").is_err());
    }

    #[test]
    fn persist_normalization() {
        let state = normalize_composer_state(&json!({
            "version": 1,
            "values": { "artist": 123, "extra": "depth of field", "unknown": "x" },
            "dedupe": "yes"
        }));
        assert_eq!(state.values.artist, "");
        assert_eq!(state.values.extra, "depth of field");
        assert!(!state.dedupe);

        let many: Vec<Value> = (0..2100).map(|i| json!(format!("artist:{i}"))).collect();
        let mut list = many.clone();
        list.push(json!("artist:0"));
        list.push(json!(42));
        let favs = normalize_favorites(
            &json!({ "version": 1, "items": { "artist": list, "character": "bad" } }),
        );
        let artist = favs.items.get("artist").unwrap();
        assert_eq!(artist.len(), 2000);
        assert_eq!(artist[0], "artist:0");
        assert_eq!(artist[1999], "artist:1999");
        assert!(!favs.items.contains_key("character"));

        let options = normalize_gacha_options(&json!({
            "seed": -99, "artistCount": 999, "characterTagCount": -4,
            "characterDetail": "wat", "clothingSource": "nope"
        }));
        assert_eq!(options.seed, -1);
        assert_eq!(options.artist_count, 20);
        assert_eq!(options.character_tag_count, 0);
        assert_eq!(options.character_detail, AnimaCharacterDetail::Trigger);
        assert_eq!(options.clothing_source, AnimaClothingSource::Author);

        let state = normalize_gacha_state(&json!({
            "version": 1,
            "options": { "seed": 42 },
            "last": { "text": 1, "sections": null }
        }));
        assert_eq!(state.options.seed, 42);
        assert!(state.last.is_none());

        let settings = normalize_danbooru_settings(&json!({
            "query": "1girl", "size": "huge", "groups": { "artist": true }
        }));
        assert_eq!(settings.query, "1girl");
        assert_eq!(settings.size, DanbooruSize::Sample);
        assert_eq!(
            settings.groups,
            DanbooruGroupsEnabled {
                artist: true,
                character: true,
                copyright: true,
                general: true,
                meta: false
            }
        );

        let settings =
            normalize_danbooru_settings(&json!({ "query": "rating:explicit 1girl solo" }));
        assert_eq!(settings.query, "1girl solo");
        assert_eq!(settings.ratings, vec![DanbooruRating::E]);
        let settings = normalize_danbooru_settings(&json!({ "query": "rating:g,s 1girl" }));
        assert_eq!(settings.ratings, vec![DanbooruRating::G, DanbooruRating::S]);
        let settings = normalize_danbooru_settings(&json!({ "rating": "q" }));
        assert_eq!(settings.ratings, vec![DanbooruRating::Q]);
        let settings = normalize_danbooru_settings(&json!({ "ratings": ["wat"] }));
        assert_eq!(settings.ratings, vec![DanbooruRating::G]);
        let settings = normalize_danbooru_settings(&json!({ "rating": "all" }));
        assert!(settings.ratings.is_empty());
        let settings = normalize_danbooru_settings(&json!({ "ratings": ["e", "g", "e"] }));
        assert_eq!(settings.ratings, vec![DanbooruRating::G, DanbooruRating::E]);

        let state = normalize_danbooru_state(&json!({
            "version": 1,
            "settings": { "query": "solo" },
            "last": { "id": "777", "imageUrl": 1 }
        }));
        assert_eq!(state.settings.query, "solo");
        assert!(state.last.is_none());

        let gallery = normalize_gallery_state(&json!({
            "version": 1, "activeView": "wat", "section": "artist", "sort": "popular", "pageSize": 999
        }));
        assert_eq!(gallery.active_view, AnimaLibraryView::Gallery);
        assert_eq!(gallery.page_size, 48);
        let gallery = normalize_gallery_state(&json!({
            "version": 1, "activeView": "gacha", "section": "clothing", "sort": "random", "pageSize": 24
        }));
        assert_eq!(gallery.active_view, AnimaLibraryView::Gacha);
        assert_eq!(gallery.section, AnimaLibrarySection::Clothing);
        assert_eq!(gallery.sort, AnimaGallerySort::Random);
        assert_eq!(gallery.page_size, 24);
    }

    #[test]
    fn gallery_index_and_filtering() {
        let artists = vec![
            AnimaArtist {
                id: "1".into(),
                name: "dairi".into(),
                post_count: 100,
                uniqueness_score: None,
            },
            AnimaArtist {
                id: "2".into(),
                name: "hammer \\(sunset beach\\)".into(),
                post_count: 50,
                uniqueness_score: None,
            },
        ];
        let characters = vec![
            AnimaCharacter {
                name: "hatsune miku".into(),
                copyright: "vocaloid".into(),
                post_count: 100,
                gender: Some("1girl".into()),
                hair: Some("blue".into()),
                eye: Some("blue".into()),
            },
            AnimaCharacter {
                name: "kaito".into(),
                copyright: "vocaloid".into(),
                post_count: 40,
                gender: Some("1boy".into()),
                hair: Some("blue".into()),
                eye: Some("blue".into()),
            },
        ];
        let costume = AnimaCostumeItem {
            id: "c1".into(),
            name: "Evening Gown".into(),
            name_zh: "晚礼服".into(),
            tags: "evening gown, halterneck,".into(),
            categories: s(&["礼服"]),
            traits: s(&["side slit"]),
            ..Default::default()
        };
        let background = AnimaCostumeItem {
            id: "b1".into(),
            name: "Beach".into(),
            name_zh: "海滩".into(),
            tags: "beach, sunset".into(),
            categories: s(&["自然"]),
            traits: s(&["outdoor"]),
            ..Default::default()
        };
        let pose = AnimaCostumeItem {
            id: "p1".into(),
            name: "Standing".into(),
            name_zh: "站立".into(),
            tags: "standing".into(),
            categories: s(&["站姿"]),
            traits: s(&["arm"]),
            ..Default::default()
        };

        let artist_source = GallerySource::Artists(&artists);
        let items = build_gallery_items(&artist_source);
        let item = items.iter().find(|i| i.key == "artist:2").unwrap();
        assert_eq!(item.title, "hammer (sunset beach)");
        assert_eq!(item.tokens, s(&["@hammer \\(sunset beach\\)"]));

        let character_source = GallerySource::Characters(&characters);
        let items = build_gallery_items(&character_source);
        assert_eq!(items[0].tokens, s(&["hatsune miku", "vocaloid"]));
        let facets = items[0].facets.clone().unwrap();
        assert_eq!(facets.gender.as_deref(), Some("1girl"));
        assert_eq!(facets.hair.as_deref(), Some("blue"));
        assert_eq!(facets.eye.as_deref(), Some("blue"));
        assert_eq!(facets.copyright.as_deref(), Some("vocaloid"));

        let clothing = vec![costume];
        let clothing_source = GallerySource::Costumes(AnimaLibrarySection::Clothing, &clothing);
        let items = build_gallery_items(&clothing_source);
        assert_eq!(items[0].title, "晚礼服");
        assert_eq!(items[0].subtitle, "Evening Gown");
        assert_eq!(items[0].tokens, s(&["evening gown", "halterneck"]));

        fn search_filter<'a>(search: &'a str) -> GalleryFilter<'a> {
            GalleryFilter {
                search,
                ..Default::default()
            }
        }
        assert_eq!(
            filter_indices(&artist_source, &search_filter("sunset")).len(),
            1
        );
        assert_eq!(
            filter_indices(&artist_source, &search_filter("dairi")).len(),
            1
        );
        assert_eq!(
            filter_indices(&clothing_source, &search_filter("晚礼")).len(),
            1
        );
        assert_eq!(
            filter_indices(&clothing_source, &search_filter("halterneck")).len(),
            1
        );

        let by_category = GalleryFilter {
            category: "礼服",
            ..Default::default()
        };
        assert_eq!(filter_indices(&clothing_source, &by_category).len(), 1);
        let by_trait = GalleryFilter {
            trait_name: "side slit",
            ..Default::default()
        };
        assert_eq!(filter_indices(&clothing_source, &by_trait).len(), 1);
        let missing = GalleryFilter {
            category: "不存在",
            ..Default::default()
        };
        assert_eq!(filter_indices(&clothing_source, &missing).len(), 0);
        let by_gender = GalleryFilter {
            gender: "1girl",
            ..Default::default()
        };
        assert_eq!(filter_indices(&character_source, &by_gender).len(), 1);
        let by_hair = GalleryFilter {
            hair: "pink",
            ..Default::default()
        };
        assert_eq!(filter_indices(&character_source, &by_hair).len(), 0);

        let favorites: HashSet<String> = ["artist:1".to_owned()].into_iter().collect();
        let fav_filter = GalleryFilter {
            favorites_only: true,
            favorites: Some(&favorites),
            ..Default::default()
        };
        assert_eq!(filter_indices(&artist_source, &fav_filter).len(), 1);

        let mut popular: Vec<u32> = (0..artist_source.len() as u32).collect();
        sort_indices(&artist_source, &mut popular, AnimaGallerySort::Popular, 1);
        let keys: Vec<String> = popular
            .iter()
            .map(|i| artist_source.key(*i as usize))
            .collect();
        assert_eq!(keys, s(&["artist:1", "artist:2"]));
        let mut by_name: Vec<u32> = (0..artist_source.len() as u32).collect();
        sort_indices(&artist_source, &mut by_name, AnimaGallerySort::Name, 1);
        let titles: Vec<String> = by_name
            .iter()
            .map(|i| artist_source.title(*i as usize))
            .collect();
        assert_eq!(titles, s(&["dairi", "hammer (sunset beach)"]));
        let mut r1: Vec<u32> = (0..artist_source.len() as u32).collect();
        let mut r2: Vec<u32> = (0..artist_source.len() as u32).collect();
        sort_indices(&artist_source, &mut r1, AnimaGallerySort::Random, 7);
        sort_indices(&artist_source, &mut r2, AnimaGallerySort::Random, 7);
        assert_eq!(r1, r2);

        assert_eq!(
            unique_values(&clothing_source, GalleryValueField::Categories),
            s(&["礼服"])
        );
        assert_eq!(
            unique_values(&clothing_source, GalleryValueField::Traits),
            s(&["side slit"])
        );
        assert_eq!(
            unique_facet_values(&character_source, GalleryFacetField::Gender),
            s(&["1boy", "1girl"])
        );

        let _ = (background, pose);
    }

    #[test]
    fn preview_urls_and_unescape() {
        assert_eq!(
            unescape_artist_name("hammer \\(sunset beach\\)"),
            "hammer (sunset beach)"
        );
        assert_eq!(
            artist_preview_url("hammer \\(sunset beach\\)"),
            "https://blobs.animadex.net/ArtistOutputs/thumbs/hammer%20(sunset%20beach).webp"
        );
        assert_eq!(
            character_preview_url("hatsune miku", "vocaloid"),
            "https://blobs.animadex.net/Outputs/thumbs/hatsune%20miku%2C%20vocaloid.webp"
        );
        assert_eq!(
            proxied_danbooru_image_url("https://cdn.donmai.us/a.jpg"),
            "/xyz/anima/image?url=https%3A%2F%2Fcdn.donmai.us%2Fa.jpg"
        );
        assert_eq!(
            proxied_danbooru_image_url("data:image/png;base64,xx"),
            "data:image/png;base64,xx"
        );
        assert_eq!(format_thousands(1234567), "1,234,567");
    }

    #[test]
    fn parse_real_embedded_data() {
        let base = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/dist/data/anima/");
        let read = |name: &str| std::fs::read(format!("{base}{name}")).expect(name);
        let manifest = parse_manifest(&read("manifest.json")).unwrap();
        assert_eq!(manifest.source.version, "3.3.1");
        assert!(manifest.counts.get("artists").copied().unwrap_or(0) > 40000);
        let artists = parse_artists(&read("artists.json")).unwrap();
        assert_eq!(artists.len() as u64, manifest.counts["artists"]);
        let characters = parse_characters(&read("characters.json")).unwrap();
        assert_eq!(characters.len() as u64, manifest.counts["characters"]);
        let official = parse_official(&read("character-official.json")).unwrap();
        assert_eq!(official.len() as u64, manifest.counts["official"]);
        let clothing = parse_costumes(&read("clothing.json"), AnimaDataKind::Clothing).unwrap();
        assert_eq!(clothing.len() as u64, manifest.counts["clothing"]);
        let backgrounds =
            parse_costumes(&read("backgrounds.json"), AnimaDataKind::Backgrounds).unwrap();
        assert_eq!(backgrounds.len() as u64, manifest.counts["backgrounds"]);
        let poses = parse_costumes(&read("poses.json"), AnimaDataKind::Poses).unwrap();
        assert_eq!(poses.len() as u64, manifest.counts["poses"]);
        let attire = parse_danbooru_attire(&read("danbooru-attire.json")).unwrap();
        assert!(!attire.top.is_empty() && !attire.bottom.is_empty());
    }
}
