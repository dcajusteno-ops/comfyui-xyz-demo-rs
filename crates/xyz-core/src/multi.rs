//! 多人工作流领域模型（S2.5，对齐 `types.ts` 的 `MultiGenerationParams`/`MultiCharacter`、
//! `lib/multiCharacters.ts`、`lib/multiCanvas.ts`、`data/multiTemplate.ts`）。
//!
//! 参数 JSON 与前端 `comfyui_multi_params` 完全一致（camelCase），可交替读写。

use serde::{Deserialize, Serialize};

use crate::workflow::BaseGenerationParams;

pub const MIN_MASK_SIZE: f64 = 0.02;
pub const PALETTE: [&str; 6] = [
    "#e17055", "#74b9ff", "#d17e47", "#45b7d1", "#96ceb4", "#a29bfe",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiCharacterMask {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub character_id: String,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default)]
    pub feather: f64,
    #[serde(default = "default_blend_mode", rename = "blend_mode")]
    pub blend_mode: String,
    #[serde(default)]
    pub z_index: f64,
}

fn default_blend_mode() -> String {
    "normal".to_owned()
}

impl Default for MultiCharacterMask {
    fn default() -> Self {
        Self {
            id: String::new(),
            character_id: String::new(),
            x: 0.0,
            y: 0.125,
            width: 0.46875,
            height: 0.6875,
            feather: 0.0,
            blend_mode: default_blend_mode(),
            z_index: 0.0,
        }
    }
}

pub const DEFAULT_MULTI_LAYOUT_PRESETS_JSON: &str =
    include_str!("../../../data/multi_layout_presets.json");

pub const LAYER_KIND_BACKGROUND: &str = "background";
pub const LAYER_KIND_CHARACTER: &str = "character";
pub const LAYER_KIND_OBJECT: &str = "object";
pub const REGION_AREA_DEFAULT: &str = "default";
pub const REGION_AREA_MASK_BOUNDS: &str = "mask bounds";

fn default_layer_kind() -> String {
    LAYER_KIND_CHARACTER.to_owned()
}

fn default_region_area_mode() -> String {
    REGION_AREA_DEFAULT.to_owned()
}

fn default_global_phase_end() -> f64 {
    0.12
}

fn default_global_tail_strength() -> f64 {
    0.25
}

pub const FUSION_MODE_FAST_MASK: &str = "fast_mask";
pub const FUSION_MODE_COUPLE: &str = "couple";
pub const FUSION_MODE_DIRECT: &str = "direct";

fn default_region_stage_end() -> f64 {
    0.50
}

fn default_region_global_strength() -> f64 {
    0.50
}

pub fn normalize_fusion_mode(raw: &str) -> &'static str {
    match raw.trim() {
        FUSION_MODE_COUPLE => FUSION_MODE_COUPLE,
        FUSION_MODE_DIRECT => FUSION_MODE_DIRECT,
        _ => FUSION_MODE_FAST_MASK,
    }
}

pub fn normalize_layer_kind(raw: &str) -> &'static str {
    match raw.trim() {
        LAYER_KIND_BACKGROUND => LAYER_KIND_BACKGROUND,
        LAYER_KIND_OBJECT => LAYER_KIND_OBJECT,
        _ => LAYER_KIND_CHARACTER,
    }
}

pub fn normalize_region_area_mode(raw: &str) -> &'static str {
    match raw.trim() {
        "mask_bounds" | REGION_AREA_MASK_BOUNDS => REGION_AREA_MASK_BOUNDS,
        _ => REGION_AREA_DEFAULT,
    }
}

pub fn layer_kind_label(kind: &str) -> &'static str {
    match normalize_layer_kind(kind) {
        LAYER_KIND_BACKGROUND => "背景",
        LAYER_KIND_OBJECT => "道具",
        _ => "角色",
    }
}

