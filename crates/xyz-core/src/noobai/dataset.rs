//! NoobAI 词库（对齐 `internal/noobai/data.go`）：
//! 15 段 / 3,018 选项 / 754 精选角色 / 600 精选画师 / 381 服装 / 457 场景，
//! 以及懒加载的全量角色索引（14,937）与画师索引（42,232）。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::Deserializer;
use serde::ser::SerializeTuple;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

use crate::gojson::go_float;

use super::assets;
use super::pinyin::{character_aliases, pinyin_initials};
use super::regexes::{PARENTHETICAL_RE, STYLEISH_RE};
use super::rng::GoRand;
use super::state::{Settings, State};
use super::util::{non_empty, norm_tag, split_tags};

pub const VERSION: &str = "1.4.0";

pub static LEVEL_CHOICES: [&str; 6] = [
    "sfw",
    "suggestive",
    "explicit",
    "hardcore",
    "extreme",
    "any",
];
pub static TAG_CAP_CHOICES: [&str; 8] = ["自动", "24", "32", "40", "48", "56", "64", "80"];
pub static OUTFIT_STYLES: [&str; 15] = [
    "随机",
    "不限",
    "日常",
    "校园",
    "职业",
    "传统",
    "礼服",
    "居家",
    "泳装",
    "战斗",
    "主题扮演",
    "丝袜",
    "运动",
    "哥特",
    "NSFW",
];
pub static SECTION_ORDER: [&str; 15] = [
    "quality",
    "count",
    "artist",
    "hair",
    "face",
    "body",
    "makeup",
    "outfit",
    "outfit_nsfw",
    "pose",
    "pose_nsfw",
    "scene",
    "lighting",
    "camera",
    "style",
];
pub static POOL_FILES: [&str; 4] = [
    "pools_appearance.json",
    "pools_outfit.json",
    "pools_pose_scene.json",
    "pools_camera_style.json",
];
pub static ARTIST_STYLES: [&str; 8] = [
    "随机",
    "不限",
    "唯美厚涂",
    "二次元萌系",
    "轻小说插画",
    "赛博机械",
    "经典复古",
    "水彩梦幻",
];

pub static CORE_FIELD_ORDER: [&str; 7] = [
    "hair.length",
    "hair.color",
    "face.eye_color",
    "hair.style",
    "hair.texture",
    "hair.acc",
    "face.feature",
];
pub static CORE_MULTI_FIELDS: [&str; 4] =
    ["hair.style", "hair.texture", "hair.acc", "face.feature"];
pub static CORE_FIELD_KEYS: [&str; 7] = [
    "hair.length",
    "hair.color",
    "hair.style",
    "hair.texture",
    "hair.acc",
    "face.eye_color",
    "face.feature",
];

pub fn is_core_field(key: &str) -> bool {
    CORE_FIELD_KEYS.contains(&key)
}

pub fn level_num_key(key: &str) -> Option<i32> {
    match key {
        "sfw" => Some(0),
        "suggestive" => Some(1),
        "explicit" => Some(2),
        "hardcore" => Some(3),
        "extreme" => Some(4),
        "any" => Some(99),
        _ => None,
    }
}

pub fn level_label_for(num: i32) -> &'static str {
    match num {
        0 => "全年龄",
        1 => "暗示",
        2 => "成人",
        3 => "硬核",
        4 => "极限",
        _ if num >= 99 => "不限",
        _ => "全年龄",
    }
}

pub struct QualityProfile {
    pub name: &'static str,
    pub tags: &'static str,
}

pub static QUALITY_PROFILES: [QualityProfile; 13] = [
    QualityProfile { name: "NoobAI 标准", tags: "masterpiece, best quality, very aesthetic, absurdres" },
    QualityProfile { name: "NoobAI 精细", tags: "masterpiece, best quality, amazing quality, very aesthetic, absurdres, newest" },
    QualityProfile { name: "Illustrious 标准", tags: "masterpiece, best quality, amazing quality, very aesthetic, absurdres" },
    QualityProfile { name: "新番动画 (Modern Anime)", tags: "masterpiece, best quality, very aesthetic, absurdres, anime screencap, vibrant colors, clean lineart, sharp focus" },
    QualityProfile { name: "胶片厚涂 (Film & Impasto)", tags: "masterpiece, best quality, very aesthetic, absurdres, oil painting (medium), impasto, rich texture, film grain, cinematic lighting" },
    QualityProfile { name: "90年代复古日漫 (90s Retro)", tags: "masterpiece, best quality, very aesthetic, 1990s (style), retro anime, cel shading, vintage color, soft chromatic aberration" },
    QualityProfile { name: "黑白精细漫画 (Detailed Manga)", tags: "masterpiece, best quality, very aesthetic, absurdres, manga, monochrome, comic, screentone, fine lineart, detailed hatching" },
    QualityProfile { name: "赛博霓虹 (Cyberpunk Neon)", tags: "masterpiece, best quality, very aesthetic, absurdres, cyberpunk, neon lighting, rim light, volumetric lighting, futuristic, glowing edges" },
    QualityProfile { name: "柔光梦幻 (Ethereal Dreamy)", tags: "masterpiece, best quality, very aesthetic, absurdres, dreamlike, soft light, pastel colors, soft bloom, light particles, ethereal atmosphere" },
    QualityProfile { name: "NoobAI V-Pred", tags: "masterpiece, best quality, newest, absurdres, highres, safe" },
    QualityProfile { name: "WAI Illustrious", tags: "masterpiece, best quality, amazing quality" },
    QualityProfile { name: "极简", tags: "best quality" },
    QualityProfile { name: "不加画质串", tags: "" },
];

