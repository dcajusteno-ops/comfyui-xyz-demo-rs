//! 造型台结果 → 公共工作台（拼接台）分区（`lib/wardrobe/workbench.ts` 的移植）。
//!
//! 造型台会做颜色合成、互斥消解与 repair 修正，结果里的词未必还在选项表里，
//! 所以主路径是**按抽取状态分桶**：`draw()` 的 state 里每个字段都有明确槽位
//! （`FIELD_SLOT`），`collect()` 就是把这些值按槽位序拼起来的，分桶结果与最终
//! 文本同源，不会错位。只有 state 覆盖不到的词（repair 新增、手写补充）才落到
//! `bucket_of_unknown()` 兜底：画质词 → quality，性别词 → character，其余 → extra。

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::anima_library::{
    is_gender_tag, merge_composer_slots, normalize_token_key, AnimaComposerValues, ComposerSlot,
};

/// 造型台字段 → 输出槽位（`slots.ts` 的 `FIELD_SLOT`）。
pub const FIELD_SLOT: &[(&str, &str)] = &[
    ("count", "count"),
    ("role", "character"),
    ("hair_len", "appearance"),
    ("hair_color", "appearance"),
    ("hair_curl", "appearance"),
    ("hair_tie", "appearance"),
    ("hair_bangs", "appearance"),
    ("hair_fx", "appearance"),
    ("hair_acc", "appearance"),
    ("face_shape", "appearance"),
    ("eyes_color", "appearance"),
    ("temperament", "appearance"),
    ("emotion", "expression"),
    ("eye_gaze", "expression"),
    ("mouth", "expression"),
    ("figure", "appearance"),
    ("skin", "appearance"),
    ("leg", "appearance"),
    ("skin_detail", "detail"),
    ("makeup", "detail"),
    ("nails", "detail"),
    ("outfit", "clothing"),
    ("cloth_mat", "clothing"),
    ("cloth_state_sfw", "clothing"),
    ("socks", "clothing"),
    ("shoes", "clothing"),
    ("accessory", "clothing"),
    ("cloth_color", "clothing"),
    ("sock_color", "clothing"),
    ("top", "clothing"),
    ("bottom", "clothing"),
    ("pose_base", "pose"),
    ("arms_hands", "pose"),
    ("action", "pose"),
    ("pose_risque", "pose"),
    ("shot_size", "camera"),
    ("viewpoint", "camera"),
    ("dof", "camera"),
    ("device", "camera"),
    ("place", "scene"),
    ("prop", "scene"),
    ("weather", "scene"),
    ("comp", "camera"),
    ("texture_fx", "detail"),
    ("light_fx", "lighting"),
    ("n_state", "clothing"),
    ("n_exposure", "clothing"),
    ("n_body", "clothing"),
    ("n_fabric", "clothing"),
    ("n_shoes_keep", "clothing"),
    ("n_act", "pose"),
    ("n_pos", "pose"),
    ("n_orgasm", "pose"),
    ("n_cum", "pose"),
    ("n_fluid", "pose"),
    ("n_theme", "detail"),
    ("n_canon", "free"),
    ("n_extra", "free"),
    ("nl", "free"),
];

/// 内部字段（`_` 前缀）之外，collect 还要跳过的主键。
pub const NO_EMIT_FIELDS: &[&str] = &["n_canon"];

pub fn field_slot(key: &str) -> Option<&'static str> {
    FIELD_SLOT
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, slot)| *slot)
}

/// 造型台槽位 → 工作台分区。画师段造型台没有，永远由工作台自己补。
pub fn slot_to_composer(slot: &str) -> Option<ComposerSlot> {
    match slot {
        "count" | "character" | "appearance" => Some(ComposerSlot::Character),
        "clothing" => Some(ComposerSlot::Clothing),
        "pose" | "expression" | "camera" => Some(ComposerSlot::Pose),
        "scene" => Some(ComposerSlot::Background),
        "lighting" | "detail" | "free" => Some(ComposerSlot::Extra),
        _ => None,
    }
}