pub fn layer_kind_order(kind: &str) -> u8 {
    match normalize_layer_kind(kind) {
        LAYER_KIND_BACKGROUND => 0,
        LAYER_KIND_CHARACTER => 1,
        LAYER_KIND_OBJECT => 2,
        _ => 1,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiCharacter {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_layer_kind")]
    pub kind: String,
    #[serde(default)]
    pub prompt: String,
    #[serde(default = "default_weight")]
    pub weight: f64,
    #[serde(default)]
    pub color: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub position: f64,
    #[serde(default)]
    pub mask: MultiCharacterMask,
    #[serde(default = "default_syntax_type", rename = "syntax_type")]
    pub syntax_type: String,
    #[serde(default = "default_true", rename = "use_mask_syntax")]
    pub use_mask_syntax: bool,
    #[serde(default, rename = "use_fill")]
    pub use_fill: bool,
    #[serde(default)]
    pub feather: f64,
}

fn default_weight() -> f64 {
    1.0
}

fn default_true() -> bool {
    true
}

fn default_syntax_type() -> String {
    "COUPLE".to_owned()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiGenerationParams {
    #[serde(flatten)]
    pub base: BaseGenerationParams,
    /// 画风 / LoRA 触发词前缀（独立保存，切换构图模板时不会被覆盖，自动拼在全局提示词最前）。
    #[serde(default)]
    pub style_prefix: String,
    #[serde(default)]
    pub global_prompt: String,
    #[serde(default = "default_syntax_mode")]
    pub syntax_mode: String,
    #[serde(default = "default_fusion_mode")]
    pub fusion_mode: String,
    #[serde(default)]
    pub use_fill: bool,
    #[serde(default = "default_region_area_mode")]
    pub region_area_mode: String,
    /// 前段全局构图协同占比（0.0–0.5）：0.0 表示全程分区；0.10–0.20 先统一姿势/互动再锁角色特征。
    #[serde(default = "default_global_phase_end")]
    pub global_phase_end: f64,
    /// 后段分区阶段保留的全局背景权重（0.0–1.0）：压低到 0.2–0.3 可防止全局/背景压过角色框。
    #[serde(default = "default_global_tail_strength")]
    pub global_tail_strength: f64,
    /// `fast_mask` 模式下分区锁位阶段占比（0.15–0.80）：越高越防串色，越低越自然融图。
    #[serde(default = "default_region_stage_end")]
    pub region_stage_end: f64,
    /// `fast_mask` 模式下分区阶段内全局提示词的叠加权重（0.0–1.0）：避免 1.0+1.0+1.0 三重叠加冲淡画风与对比度。
    #[serde(default = "default_region_global_strength")]
    pub region_global_strength: f64,
    #[serde(default = "default_canvas_size")]
    pub canvas_width: i64,
    #[serde(default = "default_canvas_size")]
    pub canvas_height: i64,
    #[serde(default)]
    pub characters: Vec<MultiCharacter>,
}

fn default_syntax_mode() -> String {
    "attention_couple".to_owned()
}

fn default_fusion_mode() -> String {
    FUSION_MODE_FAST_MASK.to_owned()
}

fn default_canvas_size() -> i64 {
    1024
}

impl Default for MultiGenerationParams {
    fn default() -> Self {
        default_multi_params()
    }
}

pub fn default_multi_params() -> MultiGenerationParams {
    let base = BaseGenerationParams {
        width: 1024,
        height: 1536,
        steps: 25,
        cfg: 5.0,
        scheduler: "karras".to_owned(),
        filename_prefix: "多人/%date:yyyy-MM-dd%/ComfyUI".to_owned(),
        ..BaseGenerationParams::default()
    };
    MultiGenerationParams {
        base,
        style_prefix: String::new(),
        global_prompt: String::new(),
        syntax_mode: default_syntax_mode(),
        fusion_mode: default_fusion_mode(),
        use_fill: false,
        region_area_mode: default_region_area_mode(),
        global_phase_end: default_global_phase_end(),
        global_tail_strength: default_global_tail_strength(),
        region_stage_end: default_region_stage_end(),
        region_global_strength: default_region_global_strength(),
        canvas_width: 1024,
        canvas_height: 1024,
        characters: template_characters(),
    }
}

struct TemplateEntry {
    id: &'static str,
    name: &'static str,
    color: &'static str,
    enabled: bool,
    position: usize,
    mask_id: &'static str,
    x: f64,
    z_index: f64,
    feather: f64,
}

const TEMPLATE: [TemplateEntry; 8] = [
    TemplateEntry {
        id: "character_1774369729665_15b7clafb",
        name: "本体",
        color: "#e17055",
        enabled: false,
        position: 0,
        mask_id: "mask_1774369729665_hhxxmlkl2",
        x: 0.0,
        z_index: 0.0,
        feather: 5.0,
    },
    TemplateEntry {
        id: "character_1774369753359_6uzqhuqz5",
        name: "椎名真昼",
        color: "#74b9ff",
        enabled: false,
        position: 1,
        mask_id: "mask_1774369753359_ls6sft588",
        x: 0.53125,
        z_index: 1.0,
        feather: 0.0,
    },
    TemplateEntry {
        id: "character_1775732276059_z9ba00czq",
        name: "林翩翩",
        color: "#d17e47",
        enabled: true,
        position: 2,
        mask_id: "mask_1775732276059_1ato5ph1k",
        x: 0.0,
        z_index: 2.0,
        feather: 0.0,
    },
    TemplateEntry {
        id: "character_1775308828234_szbq6ijz1",
        name: "男1",
        color: "#45b7d1",
        enabled: false,
        position: 3,
        mask_id: "mask_1775308828234_3xopifi9a",
        x: 0.53125,
        z_index: 2.0,
        feather: 0.0,
    },
    TemplateEntry {
        id: "character_1775311925164_xw21lnhv9",
        name: "男2",
        color: "#45b7d1",
        enabled: false,
        position: 4,
        mask_id: "mask_1775311925164_1qpp2utaz",
        x: 0.53125,
        z_index: 2.0,
        feather: 0.0,
    },
    TemplateEntry {
        id: "character_1775973816467_g3v9lhvov",
        name: "达妮娅",
        color: "#45b7d1",
        enabled: true,
        position: 5,
        mask_id: "mask_1775973816467_1jnjhiask",
        x: 0.53125,
        z_index: 1.0,
        feather: 0.0,
    },
    TemplateEntry {
        id: "character_1776425058117_zy3qu5fpd",
        name: "古月娜",
        color: "#365610",
        enabled: false,
        position: 6,
        mask_id: "mask_1776425058117_5ryxqlsnj",
        x: 0.0,
        z_index: 0.0,
        feather: 0.0,
    },
    TemplateEntry {
        id: "character_1776425068498_schc3b7fn",
        name: "白秀秀",
        color: "#96ceb4",
        enabled: false,
        position: 7,
        mask_id: "mask_1776425068498_dsvamx3ia",
        x: 0.53125,
        z_index: 2.0,
        feather: 0.0,
    },
];

/// 对齐 `data/multiTemplate.ts` 的 `originalMultiCharacterConfig.characters`（8 个模板角色）。
pub fn template_characters() -> Vec<MultiCharacter> {
    TEMPLATE
        .iter()
        .map(|entry| MultiCharacter {
            id: entry.id.to_owned(),
            name: entry.name.to_owned(),
            kind: default_layer_kind(),
            prompt: String::new(),
            weight: 1.0,
            color: entry.color.to_owned(),
            enabled: entry.enabled,
            position: entry.position as f64,
            mask: MultiCharacterMask {
                id: entry.mask_id.to_owned(),
                character_id: entry.id.to_owned(),
                x: entry.x,
                y: 0.125,
                width: 0.46875,
                height: 0.6875,
                feather: 0.0,
                blend_mode: "normal".to_owned(),
                z_index: entry.z_index,
            },
            syntax_type: "COUPLE".to_owned(),
            use_mask_syntax: true,
            use_fill: false,
            feather: entry.feather,
        })
        .collect()
}

fn now_millis() -> i64 {
    (time::OffsetDateTime::now_utc().unix_timestamp_nanos() / 1_000_000) as i64
}

fn unique_suffix() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = time::OffsetDateTime::now_utc().unix_timestamp_nanos() as u64;
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let mixed = nanos ^ count.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    format!("{:08x}", (mixed & 0xFFFF_FFFF) as u32)
}

pub fn palette_color(index: usize) -> &'static str {
    PALETTE[index % PALETTE.len()]
}

fn default_character(position: usize) -> MultiCharacter {
    let id = format!("character_{}_{}", now_millis(), unique_suffix());
    let mask_id = format!("mask_{}_{}", now_millis(), unique_suffix());
    MultiCharacter {
        id: id.clone(),
        name: format!("角色 {}", position + 1),
        kind: default_layer_kind(),
        prompt: String::new(),
        weight: 1.0,
        color: palette_color(position).to_owned(),
        enabled: true,
        position: position as f64,
        mask: MultiCharacterMask {
            id: mask_id,
            character_id: id,
            x: if position.is_multiple_of(2) {
                0.0
            } else {
                0.53125
            },
            y: 0.125,
            width: 0.46875,
            height: 0.6875,
            feather: 0.0,
            blend_mode: "normal".to_owned(),
            z_index: position as f64,
        },
        syntax_type: "COUPLE".to_owned(),
        use_mask_syntax: true,
        use_fill: false,
        feather: 0.0,
    }
}

pub fn create_character(position: usize, source: Option<&MultiCharacter>) -> MultiCharacter {
    let id = format!("character_{}_{}", now_millis(), unique_suffix());
    let mask_id = format!("mask_{}_{}", now_millis(), unique_suffix());
    let mut character = source
        .cloned()
        .unwrap_or_else(|| default_character(position));
    character.id = id.clone();
    character.name = match source {
        Some(src) => format!("{} 副本", src.name),
        None => format!("角色 {}", position + 1),
    };
    character.position = position as f64;
    character.color = match source {
        Some(src) => src.color.clone(),
        None => palette_color(position).to_owned(),
    };
    character.enabled = source.map(|src| src.enabled).unwrap_or(true);
    character.mask.id = mask_id;
    character.mask.character_id = id;
    character.mask.z_index = position as f64;
    character
}

pub fn normalize_characters(characters: Vec<MultiCharacter>) -> Vec<MultiCharacter> {
    characters
        .into_iter()
        .enumerate()
        .map(|(index, mut character)| {
            character.position = index as f64;
            character.mask.z_index = index as f64;
            character
        })
        .collect()
}

pub fn add_character(characters: &[MultiCharacter]) -> Vec<MultiCharacter> {
    add_layer(characters, LAYER_KIND_CHARACTER)
}

pub fn add_layer(characters: &[MultiCharacter], kind: &str) -> Vec<MultiCharacter> {
    let kind = normalize_layer_kind(kind);
    let mut next = characters.to_vec();
    let mut item = create_character(characters.len(), None);
    item.kind = kind.to_owned();
    match kind {
        LAYER_KIND_BACKGROUND => {
            item.name = "背景".to_owned();
            item.color = "#64748b".to_owned();
            item.feather = 0.0;
            item.mask.x = 0.0;
            item.mask.y = 0.0;
            item.mask.width = 1.0;
            item.mask.height = 1.0;
        }
        LAYER_KIND_OBJECT => {
            let count = characters
                .iter()
                .filter(|c| normalize_layer_kind(&c.kind) == LAYER_KIND_OBJECT)
                .count();
            item.name = format!("道具 {}", count + 1);
            item.color = "#f59e0b".to_owned();
            item.feather = 20.0;
            item.mask.x = 0.30;
            item.mask.y = 0.56;
            item.mask.width = 0.40;
            item.mask.height = 0.36;
        }
        _ => {
            let count = characters
                .iter()
                .filter(|c| normalize_layer_kind(&c.kind) == LAYER_KIND_CHARACTER)
                .count();
            item.name = format!("角色 {}", count + 1);
            item.feather = 20.0;
        }
    }
    next.push(item);
    normalize_characters(next)
}

pub fn set_full_canvas(mask: &mut MultiCharacterMask) {
    mask.x = 0.0;
    mask.y = 0.0;
    mask.width = 1.0;
    mask.height = 1.0;
}

pub fn duplicate_character(characters: &[MultiCharacter], index: usize) -> Vec<MultiCharacter> {
    let Some(source) = characters.get(index) else {
        return characters.to_vec();
    };
    let mut next = characters.to_vec();
    next.push(create_character(characters.len(), Some(source)));
    normalize_characters(next)
}

pub fn remove_character(characters: &[MultiCharacter], index: usize) -> Vec<MultiCharacter> {
    let next: Vec<MultiCharacter> = characters
        .iter()
        .enumerate()
        .filter(|(item_index, _)| *item_index != index)
        .map(|(_, character)| character.clone())
        .collect();
    normalize_characters(next)
}

pub fn enabled_canvas_characters(characters: &[MultiCharacter]) -> Vec<&MultiCharacter> {
    characters.iter().filter(|c| c.enabled).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskHandle {
    Nw,
    Ne,
    Sw,
    Se,
}

impl MaskHandle {
    pub fn as_str(self) -> &'static str {
        match self {
            MaskHandle::Nw => "nw",
            MaskHandle::Ne => "ne",
            MaskHandle::Sw => "sw",
            MaskHandle::Se => "se",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "nw" => Some(MaskHandle::Nw),
            "ne" => Some(MaskHandle::Ne),
            "sw" => Some(MaskHandle::Sw),
            "se" => Some(MaskHandle::Se),
            _ => None,
        }
    }

    fn includes_e(self) -> bool {
        matches!(self, MaskHandle::Ne | MaskHandle::Se)
    }

    fn includes_s(self) -> bool {
        matches!(self, MaskHandle::Sw | MaskHandle::Se)
    }

    fn includes_w(self) -> bool {
        matches!(self, MaskHandle::Nw | MaskHandle::Sw)
    }

    fn includes_n(self) -> bool {
        matches!(self, MaskHandle::Nw | MaskHandle::Ne)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MaskRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

fn clamp(value: f64, min: f64, max: f64) -> f64 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        min
    }
}

pub fn clamp_mask_rect(mask: &MultiCharacterMask) -> MultiCharacterMask {
    let width = clamp(mask.width, MIN_MASK_SIZE, 1.0);
    let height = clamp(mask.height, MIN_MASK_SIZE, 1.0);
    let mut next = mask.clone();
    next.width = width;
    next.height = height;
    next.x = clamp(mask.x, 0.0, 1.0 - width);
    next.y = clamp(mask.y, 0.0, 1.0 - height);
    next
}

pub fn move_mask_rect(mask: &MultiCharacterMask, delta_x: f64, delta_y: f64) -> MultiCharacterMask {
    let mut next = mask.clone();
    next.x = mask.x + delta_x;
    next.y = mask.y + delta_y;
    clamp_mask_rect(&next)
}

pub fn resize_mask_rect(
    mask: &MultiCharacterMask,
    handle: MaskHandle,
    delta_x: f64,
    delta_y: f64,
) -> MultiCharacterMask {
    let mut next = mask.clone();
    if handle.includes_e() {
        next.width = mask.width + delta_x;
    }
    if handle.includes_s() {
        next.height = mask.height + delta_y;
    }
    if handle.includes_w() {
        next.x = mask.x + delta_x;
        next.width = mask.width - delta_x;
    }
    if handle.includes_n() {
        next.y = mask.y + delta_y;
        next.height = mask.height - delta_y;
    }
    let clamped = clamp_resize_to_canvas(&next, mask);
    let mut out = mask.clone();
    out.x = clamped.x;
    out.y = clamped.y;
    out.width = clamped.width;
    out.height = clamped.height;
    out
}

fn clamp_resize_to_canvas(next: &MultiCharacterMask, previous: &MultiCharacterMask) -> MaskRect {
    let mut x = clamp(next.x, 0.0, 1.0 - MIN_MASK_SIZE);
    let mut y = clamp(next.y, 0.0, 1.0 - MIN_MASK_SIZE);
    let mut width = next.width;
    let mut height = next.height;

    if width < MIN_MASK_SIZE {
        if next.x != previous.x {
            x = previous.x + previous.width - MIN_MASK_SIZE;
        }
        width = MIN_MASK_SIZE;
    }
    if height < MIN_MASK_SIZE {
        if next.y != previous.y {
            y = previous.y + previous.height - MIN_MASK_SIZE;
        }
        height = MIN_MASK_SIZE;
    }

    width = clamp(width, MIN_MASK_SIZE, 1.0 - x);
    height = clamp(height, MIN_MASK_SIZE, 1.0 - y);
    MaskRect {
        x,
        y,
        width,
        height,
    }
}

pub fn get_intersection(a: &MultiCharacterMask, b: &MultiCharacterMask) -> Option<MaskRect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let x2 = (a.x + a.width).min(b.x + b.width);
    let y2 = (a.y + a.height).min(b.y + b.height);
    let width = x2 - x;
    let height = y2 - y;
    if width > 0.0 && height > 0.0 {
        Some(MaskRect {
            x,
            y,
            width,
            height,
        })
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct OverlapRegion {
    pub a: String,
    pub b: String,
    pub rect: MaskRect,
}

pub fn find_overlap_regions(characters: &[MultiCharacter]) -> Vec<OverlapRegion> {
    let visible: Vec<&MultiCharacter> = enabled_canvas_characters(characters)
        .into_iter()
        .filter(|c| normalize_layer_kind(&c.kind) == LAYER_KIND_CHARACTER)
        .collect();
    let mut overlaps = Vec::new();
    for i in 0..visible.len() {
        for j in (i + 1)..visible.len() {
            if let Some(rect) = get_intersection(&visible[i].mask, &visible[j].mask) {
                overlaps.push(OverlapRegion {
                    a: visible[i].id.clone(),
                    b: visible[j].id.clone(),
                    rect,
                });
            }
        }
    }
    overlaps
}

pub fn auto_balance_weights(characters: &[MultiCharacter]) -> Vec<MultiCharacter> {
    let visible: Vec<&MultiCharacter> = enabled_canvas_characters(characters)
        .into_iter()
        .filter(|c| normalize_layer_kind(&c.kind) == LAYER_KIND_CHARACTER)
        .collect();
    if visible.len() < 2 {
        return characters.to_vec();
    }
    let mut overlap_areas: Vec<(String, f64)> = visible
        .iter()
        .map(|character| (character.id.clone(), 0.0))
        .collect();
    for i in 0..visible.len() {
        for j in (i + 1)..visible.len() {
            if let Some(rect) = get_intersection(&visible[i].mask, &visible[j].mask) {
                let area = rect.width * rect.height;
                for id in [&visible[i].id, &visible[j].id] {
                    if let Some(entry) = overlap_areas.iter_mut().find(|(key, _)| key == id) {
                        entry.1 += area;
                    }
                }
            }
        }
    }
    characters
        .iter()
        .map(|character| {
            if !character.enabled {
                return character.clone();
            }
            let overlap_area = overlap_areas
                .iter()
                .find(|(id, _)| id == &character.id)
                .map(|(_, area)| *area)
                .unwrap_or(0.0);
            let self_area = character.mask.width * character.mask.height;
            let overlap_ratio = if self_area > 0.0 {
                overlap_area / self_area
            } else {
                0.0
            };
            if overlap_ratio > 0.1 {
                let new_weight =
                    (0.5_f64).max(character.weight * (1.0 - (overlap_ratio * 0.5).min(0.3)));
                let mut next = character.clone();
                next.weight = (new_weight * 100.0).round() / 100.0;
                next
            } else {
                character.clone()
            }
        })
        .collect()
}

pub fn round_canvas_mask(mask: &MultiCharacterMask) -> MultiCharacterMask {
    let round = |value: f64| (value * 10000.0).round() / 10000.0;
    let mut next = mask.clone();
    next.x = round(mask.x);
    next.y = round(mask.y);
    next.width = round(mask.width);
    next.height = round(mask.height);
    next
}

impl MultiGenerationParams {
    /// 同步 ResolutionSelector 参数，并把派生尺寸写入多人画布宽高。
    /// `MultiCharacterEditorNode` 画布上限 2048，超出时降低百万像素直到最长边不超限。
    pub fn ensure_resolution(&mut self) {
        self.base.ensure_resolution();
        self.sync_resolution_canvas();
    }

    /// 仅同步已有 ResolutionSelector 参数与多人画布（不把旧字面量宽高迁移成 resolution）。
    pub fn sync_resolution_canvas(&mut self) {
        if let Some(resolution) = self.base.resolution.clone() {
            self.base.resolution = Some(resolution.clamped_to_max_side(2048));
            self.base.sync_resolution_size();
        }
        let (width, height) = self.base.resolved_size();
        self.canvas_width = width;
        self.canvas_height = height;
    }
}

/* ------------------------------------------------------------------ *
 * 多人画框构图模板（data/multi_layout_presets.json，热重载）
 * ------------------------------------------------------------------ */

fn default_preset_feather() -> f64 {
    20.0
}

#[derive(Debug, Clone, Deserialize)]
pub struct MultiLayoutPresetFile {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub presets: Vec<MultiLayoutPreset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MultiLayoutPreset {
    pub label: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub nsfw: bool,
    #[serde(default)]
    pub suggested_aspect: String,
    #[serde(default)]
    pub global_prompt: String,
    #[serde(default)]
    pub negative_prompt: String,
    #[serde(default)]
    pub bg_caption: String,
    #[serde(default)]
    pub chars: Vec<MultiLayoutPresetBox>,
    #[serde(default)]
    pub objects: Vec<MultiLayoutPresetBox>,
}

impl MultiLayoutPreset {
    pub fn effective_category(&self) -> &str {
        let explicit = self.category.trim();
        if !explicit.is_empty() {
            return explicit;
        }
        match self.chars.len() {
            0..=1 => "单人",
            2 => "双人",
            _ => "多人",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct MultiLayoutPresetBox {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub prompt: String,
    pub bbox: [f64; 4], // [x, y, width, height] 归一化 0..1
    #[serde(default = "default_weight")]
    pub weight: f64,
    #[serde(default = "default_preset_feather")]
    pub feather: f64,
}

pub fn parse_multi_layout_presets(text: &str) -> Vec<MultiLayoutPreset> {
    serde_json::from_str::<MultiLayoutPresetFile>(text)
        .map(|file| {
            file.presets
                .into_iter()
                .filter(|p| !p.label.trim().is_empty())
                .collect()
        })
        .unwrap_or_default()
}

pub fn load_multi_layout_presets(path: &std::path::Path) -> Vec<MultiLayoutPreset> {
    if let Ok(text) = std::fs::read_to_string(path) {
        let parsed = parse_multi_layout_presets(&text);
        if !parsed.is_empty() {
            return parsed;
        }
    }
    parse_multi_layout_presets(DEFAULT_MULTI_LAYOUT_PRESETS_JSON)
}

/// 移除负面提示词里误残留的 `1boy` / `male`（切换 `女女 → 男女` 模板时防止禁用男性角色）。
fn strip_male_bans(negative: &str) -> String {
    negative
        .split(',')
        .map(str::trim)
        .filter(|tok| {
            let lower = tok.to_ascii_lowercase();
            !tok.is_empty() && lower != "1boy" && lower != "male" && lower != "boy"
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 将构图模板应用到 `MultiGenerationParams`：替换分层画框、更新全局/反向提示词（若模板提供），
/// 并自动同步推荐画幅比例。返回是否同步了画幅比例。
pub fn apply_multi_layout_preset(
    params: &mut MultiGenerationParams,
    preset: &MultiLayoutPreset,
) -> bool {
    let mut layers: Vec<MultiCharacter> = Vec::new();
    if !preset.bg_caption.trim().is_empty() {
        let mut bg = create_character(layers.len(), None);
        bg.kind = LAYER_KIND_BACKGROUND.to_owned();
        bg.name = "背景".to_owned();
        bg.color = "#64748b".to_owned();
        bg.prompt = preset.bg_caption.trim().to_owned();
        bg.weight = 1.0;
        bg.feather = 0.0;
        set_full_canvas(&mut bg.mask);
        layers.push(bg);
    }
    for (idx, item) in preset.chars.iter().enumerate() {
        let mut ch = create_character(layers.len(), None);
        ch.kind = LAYER_KIND_CHARACTER.to_owned();
        ch.name = if item.name.trim().is_empty() {
            format!("角色 {}", idx + 1)
        } else {
            item.name.trim().to_owned()
        };
        ch.color = palette_color(idx).to_owned();
        ch.prompt = item.prompt.trim().to_owned();
        ch.weight = clamp(item.weight, 0.0, 2.0);
        ch.feather = clamp(item.feather, 0.0, 128.0);
        ch.mask.x = item.bbox[0];
        ch.mask.y = item.bbox[1];
        ch.mask.width = item.bbox[2];
        ch.mask.height = item.bbox[3];
        ch.mask = round_canvas_mask(&clamp_mask_rect(&ch.mask));
        layers.push(ch);
    }
    for (idx, item) in preset.objects.iter().enumerate() {
        let mut obj = create_character(layers.len(), None);
        obj.kind = LAYER_KIND_OBJECT.to_owned();
        obj.name = if item.name.trim().is_empty() {
            format!("道具 {}", idx + 1)
        } else {
            item.name.trim().to_owned()
        };
        obj.color = "#f59e0b".to_owned();
        obj.prompt = item.prompt.trim().to_owned();
        obj.weight = clamp(item.weight, 0.0, 2.0);
        obj.feather = clamp(item.feather, 0.0, 128.0);
        obj.mask.x = item.bbox[0];
        obj.mask.y = item.bbox[1];
        obj.mask.width = item.bbox[2];
        obj.mask.height = item.bbox[3];
        obj.mask = round_canvas_mask(&clamp_mask_rect(&obj.mask));
        layers.push(obj);
    }
    params.characters = normalize_characters(layers);
    params.global_prompt = preset.global_prompt.trim().to_owned();
    if !preset.negative_prompt.trim().is_empty() {
        params.base.negative_prompt = preset.negative_prompt.trim().to_owned();
    } else if preset.effective_category() == "男女"
        || preset.global_prompt.to_ascii_lowercase().contains("1boy")
        || preset
            .chars
            .iter()
            .any(|c| c.prompt.to_ascii_lowercase().contains("1boy"))
    {
        // 避免上一个「女女」模板残留的 `1boy, male` 误伤「男女」模板里的男性角色。
        params.base.negative_prompt = strip_male_bans(&params.base.negative_prompt);
    }
    let aspect_raw = preset.suggested_aspect.trim();
    if !aspect_raw.is_empty() {
        let canonical = crate::resolution::canonical_aspect_ratio(aspect_raw);
        let res = params.base.resolution.get_or_insert_with(|| {
            crate::resolution::ResolutionParams::from_legacy_size(
                params.base.width,
                params.base.height,
            )
        });
        let changed = res.aspect_ratio != canonical;
        res.aspect_ratio = canonical;
        res.normalize();
        params.sync_resolution_canvas();
        changed
    } else {
        params.sync_resolution_canvas();
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_resolution_clamps_canvas_to_2048() {
        let mut params = MultiGenerationParams::default();
        params.base.resolution = Some(crate::resolution::ResolutionParams::new(
            crate::resolution::RATIO_ULTRAWIDE_H,
            2.0,
            16,
        ));
        params.base.sync_resolution_size();
        params.ensure_resolution();
        let resolution = params.base.resolution.as_ref().unwrap();
        assert!(resolution.megapixels < 2.0);
        assert!(params.canvas_width.max(params.canvas_height) <= 2048);
        assert_eq!(
            (params.canvas_width, params.canvas_height),
            resolution.size()
        );
        assert_eq!((params.base.width, params.base.height), resolution.size());
    }

    #[test]
    fn template_matches_ts_config() {
        let params = default_multi_params();
        assert_eq!(params.base.width, 1024);
        assert_eq!(params.base.height, 1536);
        assert_eq!(params.base.steps, 25);
        assert_eq!(params.base.cfg, 5.0);
        assert_eq!(params.base.scheduler, "karras");
        assert_eq!(
            params.base.filename_prefix,
            "多人/%date:yyyy-MM-dd%/ComfyUI"
        );
        assert_eq!(params.syntax_mode, "attention_couple");
        assert_eq!(params.fusion_mode, FUSION_MODE_FAST_MASK);
        assert_eq!(params.canvas_width, 1024);
        assert_eq!(params.canvas_height, 1024);
        assert_eq!(params.characters.len(), 8);
        let enabled: Vec<&str> = params
            .characters
            .iter()
            .filter(|c| c.enabled)
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(enabled, vec!["林翩翩", "达妮娅"]);
        assert_eq!(params.characters[0].name, "本体");
        assert_eq!(params.characters[0].feather, 5.0);
        assert_eq!(params.characters[1].mask.x, 0.53125);
        assert_eq!(params.characters[2].mask.z_index, 2.0);
        assert_eq!(params.characters[7].color, "#96ceb4");
    }

    #[test]
    fn params_round_trip_flat_json() {
        let params = default_multi_params();
        let value = serde_json::to_value(&params).unwrap();
        assert_eq!(value["width"], 1024);
        assert_eq!(value["globalPrompt"], "");
        assert_eq!(value["canvasWidth"], 1024);
        assert_eq!(value["characters"][0]["mask"]["blend_mode"], "normal");
        let parsed: MultiGenerationParams = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, params);
    }

    #[test]
    fn add_duplicate_remove_normalize() {
        let params = default_multi_params();
        let added = add_character(&params.characters);
        assert_eq!(added.len(), 9);
        assert_eq!(added[8].name, "角色 9");
        assert_eq!(added[8].position, 8.0);
        assert_eq!(added[8].mask.z_index, 8.0);
        assert_eq!(added[8].color, palette_color(8));
        assert!(added[8].enabled);
        assert_eq!(added[8].kind, LAYER_KIND_CHARACTER);

        let with_bg = add_layer(&added, LAYER_KIND_BACKGROUND);
        assert_eq!(with_bg[9].kind, LAYER_KIND_BACKGROUND);
        assert_eq!(
            (
                with_bg[9].mask.x,
                with_bg[9].mask.y,
                with_bg[9].mask.width,
                with_bg[9].mask.height
            ),
            (0.0, 0.0, 1.0, 1.0)
        );
        // 背景框覆盖全画幅，但不会增加角色重叠告警。
        assert_eq!(
            find_overlap_regions(&with_bg).len(),
            find_overlap_regions(&added).len()
        );

        let dup = duplicate_character(&added, 2);
        assert_eq!(dup.len(), 10);
        assert_eq!(dup[9].name, "林翩翩 副本");
        assert_eq!(dup[9].prompt, "");
        assert_eq!(dup[9].color, "#d17e47");
        assert!(dup[9].enabled);
        assert_ne!(dup[9].id, dup[2].id);
        assert_ne!(dup[9].mask.id, dup[2].mask.id);
        assert_eq!(dup[9].mask.character_id, dup[9].id);

        let removed = remove_character(&dup, 0);
        assert_eq!(removed.len(), 9);
        assert_eq!(removed[0].name, "椎名真昼");
        assert_eq!(removed[0].position, 0.0);
        assert_eq!(removed[0].mask.z_index, 0.0);
        assert_eq!(removed[8].position, 8.0);
    }

    #[test]
    fn mask_clamp_move_and_resize() {
        let mut mask = MultiCharacterMask {
            x: 0.5,
            y: 0.5,
            width: 0.4,
            height: 0.4,
            ..Default::default()
        };
        let moved = move_mask_rect(&mask, 0.5, 0.5);
        assert_eq!((moved.x, moved.y), (0.6, 0.6));
        let moved_back = move_mask_rect(&mask, -1.0, -1.0);
        assert_eq!((moved_back.x, moved_back.y), (0.0, 0.0));

        let resized = resize_mask_rect(&mask, MaskHandle::Se, 0.5, 0.5);
        assert_eq!((resized.width, resized.height), (0.5, 0.5));
        assert_eq!((resized.x, resized.y), (0.5, 0.5));

        let shrunk = resize_mask_rect(&mask, MaskHandle::Nw, 0.5, 0.5);
        assert_eq!((shrunk.x, shrunk.y), (0.88, 0.88));
        assert_eq!(
            (shrunk.width, shrunk.height),
            (MIN_MASK_SIZE, MIN_MASK_SIZE)
        );

        mask.width = 0.0;
        let clamped = clamp_mask_rect(&mask);
        assert_eq!(clamped.width, MIN_MASK_SIZE);
        assert!(clamped.x <= 1.0 - MIN_MASK_SIZE);
    }

    #[test]
    fn overlaps_and_auto_balance() {
        let params = default_multi_params();
        assert!(find_overlap_regions(&params.characters).is_empty());

        let mut characters = params.characters.clone();
        characters[2].mask.x = 0.5;
        let overlaps = find_overlap_regions(&characters);
        assert_eq!(overlaps.len(), 1);
        assert_eq!(overlaps[0].a, "character_1775732276059_z9ba00czq");
        assert_eq!(overlaps[0].b, "character_1775973816467_g3v9lhvov");
        assert!((overlaps[0].rect.x - 0.53125).abs() < 1e-9);
        assert!((overlaps[0].rect.width - 0.4375).abs() < 1e-9);

        let ratio: f64 = (0.4375 * 0.6875) / (0.46875 * 0.6875);
        let expected: f64 = ((1.0 - (ratio * 0.5).min(0.3)) * 100.0).round() / 100.0;
        let balanced = auto_balance_weights(&characters);
        assert_eq!(balanced[2].weight, expected);
        assert_eq!(balanced[5].weight, expected);
        assert_eq!(balanced[0].weight, 1.0);
        assert!(!balanced[0].enabled);
    }

    #[test]
    fn round_canvas_mask_rounds_to_four_decimals() {
        let mask = MultiCharacterMask {
            x: 0.123456,
            y: 0.987654,
            width: 0.333333,
            height: 0.666666,
            ..Default::default()
        };
        let rounded = round_canvas_mask(&mask);
        assert_eq!(rounded.x, 0.1235);
        assert_eq!(rounded.y, 0.9877);
        assert_eq!(rounded.width, 0.3333);
        assert_eq!(rounded.height, 0.6667);
    }

    #[test]
    fn embedded_multi_layout_presets_parse_and_apply() {
        let presets = parse_multi_layout_presets(DEFAULT_MULTI_LAYOUT_PRESETS_JSON);
        assert!(
            presets.len() >= 20,
            "expected >= 20 presets, got {}",
            presets.len()
        );
        let kiss = presets
            .iter()
            .find(|p| p.label == "女女侧脸亲吻")
            .expect("missing yuri kiss preset");
        let mut params = default_multi_params();
        let synced = apply_multi_layout_preset(&mut params, kiss);
        assert!(synced);
        assert_eq!(
            params.base.resolution.as_ref().unwrap().aspect_ratio,
            "4:3 (Standard)"
        );
        assert_eq!(params.characters.len(), 3); // 1 background + 2 characters
        assert_eq!(params.characters[0].kind, LAYER_KIND_BACKGROUND);
        assert_eq!(params.characters[1].kind, LAYER_KIND_CHARACTER);
        assert_eq!(params.characters[2].kind, LAYER_KIND_CHARACTER);
        assert!(params.global_prompt.contains("kiss"));
        assert!(params.base.negative_prompt.contains("1boy"));

        let hetero = presets
            .iter()
            .find(|p| p.label == "男女牵手回眸")
            .expect("missing hetero beach preset");
        apply_multi_layout_preset(&mut params, hetero);
        assert!(!params
            .base
            .negative_prompt
            .to_ascii_lowercase()
            .contains("1boy"));
        assert!(!params
            .base
            .negative_prompt
            .to_ascii_lowercase()
            .contains("male"));
        assert_eq!(
            strip_male_bans("worst quality, 1boy, male, boy, watermark"),
            "worst quality, watermark"
        );
    }
}