pub fn quality_tags(name: &str) -> Option<&'static str> {
    QUALITY_PROFILES
        .iter()
        .find(|profile| profile.name == name)
        .map(|profile| profile.tags)
}

pub fn style_cat(style: &str) -> Option<&'static str> {
    match style {
        "日常" => Some("casual"),
        "校园" => Some("school"),
        "职业" => Some("office"),
        "传统" => Some("traditional"),
        "礼服" => Some("formal"),
        "居家" => Some("home"),
        "泳装" => Some("swim"),
        "战斗" => Some("combat"),
        "主题扮演" => Some("cosplay"),
        "丝袜" => Some("hosiery"),
        "运动" => Some("sport"),
        "哥特" => Some("gothic"),
        "NSFW" => Some("nsfw_outfit"),
        _ => None,
    }
}

// ── 数据类型 ────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct PoolOption {
    pub zh: String,
    pub tags: String,
    pub level: i32,
}

impl Serialize for PoolOption {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut tuple = serializer.serialize_tuple(3)?;
        tuple.serialize_element(&self.zh)?;
        tuple.serialize_element(&self.tags)?;
        tuple.serialize_element(&self.level)?;
        tuple.end()
    }
}

impl<'de> Deserialize<'de> for PoolOption {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let arr: Vec<Value> = Vec::deserialize(deserializer)?;
        let zh = arr.first().and_then(Value::as_str).unwrap_or("").to_owned();
        let tags = arr.get(1).and_then(Value::as_str).unwrap_or("").to_owned();
        let level = arr.get(2).and_then(Value::as_i64).unwrap_or(0) as i32;
        Ok(PoolOption { zh, tags, level })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Field {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub lab: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub req: bool,
    #[serde(default, serialize_with = "go_float::serialize")]
    pub prob: f64,
    #[serde(default)]
    pub slot: String,
    #[serde(default)]
    pub min: i32,
    #[serde(default)]
    pub max: i32,
    #[serde(default)]
    pub opts: Vec<PoolOption>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Section {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default)]
    pub floor: i32,
    #[serde(default, serialize_with = "go_float::serialize")]
    pub weight: f64,
    #[serde(default)]
    pub fields: Vec<Field>,
    #[serde(skip)]
    pub order: i32,
}

fn is_zero_i64(value: &i64) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Character {
    pub tag: String,
    #[serde(default)]
    pub zh: String,
    #[serde(default)]
    pub work: String,
    #[serde(default)]
    pub work_zh: String,
    #[serde(default)]
    pub level: i32,
    #[serde(default)]
    pub appearance: Option<Vec<String>>,
    #[serde(default)]
    pub outfit: Option<Vec<String>>,
    #[serde(default)]
    pub core: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pinyin_abbr: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
}

impl Character {
    pub fn appearance_tags(&self) -> &[String] {
        self.appearance.as_deref().unwrap_or(&[])
    }

