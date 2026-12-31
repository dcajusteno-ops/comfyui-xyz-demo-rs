//! 幸运大转盘领域层（S2.14）：扇区模型、词池构建、候选筛选、抽词与转盘几何。
//!
//! 对齐 `lib/luckyWheel.ts` / `lib/spinWheel.ts` / `lib/promptLibrary.ts`：
//! 角度约定 0° = 12 点方向、顺时针为正；扇区 i 占本地角 `[i·(360/n), (i+1)·(360/n))`。

use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::workflow::Mulberry32;

pub const MAX_SECTORS: usize = 14;
pub const MAX_TAG_LENGTH: usize = 80;
pub const HISTORY_LIMIT: usize = 20;
pub const WHEEL_SIZE: f32 = 200.0;
pub const WHEEL_CENTER: f32 = 100.0;
pub const WHEEL_OUTER_R: f32 = 96.0;
pub const WHEEL_HUB_R: f32 = 30.0;
pub const CHECK_BADGE_UNITS: usize = 2;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptRecord {
    #[serde(default)]
    pub text_en: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_zh: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

fn default_true() -> bool {
    true
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WheelSector {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub extra_tags: Vec<String>,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub allow_r18: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SectorResult {
    pub sector_id: String,
    pub tag: PromptRecord,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryItem {
    pub time: i64,
    pub snapshot: BTreeMap<String, SectorResult>,
}

fn sector(id: &str, label: &str, categories: &[&str]) -> WheelSector {
    WheelSector {
        id: id.to_owned(),
        label: label.to_owned(),
        categories: categories.iter().map(|c| (*c).to_owned()).collect(),
        extra_tags: Vec::new(),
        enabled: true,
        allow_r18: false,
    }
}

/// 默认扇区（对齐 `DEFAULT_WHEEL_SECTORS`；同时兼容旧 79 类词库与 Obsidian 18 类统一词库）。
pub fn default_sectors() -> Vec<WheelSector> {
    vec![
        sector(
            "character",
            "角色",
            &[
                "人物",
                "person",
                "人物&角色",
                "hair",
                "头发",
                "头发&发饰",
                "人物与角色",
                "发型与身体",
            ],
        ),
        sector(
            "clothing",
            "服饰",
            &[
                "服饰",
                "clothes",
                "衣服",
                "服装",
                "裙子",
                "裤子",
                "服装与鞋袜",
            ],
        ),
        sector(
            "accessory",
            "配件",
            &[
                "饰品",
                "配饰",
                "装饰",
                "decor",
                "手套",
                "鞋子",
                "shoes",
                "鞋",
                "袜子",
                "袜子&腿饰",
                "socks",
                "物品与配饰",
            ],
        ),
        sector(
            "action",
            "动作",
            &["动作", "action", "表情动作", "动作与姿势"],
        ),
        sector(
            "expression",
            "表情",
            &[
                "表情",
                "五官&表情",
                "脸",
                "face",
                "eye",
                "眼",
                "眼睛",
                "头部",
                "表情与五官",
            ],
        ),
        sector(
            "scene",
            "场景",
            &[
                "场景",
                "scene",
                "环境",
                "env",
                "背景",
                "背景建筑",
                "环境与场景",
            ],
        ),
        sector(
            "style",
            "画风",
            &["style", "艺术风格", "风格", "画面", "画风与画师"],
        ),
        sector(
            "lighting",
            "光影",
            &["光影效果", "摄影", "画面效果", "光影与色彩", "构图与镜头"],
        ),
        sector("prop", "物品", &["物品", "goods", "物品与配饰"]),
        sector(
            "pose",
            "姿势",
            &[
                "姿势",
                "视角",
                "镜头",
                "手",
                "腿",
                "身体",
                "胸部",
                "动作与姿势",
                "构图与镜头",
            ],
        ),
    ]
}

pub fn active_sectors(sectors: &[WheelSector]) -> Vec<&WheelSector> {
    sectors.iter().filter(|s| s.enabled).collect()
}

pub fn normalize_category(name: &str) -> String {
    name.trim().to_lowercase()
}

/// 候选词条：非负面词、单条词（不含逗号）、有英文词与分类；R18 需显式放行。
pub fn is_candidate_record(record: &PromptRecord, allow_r18: bool) -> bool {
    let scope = record.scope.as_deref().unwrap_or("").to_lowercase();
    let text = record.text_en.trim();
    if scope == "negative_default" {
        return false;
    }
    if !allow_r18 && scope == "r18" {
        return false;
    }
    !text.is_empty()
        && !text.contains(',')
        && !text.contains('，')
        && record
            .category
            .as_deref()
            .is_some_and(|c| !c.trim().is_empty())
}

/// 词池 = 手填补充词（在前）+ 词库分类命中；按 `text_en` 小写去重、剔除超长整句。
pub fn build_sector_pool(sector: &WheelSector, records: &[PromptRecord]) -> Vec<PromptRecord> {
    let wanted: HashSet<String> = sector
        .categories
        .iter()
        .map(|c| normalize_category(c))
        .collect();
    let mut out: Vec<PromptRecord> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for tag in &sector.extra_tags {
        let tag = tag.trim();
        if tag.is_empty() || tag.chars().count() > MAX_TAG_LENGTH {
            continue;
        }
        if seen.insert(tag.to_lowercase()) {
            out.push(PromptRecord {
                text_en: tag.to_owned(),
                text_zh: None,
                category: Some(sector.label.clone()),
                scope: None,
            });
        }
    }
    for record in records {
        if !is_candidate_record(record, sector.allow_r18) {
            continue;
        }
        if record.text_en.trim().chars().count() > MAX_TAG_LENGTH {
            continue;
        }
        let category = normalize_category(record.category.as_deref().unwrap_or(""));
        if !wanted.contains(&category) {
            continue;
        }
        if seen.insert(record.text_en.trim().to_lowercase()) {
            out.push(record.clone());
        }
    }
    out
}

/// 从词池随机抽取 `count` 个不重复词条（洗牌后按 `text_en` 去重，写入 `exclude`）。
pub fn draw_from_pool(
    pool: &[PromptRecord],
    count: usize,
    exclude: &mut HashSet<String>,
    rng: &mut Mulberry32,
) -> Vec<PromptRecord> {
    let mut available: Vec<&PromptRecord> = pool
        .iter()
        .filter(|r| !exclude.contains(&r.text_en.trim().to_lowercase()))
        .collect();
    if available.is_empty() || count == 0 {
        return Vec::new();
    }
    for i in (1..available.len()).rev() {
        let j = ((rng.next_f64() * (i + 1) as f64).floor() as usize).min(i);
        available.swap(i, j);
    }
    let mut picked = Vec::new();
    for record in available {
        picked.push(record.clone());
        exclude.insert(record.text_en.trim().to_lowercase());
        if picked.len() >= count {
            break;
        }
    }
    picked
}

pub fn draw_tag_for_sector(
    sector: &WheelSector,
    records: &[PromptRecord],
    rng: &mut Mulberry32,
    exclude: &mut HashSet<String>,
) -> Option<PromptRecord> {
    let pool = build_sector_pool(sector, records);
    draw_from_pool(&pool, 1, exclude, rng).into_iter().next()
}

/// 候选扇区下标：启用 + 词池非空 + 未锁定；`mode_empty` 时只要尚无结果的扇区。
pub fn pick_candidate_sectors(
    sectors: &[WheelSector],
    results: &BTreeMap<String, SectorResult>,
    records: &[PromptRecord],
    mode_empty: bool,
) -> Vec<usize> {
    let mut out = Vec::new();
    for (index, sector) in sectors.iter().enumerate() {
        if !sector.enabled {
            continue;
        }
        let existing = results.get(&sector.id);
        if existing.is_some_and(|r| r.locked) {
            continue;
        }
        if mode_empty && existing.is_some() {
            continue;
        }
        if build_sector_pool(sector, records).is_empty() {
            continue;
        }
        out.push(index);
    }
    out
}

/// 按扇区顺序取出已抽到的词条（应用 / 复制 / 历史的统一口径）。
pub fn collect_result_tags(
    results: &BTreeMap<String, SectorResult>,
    sectors: &[WheelSector],
) -> Vec<PromptRecord> {
    active_sectors(sectors)
        .iter()
        .filter_map(|sector| results.get(&sector.id).map(|r| r.tag.clone()))
        .collect()
}

pub fn join_result_tags(
    results: &BTreeMap<String, SectorResult>,
    sectors: &[WheelSector],
) -> String {
    collect_result_tags(results, sectors)
        .iter()
        .map(|r| r.text_en.trim())
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn normalize_angle(deg: f32) -> f32 {
    ((deg % 360.0) + 360.0) % 360.0
}

pub fn sector_center_angle(index: usize, count: usize) -> f32 {
    (index as f32 + 0.5) * (360.0 / count as f32)
}

pub fn polar_to_cartesian(cx: f32, cy: f32, r: f32, deg: f32) -> (f32, f32) {
    let rad = deg.to_radians();
    (cx + r * rad.sin(), cy - r * rad.cos())
}

/// 让 `winner_index` 扇区中心停在指针下所需的目标角度（严格大于 `current`）。
pub fn compute_target_rotation(
    current: f32,
    winner_index: usize,
    sector_count: usize,
    min_turns: i32,
    max_turns: i32,
    offset_ratio: f32,
    rng: &mut Mulberry32,
) -> f32 {
    if sector_count == 0 {
        return current;
    }
    let section = 360.0 / sector_count as f32;
    let center = sector_center_angle(winner_index, sector_count);
    let jitter = (rng.next_f64() as f32 * 2.0 - 1.0) * offset_ratio.abs().min(0.49) * section;
    let desired_mod = normalize_angle(-(center + jitter));
    let mut delta = desired_mod - normalize_angle(current);
    if delta < 0.0 {
        delta += 360.0;
    }
    let span = (max_turns - min_turns).max(0);
    let turns = min_turns + (rng.next_f64() * (span + 1) as f64).floor() as i32;
    current + delta + turns as f32 * 360.0
}

/// 逆运算：给定 rotation 返回指针指向的扇区下标（空盘返回 -1）。
pub fn resolve_winner_index(rotation: f32, sector_count: usize) -> i32 {
    if sector_count == 0 {
        return -1;
    }
    ((normalize_angle(-rotation) / (360.0 / sector_count as f32)).floor() as i32)
        % sector_count as i32
}

fn char_width(ch: char) -> usize {
    let code = ch as u32;
    if (0x2e80..=0x9fff).contains(&code)
        || (0xff00..=0xffef).contains(&code)
        || (0x3000..=0x303f).contains(&code)
    {
        2
    } else {
        1
    }
}

pub fn measure_label_width(text: &str) -> usize {
    text.trim().chars().map(char_width).sum()
}

/// 按显示宽度截断标签（省略号本身占 1 单位）。
pub fn truncate_label(text: &str, max_chars: usize) -> String {
    let source = text.trim();
    if source.is_empty() || max_chars <= 1 {
        return String::new();
    }
    if measure_label_width(source) <= max_chars {
        return source.to_owned();
    }
    let mut kept: Vec<char> = source.chars().collect();
    let mut width: usize = kept.iter().map(|c| char_width(*c)).sum();
    while !kept.is_empty() && width + 1 > max_chars {
        if let Some(ch) = kept.pop() {
            width -= char_width(ch);
        }
    }
    if kept.is_empty() {
        String::new()
    } else {
        let mut out: String = kept.into_iter().collect();
        out.push('…');
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WheelLabelLayout {
    pub x: f32,
    pub y: f32,
    pub rotate: f32,
    pub anchor_end: bool,
    pub font_size: f32,
    pub max_chars: usize,
}

/// 径向排布扇区标签；左半侧翻转 180° 以免文字倒置。
pub fn wheel_label_layout(
    index: usize,
    count: usize,
    r_inner: f32,
    r_outer: f32,
) -> WheelLabelLayout {
    let angle = sector_center_angle(index, count);
    let r_text = r_inner + (r_outer - r_inner) * 0.12;
    let (x, y) = polar_to_cartesian(WHEEL_CENTER, WHEEL_CENTER, r_text, angle);
    let flip = angle.to_radians().sin() < 0.0;
    let font_size = 13.0_f32.min((r_outer / 8.0 - count as f32 * 0.12).max(9.0));
    let max_chars = (((r_outer - r_text - 6.0) / (font_size * 0.62)).floor() as usize).max(2);
    WheelLabelLayout {
        x,
        y,
        rotate: if flip { angle + 90.0 } else { angle - 90.0 },
        anchor_end: flip,
        font_size,
        max_chars,
    }
}

/// 逗号分隔列表 → 字符串数组（半角 / 全角逗号都认）。
pub fn parse_list(text: &str) -> Vec<String> {
    text.split([',', '，'])
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// 追加提示词并去重（对齐 `appendPromptUpdater` 的 `dedupe: true`）。
pub fn append_prompt_dedup(current: &str, text: &str) -> String {
    let current = current.trim();
    let existing: HashSet<String> = current
        .split([',', '，'])
        .map(|part| part.trim().to_lowercase())
        .collect();
    let to_add: Vec<&str> = text
        .split([',', '，'])
        .map(|part| part.trim())
        .filter(|part| !part.is_empty() && !existing.contains(&part.to_lowercase()))
        .collect();
    if to_add.is_empty() {
        return current.to_owned();
    }
    let addition = to_add.join(", ");
    if current.is_empty() {
        addition
    } else {
        format!("{current}, {addition}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(text: &str, category: &str, scope: Option<&str>) -> PromptRecord {
        PromptRecord {
            text_en: text.to_owned(),
            text_zh: None,
            category: Some(category.to_owned()),
            scope: scope.map(str::to_owned),
        }
    }

    #[test]
    fn default_sectors_match_frontend() {
        let sectors = default_sectors();
        assert_eq!(sectors.len(), 10);
        assert_eq!(sectors[0].id, "character");
        assert_eq!(sectors[0].label, "角色");
        assert!(sectors[0].categories.contains(&"头发&发饰".to_owned()));
        assert!(sectors[0].categories.contains(&"人物与角色".to_owned()));
        assert!(sectors[0].categories.contains(&"发型与身体".to_owned()));
        assert!(sectors[1].categories.contains(&"服装与鞋袜".to_owned()));
        assert!(sectors[6].categories.contains(&"画风与画师".to_owned()));
        assert_eq!(sectors[9].id, "pose");
        assert!(sectors.iter().all(|s| s.enabled && !s.allow_r18));
    }

    #[test]
    fn candidate_filter_excludes_negative_r18_and_multi_tag() {
        assert!(is_candidate_record(&record("1girl", "人物", None), false));
        assert!(!is_candidate_record(
            &record("bad hands", "负面", Some("negative_default")),
            true
        ));
        assert!(!is_candidate_record(
            &record("nsfw", "人物", Some("r18")),
            false
        ));
        assert!(is_candidate_record(
            &record("nsfw", "人物", Some("r18")),
            true
        ));
        assert!(!is_candidate_record(&record("a, b", "人物", None), false));
        assert!(!is_candidate_record(&record("a，b", "人物", None), false));
        assert!(!is_candidate_record(&record("  ", "人物", None), false));
        assert!(!is_candidate_record(&record("x", "  ", None), false));
    }

    #[test]
    fn pool_puts_manual_first_dedupes_and_filters_by_category() {
        let mut sector = sector("character", "角色", &["人物", "hair"]);
        sector.extra_tags = vec![" 手动词 ".to_owned(), "1girl".to_owned(), "".to_owned()];
        let records = vec![
            record("1girl", "人物", None),
            record("long hair", "Hair", None),
            record("smile", "表情", None),
            record("nsfw tag", "人物", Some("r18")),
            record("bad", "人物", Some("negative_default")),
        ];
        let pool = build_sector_pool(&sector, &records);
        let texts: Vec<&str> = pool.iter().map(|r| r.text_en.as_str()).collect();
        assert_eq!(texts, vec!["手动词", "1girl", "long hair"]);
        assert_eq!(pool[0].category.as_deref(), Some("角色"));
    }

    #[test]
    fn draw_without_replacement_respects_exclude() {
        let pool = vec![
            record("a", "x", None),
            record("b", "x", None),
            record("c", "x", None),
        ];
        let mut rng = Mulberry32::new(7);
        let mut exclude = HashSet::new();
        let picked = draw_from_pool(&pool, 2, &mut exclude, &mut rng);
        assert_eq!(picked.len(), 2);
        assert_ne!(picked[0].text_en, picked[1].text_en);
        assert_eq!(exclude.len(), 2);
        let rest = draw_from_pool(&pool, 2, &mut exclude, &mut rng);
        assert_eq!(rest.len(), 1);
        assert!(draw_from_pool(&pool, 1, &mut exclude, &mut rng).is_empty());
    }

    #[test]
    fn pick_candidates_skips_disabled_locked_and_empty_pools() {
        let mut sectors = default_sectors();
        sectors[1].enabled = false;
        sectors[2].categories = vec!["不存在的分类".to_owned()];
        let records = vec![record("1girl", "人物", None), record("smile", "表情", None)];
        let mut results = BTreeMap::new();
        results.insert(
            "character".to_owned(),
            SectorResult {
                sector_id: "character".to_owned(),
                tag: record("1girl", "人物", None),
                locked: true,
                at: 1,
            },
        );
        let any = pick_candidate_sectors(&sectors, &results, &records, false);
        assert_eq!(any, vec![4]);
        let empty = pick_candidate_sectors(&sectors, &results, &records, true);
        assert_eq!(empty, vec![4]);
        results.get_mut("character").unwrap().locked = false;
        let any = pick_candidate_sectors(&sectors, &results, &records, false);
        assert_eq!(any, vec![0, 4]);
        let empty = pick_candidate_sectors(&sectors, &results, &records, true);
        assert_eq!(empty, vec![4]);
    }

    #[test]
    fn join_tags_follows_active_sector_order() {
        let sectors = default_sectors();
        let mut results = BTreeMap::new();
        results.insert(
            "expression".to_owned(),
            SectorResult {
                sector_id: "expression".to_owned(),
                tag: record("smile", "表情", None),
                locked: false,
                at: 2,
            },
        );
        results.insert(
            "character".to_owned(),
            SectorResult {
                sector_id: "character".to_owned(),
                tag: record("1girl", "人物", None),
                locked: false,
                at: 1,
            },
        );
        assert_eq!(join_result_tags(&results, &sectors), "1girl, smile");
        assert_eq!(collect_result_tags(&results, &sectors).len(), 2);
    }

    #[test]
    fn target_rotation_lands_on_winner() {
        let mut rng = Mulberry32::new(42);
        for count in [1usize, 2, 3, 5, 10, 14] {
            let mut rotation = 0.0_f32;
            for winner in 0..count {
                let target = compute_target_rotation(rotation, winner, count, 3, 6, 0.3, &mut rng);
                assert!(target > rotation);
                assert_eq!(resolve_winner_index(target, count), winner as i32);
                rotation = target;
            }
        }
        assert_eq!(resolve_winner_index(0.0, 0), -1);
    }

    #[test]
    fn label_truncation_counts_cjk_as_two_units() {
        assert_eq!(measure_label_width("角色"), 4);
        assert_eq!(measure_label_width("pose"), 4);
        assert_eq!(truncate_label("角色", 4), "角色");
        assert_eq!(truncate_label("角色扮演", 4), "角…");
        assert_eq!(truncate_label("abcdef", 4), "abc…");
        assert_eq!(truncate_label("abc", 1), "");
        let layout = wheel_label_layout(0, 10, WHEEL_HUB_R, WHEEL_OUTER_R);
        assert!(!layout.anchor_end);
        assert!(layout.font_size >= 9.0);
        let left = wheel_label_layout(5, 10, WHEEL_HUB_R, WHEEL_OUTER_R);
        assert!(left.anchor_end);
    }

    #[test]
    fn append_prompt_dedupes_case_insensitively() {
        assert_eq!(append_prompt_dedup("", "1girl, smile"), "1girl, smile");
        assert_eq!(
            append_prompt_dedup("1girl, Smile", "smile, long hair"),
            "1girl, Smile, long hair"
        );
        assert_eq!(append_prompt_dedup("1girl", "1GIRL"), "1girl");
        assert_eq!(parse_list("人物, face，hair"), vec!["人物", "face", "hair"]);
    }
}