/// 画质/评分词：造型台的「加画质前缀」会把这些词写在最前面，归 quality 分区。
pub const QUALITY_WORDS: &[&str] = &[
    "masterpiece",
    "best quality",
    "amazing quality",
    "very aesthetic",
    "high quality",
    "normal quality",
    "good quality",
    "worst quality",
    "highres",
    "absurdres",
    "newest",
    "anime coloring",
];

/// 去掉权重括号与多余空白，只用于判断「这是不是画质词」。
pub fn bare_token(token: &str) -> String {
    let cleaned: String = token
        .chars()
        .map(|c| {
            if matches!(c, '(' | ')' | '[' | ']' | ':') {
                ' '
            } else {
                c
            }
        })
        .collect();
    normalize_token_key(&cleaned)
}

pub fn bucket_of_unknown(token: &str) -> ComposerSlot {
    let raw = token.trim();
    if raw.starts_with('@') {
        return ComposerSlot::Artist;
    }
    let bare = bare_token(raw);
    if bare.is_empty() {
        return ComposerSlot::Extra;
    }
    if QUALITY_WORDS.contains(&bare.as_str()) {
        return ComposerSlot::Quality;
    }
    if is_gender_tag(&bare) {
        return ComposerSlot::Character;
    }
    ComposerSlot::Extra
}

/// 造型台结果拆出的分区桶（`WardrobeWorkbenchSplit`）。
///
/// 字段是 `Option<Vec<String>>`：`None` = 该分区没有内容（序列化时省略），
/// `Some(vec![])` = 存档里显式写了空数组（与 `Object.keys(slots).length` 语义对齐）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WorkbenchSplit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clothing: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<Vec<String>>,
}

impl WorkbenchSplit {
    pub fn slot(&self, slot: ComposerSlot) -> Option<&Vec<String>> {
        match slot {
            ComposerSlot::Quality => self.quality.as_ref(),
            ComposerSlot::Artist => self.artist.as_ref(),
            ComposerSlot::Character => self.character.as_ref(),
            ComposerSlot::Clothing => self.clothing.as_ref(),
            ComposerSlot::Background => self.background.as_ref(),
            ComposerSlot::Pose => self.pose.as_ref(),
            ComposerSlot::Extra => self.extra.as_ref(),
        }
    }