    pub fn outfit_tags(&self) -> &[String] {
        self.outfit.as_deref().unwrap_or(&[])
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Outfit {
    pub id: String,
    #[serde(default)]
    pub zh: String,
    #[serde(default)]
    pub cat: String,
    #[serde(default)]
    pub level: i32,
    #[serde(default)]
    pub tags: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene {
    pub id: String,
    #[serde(default)]
    pub zh: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub level: i32,
    #[serde(default)]
    pub tags: BTreeMap<String, String>,
    #[serde(default)]
    pub extra: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    #[serde(default)]
    pub zh: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Group {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub desc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkItem {
    pub work: String,
    pub work_zh: String,
    pub count: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Artist {
    pub tag: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub zh: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub style: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub desc: String,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub post_count: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pinyin_abbr: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub curated: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_thumb: bool,
}

#[derive(Debug, Deserialize)]
struct PoolsFile {
    #[serde(default)]
    sections: Vec<Section>,
}

// ── 响应结构体（字段顺序对齐 Go 的 map 字母序 / 结构体声明序）────────────

#[derive(Debug, Serialize)]
pub struct LevelItem {
    pub key: &'static str,
    pub label: &'static str,
    pub num: i32,
}

#[derive(Debug, Serialize)]
pub struct QualityProfileOut {
    pub name: &'static str,
    pub tags: &'static str,
}

#[derive(Debug, Serialize)]
pub struct PoolsCounters {
    pub fields: usize,
    pub options: usize,
    pub sections: usize,
}

#[derive(Debug, Serialize)]
pub struct PoolsMeta {
    pub counters: PoolsCounters,
    pub schema: &'static str,
    pub version: &'static str,
}

#[derive(Debug, Serialize)]
pub struct PoolsResponse<'a> {
    #[serde(rename = "_meta")]
    pub meta: PoolsMeta,
    pub artist_styles: &'static [&'static str],
    pub levels: Vec<LevelItem>,
    pub outfit_styles: &'static [&'static str],
    pub quality_profiles: Vec<QualityProfileOut>,
    pub sections: &'a [Section],
    pub tag_cap_choices: &'static [&'static str],
    pub version: &'static str,
}

#[derive(Debug, Serialize)]
pub struct ArtistsMeta {
    pub count: usize,
    pub schema: &'static str,
    pub styles: usize,
    pub total_index_count: usize,
    pub version: &'static str,
}

#[derive(Debug, Serialize)]
pub struct ArtistsResponse<'a> {
    #[serde(rename = "_meta")]
    pub meta: ArtistsMeta,
    pub artists: &'a [Artist],
    pub count: usize,
    pub styles: &'a [String],
    pub total_index: usize,
    pub total_index_count: usize,
    pub version: &'static str,
}

#[derive(Debug, Serialize)]
pub struct CharactersMeta {
    pub count: usize,
    pub schema: &'static str,
    pub version: &'static str,
    pub works: usize,
}

#[derive(Debug, Serialize)]
pub struct CharactersResponse<'a> {
    #[serde(rename = "_meta")]
    pub meta: CharactersMeta,
    pub characters: &'a [Character],
    pub count: usize,
    pub version: &'static str,
    pub works: &'a [WorkItem],
}

#[derive(Debug, Serialize)]
pub struct OutfitsMeta<'a> {
    pub active: &'a str,
    pub count: usize,
    pub overrides: &'a BTreeMap<String, String>,
    pub schema: &'static str,
    pub version: &'static str,
}

#[derive(Debug, Serialize)]
pub struct OutfitsResponse<'a> {
    #[serde(rename = "_meta")]
    pub meta: OutfitsMeta<'a>,
    pub categories: &'a [Category],
    pub count: usize,
    pub outfits: &'a [Outfit],
    pub version: &'static str,
}

#[derive(Debug, Serialize)]
pub struct ScenesMeta {
    pub count: usize,
    pub schema: &'static str,
    pub version: &'static str,
}

#[derive(Debug, Serialize)]
pub struct ScenesResponse<'a> {
    #[serde(rename = "_meta")]
    pub meta: ScenesMeta,
    pub count: usize,
    pub groups: &'a [Group],
    pub scenes: &'a [Scene],
    pub version: &'static str,
}

#[derive(Debug, Serialize)]
pub struct HealthCounts {
    pub artist_index: usize,
    pub artists: usize,
    pub character_index: usize,
    pub characters: usize,
    pub options: usize,
    pub outfits: usize,
    pub scenes: usize,
    pub sections: usize,
}

#[derive(Debug, Serialize)]
pub struct HealthMeta<'a> {
    pub settings: &'a Settings,
}

#[derive(Debug, Serialize)]
pub struct HealthResponse<'a> {
    #[serde(rename = "_meta")]
    pub meta: HealthMeta<'a>,
    pub counts: HealthCounts,
    pub name: &'static str,
    pub ok: bool,
    pub version: &'static str,
}

#[derive(Debug, Serialize)]
pub struct CharacterSearchResponse<'a> {
    pub characters: Vec<&'a Character>,
    pub count: usize,
    pub index_count: usize,
    pub offset: usize,
    pub ok: bool,
    pub total: usize,
}

#[derive(Debug, Serialize)]
pub struct ArtistSearchResponse<'a> {
    /// Go 在 `q != ""` 且无命中时 `hits` 为 nil 切片，序列化为 `null`。
    pub artists: Option<Vec<&'a Artist>>,
    pub count: usize,
    pub curated_count: usize,
    pub index_count: usize,
    pub offset: usize,
    pub ok: bool,
    pub total: usize,
}

#[derive(Debug, Deserialize)]
struct CharactersFile {
    #[serde(default)]
    characters: Vec<Character>,
}

#[derive(Debug, Deserialize)]
struct ArtistsFile {
    #[serde(default)]
    artists: Vec<Artist>,
    #[serde(default)]
    styles: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ArtistIndexFile {
    #[serde(default)]
    artists: Vec<Artist>,
}

#[derive(Debug, Default, Deserialize)]
struct OutfitsFileMeta {
    #[serde(default)]
    categories: Vec<Category>,
}

#[derive(Debug, Deserialize)]
struct OutfitsFile {
    #[serde(default)]
    outfits: Vec<Outfit>,
    #[serde(default, rename = "_meta")]
    meta: OutfitsFileMeta,
}

#[derive(Debug, Deserialize)]
struct ScenesFile {
    #[serde(default)]
    scenes: Vec<Scene>,
    #[serde(default)]
    groups: Vec<Group>,
}

#[derive(Debug, Deserialize)]
struct CharacterIndexFile {
    #[serde(default)]
    characters: Vec<Character>,
}

pub struct CharSearchRow {
    pub blob: Box<str>,
    pub char_idx: usize,
}

pub struct CharacterIndex {
    pub all: Vec<Character>,
    pub by_tag: HashMap<String, usize>,
    pub base: HashMap<String, usize>,
    pub search: Vec<CharSearchRow>,
}

pub struct ArtistSearchRow {
    pub blob: Box<str>,
    pub artist_idx: usize,
    pub curated: bool,
}

pub struct ArtistIndex {
    pub all: Vec<Artist>,
    pub by_tag: HashMap<String, usize>,
    pub search: Vec<ArtistSearchRow>,
    pub rows: Vec<usize>,
}

pub struct Dataset {
    pub sections: Vec<Section>,
    pub characters: Vec<Character>,
    pub works: Vec<WorkItem>,
    pub artists: Vec<Artist>,
    pub artist_styles: Vec<String>,
    pub outfits: Vec<Outfit>,
    pub outfit_cats: Vec<Category>,
    pub scenes: Vec<Scene>,
    pub scene_groups: Vec<Group>,
    pub tag_levels: HashMap<String, i32>,
    pub tag_fields: HashMap<String, HashSet<String>>,
    pub hair_colors: HashSet<String>,
    pub artist_thumbs: HashSet<String>,
    character_index: OnceLock<CharacterIndex>,
    artist_index: OnceLock<ArtistIndex>,
}

impl Dataset {
    /// 读取并索引 `presets/*.json`（只解析小文件；全量角色/画师索引懒加载）。
    pub fn load() -> Result<Self, String> {
        let mut sections: Vec<Section> = Vec::new();
        for name in POOL_FILES {
            let path = format!("presets/{name}");
            let raw = assets::get(&path)
                .ok_or_else(|| format!("读取词库 {name} 失败: file does not exist"))?;
            let file: PoolsFile = serde_json::from_slice(raw)
                .map_err(|err| format!("解析词库 {name} 失败: {err}"))?;
            for mut section in file.sections {
                if section.weight == 0.0 {
                    section.weight = 1.0;
                }
                sections.push(section);
            }
        }
        let order: HashMap<&str, usize> = SECTION_ORDER
            .iter()
            .enumerate()
            .map(|(index, id)| (*id, index))
            .collect();
        sections.sort_by_key(|section| order.get(section.id.as_str()).copied().unwrap_or(0));
        for (index, section) in sections.iter_mut().enumerate() {
            section.order = index as i32;
            if section.name.is_empty() {
                section.name = section.title.clone();
            }
        }

        let raw = assets::get("presets/characters.json")
            .ok_or_else(|| "读取角色库失败: file does not exist".to_owned())?;
        let chars: CharactersFile =
            serde_json::from_slice(raw).map_err(|err| format!("解析角色库失败: {err}"))?;
        let mut works_map: HashMap<String, WorkItem> = HashMap::new();
        let mut characters: Vec<Character> = Vec::with_capacity(chars.characters.len());
        for mut character in chars.characters {
            if character.tag.trim().is_empty() {
                continue;
            }
            character.tag = norm_tag(&character.tag);
            character.pinyin_abbr = pinyin_initials(&character.zh);
            character.aliases = character_aliases(&character.tag, &character.zh, norm_tag);
            if !character.work.is_empty() {
                let work = character.work.clone();
                let work_zh = if character.work_zh.is_empty() {
                    work.clone()
                } else {
                    character.work_zh.clone()
                };
                let item = works_map.entry(work.clone()).or_insert_with(|| WorkItem {
                    work,
                    work_zh,
                    count: 0,
                });
                item.count += 1;
            }
            characters.push(character);
        }
        let mut works: Vec<WorkItem> = works_map.into_values().collect();
        works.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.work.cmp(&b.work)));

        let raw = assets::get("presets/outfits.json")
            .ok_or_else(|| "读取服装库失败: file does not exist".to_owned())?;
        let outfit_file: OutfitsFile =
            serde_json::from_slice(raw).map_err(|err| format!("解析服装库失败: {err}"))?;

        let raw = assets::get("presets/scenes.json")
            .ok_or_else(|| "读取场景库失败: file does not exist".to_owned())?;
        let scenes_file: ScenesFile =
            serde_json::from_slice(raw).map_err(|err| format!("解析场景库失败: {err}"))?;

        let mut artist_thumbs: HashSet<String> = HashSet::new();
        for name in assets::list_dir("presets/artist_thumbs") {
            if let Some(aid) = name.strip_suffix("-p1.webp") {
                artist_thumbs.insert(aid.to_owned());
            }
        }

        let mut artists: Vec<Artist> = Vec::new();
        let mut artist_styles: Vec<String> = Vec::new();
        if let Some(raw) = assets::get("presets/artists.json") {
            if let Ok(file) = serde_json::from_slice::<ArtistsFile>(raw) {
                artists = file.artists;
                if !file.styles.is_empty() {
                    artist_styles = file.styles;
                } else {
                    artist_styles = ARTIST_STYLES[2..].iter().map(|s| (*s).to_owned()).collect();
                }
            }
        }
        if artist_styles.is_empty() {
            artist_styles = ARTIST_STYLES[2..].iter().map(|s| (*s).to_owned()).collect();
        }