    pub fn slot_mut(&mut self, slot: ComposerSlot) -> &mut Option<Vec<String>> {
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

    /// 与 `Object.keys(slots).length === 0` 对齐：只看有没有分区键，不看数组是否为空。
    pub fn is_empty(&self) -> bool {
        ComposerSlot::ORDER
            .iter()
            .all(|slot| self.slot(*slot).is_none())
    }

    pub fn push(&mut self, slot: ComposerSlot, token: String) {
        self.slot_mut(slot).get_or_insert_with(Vec::new).push(token);
    }

    /// 解析存档里的 `lastResult.slots`。不是对象时返回 `None`。
    pub fn from_json(value: &Value) -> Option<Self> {
        let object = value.as_object()?;
        let mut split = Self::default();
        for slot in ComposerSlot::ORDER {
            let Some(raw) = object.get(slot.as_str()) else {
                continue;
            };
            let Some(items) = raw.as_array() else {
                continue;
            };
            let tokens: Vec<String> = items
                .iter()
                .filter_map(|item| match item {
                    Value::String(text) => Some(text.clone()),
                    Value::Null => None,
                    other => Some(other.to_string()),
                })
                .collect();
            *split.slot_mut(slot) = Some(tokens);
        }
        Some(split)
    }
}

/// 拆分造型台的抽取结果。
///
/// `state` 按 `draw()` 写入顺序传入（`(字段, 值)` 列表）；`tags` 是已 repair 的
/// 最终正文，state 里的词若被互斥 / 裁剪 / 角色触发词剥离丢掉了，就不能进桶。
pub fn split_wardrobe_to_workbench(state: &[(String, String)], tags: &[String]) -> WorkbenchSplit {
    let mut out = WorkbenchSplit::default();
    let mut covered: HashSet<String> = HashSet::new();
    let tag_set: HashSet<String> = tags
        .iter()
        .map(|tag| normalize_token_key(tag))
        .filter(|key| !key.is_empty())
        .collect();

    let push = |out: &mut WorkbenchSplit,
                covered: &mut HashSet<String>,
                slot: ComposerSlot,
                token: &str,
                trusted: bool| {
        let text = token.trim();
        if text.is_empty() {
            return;
        }
        let key = normalize_token_key(text);
        if key.is_empty() {
            return;
        }
        if !trusted && !tag_set.is_empty() && !tag_set.contains(&key) {
            return;
        }
        if !covered.insert(key) {
            return;
        }
        out.push(slot, text.to_owned());
    };

    for (key, value) in state {
        if key.starts_with('_') || NO_EMIT_FIELDS.contains(&key.as_str()) {
            continue;
        }
        let Some(wardrobe_slot) = field_slot(key) else {
            continue;
        };
        let Some(slot) = slot_to_composer(wardrobe_slot) else {
            continue;
        };
        for raw in value.split(',') {
            push(&mut out, &mut covered, slot, raw, false);
        }
    }

    // state 没覆盖到的词（repair 修正 / 额外正文）：兜底分桶，保证一个都不丢
    for raw in tags {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        let key = normalize_token_key(token);
        if key.is_empty() || covered.contains(&key) {
            continue;
        }
        push(
            &mut out,
            &mut covered,
            bucket_of_unknown(token),
            token,
            true,
        );
    }

    out
}

/// 造型台内容并进工作台时**整体替换**的分区；`extra` 追加，`artist` 永远保留。
pub const WORKBENCH_REPLACE_SLOTS: [ComposerSlot; 5] = [
    ComposerSlot::Quality,
    ComposerSlot::Character,
    ComposerSlot::Clothing,
    ComposerSlot::Background,
    ComposerSlot::Pose,
];

/// 把造型台拆好的分区桶并进拼接台 values。
///
/// 内容五区（含画质）replace —— 新一轮抽取应当整体换掉旧内容；
/// `extra` 追加 —— 手写补充是累加语义；画师与其它未涉及的分区原样保留。
pub fn apply_wardrobe_split_to_values(
    values: &AnimaComposerValues,
    split: &WorkbenchSplit,
) -> AnimaComposerValues {
    let mut replace_part: Vec<(ComposerSlot, Vec<String>)> = Vec::new();
    let mut append_part: Vec<(ComposerSlot, Vec<String>)> = Vec::new();
    for slot in ComposerSlot::ORDER {
        let Some(tokens) = split.slot(slot) else {
            continue;
        };
        if tokens.is_empty() {
            continue;
        }
        if WORKBENCH_REPLACE_SLOTS.contains(&slot) {
            replace_part.push((slot, tokens.clone()));
        } else {
            append_part.push((slot, tokens.clone()));
        }
    }
    let next = merge_composer_slots(values, &replace_part, true);
    merge_composer_slots(&next, &append_part, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn values(pairs: &[(ComposerSlot, &str)]) -> AnimaComposerValues {
        let mut out = AnimaComposerValues::default();
        for (slot, value) in pairs {
            out.set(*slot, (*value).to_owned());
        }
        out
    }

    #[test]
    fn field_slot_table_matches_source() {
        assert_eq!(field_slot("count"), Some("count"));
        assert_eq!(field_slot("role"), Some("character"));
        assert_eq!(field_slot("n_theme"), Some("detail"));
        assert_eq!(field_slot("n_canon"), Some("free"));
        assert_eq!(field_slot("nl"), Some("free"));
        assert_eq!(field_slot("unknown"), None);
        assert_eq!(FIELD_SLOT.len(), 59);
        assert_eq!(NO_EMIT_FIELDS, &["n_canon"]);
    }

    #[test]
    fn slot_to_composer_maps_all_slots() {
        assert_eq!(slot_to_composer("count"), Some(ComposerSlot::Character));
        assert_eq!(slot_to_composer("character"), Some(ComposerSlot::Character));
        assert_eq!(
            slot_to_composer("appearance"),
            Some(ComposerSlot::Character)
        );
        assert_eq!(slot_to_composer("clothing"), Some(ComposerSlot::Clothing));
        assert_eq!(slot_to_composer("pose"), Some(ComposerSlot::Pose));
        assert_eq!(slot_to_composer("expression"), Some(ComposerSlot::Pose));
        assert_eq!(slot_to_composer("camera"), Some(ComposerSlot::Pose));
        assert_eq!(slot_to_composer("scene"), Some(ComposerSlot::Background));
        assert_eq!(slot_to_composer("lighting"), Some(ComposerSlot::Extra));
        assert_eq!(slot_to_composer("detail"), Some(ComposerSlot::Extra));
        assert_eq!(slot_to_composer("free"), Some(ComposerSlot::Extra));
        assert_eq!(slot_to_composer("bogus"), None);
    }

    #[test]
    fn bucket_of_unknown_matches_source_rules() {
        assert_eq!(bucket_of_unknown("@dairi"), ComposerSlot::Artist);
        assert_eq!(bucket_of_unknown("  @wlop "), ComposerSlot::Artist);
        assert_eq!(bucket_of_unknown("masterpiece"), ComposerSlot::Quality);
        assert_eq!(bucket_of_unknown("best_quality"), ComposerSlot::Quality);
        assert_eq!(bucket_of_unknown("(highres)"), ComposerSlot::Quality);
        assert_eq!(bucket_of_unknown("1girl"), ComposerSlot::Character);
        assert_eq!(bucket_of_unknown("1boy"), ComposerSlot::Character);
        assert_eq!(bucket_of_unknown("depth of field"), ComposerSlot::Extra);
        assert_eq!(bucket_of_unknown("   "), ComposerSlot::Extra);
        assert_eq!(bucket_of_unknown("()"), ComposerSlot::Extra);
    }

    #[test]
    fn split_uses_state_slots_and_falls_back_to_tags() {
        let state = vec![
            ("count".to_owned(), "1girl, solo".to_owned()),
            ("role".to_owned(), "hatsune miku, vocaloid".to_owned()),
            ("outfit".to_owned(), "dress".to_owned()),
            ("place".to_owned(), "beach".to_owned()),
            ("pose_base".to_owned(), "standing".to_owned()),
            ("light_fx".to_owned(), "sunset".to_owned()),
            ("n_canon".to_owned(), "abbey".to_owned()),
            ("_preset_fields".to_owned(), "ignored".to_owned()),
            ("unknown_field".to_owned(), "ignored".to_owned()),
        ];
        let tags: Vec<String> = [
            "1girl",
            "solo",
            "hatsune miku",
            "dress",
            "beach",
            "standing",
            "sunset",
            "masterpiece",
            "@dairi",
            "depth of field",
        ]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
        let split = split_wardrobe_to_workbench(&state, &tags);
        assert_eq!(
            split.character,
            Some(vec![
                "1girl".to_owned(),
                "solo".to_owned(),
                "hatsune miku".to_owned()
            ])
        );
        assert_eq!(split.clothing, Some(vec!["dress".to_owned()]));
        assert_eq!(split.background, Some(vec!["beach".to_owned()]));
        assert_eq!(split.pose, Some(vec!["standing".to_owned()]));
        assert_eq!(
            split.extra,
            Some(vec!["sunset".to_owned(), "depth of field".to_owned()])
        );
        assert_eq!(split.quality, Some(vec!["masterpiece".to_owned()]));
        assert_eq!(split.artist, Some(vec!["@dairi".to_owned()]));
        // role 里的 vocaloid 不在 tags 里 → 被丢弃
        assert!(!split
            .character
            .as_ref()
            .unwrap()
            .contains(&"vocaloid".to_owned()));
    }

    #[test]
    fn split_dedupes_across_state_and_tags() {
        let state = vec![
            ("count".to_owned(), "1girl".to_owned()),
            ("hair_color".to_owned(), "blue hair".to_owned()),
        ];
        let tags: Vec<String> = ["1girl", "blue_hair", "blue hair", "smile"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let split = split_wardrobe_to_workbench(&state, &tags);
        assert_eq!(
            split.character,
            Some(vec!["1girl".to_owned(), "blue hair".to_owned()])
        );
        assert_eq!(split.extra, Some(vec!["smile".to_owned()]));
        assert_eq!(split.quality, None);
    }

    #[test]
    fn split_drops_state_tokens_missing_from_tags() {
        let state = vec![("role".to_owned(), "nitta minami, idolmaster".to_owned())];
        let tags: Vec<String> = ["nitta minami"].iter().map(|s| (*s).to_owned()).collect();
        let split = split_wardrobe_to_workbench(&state, &tags);
        assert_eq!(split.character, Some(vec!["nitta minami".to_owned()]));
    }

    #[test]
    fn apply_replaces_content_slots_and_appends_extra() {
        let current = values(&[
            (ComposerSlot::Quality, "old quality"),
            (ComposerSlot::Artist, "@keep"),
            (ComposerSlot::Character, "old char"),
            (ComposerSlot::Clothing, "old outfit"),
            (ComposerSlot::Background, "old place"),
            (ComposerSlot::Pose, "old pose"),
            (ComposerSlot::Extra, "hand note"),
        ]);
        let split = WorkbenchSplit {
            quality: Some(vec!["masterpiece".to_owned()]),
            character: Some(vec!["1girl".to_owned(), "solo".to_owned()]),
            clothing: Some(vec!["dress".to_owned()]),
            background: Some(vec!["beach".to_owned()]),
            pose: Some(vec!["standing".to_owned()]),
            extra: Some(vec!["sunset".to_owned()]),
            artist: None,
        };
        let next = apply_wardrobe_split_to_values(&current, &split);
        assert_eq!(next.quality, "masterpiece");
        assert_eq!(next.artist, "@keep");
        assert_eq!(next.character, "1girl, solo");
        assert_eq!(next.clothing, "dress");
        assert_eq!(next.background, "beach");
        assert_eq!(next.pose, "standing");
        assert_eq!(next.extra, "hand note, sunset");
    }

    #[test]
    fn apply_keeps_untouched_slots_and_appends_artist() {
        let current = values(&[
            (ComposerSlot::Quality, "masterpiece"),
            (ComposerSlot::Artist, "@keep"),
            (ComposerSlot::Extra, "depth of field"),
        ]);
        let split = WorkbenchSplit {
            artist: Some(vec!["@new".to_owned()]),
            extra: Some(vec!["depth of field".to_owned(), "sunset".to_owned()]),
            ..WorkbenchSplit::default()
        };
        let next = apply_wardrobe_split_to_values(&current, &split);
        assert_eq!(next.quality, "masterpiece");
        assert_eq!(next.artist, "@keep, @new");
        assert_eq!(next.extra, "depth of field, sunset");
        assert_eq!(next.character, "");
    }

    #[test]
    fn split_json_round_trip_and_empty_semantics() {
        let split = WorkbenchSplit {
            quality: Some(vec!["masterpiece".to_owned()]),
            character: Some(vec!["1girl".to_owned()]),
            ..WorkbenchSplit::default()
        };
        let value = serde_json::to_value(&split).unwrap();
        assert_eq!(
            value,
            json!({"quality": ["masterpiece"], "character": ["1girl"]})
        );
        let parsed = WorkbenchSplit::from_json(&value).unwrap();
        assert_eq!(parsed, split);
        assert!(!parsed.is_empty());

        assert!(WorkbenchSplit::from_json(&json!("nope")).is_none());
        assert!(WorkbenchSplit::from_json(&json!({})).unwrap().is_empty());
        let empty_array = WorkbenchSplit::from_json(&json!({"character": []})).unwrap();
        assert!(!empty_array.is_empty());
        assert_eq!(empty_array.character, Some(vec![]));
        // 未知键被忽略
        let unknown = WorkbenchSplit::from_json(&json!({"bogus": ["x"]})).unwrap();
        assert!(unknown.is_empty());
    }
}