        let mut ds = Dataset {
            sections,
            characters,
            works,
            artists,
            artist_styles,
            outfits: outfit_file.outfits,
            outfit_cats: outfit_file.meta.categories,
            scenes: scenes_file.scenes,
            scene_groups: scenes_file.groups,
            tag_levels: HashMap::new(),
            tag_fields: HashMap::new(),
            hair_colors: HashSet::new(),
            artist_thumbs,
            character_index: OnceLock::new(),
            artist_index: OnceLock::new(),
        };
        ds.build_tag_indexes();
        ds.normalize_curated_artists();
        Ok(ds)
    }

    fn build_tag_indexes(&mut self) {
        for section in &self.sections {
            for field in &section.fields {
                for option in &field.opts {
                    let tags = split_tags(&option.tags);
                    for tag in &tags {
                        let entry = self.tag_levels.entry(tag.clone()).or_insert(option.level);
                        if option.level > *entry {
                            *entry = option.level;
                        }
                        if is_core_field(&field.key) {
                            let mut key = field.key.clone();
                            if field.key == "hair.length" && STYLEISH_RE.is_match(tag) {
                                key = "hair.style".to_owned();
                            }
                            self.tag_fields.entry(tag.clone()).or_default().insert(key);
                        }
                    }
                    if field.key == "hair.color" {
                        for tag in &tags {
                            self.hair_colors.insert(tag.clone());
                        }
                    }
                }
            }
        }
        for character in &self.characters {
            let mut values: Vec<&str> = vec![character.tag.as_str()];
            values.extend(character.appearance_tags().iter().map(String::as_str));
            values.extend(character.outfit_tags().iter().map(String::as_str));
            for value in values {
                for tag in split_tags(value) {
                    self.tag_levels.entry(tag).or_insert(character.level);
                }
            }
            if !character.work.is_empty() {
                for tag in split_tags(&character.work) {
                    self.tag_levels.entry(tag).or_insert(0);
                }
            }
        }
        for outfit in &self.outfits {
            for value in outfit.tags.values() {
                for tag in split_tags(value) {
                    self.tag_levels.entry(tag).or_insert(outfit.level);
                }
            }
        }
        for scene in &self.scenes {
            for value in scene.tags.values() {
                for tag in split_tags(value) {
                    self.tag_levels.entry(tag).or_insert(scene.level);
                }
            }
            for tag in split_tags(&scene.extra) {
                self.tag_levels.entry(tag).or_insert(scene.level);
            }
        }
    }

    /// 对齐 Go `buildArtistIndex` 对 `ds.Artists` 的原地改写（Tag 归一化 / Curated / HasThumb / PinyinAbbr）。
    fn normalize_curated_artists(&mut self) {
        for artist in &mut self.artists {
            let tag = norm_tag(&artist.tag);
            if tag.is_empty() {
                continue;
            }
            artist.tag = tag;
            artist.curated = true;
            if !artist.id.is_empty() && self.artist_thumbs.contains(&artist.id) {
                artist.has_thumb = true;
            }
            if artist.pinyin_abbr.is_empty() {
                artist.pinyin_abbr = pinyin_initials(&artist.zh);
                if artist.pinyin_abbr.is_empty() {
                    artist.pinyin_abbr = pinyin_initials(&artist.tag);
                }
            }
        }
    }

    pub fn character_index(&self) -> &CharacterIndex {
        self.character_index.get_or_init(|| {
            let mut index = CharacterIndex {
                all: Vec::new(),
                by_tag: HashMap::new(),
                base: HashMap::new(),
                search: Vec::new(),
            };
            let mut base_hits: HashMap<String, Vec<usize>> = HashMap::new();
            let add_row = |mut character: Character,
                           index: &mut CharacterIndex,
                           base_hits: &mut HashMap<String, Vec<usize>>| {
                let tag = norm_tag(&character.tag);
                if tag.is_empty() || index.by_tag.contains_key(&tag) {
                    return;
                }
                character.tag = tag.clone();
                if character.pinyin_abbr.is_empty() {
                    character.pinyin_abbr = pinyin_initials(&character.zh);
                }
                if character.aliases.is_empty() {
                    character.aliases = character_aliases(&tag, &character.zh, norm_tag);
                }
                let mut parts = vec![
                    norm_tag(&character.tag),
                    norm_tag(&character.zh),
                    norm_tag(&character.work),
                    norm_tag(&character.work_zh),
                ];
                if !character.pinyin_abbr.is_empty() {
                    parts.push(character.pinyin_abbr.clone());
                }
                for alias in &character.aliases {
                    parts.push(norm_tag(alias));
                }
                let blob = non_empty(parts).join(" ");
                let char_idx = index.all.len();
                index.all.push(character);
                index.by_tag.insert(tag.clone(), char_idx);
                let base = norm_tag(&PARENTHETICAL_RE.replace_all(&tag, " "));
                if !base.is_empty() {
                    base_hits.entry(base).or_default().push(char_idx);
                }
                index.search.push(CharSearchRow {
                    blob: blob.into_boxed_str(),
                    char_idx,
                });
            };
            for character in &self.characters {
                add_row(character.clone(), &mut index, &mut base_hits);
            }
            if let Some(raw) = assets::get("presets/characters_index.json") {
                if let Ok(file) = serde_json::from_slice::<CharacterIndexFile>(raw) {
                    for character in file.characters {
                        if !character.tag.trim().is_empty() {
                            add_row(character, &mut index, &mut base_hits);
                        }
                    }
                }
            }
            for (base, hits) in base_hits {
                if hits.len() == 1 {
                    index.base.insert(base, hits[0]);
                }
            }
            index
        })
    }

    pub fn artist_index(&self) -> &ArtistIndex {
        self.artist_index.get_or_init(|| {
            let mut index = ArtistIndex {
                all: Vec::new(),
                by_tag: HashMap::new(),
                search: Vec::new(),
                rows: Vec::new(),
            };
            let push = |mut artist: Artist, curated: bool, index: &mut ArtistIndex| {
                let tag = norm_tag(&artist.tag);
                if tag.is_empty() {
                    return;
                }
                let tag_l = tag.to_lowercase();
                if index.by_tag.contains_key(&tag_l) {
                    return;
                }
                artist.tag = tag;
                artist.curated = curated;
                if !artist.id.is_empty() && self.artist_thumbs.contains(&artist.id) {
                    artist.has_thumb = true;
                }
                if artist.pinyin_abbr.is_empty() {
                    artist.pinyin_abbr = pinyin_initials(&artist.zh);
                    if artist.pinyin_abbr.is_empty() {
                        artist.pinyin_abbr = pinyin_initials(&artist.tag);
                    }
                }
                let mut parts = vec![
                    tag_l.clone(),
                    norm_tag(&artist.zh),
                    norm_tag(&artist.style),
                    artist.pinyin_abbr.clone(),
                ];
                for alias in &artist.aliases {
                    parts.push(norm_tag(alias));
                }
                let blob = non_empty(parts).join(" ").to_lowercase();
                let artist_idx = index.all.len();
                index.all.push(artist);
                index.by_tag.insert(tag_l, artist_idx);
                index.search.push(ArtistSearchRow {
                    blob: blob.into_boxed_str(),
                    artist_idx,
                    curated,
                });
            };
            for artist in &self.artists {
                push(artist.clone(), true, &mut index);
            }
            if let Some(raw) = assets::get("presets/artists_index.json") {
                if let Ok(file) = serde_json::from_slice::<ArtistIndexFile>(raw) {
                    for artist in file.artists {
                        push(artist, false, &mut index);
                    }
                }
            }
            let mut rows: Vec<usize> = (0..index.all.len()).collect();
            rows.sort_by(|&a, &b| {
                index.all[b]
                    .post_count
                    .cmp(&index.all[a].post_count)
                    .then_with(|| index.all[a].tag.cmp(&index.all[b].tag))
            });
            index.rows = rows;
            index
        })
    }

    pub fn index_count(&self) -> usize {
        self.character_index().by_tag.len()
    }

    pub fn artist_index_count(&self) -> usize {
        self.artist_index().by_tag.len()
    }

    pub fn artist_count(&self) -> usize {
        self.artists.len()
    }

    pub fn artist_curated_count(&self) -> usize {
        self.artists.len()
    }

    pub fn artist_by_tag(&self, tag_lower: &str) -> Option<&Artist> {
        let index = self.artist_index();
        index.by_tag.get(tag_lower).map(|&idx| &index.all[idx])
    }

    pub fn total_options(&self) -> usize {
        self.sections
            .iter()
            .flat_map(|section| section.fields.iter())
            .map(|field| field.opts.len())
            .sum()
    }

    // ── 查询 payload ───────────────────────────────────────────────────
    // Go 的 payload 是 map（键按字母序），其中嵌套的结构体保持字段声明顺序；
    // 这里用 `#[derive(Serialize)]` 结构体直接序列化，避免 `json!` 把结构体转成
    // 排序后的 `Value` 而丢失字段顺序。

    pub fn levels_contract(&self) -> Vec<LevelItem> {
        LEVEL_CHOICES
            .iter()
            .map(|key| {
                let num = level_num_key(key).unwrap_or(0);
                LevelItem {
                    key,
                    label: level_label_for(num),
                    num,
                }
            })
            .collect()
    }

    pub fn pools_payload(&self) -> PoolsResponse<'_> {
        let total_fields: usize = self.sections.iter().map(|s| s.fields.len()).sum();
        let total_options = self.total_options();
        PoolsResponse {
            meta: PoolsMeta {
                counters: PoolsCounters {
                    fields: total_fields,
                    options: total_options,
                    sections: self.sections.len(),
                },
                schema: "noobai-lib/pools@1",
                version: VERSION,
            },
            artist_styles: ARTIST_STYLES.as_slice(),
            levels: self.levels_contract(),
            outfit_styles: OUTFIT_STYLES.as_slice(),
            quality_profiles: QUALITY_PROFILES
                .iter()
                .map(|p| QualityProfileOut {
                    name: p.name,
                    tags: p.tags,
                })
                .collect(),
            sections: &self.sections,
            tag_cap_choices: TAG_CAP_CHOICES.as_slice(),
            version: VERSION,
        }
    }

    pub fn artists_payload(&self) -> ArtistsResponse<'_> {
        let index_count = self.artist_index_count();
        ArtistsResponse {
            meta: ArtistsMeta {
                count: self.artists.len(),
                schema: "noobai-lib/artists@1",
                styles: self.artist_styles.len(),
                total_index_count: index_count,
                version: VERSION,
            },
            artists: &self.artists,
            count: self.artists.len(),
            styles: &self.artist_styles,
            total_index: index_count,
            total_index_count: index_count,
            version: VERSION,
        }
    }

    pub fn characters_payload(&self) -> CharactersResponse<'_> {
        CharactersResponse {
            meta: CharactersMeta {
                count: self.characters.len(),
                schema: "noobai-lib/characters@1",
                version: VERSION,
                works: self.works.len(),
            },
            characters: &self.characters,
            count: self.characters.len(),
            version: VERSION,
            works: &self.works,
        }
    }

    pub fn outfits_payload<'a>(&'a self, state: &'a State) -> OutfitsResponse<'a> {
        OutfitsResponse {
            meta: OutfitsMeta {
                active: &state.active_outfit,
                count: self.outfits.len(),
                overrides: &state.overrides,
                schema: "noobai-lib/outfits@1",
                version: VERSION,
            },
            categories: &self.outfit_cats,
            count: self.outfits.len(),
            outfits: &self.outfits,
            version: VERSION,
        }
    }

    pub fn scenes_payload(&self) -> ScenesResponse<'_> {
        ScenesResponse {
            meta: ScenesMeta {
                count: self.scenes.len(),
                schema: "noobai-lib/scenes@1",
                version: VERSION,
            },
            count: self.scenes.len(),
            groups: &self.scene_groups,
            scenes: &self.scenes,
            version: VERSION,
        }
    }

    pub fn health_counts(&self) -> HealthCounts {
        HealthCounts {
            artist_index: self.artist_index_count(),
            artists: self.artists.len(),
            character_index: self.index_count(),
            characters: self.characters.len(),
            options: self.total_options(),
            outfits: self.outfits.len(),
            scenes: self.scenes.len(),
            sections: self.sections.len(),
        }
    }

    pub fn health_response<'a>(&'a self, settings: &'a Settings) -> HealthResponse<'a> {
        HealthResponse {
            meta: HealthMeta { settings },
            counts: self.health_counts(),
            name: "NoobAI_lib",
            ok: true,
            version: VERSION,
        }
    }

    // ── 搜索 ───────────────────────────────────────────────────────────

    pub fn search_characters(
        &self,
        query: &str,
        work: &str,
        limit: i64,
        offset: i64,
    ) -> CharacterSearchResponse<'_> {
        let index = self.character_index();
        let q = norm_tag(query);
        let work_key = norm_tag(work);
        let score = |row: &CharSearchRow| -> i32 {
            let character = &index.all[row.char_idx];
            if character.pinyin_abbr == q {
                return 100;
            }
            for alias in &character.aliases {
                if alias.to_lowercase() == q {
                    return 100;
                }
            }
            if character.tag.starts_with(&q) || character.zh.starts_with(&q) {
                return 80;
            }
            for token in row.blob.split_whitespace() {
                if token == q {
                    return 60;
                }
            }
            if row.blob.contains(&q) {
                return 10;
            }
            0
        };
        let mut hits: Vec<(usize, i32)> = Vec::new();
        for (row_idx, row) in index.search.iter().enumerate() {
            if !q.is_empty() {
                let pos = score(row);
                if pos > 0 {
                    hits.push((row_idx, pos));
                }
            } else {
                hits.push((row_idx, 0));
            }
        }
        if !work_key.is_empty() {
            hits.retain(|(row_idx, _)| {
                norm_tag(&index.all[index.search[*row_idx].char_idx].work) == work_key
            });
        }
        if !q.is_empty() {
            hits.sort_by_key(|item| std::cmp::Reverse(item.1));
        }
        let total = hits.len();
        let offset = offset.max(0) as usize;
        let limit = if limit < 1 {
            80
        } else if limit > 200 {
            200
        } else {
            limit as usize
        };
        let start = offset.min(total);
        let end = (start + limit).min(total);
        let page: Vec<&Character> = hits[start..end]
            .iter()
            .map(|(row_idx, _)| &index.all[index.search[*row_idx].char_idx])
            .collect();
        CharacterSearchResponse {
            characters: page,
            count: end - start,
            index_count: index.by_tag.len(),
            offset,
            ok: true,
            total,
        }
    }

    pub fn search_artists(
        &self,
        query: &str,
        style: &str,
        sort_key: &str,
        scope: &str,
        limit: i64,
        offset: i64,
    ) -> ArtistSearchResponse<'_> {
        let index = self.artist_index();
        let q = norm_tag(query).to_lowercase();
        let style_key = norm_tag(style);
        let mut sort_key = sort_key.to_lowercase();
        if sort_key.is_empty() {
            sort_key = "hot".to_owned();
        }
        let mut scope_key = scope.to_lowercase();
        if scope_key.is_empty() {
            scope_key = "all".to_owned();
        }
        let curated_only = scope_key == "curated";
        let base_rows: Vec<usize> = index
            .rows
            .iter()
            .copied()
            .filter(|&idx| !curated_only || index.all[idx].curated)
            .collect();
        let search_entries: Vec<&ArtistSearchRow> = index
            .search
            .iter()
            .filter(|row| !curated_only || row.curated)
            .collect();
        let score = |row: &ArtistSearchRow| -> i32 {
            let artist = &index.all[row.artist_idx];
            let py = artist.pinyin_abbr.to_lowercase();
            let tag = artist.tag.to_lowercase();
            let zh = artist.zh.to_lowercase();
            if py == q || tag == q {
                return 100;
            }
            for alias in &artist.aliases {
                if alias.to_lowercase() == q {
                    return 100;
                }
            }
            if tag.starts_with(&q) || (!zh.is_empty() && zh.starts_with(&q)) {
                return 80;
            }
            for token in row.blob.split_whitespace() {
                if token == q {
                    return 60;
                }
            }
            if row.blob.contains(&q) {
                return 10;
            }
            0
        };
        let mut hits: Vec<usize>;
        let mut nil_hits = false;
        if !q.is_empty() {
            let mut scored: Vec<(usize, i32)> = Vec::new();
            for row in &search_entries {
                let s = score(row);
                if s > 0 {
                    scored.push((row.artist_idx, s));
                }
            }
            nil_hits = scored.is_empty();
            if sort_key == "name" {
                scored.sort_by(|a, b| {
                    b.1.cmp(&a.1).then_with(|| {
                        let name_a = if index.all[a.0].zh.is_empty() {
                            &index.all[a.0].tag
                        } else {
                            &index.all[a.0].zh
                        };
                        let name_b = if index.all[b.0].zh.is_empty() {
                            &index.all[b.0].tag
                        } else {
                            &index.all[b.0].zh
                        };
                        name_a.to_lowercase().cmp(&name_b.to_lowercase())
                    })
                });
            } else {
                scored.sort_by(|a, b| {
                    b.1.cmp(&a.1)
                        .then_with(|| index.all[b.0].post_count.cmp(&index.all[a.0].post_count))
                });
            }
            hits = scored.into_iter().map(|(idx, _)| idx).collect();
        } else {
            hits = base_rows;
            if sort_key == "name" {
                hits.sort_by(|&a, &b| {
                    let name_a = if index.all[a].zh.is_empty() {
                        &index.all[a].tag
                    } else {
                        &index.all[a].zh
                    };
                    let name_b = if index.all[b].zh.is_empty() {
                        &index.all[b].tag
                    } else {
                        &index.all[b].zh
                    };
                    name_a.to_lowercase().cmp(&name_b.to_lowercase())
                });
            } else if sort_key == "hot" {
                hits.sort_by(|&a, &b| index.all[b].post_count.cmp(&index.all[a].post_count));
            }
        }
        if !style_key.is_empty()
            && style_key != "全部"
            && style_key != "不限"
            && style_key != "随机"
        {
            hits.retain(|&idx| norm_tag(&index.all[idx].style) == style_key);
            nil_hits = false;
        }
        let total = hits.len();
        let offset = offset.max(0) as usize;
        let limit = if limit < 1 {
            80
        } else if limit > 200 {
            200
        } else {
            limit as usize
        };
        let start = offset.min(total);
        let end = (start + limit).min(total);
        let page: Vec<&Artist> = hits[start..end]
            .iter()
            .map(|&idx| &index.all[idx])
            .collect();
        ArtistSearchResponse {
            artists: if nil_hits { None } else { Some(page) },
            count: end - start,
            curated_count: self.artists.len(),
            index_count: index.by_tag.len(),
            offset,
            ok: true,
            total,
        }
    }

    pub fn random_artist(&self, scope: &str, style: &str) -> Option<&Artist> {
        let scope_key = scope.to_lowercase();
        let mut pool: Vec<&Artist> = Vec::new();
        if scope_key == "curated" {
            pool.extend(self.artists.iter());
        } else {
            let index = self.artist_index();
            pool.extend(index.rows.iter().map(|&idx| &index.all[idx]));
        }
        let style_key = norm_tag(style);
        if !style_key.is_empty()
            && style_key != "全部"
            && style_key != "随机"
            && style_key != "不限"
        {
            pool.retain(|artist| norm_tag(&artist.style) == style_key);
        }
        if pool.is_empty() {
            return None;
        }
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as i64)
            .unwrap_or(0);
        let mut rng = GoRand::new((nanos % 2147483645) + 1);
        Some(pool[rng.intn(pool.len())])
    }
}
