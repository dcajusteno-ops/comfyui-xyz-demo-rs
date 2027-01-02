//! 多人工作流领域模型 v2（从头重写 · 参考 MOSS 分层画框数据模型，底层驱动 SDXL/NoobAI 分区条件）。
//!
//! 设计原则：
//! - 坐标统一采用归一化 `[y1, x1, y2, x2]`（`0.0..=1.0`），与 MOSS 画框编辑器完全一致。
//! - 数据结构极简无历史包袱：移除旧 `MultiCharacterEditorNode` / `syntax_mode` / `fusion_mode` /
//!   `use_fill` / `region_area_mode` / `blend_mode` / `z_index` / `position` 等全部废弃字段。
//! - 参数仍持久化至 `comfyui_multi_params`（全新 v2 schema，旧存档读取失败时自动回退默认）。

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::resolution::ratio_for_moss_aspect;
use crate::workflow::BaseGenerationParams;

/// 画框最小归一化边长。
pub const MIN_BOX_SIZE: f64 = 0.05;

/// 多人画布最长边上限（对齐 SDXL 显存安全边界）。
pub const MAX_CANVAS_SIDE: i64 = 2048;

/// 默认内侧羽化像素（贴画布四边方向羽化始终强制为 0，杜绝四周暗边变成画框）。
pub const DEFAULT_INNER_FEATHER: i64 = 48;

/// 默认分区阶段结束时间步（S3.74 实测双角色 LoRA 下 0.65 锁位更稳且仅 ~25–31s）。
pub const DEFAULT_REGION_END: f64 = 0.65;

/// 默认全局弱桥接权重（S3.74 实测即使亲吻/拥抱也以 0.00 最纯净、零串味、最听话）。
pub const DEFAULT_BRIDGE_STRENGTH: f64 = 0.0;

/// 图层默认配色板。
pub const PALETTE: [&str; 6] = [
    "#e17055", "#60a5fa", "#f59e0b", "#34d399", "#a78bfa", "#f472b6",
];

/// 背景层默认颜色。
pub const BG_COLOR: &str = "#64748b";
/// 道具层默认颜色。
pub const OBJECT_COLOR: &str = "#f59e0b";

/// 内置构图模板 JSON（与 `data/multi_layout_presets.json` 同一份文件，缺失或损坏时回退）。
pub const DEFAULT_MULTI_LAYOUT_PRESETS_JSON: &str =
    include_str!("../../../data/multi_layout_presets.json");

/* ------------------------------------------------------------------ *
 * 图层类型与 8 向缩放手柄（对齐 MOSS 画框编辑器）
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RegionKind {
    Background,
    #[default]
    Character,
    Object,
}

impl RegionKind {
    pub const ALL: [RegionKind; 3] = [
        RegionKind::Background,
        RegionKind::Character,
        RegionKind::Object,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            RegionKind::Background => "背景",
            RegionKind::Character => "角色",
            RegionKind::Object => "道具",
        }
    }

    /// 渲染/合成顺序：背景 → 角色 → 道具。
    pub fn order(self) -> u8 {
        match self {
            RegionKind::Background => 0,
            RegionKind::Character => 1,
            RegionKind::Object => 2,
        }
    }
}

/// 8 向缩放手柄 + 整体平移。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxHandle {
    Move,
    N,
    S,
    E,
    W,
    Nw,
    Ne,
    Sw,
    Se,
}

/* ------------------------------------------------------------------ *
 * 归一化 bbox `[y1, x1, y2, x2]` 工具函数
 * ------------------------------------------------------------------ */

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

pub fn clamp_bbox(raw: [f64; 4]) -> [f64; 4] {
    let mut y1 = if raw[0].is_finite() { raw[0] } else { 0.0 };
    let mut x1 = if raw[1].is_finite() { raw[1] } else { 0.0 };
    let mut y2 = if raw[2].is_finite() { raw[2] } else { 1.0 };
    let mut x2 = if raw[3].is_finite() { raw[3] } else { 1.0 };
    y1 = y1.clamp(0.0, 1.0);
    x1 = x1.clamp(0.0, 1.0);
    y2 = y2.clamp(0.0, 1.0);
    x2 = x2.clamp(0.0, 1.0);
    if y1 > y2 {
        std::mem::swap(&mut y1, &mut y2);
    }
    if x1 > x2 {
        std::mem::swap(&mut x1, &mut x2);
    }
    if y2 - y1 < MIN_BOX_SIZE {
        if y1 + MIN_BOX_SIZE <= 1.0 {
            y2 = y1 + MIN_BOX_SIZE;
        } else {
            y1 = (1.0 - MIN_BOX_SIZE).max(0.0);
            y2 = 1.0;
        }
    }
    if x2 - x1 < MIN_BOX_SIZE {
        if x1 + MIN_BOX_SIZE <= 1.0 {
            x2 = x1 + MIN_BOX_SIZE;
        } else {
            x1 = (1.0 - MIN_BOX_SIZE).max(0.0);
            x2 = 1.0;
        }
    }
    [round3(y1), round3(x1), round3(y2), round3(x2)]
}

pub fn is_full_canvas_bbox(bbox: [f64; 4]) -> bool {
    bbox[0] <= 0.002 && bbox[1] <= 0.002 && bbox[2] >= 0.998 && bbox[3] >= 0.998
}

pub fn center_bbox(bbox: [f64; 4]) -> [f64; 4] {
    let b = clamp_bbox(bbox);
    let h = b[2] - b[0];
    let w = b[3] - b[1];
    let y1 = (1.0 - h) * 0.5;
    let x1 = (1.0 - w) * 0.5;
    clamp_bbox([y1, x1, y1 + h, x1 + w])
}

pub fn bbox_area(bbox: [f64; 4]) -> f64 {
    ((bbox[2] - bbox[0]).max(0.0)) * ((bbox[3] - bbox[1]).max(0.0))
}

pub fn bbox_overlap_ratio(a: [f64; 4], b: [f64; 4]) -> f64 {
    let iy1 = a[0].max(b[0]);
    let ix1 = a[1].max(b[1]);
    let iy2 = a[2].min(b[2]);
    let ix2 = a[3].min(b[3]);
    let inter = (iy2 - iy1).max(0.0) * (ix2 - ix1).max(0.0);
    let denom = bbox_area(a).min(bbox_area(b));
    if denom <= 1e-6 {
        0.0
    } else {
        inter / denom
    }
}

/// 根据拖拽起始 bbox、手柄方向与归一化位移 `(dx, dy)` 计算新 bbox。
pub fn apply_bbox_drag(orig: [f64; 4], handle: BoxHandle, dx: f64, dy: f64) -> [f64; 4] {
    let [y1, x1, y2, x2] = clamp_bbox(orig);
    let next = match handle {
        BoxHandle::Move => {
            let bh = (y2 - y1).clamp(MIN_BOX_SIZE, 1.0);
            let bw = (x2 - x1).clamp(MIN_BOX_SIZE, 1.0);
            let ny1 = (y1 + dy).clamp(0.0, 1.0 - bh);
            let nx1 = (x1 + dx).clamp(0.0, 1.0 - bw);
            [ny1, nx1, ny1 + bh, nx1 + bw]
        }
        BoxHandle::N => [(y1 + dy).clamp(0.0, y2 - MIN_BOX_SIZE), x1, y2, x2],
        BoxHandle::S => [y1, x1, (y2 + dy).clamp(y1 + MIN_BOX_SIZE, 1.0), x2],
        BoxHandle::W => [y1, (x1 + dx).clamp(0.0, x2 - MIN_BOX_SIZE), y2, x2],
        BoxHandle::E => [y1, x1, y2, (x2 + dx).clamp(x1 + MIN_BOX_SIZE, 1.0)],
        BoxHandle::Nw => [
            (y1 + dy).clamp(0.0, y2 - MIN_BOX_SIZE),
            (x1 + dx).clamp(0.0, x2 - MIN_BOX_SIZE),
            y2,
            x2,
        ],
        BoxHandle::Ne => [
            (y1 + dy).clamp(0.0, y2 - MIN_BOX_SIZE),
            x1,
            y2,
            (x2 + dx).clamp(x1 + MIN_BOX_SIZE, 1.0),
        ],
        BoxHandle::Sw => [
            y1,
            (x1 + dx).clamp(0.0, x2 - MIN_BOX_SIZE),
            (y2 + dy).clamp(y1 + MIN_BOX_SIZE, 1.0),
            x2,
        ],
        BoxHandle::Se => [
            y1,
            x1,
            (y2 + dy).clamp(y1 + MIN_BOX_SIZE, 1.0),
            (x2 + dx).clamp(x1 + MIN_BOX_SIZE, 1.0),
        ],
    };
    clamp_bbox(next)
}

/* ------------------------------------------------------------------ *
 * 核心数据结构
 * ------------------------------------------------------------------ */

fn default_weight() -> f64 {
    1.0
}

fn default_feather() -> i64 {
    DEFAULT_INNER_FEATHER
}

fn default_true() -> bool {
    true
}

fn default_region_end() -> f64 {
    DEFAULT_REGION_END
}

fn default_bridge_strength() -> f64 {
    DEFAULT_BRIDGE_STRENGTH
}

fn default_refine_denoise() -> f64 {
    0.50
}

fn default_refine_steps() -> i64 {
    14
}

fn default_lora_strength() -> f64 {
    0.80
}

fn default_canvas_width() -> i64 {
    1152
}

fn default_canvas_height() -> i64 {
    864
}

fn default_color() -> String {
    PALETTE[0].to_owned()
}

pub fn palette_color(index: usize) -> &'static str {
    PALETTE[index % PALETTE.len()]
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiRegion {
    pub id: String,
    #[serde(default)]
    pub kind: RegionKind,
    #[serde(default)]
    pub name: String,
    /// 角色外貌/服装特征（道具/背景时为描述文本）。
    #[serde(default)]
    pub prompt: String,
    /// 角色独立行为/姿态/朝向/表情（仅 `Character` 使用，编译时自动拼接在 `prompt` 后）。
    #[serde(default)]
    pub action: String,
    /// 归一化 `[y1, x1, y2, x2]`（0.0..=1.0）。
    pub bbox: [f64; 4],
    #[serde(default = "default_weight")]
    pub weight: f64,
    /// 内侧羽化像素（贴画布边缘方向始终自动归零）。
    #[serde(default = "default_feather")]
    pub feather: i64,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// 「分角色独立 LoRA 精修」模式下绑定给该角色的专属 LoRA（Pass 1 自动排除，仅在 Pass 2 该角色框生效）。
    #[serde(default)]
    pub lora_name: String,
    /// 专属 LoRA 强度（0.0..=1.5，默认 0.85）。
    #[serde(default = "default_lora_strength")]
    pub lora_strength: f64,
}

impl MultiRegion {
    pub fn new(id: impl Into<String>, kind: RegionKind, index: usize) -> Self {
        let (name, color, bbox, weight, feather) = match kind {
            RegionKind::Background => (
                "局部背景".to_owned(),
                BG_COLOR.to_owned(),
                [0.0, 0.0, 0.55, 1.0],
                0.9,
                DEFAULT_INNER_FEATHER,
            ),
            RegionKind::Object => (
                format!("道具 {}", index + 1),
                OBJECT_COLOR.to_owned(),
                [0.62, 0.34, 0.96, 0.66],
                0.9,
                36,
            ),
            RegionKind::Character => (
                format!("角色 {}", index + 1),
                palette_color(index).to_owned(),
                [0.0, 0.0, 1.0, 0.5],
                1.0,
                DEFAULT_INNER_FEATHER,
            ),
        };
        Self {
            id: id.into(),
            kind,
            name,
            prompt: String::new(),
            action: String::new(),
            bbox,
            weight,
            feather,
            color,
            enabled: true,
            lora_name: String::new(),
            lora_strength: default_lora_strength(),
        }
    }

    /// 合并特征与行为为实际下发给 SDXL 分区节点的文本。
    pub fn compiled_prompt(&self) -> String {
        if self.kind == RegionKind::Character {
            join_non_empty(&[&self.prompt, &self.action])
        } else {
            self.prompt.trim().to_owned()
        }
    }

    pub fn normalize(&mut self) {
        self.bbox = clamp_bbox(self.bbox);
        self.weight = if self.weight.is_finite() {
            (self.weight.clamp(0.0, 2.0) * 100.0).round() / 100.0
        } else {
            1.0
        };
        self.feather = self.feather.clamp(0, 128);
        self.lora_strength = if self.lora_strength.is_finite() {
            (self.lora_strength.clamp(0.0, 1.5) * 100.0).round() / 100.0
        } else {
            default_lora_strength()
        };
        if self.color.trim().is_empty() {
            self.color = match self.kind {
                RegionKind::Background => BG_COLOR.to_owned(),
                RegionKind::Object => OBJECT_COLOR.to_owned(),
                RegionKind::Character => PALETTE[0].to_owned(),
            };
        }
    }
}

/// SDXL 两阶段分区调度参数（简洁 3 项，告别旧版 8 个晦涩滑块）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiSchedule {
    /// 前段分区锁位结束比例（0.20..=0.90，默认 0.55）。后段仅用全局词润色光影，不混拼角色特征防串味。
    #[serde(default = "default_region_end")]
    pub region_end: f64,
    /// 前段全局弱桥接强度（0.0..=0.60，默认 0.0 最纯净最快 ~17.5s；亲吻/拥抱可调 0.15–0.30）。
    #[serde(default = "default_bridge_strength")]
    pub bridge_strength: f64,
    /// 是否将靠近画布边缘（12% 内）的分区框自动吸附到画布边界并关闭外边缘羽化（防木头画框）。
    #[serde(default = "default_true")]
    pub auto_full_bleed: bool,
    /// 全局互补背景描述（自动填充未覆盖像素，不与角色层双倍权重争夺）。
    #[serde(default)]
    pub background_prompt: String,
    /// 开启「分角色独立 LoRA 精修」两步模式（Pass 1 仅用画风 LoRA 构图 → Pass 2 逐角色单独挂 LoRA 遮罩精修）。
    #[serde(default)]
    pub refine_per_char_lora: bool,
    /// Pass 2 单角色精修重绘幅度（0.25..=0.70，默认 0.45）。
    #[serde(default = "default_refine_denoise")]
    pub refine_denoise: f64,
    /// Pass 2 单角色精修步数（8..=28，默认 14；实际有效步数 ≈ 步数 × denoise）。
    #[serde(default = "default_refine_steps")]
    pub refine_steps: i64,
}

impl Default for MultiSchedule {
    fn default() -> Self {
        Self {
            region_end: DEFAULT_REGION_END,
            bridge_strength: DEFAULT_BRIDGE_STRENGTH,
            auto_full_bleed: true,
            background_prompt: String::new(),
            refine_per_char_lora: false,
            refine_denoise: default_refine_denoise(),
            refine_steps: default_refine_steps(),
        }
    }
}

impl MultiSchedule {
    pub fn normalize(&mut self) {
        self.region_end = if self.region_end.is_finite() {
            (self.region_end.clamp(0.20, 0.90) * 100.0).round() / 100.0
        } else {
            DEFAULT_REGION_END
        };
        self.bridge_strength = if self.bridge_strength.is_finite() {
            (self.bridge_strength.clamp(0.0, 0.60) * 100.0).round() / 100.0
        } else {
            DEFAULT_BRIDGE_STRENGTH
        };
        self.refine_denoise = if self.refine_denoise.is_finite() {
            (self.refine_denoise.clamp(0.25, 0.70) * 100.0).round() / 100.0
        } else {
            default_refine_denoise()
        };
        self.refine_steps = self.refine_steps.clamp(8, 28);
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MultiGenerationParams {
    #[serde(flatten)]
    pub base: BaseGenerationParams,
    /// 画风 / LoRA 触发词前缀（独立保存，切换构图模板不会被覆盖）。
    #[serde(default)]
    pub style_prefix: String,
    /// 共享场景、人数、互动与光影描述（类似 MOSS `summary.caption`）。
    #[serde(default)]
    pub summary: String,
    /// 分区调度与互补背景配置。
    #[serde(default)]
    pub schedule: MultiSchedule,
    /// 分层画框列表（角色 / 道具 / 局部背景）。
    #[serde(default)]
    pub regions: Vec<MultiRegion>,
    #[serde(default = "default_canvas_width")]
    pub canvas_width: i64,
    #[serde(default = "default_canvas_height")]
    pub canvas_height: i64,
}

impl Default for MultiGenerationParams {
    fn default() -> Self {
        default_multi_params()
    }
}

pub fn default_multi_params() -> MultiGenerationParams {
    let mut base = BaseGenerationParams {
        width: 1152,
        height: 864,
        steps: 24,
        cfg: 5.5,
        sampler_name: "euler_ancestral".to_owned(),
        scheduler: "simple".to_owned(),
        negative_prompt: "worst quality, low quality, blurry, jpeg artifacts, bad anatomy, bad hands, extra fingers, missing fingers, extra arms, extra person, multiple views, split screen, comic panel, border, frame, text, watermark, signature".to_owned(),
        filename_prefix: "多人/%date:yyyy-MM-dd%/ComfyUI".to_owned(),
        ..Default::default()
    };
    base.ensure_resolution();
    let (cw, ch) = base.resolved_size();

    let mut params = MultiGenerationParams {
        base,
        style_prefix: "masterpiece, best quality, amazing quality, crisp lighting, rich contrast"
            .to_owned(),
        summary: "2girls, yuri, sitting in cafe by sunlit window, warm sunset bokeh, upper body"
            .to_owned(),
        schedule: MultiSchedule {
            background_prompt:
                "cozy cafe interior, sunlit window, warm golden bokeh, wooden wall, soft curtains"
                    .to_owned(),
            ..Default::default()
        },
        regions: vec![
            MultiRegion {
                id: "reg-1".to_owned(),
                kind: RegionKind::Character,
                name: "左侧角色".to_owned(),
                prompt: "1girl, crimson red hair, long wavy hair, amber eyes, white ruffled blouse, black ribbon".to_owned(),
                action: "smiling, looking at viewer".to_owned(),
                bbox: [0.0, 0.0, 1.0, 0.52],
                weight: 1.0,
                feather: DEFAULT_INNER_FEATHER,
                color: PALETTE[0].to_owned(),
                enabled: true,
                lora_name: String::new(),
                lora_strength: 0.85,
            },
            MultiRegion {
                id: "reg-2".to_owned(),
                kind: RegionKind::Character,
                name: "右侧角色".to_owned(),
                prompt: "1girl, ice blue hair, short bob hair, emerald green eyes, navy sailor uniform, yellow scarf".to_owned(),
                action: "shy blush, looking at viewer".to_owned(),
                bbox: [0.0, 0.48, 1.0, 1.0],
                weight: 1.0,
                feather: DEFAULT_INNER_FEATHER,
                color: PALETTE[1].to_owned(),
                enabled: true,
                lora_name: String::new(),
                lora_strength: 0.85,
            },
        ],
        canvas_width: cw,
        canvas_height: ch,
    };
    params.sync_resolution_canvas();
    params
}

impl MultiGenerationParams {
    pub fn ensure_resolution(&mut self) {
        self.base.ensure_resolution();
        self.sync_resolution_canvas();
    }

    pub fn sync_resolution_canvas(&mut self) {
        if let Some(resolution) = self.base.resolution.clone() {
            self.base.resolution = Some(resolution.clamped_to_max_side(MAX_CANVAS_SIDE));
            self.base.sync_resolution_size();
        }
        let (width, height) = self.base.resolved_size();
        self.canvas_width = width.clamp(64, MAX_CANVAS_SIDE);
        self.canvas_height = height.clamp(64, MAX_CANVAS_SIDE);
    }

    pub fn normalize(&mut self) {
        self.schedule.normalize();
        for region in &mut self.regions {
            region.normalize();
        }
        self.ensure_resolution();
    }

    fn next_id(&self) -> String {
        let mut n = self.regions.len() + 1;
        loop {
            let candidate = format!("reg-{n}");
            if !self.regions.iter().any(|r| r.id == candidate) {
                return candidate;
            }
            n += 1;
        }
    }

    pub fn add_region(&mut self, kind: RegionKind) -> String {
        let same_kind = self.regions.iter().filter(|r| r.kind == kind).count();
        let id = self.next_id();
        let mut region = MultiRegion::new(id.clone(), kind, same_kind);
        if kind == RegionKind::Character {
            let offset = (same_kind % 3) as f64 * 0.16;
            region.bbox = clamp_bbox([0.0, offset, 1.0, (offset + 0.48).min(1.0)]);
        }
        self.regions.push(region);
        id
    }

    pub fn duplicate_region(&mut self, index: usize) -> Option<String> {
        let mut copy = self.regions.get(index)?.clone();
        copy.id = self.next_id();
        copy.name = format!("{} 副本", copy.name);
        let shift = 0.04;
        copy.bbox = clamp_bbox([
            (copy.bbox[0] + shift).min(0.95),
            (copy.bbox[1] + shift).min(0.95),
            (copy.bbox[2] + shift).min(1.0),
            (copy.bbox[3] + shift).min(1.0),
        ]);
        let id = copy.id.clone();
        self.regions.insert(index + 1, copy);
        Some(id)
    }

    pub fn remove_region(&mut self, index: usize) {
        if index < self.regions.len() {
            self.regions.remove(index);
        }
    }

    /// 一键将 `count` 位角色横向均分铺满画布（保留道具与局部背景）。
    pub fn distribute_characters_even(&mut self, count: usize) {
        let count = count.clamp(1, 6);
        let mut others: Vec<MultiRegion> = self
            .regions
            .iter()
            .filter(|r| r.kind != RegionKind::Character)
            .cloned()
            .collect();
        let mut chars: Vec<MultiRegion> = self
            .regions
            .iter()
            .filter(|r| r.kind == RegionKind::Character)
            .cloned()
            .collect();
        while chars.len() < count {
            let idx = chars.len();
            let mut ch = MultiRegion::new(self.next_id(), RegionKind::Character, idx);
            // 避免和已有的 `chars` 中 id 撞车
            while chars.iter().any(|c| c.id == ch.id) {
                ch.id = format!("{}-{}", ch.id, idx + 1);
            }
            chars.push(ch);
        }
        let step = 1.0 / count as f64;
        let overlap = if count > 1 { 0.03 } else { 0.0 };
        for (i, ch) in chars.iter_mut().enumerate() {
            ch.enabled = i < count;
            if i < count {
                let x1 = (step * i as f64 - if i == 0 { 0.0 } else { overlap }).max(0.0);
                let x2 =
                    (step * (i + 1) as f64 + if i + 1 == count { 0.0 } else { overlap }).min(1.0);
                ch.bbox = clamp_bbox([0.0, x1, 1.0, x2]);
            }
        }
        others.extend(chars);
        self.regions = others;
    }

    /// 角色框过度重叠提示（仅提醒，不阻塞生成）。
    pub fn overlap_warnings(&self) -> Vec<String> {
        let active: Vec<&MultiRegion> = self
            .regions
            .iter()
            .filter(|r| r.enabled && r.kind == RegionKind::Character)
            .collect();
        let mut out = Vec::new();
        for i in 0..active.len() {
            for j in (i + 1)..active.len() {
                let ratio = bbox_overlap_ratio(active[i].bbox, active[j].bbox);
                if ratio >= 0.45 {
                    out.push(format!(
                        "「{}」与「{}」重叠 {:.0}%（拥抱/亲吻可接受；否则建议拉开或略降权重）",
                        active[i].name,
                        active[j].name,
                        ratio * 100.0
                    ));
                }
            }
        }
        out
    }
}

/* ------------------------------------------------------------------ *
 * 提示词剥离与分区像素规划（与 workflow.rs 共用，保证所见即所得）
 * ------------------------------------------------------------------ */

/// 剥离人数类标签（`2girls` / `3boys` / `multiple girls` 等），避免注入单个角色分区后生出多余人物。
pub fn strip_count_tags(text: &str) -> String {
    text.split(',')
        .map(str::trim)
        .filter(|part| {
            if part.is_empty() {
                return false;
            }
            let low = part.to_ascii_lowercase();
            if matches!(
                low.as_str(),
                "multiple girls" | "multiple boys" | "group" | "group portrait" | "group photo"
            ) {
                return false;
            }
            let bytes = low.as_bytes();
            let mut i = 0;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i > 0 {
                let rest = low[i..].trim();
                if matches!(
                    rest,
                    "girl" | "girls" | "boy" | "boys" | "other" | "others" | "people"
                ) {
                    return false;
                }
            }
            true
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 分区像素矩形与内侧羽化（贴画布外边方向羽化严格为 0）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionMaskRect {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub feather_left: i64,
    pub feather_right: i64,
    pub feather_top: i64,
    pub feather_bottom: i64,
}

/// 将归一化画框列表转换为像素 Mask 矩形：
/// - `auto_full_bleed = true` 时，靠近画布四边（12% 内）自动贴边，消除四周暗边导致的木头画框；
/// - 单排水平布局（常见并排双人/三人）自动按角色中心线留柔和重叠渐变，消除竖线接缝；
/// - 外边缘羽化严格强制为 0。
pub fn compute_region_mask_rects(
    regions: &[&MultiRegion],
    canvas_w: i64,
    canvas_h: i64,
    auto_full_bleed: bool,
) -> Vec<RegionMaskRect> {
    let cw = canvas_w.max(16);
    let ch = canvas_h.max(16);
    let cwf = cw as f64;
    let chf = ch as f64;
    if regions.is_empty() {
        return Vec::new();
    }
    if regions.len() == 1 && auto_full_bleed && regions[0].kind == RegionKind::Character {
        return vec![RegionMaskRect {
            x: 0,
            y: 0,
            w: cw,
            h: ch,
            feather_left: 0,
            feather_right: 0,
            feather_top: 0,
            feather_bottom: 0,
        }];
    }

    // 仅对并排角色做中心线无缝切分，避免道具或局部背景打乱角色切分
    let char_indices: Vec<usize> = regions
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind == RegionKind::Character)
        .map(|(i, _)| i)
        .collect();

    let mut out: Vec<RegionMaskRect> = regions
        .iter()
        .map(|r| build_freeform_mask(r.bbox, r.feather, cw, ch, auto_full_bleed))
        .collect();

    if auto_full_bleed && char_indices.len() >= 2 {
        let max_y1 = char_indices
            .iter()
            .map(|&i| regions[i].bbox[0])
            .fold(0.0_f64, f64::max);
        let min_y2 = char_indices
            .iter()
            .map(|&i| regions[i].bbox[2])
            .fold(1.0_f64, f64::min);
        let mut order = char_indices.clone();
        order.sort_by(|&a, &b| {
            let ca = (regions[a].bbox[1] + regions[a].bbox[3]) * 0.5;
            let cb = (regions[b].bbox[1] + regions[b].bbox[3]) * 0.5;
            ca.total_cmp(&cb)
        });
        let centers: Vec<f64> = order
            .iter()
            .map(|&i| (regions[i].bbox[1] + regions[i].bbox[3]) * 0.5)
            .collect();
        let min_gap = centers
            .windows(2)
            .map(|w| w[1] - w[0])
            .fold(f64::INFINITY, f64::min);
        // 仅在真正单排并排（纵向重叠≥25%且中心间距≥10%）时切分中心线，不强拉错位/上下构图
        if (min_y2 - max_y1) >= 0.25 && min_gap >= 0.10 {
            let n = order.len();
            // 如果所有角色本来就接近全高，保持全高；否则保留各自纵向范围（仅贴近顶底时吸附）
            let all_near_full_h = char_indices.iter().all(|&i| {
                let b = regions[i].bbox;
                b[0] <= 0.12 && b[2] >= 0.88
            });
            for pos in 0..n {
                let idx = order[pos];
                let r = regions[idx];
                let b = clamp_bbox(r.bbox);
                let left_bound = if pos == 0 {
                    0.0
                } else {
                    (centers[pos - 1] + centers[pos]) * 0.5
                };
                let right_bound = if pos + 1 == n {
                    1.0
                } else {
                    (centers[pos] + centers[pos + 1]) * 0.5
                };
                let ov_l = if pos == 0 {
                    0.0
                } else {
                    ((centers[pos] - centers[pos - 1]) * 0.10).clamp(0.025, 0.05)
                };
                let ov_r = if pos + 1 == n {
                    0.0
                } else {
                    ((centers[pos + 1] - centers[pos]) * 0.10).clamp(0.025, 0.05)
                };
                let x1 = (left_bound - ov_l).clamp(0.0, 1.0);
                let x2 = (right_bound + ov_r).clamp(x1, 1.0);
                let (y1, y2) = if all_near_full_h {
                    (0.0, 1.0)
                } else {
                    (
                        if b[0] <= 0.12 { 0.0 } else { b[0] },
                        if b[2] >= 0.88 { 1.0 } else { b[2] },
                    )
                };
                let px1 = (x1 * cwf).round().clamp(0.0, (cw - 1) as f64) as i64;
                let px2 = (x2 * cwf).round().clamp((px1 + 1) as f64, cwf) as i64;
                let py1 = (y1 * chf).round().clamp(0.0, (ch - 1) as f64) as i64;
                let py2 = (y2 * chf).round().clamp((py1 + 1) as f64, chf) as i64;
                let pw = (px2 - px1).max(1);
                let ph = (py2 - py1).max(1);
                let user_f = r.feather.clamp(0, 128);
                let seam_l = user_f.min(64);
                let seam_r = user_f.min(64);
                out[idx] = RegionMaskRect {
                    x: px1,
                    y: py1,
                    w: pw,
                    h: ph,
                    feather_left: if px1 == 0 { 0 } else { seam_l.min(pw / 2) },
                    feather_right: if px2 >= cw { 0 } else { seam_r.min(pw / 2) },
                    feather_top: if py1 == 0 { 0 } else { user_f.min(ph / 2) },
                    feather_bottom: if py2 >= ch { 0 } else { user_f.min(ph / 2) },
                };
            }
        }
    }
    out
}

fn build_freeform_mask(
    bbox: [f64; 4],
    feather: i64,
    cw: i64,
    ch: i64,
    auto_full_bleed: bool,
) -> RegionMaskRect {
    let [mut y1, mut x1, mut y2, mut x2] = clamp_bbox(bbox);
    if auto_full_bleed {
        if x1 <= 0.12 {
            x1 = 0.0;
        }
        if y1 <= 0.12 {
            y1 = 0.0;
        }
        if x2 >= 0.88 {
            x2 = 1.0;
        }
        if y2 >= 0.88 {
            y2 = 1.0;
        }
    }
    let cwf = cw as f64;
    let chf = ch as f64;
    let px1 = (x1 * cwf).round().clamp(0.0, (cw - 1) as f64) as i64;
    let py1 = (y1 * chf).round().clamp(0.0, (ch - 1) as f64) as i64;
    let px2 = (x2 * cwf).round().clamp((px1 + 1) as f64, cwf) as i64;
    let py2 = (y2 * chf).round().clamp((py1 + 1) as f64, chf) as i64;
    let pw = (px2 - px1).max(1);
    let ph = (py2 - py1).max(1);
    let f = feather.clamp(0, 128);
    RegionMaskRect {
        x: px1,
        y: py1,
        w: pw,
        h: ph,
        feather_left: if px1 == 0 { 0 } else { f.min(pw / 2) },
        feather_right: if px2 >= cw { 0 } else { f.min(pw / 2) },
        feather_top: if py1 == 0 { 0 } else { f.min(ph / 2) },
        feather_bottom: if py2 >= ch { 0 } else { f.min(ph / 2) },
    }
}

/// 预览结构：展示实际编译到各阶段的文本，方便排错。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompiledMultiPreview {
    pub global_text: String,
    pub background_text: String,
    pub regions: Vec<(String, RegionKind, String)>,
}

pub fn compile_multi_preview(params: &MultiGenerationParams) -> CompiledMultiPreview {
    let mut global_parts = Vec::new();
    if !params.style_prefix.trim().is_empty() {
        global_parts.push(params.style_prefix.trim().to_owned());
    }
    if !params.summary.trim().is_empty() {
        global_parts.push(params.summary.trim().to_owned());
    }
    if !params.schedule.background_prompt.trim().is_empty() {
        global_parts.push(params.schedule.background_prompt.trim().to_owned());
    }
    let global_text = global_parts.join(", ");
    let base_for_region = strip_count_tags(&global_text);

    let bg_text = if params.schedule.background_prompt.trim().is_empty() {
        String::new()
    } else if params.style_prefix.trim().is_empty() {
        params.schedule.background_prompt.trim().to_owned()
    } else {
        format!(
            "{}, {}",
            params.style_prefix.trim(),
            params.schedule.background_prompt.trim()
        )
    };

    let mut active: Vec<&MultiRegion> = params
        .regions
        .iter()
        .filter(|r| r.enabled && !r.compiled_prompt().is_empty())
        .collect();
    active.sort_by_key(|r| r.kind.order());

    let regions = active
        .into_iter()
        .map(|r| {
            let body = r.compiled_prompt();
            let compiled = if base_for_region.is_empty() {
                body
            } else {
                format!("{base_for_region}, {body}")
            };
            (r.name.clone(), r.kind, compiled)
        })
        .collect();

    CompiledMultiPreview {
        global_text,
        background_text: bg_text,
        regions,
    }
}

/// 解析动态提示词（与 `workflow::resolve_dynamic_prompt` 对齐）的占位便捷包装。
pub fn join_non_empty(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/* ------------------------------------------------------------------ *
 * 构图模板库 v2（data/multi_layout_presets.json，热重载）
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, Deserialize)]
pub struct MultiLayoutPresetFile {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub presets: Vec<MultiLayoutPreset>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MultiLayoutPresetItem {
    #[serde(default)]
    pub kind: RegionKind,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub action: String,
    /// 归一化 `[y1, x1, y2, x2]`。
    pub bbox: [f64; 4],
    #[serde(default = "default_weight")]
    pub weight: f64,
    #[serde(default = "default_feather")]
    pub feather: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MultiLayoutPreset {
    pub label: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub suggested_aspect: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub negative_prompt: String,
    #[serde(default)]
    pub background: String,
    #[serde(default)]
    pub items: Vec<MultiLayoutPresetItem>,
}

impl MultiLayoutPreset {
    pub fn effective_category(&self) -> &str {
        let cat = self.category.trim();
        if !cat.is_empty() {
            return cat;
        }
        let char_count = self
            .items
            .iter()
            .filter(|i| i.kind == RegionKind::Character)
            .count();
        match char_count {
            0..=1 => "单人",
            2 => "双人",
            _ => "多人",
        }
    }
}

pub fn parse_multi_layout_presets(text: &str) -> Vec<MultiLayoutPreset> {
    serde_json::from_str::<MultiLayoutPresetFile>(text)
        .map(|f| {
            f.presets
                .into_iter()
                .filter(|p| !p.label.trim().is_empty())
                .collect()
        })
        .unwrap_or_default()
}

pub fn load_multi_layout_presets(path: &Path) -> Vec<MultiLayoutPreset> {
    if let Ok(text) = std::fs::read_to_string(path) {
        let parsed = parse_multi_layout_presets(&text);
        if !parsed.is_empty() {
            return parsed;
        }
    }
    parse_multi_layout_presets(DEFAULT_MULTI_LAYOUT_PRESETS_JSON)
}

fn strip_male_bans(negative: &str) -> String {
    negative
        .split(',')
        .map(str::trim)
        .filter(|tok| {
            let low = tok.to_ascii_lowercase();
            !tok.is_empty() && low != "1boy" && low != "male" && low != "boy"
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 将 v2 构图模板应用到 `MultiGenerationParams`，保留 `style_prefix` 与 LoRA，自动同步推荐画幅比例。
pub fn apply_multi_layout_preset(
    params: &mut MultiGenerationParams,
    preset: &MultiLayoutPreset,
) -> bool {
    let mut regions = Vec::with_capacity(preset.items.len());
    let mut char_idx = 0usize;
    let mut obj_idx = 0usize;
    for (idx, item) in preset.items.iter().enumerate() {
        let (default_name, color) = match item.kind {
            RegionKind::Background => ("局部背景".to_owned(), BG_COLOR.to_owned()),
            RegionKind::Object => {
                obj_idx += 1;
                (format!("道具 {obj_idx}"), OBJECT_COLOR.to_owned())
            }
            RegionKind::Character => {
                let c = palette_color(char_idx).to_owned();
                char_idx += 1;
                (format!("角色 {char_idx}"), c)
            }
        };
        regions.push(MultiRegion {
            id: format!("reg-{}", idx + 1),
            kind: item.kind,
            name: if item.name.trim().is_empty() {
                default_name
            } else {
                item.name.trim().to_owned()
            },
            prompt: item.prompt.trim().to_owned(),
            action: item.action.trim().to_owned(),
            bbox: clamp_bbox(item.bbox),
            weight: item.weight.clamp(0.0, 2.0),
            feather: item.feather.clamp(0, 128),
            color,
            enabled: true,
            lora_name: String::new(),
            lora_strength: 0.85,
        });
    }
    params.regions = regions;
    params.summary = preset.summary.trim().to_owned();
    params.schedule.background_prompt = preset.background.trim().to_owned();

    if !preset.negative_prompt.trim().is_empty() {
        params.base.negative_prompt = preset.negative_prompt.trim().to_owned();
    } else {
        let has_male = preset.effective_category() == "男女"
            || preset.summary.to_ascii_lowercase().contains("1boy")
            || preset
                .items
                .iter()
                .any(|i| i.prompt.to_ascii_lowercase().contains("1boy"));
        if has_male {
            params.base.negative_prompt = strip_male_bans(&params.base.negative_prompt);
        }
    }

    let aspect = preset.suggested_aspect.trim();
    if !aspect.is_empty() {
        let ratio = ratio_for_moss_aspect(aspect);
        let res = params.base.resolution.get_or_insert_with(Default::default);
        res.aspect_ratio = ratio.to_owned();
        params.sync_resolution_canvas();
        true
    } else {
        false
    }
}

fn is_multi_count_tag(low: &str) -> bool {
    if matches!(
        low,
        "multiple girls" | "multiple boys" | "group" | "group portrait" | "group photo"
    ) {
        return true;
    }
    let bytes = low.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 {
        if let Ok(n) = low[..i].parse::<u32>() {
            let rest = low[i..].trim();
            if n >= 2
                && matches!(
                    rest,
                    "girl" | "girls" | "boy" | "boys" | "other" | "others" | "people"
                )
            {
                return true;
            }
        }
    }
    false
}

/// 多人角色分区冲突词剥离：移除 `solo` / `solo focus` 以及 `2girls` / `3boys` 等多人总数词，
/// **保留单人性别标识 `1girl` / `1boy`**。
pub fn strip_solo_and_count_tags(text: &str) -> String {
    text.split(',')
        .map(str::trim)
        .filter(|part| {
            let low = part.to_ascii_lowercase();
            !part.is_empty() && low != "solo" && low != "solo focus" && !is_multi_count_tag(&low)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 旧版 S3.74 误写入的带 `cozy`/`soft curtains` 背景（易让空白区把角色裹进毛毯或枕头）。
pub const LEGACY_S374_POISONED_BG: &str =
    "cozy warm room interior, sunlit window, wooden wall, soft curtains, bokeh";

/// 清爽室内背景（不含 `cozy`/`soft curtains` 等易误触发毛毯/衣物的词）。
pub const CLEAN_ROOM_BG: &str =
    "indoor room, wooden wall, window, natural lighting, shallow depth of field";

/// Pass 2 单角色遮罩精修时剥离容易在单人框内生出第二张脸的双人互动词（保留单人身份/朝向/表情）。
pub fn strip_interaction_for_solo_refine(text: &str) -> String {
    text.split(',')
        .map(str::trim)
        .filter(|part| {
            let low = part.to_ascii_lowercase();
            !part.is_empty()
                && low != "solo"
                && low != "solo focus"
                && !is_multi_count_tag(&low)
                && !matches!(
                    low.as_str(),
                    "yuri"
                        | "yaoi"
                        | "face-to-face"
                        | "kiss"
                        | "kissing"
                        | "french kiss"
                        | "hug"
                        | "hugging"
                        | "hugging waist"
                        | "breast grab"
                        | "groping"
                        | "sitting on desk"
                        | "looking at partner"
                )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// 通用跨角色互斥负向词生成：收集其他启用角色独有、且当前角色未出现的外貌/服饰特征标签，
/// 自动过滤通用人数/姿态/互动/表情词、权重语法及单字大写 LoRA 触发词。
pub fn cross_character_exclusive_tags(mine: &str, others: &[&str]) -> String {
    const COMMON_SKIP: &[&str] = &[
        "1girl",
        "1boy",
        "solo",
        "solo focus",
        "nude",
        "yuri",
        "yaoi",
        "face-to-face",
        "facing left",
        "facing right",
        "gentle smile",
        "smile",
        "smiling",
        "blush",
        "eyes closed",
        "closed eyes",
        "very long hair",
        "long hair",
        "short hair",
        "sidelocks",
        "ahoge",
        "hair between eyes",
        "hair intakes",
        "straight hair",
        "wavy hair",
        "blunt bangs",
        "profile",
        "looking at viewer",
        "looking at partner",
        // 互动/动作/姿势兜底过滤：即使误填进外貌框也绝不塞进另一角色的精修负向
        "kiss",
        "kissing",
        "french kiss",
        "hug",
        "hugging",
        "hugging waist",
        "breast grab",
        "groping",
        "grabbing",
        "sitting",
        "sitting on desk",
        "sitting on bed",
        "standing",
        "lying",
        "on bed",
        "on desk",
    ];
    let mine_set: std::collections::BTreeSet<String> = mine
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for other in others {
        for raw in other.split(',') {
            let tag = raw.trim();
            if tag.is_empty() || tag.contains('(') || tag.contains(':') {
                continue;
            }
            let low = tag.to_ascii_lowercase();
            if mine_set.contains(&low)
                || COMMON_SKIP.contains(&low.as_str())
                || seen.contains(&low)
                || is_multi_count_tag(&low)
            {
                continue;
            }
            // 跳过明显的动作/体位前缀，避免误伤双人互动
            if low.starts_with("kiss")
                || low.starts_with("hug")
                || low.starts_with("sitting ")
                || low.starts_with("lying ")
                || low.starts_with("facing ")
                || low.starts_with("looking ")
            {
                continue;
            }
            // 跳过单字大写触发词（如 Queen / XingMeng）
            if !tag.contains(' ') && tag.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
                continue;
            }
            seen.insert(low.clone());
            out.push(tag.to_owned());
            if matches!(
                low.as_str(),
                "cat ears"
                    | "fox ears"
                    | "wolf ears"
                    | "dog ears"
                    | "rabbit ears"
                    | "bunny ears"
                    | "animal ear fluff"
            ) {
                for syn in ["animal ears", "kemonomimi"] {
                    if !mine_set.contains(syn) && seen.insert(syn.to_owned()) {
                        out.push(syn.to_owned());
                    }
                }
            }
        }
    }
    out.join(", ")
}

/// 智能检查当前多人工作流配置中容易导致“不听话”的常见问题。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MultiLintKind {
    BridgeNonZero,
    RegionEndLow,
    RegionEndTooHigh,
    GlobalMultiLoraWithoutIsolation,
    TwoPassLowersLikeness,
    RefineStepsTooLow,
    NoStyleLoraInRefine,
    CharLoraStrengthHigh,
    CrushedCharBox,
    InjectedBlanketBg,
    SoloInMulti,
    CountInRegion,
    ContradictingExpression,
    ShotPoseMismatch,
    VagueBackground,
    EmptyObject,
    PropOverlapsChars,
    TallAspectForMulti,
    ProseInAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiLintIssue {
    pub kind: MultiLintKind,
    pub message: String,
}

fn split_tags_lower(text: &str) -> Vec<String> {
    text.split(',')
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn multi_lint_issues(params: &MultiGenerationParams) -> Vec<MultiLintIssue> {
    let mut issues = Vec::new();
    let active_chars: Vec<&MultiRegion> = params
        .regions
        .iter()
        .filter(|r| r.enabled && r.kind == RegionKind::Character)
        .collect();
    let multi = active_chars.len() >= 2;

    if multi {
        if params.schedule.bridge_strength > 0.05 {
            issues.push(MultiLintIssue {
                kind: MultiLintKind::BridgeNonZero,
                message: format!(
                    "当前全局桥接 {:.2} 偏高，双人 LoRA 下易导致瞳色/兽耳串味，建议归零（实测亲吻/拥抱 0.00 也更听话）",
                    params.schedule.bridge_strength
                ),
            });
        }
        if params.schedule.region_end < 0.60 {
            issues.push(MultiLintIssue {
                kind: MultiLintKind::RegionEndLow,
                message: format!(
                    "当前分区锁位 {:.2} 偏早，双角色特征容易松散，建议升至 0.65",
                    params.schedule.region_end
                ),
            });
        } else if params.schedule.region_end > 0.70 {
            issues.push(MultiLintIssue {
                kind: MultiLintKind::RegionEndTooHigh,
                message: format!(
                    "当前分区锁位 {:.2} 偏高，后段融合步数太少易画质发硬/光影割裂，建议回调至 0.65",
                    params.schedule.region_end
                ),
            });
        }
        let active_global_loras = params
            .base
            .loras
            .iter()
            .filter(|l| l.active && !l.name.trim().is_empty())
            .count();
        let bound_char_loras = active_chars
            .iter()
            .filter(|r| !r.lora_name.trim().is_empty())
            .count();
        if params.schedule.refine_per_char_lora && bound_char_loras > 0 {
            issues.push(MultiLintIssue {
                kind: MultiLintKind::TwoPassLowersLikeness,
                message: "当前开启了「两步精修（Pass 1 剔除角色 LoRA）」：实测会让角色退化为通用脸且耗时翻倍（~65 s）；推荐关闭改用「单步 + 分区负向隔离（双角色 LoRA 0.65，~31 s，4/4 高度还原）」"
                    .to_owned(),
            });
        } else if !params.schedule.refine_per_char_lora
            && active_global_loras >= 2
            && params
                .base
                .loras
                .iter()
                .filter(|l| l.active && l.strength >= 0.78)
                .count()
                >= 2
        {
            issues.push(MultiLintIssue {
                kind: MultiLintKind::GlobalMultiLoraWithoutIsolation,
                message: "双角色 LoRA 全局权重偏高（≥ 0.78），单步分区负向隔离下建议将角色 LoRA 调至 0.65（实测 4/4 零串耳且还原度最高，~31 s）"
                    .to_owned(),
            });
        }
        if params.schedule.refine_per_char_lora && bound_char_loras > 0 {
            let eff_steps = params.schedule.refine_steps as f64 * params.schedule.refine_denoise;
            if eff_steps < 5.0 {
                issues.push(MultiLintIssue {
                    kind: MultiLintKind::RefineStepsTooLow,
                    message: format!(
                        "Pass 2 有效步数仅约 {:.1} 步（{} × {:.2}），易导致异色瞳/模糊五官，建议提至 14 步 / denoise 0.50",
                        eff_steps, params.schedule.refine_steps, params.schedule.refine_denoise
                    ),
                });
            }
            let bound_norm: Vec<String> = active_chars
                .iter()
                .filter(|r| !r.lora_name.trim().is_empty())
                .map(|r| {
                    r.lora_name
                        .trim()
                        .replace('/', "\\")
                        .trim_end_matches(".safetensors")
                        .to_ascii_lowercase()
                })
                .collect();
            let style_loras = params
                .base
                .loras
                .iter()
                .filter(|l| {
                    if !l.active || l.name.trim().is_empty() {
                        return false;
                    }
                    let n = l
                        .name
                        .trim()
                        .replace('/', "\\")
                        .trim_end_matches(".safetensors")
                        .to_ascii_lowercase();
                    !bound_norm.contains(&n)
                })
                .count();
            if style_loras == 0 {
                issues.push(MultiLintIssue {
                    kind: MultiLintKind::NoStyleLoraInRefine,
                    message: "当前 Pass 1 未启用画风 LoRA（已启用的 LoRA 全部被角色隔离），裸底模易发平/线条偏粗；建议开启 1 个画风 LoRA（约 0.35–0.45）或填写画师词"
                        .to_owned(),
                });
            }
            if active_chars
                .iter()
                .any(|r| !r.lora_name.trim().is_empty() && r.lora_strength >= 0.90)
            {
                issues.push(MultiLintIssue {
                    kind: MultiLintKind::CharLoraStrengthHigh,
                    message:
                        "专属角色 LoRA 强度 ≥ 0.90 在人脸精修框内偏猛，易过曝/串瞳色，建议降至 0.80"
                            .to_owned(),
                });
            }
        }
        let has_solo = active_chars.iter().any(|r| {
            r.prompt.split(',').any(|t| {
                matches!(
                    t.trim().to_ascii_lowercase().as_str(),
                    "solo" | "solo focus"
                )
            })
        });
        if has_solo {
            issues.push(MultiLintIssue {
                kind: MultiLintKind::SoloInMulti,
                message: "多人模式下角色特征含 `solo`（下发时已自动剥离，建议点右侧按钮彻底清理）"
                    .to_owned(),
            });
        }
        let has_multi_count = active_chars.iter().any(|r| {
            r.prompt
                .split(',')
                .any(|t| is_multi_count_tag(&t.trim().to_ascii_lowercase()))
        });
        if has_multi_count {
            issues.push(MultiLintIssue {
                kind: MultiLintKind::CountInRegion,
                message: "角色框内含 `2girls/3boys` 等总数词（总人数应写在「共享场景」）"
                    .to_owned(),
            });
        }
        let ch = params.canvas_height.max(1) as f64;
        let cw = params.canvas_width.max(1) as f64;
        if ch > cw * 1.4 {
            issues.push(MultiLintIssue {
                kind: MultiLintKind::TallAspectForMulti,
                message: format!(
                    "当前竖屏 {}×{} 偏窄，双人并排易上下堆叠/裁掉道具，建议改用 4:3 或 16:9",
                    params.canvas_width, params.canvas_height
                ),
            });
        }
        let bg_trim = params.schedule.background_prompt.trim();
        let bg_words = bg_trim.split([',', ' ']).filter(|s| !s.is_empty()).count();
        if bg_trim.eq_ignore_ascii_case(LEGACY_S374_POISONED_BG) {
            issues.push(MultiLintIssue {
                kind: MultiLintKind::InjectedBlanketBg,
                message: "检测到旧版一键优化写入的 `cozy`/`soft curtains` 背景，易把角色裹进毛毯或枕头，建议换为清爽室内背景"
                    .to_owned(),
            });
        } else if bg_trim.is_empty() || bg_words <= 1 {
            issues.push(MultiLintIssue {
                kind: MultiLintKind::VagueBackground,
                message: "背景环境过于简略（如仅 `Room`），建议补足室内光线/窗景等描述以稳住构图"
                    .to_owned(),
            });
        }
    }

    let summary_low = params.summary.to_ascii_lowercase();
    let short_shot = summary_low.contains("upper body")
        || summary_low.contains("close-up")
        || summary_low.contains("portrait");
    let mut reported_shot_mismatch = false;

    for (idx, r) in params.regions.iter().enumerate().filter(|(_, r)| r.enabled) {
        if r.kind != RegionKind::Character && r.prompt.trim().is_empty() {
            issues.push(MultiLintIssue {
                kind: MultiLintKind::EmptyObject,
                message: format!("「{}」描述为空，生成时会被跳过", r.name),
            });
        }
        if r.kind == RegionKind::Object && multi && !r.prompt.trim().is_empty() {
            let overlaps = active_chars
                .iter()
                .any(|c| bbox_overlap_ratio(c.bbox, r.bbox) >= 0.35);
            if overlaps {
                issues.push(MultiLintIssue {
                    kind: MultiLintKind::PropOverlapsChars,
                    message: format!("「{}」与角色框重叠较大，容易互相抢权重导致不听话", r.name),
                });
            }
        }
        if r.kind == RegionKind::Character {
            let box_h = (r.bbox[2] - r.bbox[0]).max(0.0);
            if box_h < 0.65 && !is_stacked_char_row(&params.regions, idx) {
                issues.push(MultiLintIssue {
                    kind: MultiLintKind::CrushedCharBox,
                    message: format!(
                        "「{}」画框高度仅 {:.0}%，角色会被压扁并在下方空白区乱生毛毯/杂物，建议恢复至 80%–100%",
                        r.name,
                        box_h * 100.0
                    ),
                });
            }
            let combined_low = r.compiled_prompt().to_ascii_lowercase();
            let tags = split_tags_lower(&combined_low);
            let has_expr_none = tags
                .iter()
                .any(|t| t == "expressionless" || t == "blank stare" || t == "emotionless");
            let has_smile = tags.iter().any(|t| {
                t.contains("smile")
                    || t.contains("smiling")
                    || t.contains("laugh")
                    || t.contains("grin")
            });
            let has_eyes_closed = tags
                .iter()
                .any(|t| t == "eyes closed" || t == "closed eyes");
            let has_looking = tags
                .iter()
                .any(|t| t.contains("looking at partner") || t.contains("looking at viewer"));
            if (has_expr_none && has_smile) || (has_eyes_closed && has_looking) {
                issues.push(MultiLintIssue {
                    kind: MultiLintKind::ContradictingExpression,
                    message: format!(
                        "「{}」同时写了冲突表情/眼神（如 `expressionless`+`smile` 或 `eyes closed`+`looking at`）",
                        r.name
                    ),
                });
            }
            if !reported_shot_mismatch
                && short_shot
                && (combined_low.contains("sitting on")
                    || combined_low.contains("full body")
                    || combined_low.contains("legs")
                    || combined_low.contains("feet"))
            {
                issues.push(MultiLintIssue {
                    kind: MultiLintKind::ShotPoseMismatch,
                    message:
                        "共享场景写了半身/特写（`upper body`/`close-up`），与角色坐姿/下身描述冲突，建议改为 `cowboy shot`"
                            .to_owned(),
                });
                reported_shot_mismatch = true;
            }
            let act_low = r.action.to_ascii_lowercase();
            if act_low.contains("your partner")
                || act_low.contains("other person")
                || act_low.contains("another's")
                || act_low.contains("kneading_(behavior)")
            {
                issues.push(MultiLintIssue {
                    kind: MultiLintKind::ProseInAction,
                    message: format!(
                        "「{}」行为含自然语言短语，SDXL 更听懂 Danbooru 标签（如 kissing, hugging waist, breast grab）",
                        r.name
                    ),
                });
            }
        }
    }
    issues
}

/// 一键应用实测推荐的双人调度参数（锁位 0.65 / 桥接 0.00）。
pub fn apply_recommended_schedule(params: &mut MultiGenerationParams) {
    params.schedule.region_end = DEFAULT_REGION_END;
    params.schedule.bridge_strength = DEFAULT_BRIDGE_STRENGTH;
}

/// 一键把共享场景里的半身/特写景别调整为 `cowboy shot`，避免与坐姿/桌面道具冲突。
pub fn fix_shot_for_pose(params: &mut MultiGenerationParams) {
    let mut parts: Vec<String> = params
        .summary
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let low = s.to_ascii_lowercase();
            if matches!(low.as_str(), "upper body" | "close-up" | "portrait") {
                "cowboy shot".to_owned()
            } else {
                s.to_owned()
            }
        })
        .collect();
    // 去重 cowboy shot
    let mut seen_cowboy = false;
    parts.retain(|p| {
        if p.eq_ignore_ascii_case("cowboy shot") {
            if seen_cowboy {
                return false;
            }
            seen_cowboy = true;
        }
        true
    });
    params.summary = parts.join(", ");
}

/// 将常见自然语言行为短语规范化为 SDXL 更容易执行的 Danbooru 标签。
pub fn normalize_prose_action_tags(params: &mut MultiGenerationParams) {
    const REPLACEMENTS: [(&str, &str); 10] = [
        ("kiss your partner", "kissing"),
        ("embrace the other person's waist", "hugging waist"),
        ("hands on another's breast", "breast grab"),
        ("hand on another's breast", "breast grab"),
        ("kneading_(behavior)", "groping"),
        ("smiling softly", "gentle smile"),
        ("sitting on the desk", "sitting on desk"),
        ("sit on the desk", "sitting on desk"),
        ("look at your partner", "looking at partner"),
        ("hug your partner", "hugging"),
    ];
    for r in &mut params.regions {
        if r.kind != RegionKind::Character {
            continue;
        }
        let mapped: Vec<String> = r
            .action
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| {
                let low = s.to_ascii_lowercase();
                for (from, to) in REPLACEMENTS {
                    if low == from {
                        return to.to_owned();
                    }
                }
                s.to_owned()
            })
            .collect();
        r.action = mapped.join(", ");
    }
}

/// 清理同一角色内部的冲突表情（保留更强动作意图：有笑/吻则去 `expressionless`；有闭眼则去 `looking at`）。
pub fn clean_contradicting_expressions(params: &mut MultiGenerationParams) {
    for r in &mut params.regions {
        if r.kind != RegionKind::Character {
            continue;
        }
        let combined = r.compiled_prompt().to_ascii_lowercase();
        let tags = split_tags_lower(&combined);
        let has_smile = tags.iter().any(|t| {
            t.contains("smile") || t.contains("smiling") || t.contains("kiss") || t.contains("grin")
        });
        let has_eyes_closed = tags
            .iter()
            .any(|t| t == "eyes closed" || t == "closed eyes");
        let strip_expr = |src: &str| -> String {
            src.split(',')
                .map(str::trim)
                .filter(|s| {
                    if s.is_empty() {
                        return false;
                    }
                    let low = s.to_ascii_lowercase();
                    if has_smile
                        && matches!(
                            low.as_str(),
                            "expressionless" | "blank stare" | "emotionless"
                        )
                    {
                        return false;
                    }
                    if has_eyes_closed
                        && (low.contains("looking at partner") || low.contains("looking at viewer"))
                    {
                        return false;
                    }
                    true
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        r.prompt = strip_expr(&r.prompt);
        r.action = strip_expr(&r.action);
    }
}

/// 一键修复所有可安全自动优化的问题。
pub fn fix_all_lint_issues(params: &mut MultiGenerationParams) {
    let active_chars = params
        .regions
        .iter()
        .filter(|r| r.enabled && r.kind == RegionKind::Character)
        .count();
    if active_chars >= 2 {
        apply_recommended_schedule(params);
    }
    if params.schedule.refine_per_char_lora {
        let eff = params.schedule.refine_steps as f64 * params.schedule.refine_denoise;
        if eff < 5.0 {
            params.schedule.refine_steps = default_refine_steps();
            if params.schedule.refine_denoise < default_refine_denoise() {
                params.schedule.refine_denoise = default_refine_denoise();
            }
        }
        for r in &mut params.regions {
            if r.enabled
                && r.kind == RegionKind::Character
                && !r.lora_name.trim().is_empty()
                && r.lora_strength >= 0.90
            {
                r.lora_strength = default_lora_strength();
            }
        }
    }
    clean_region_conflict_tags(params);
    normalize_prose_action_tags(params);
    clean_contradicting_expressions(params);
    lift_chars_above_bottom_props(params);
    let summary_low = params.summary.to_ascii_lowercase();
    let short_shot = summary_low.contains("upper body")
        || summary_low.contains("close-up")
        || summary_low.contains("portrait");
    let needs_cowboy = short_shot
        && params.regions.iter().any(|r| {
            let c = r.compiled_prompt().to_ascii_lowercase();
            r.enabled && r.kind == RegionKind::Character && c.contains("sitting on")
        });
    if needs_cowboy {
        fix_shot_for_pose(params);
    }
    // 若用户存档里残留的是 S3.74 误写入的带 `cozy`/`soft curtains` 背景，精准替换为清爽室内背景；
    // 其他任何自定义背景词均绝不擅自覆盖。
    if params
        .schedule
        .background_prompt
        .trim()
        .eq_ignore_ascii_case(LEGACY_S374_POISONED_BG)
    {
        params.schedule.background_prompt = CLEAN_ROOM_BG.to_owned();
    }
}

/// 一键修复 `SoloInMulti` / `CountInRegion` 冲突词。
pub fn clean_region_conflict_tags(params: &mut MultiGenerationParams) {
    let active_chars = params
        .regions
        .iter()
        .filter(|r| r.enabled && r.kind == RegionKind::Character)
        .count();
    for r in &mut params.regions {
        if r.kind == RegionKind::Character {
            r.prompt = if active_chars >= 2 {
                strip_solo_and_count_tags(&r.prompt)
            } else {
                strip_count_tags(&r.prompt)
            };
        }
    }
}

/// 判断角色框是否为「上下整宽行」分区的一员（如传教士/骑乘位的上下叠放构图）。
/// 上下叠放的行高约 52%，属于正常布局，不应被当成被压扁的角色框。
fn is_stacked_char_row(regions: &[MultiRegion], idx: usize) -> bool {
    let Some(r) = regions.get(idx) else {
        return false;
    };
    if !r.enabled || r.kind != RegionKind::Character {
        return false;
    }
    if r.bbox[1] > 0.02 || r.bbox[3] < 0.98 {
        return false;
    }
    let cy = (r.bbox[0] + r.bbox[2]) / 2.0;
    regions.iter().enumerate().any(|(j, other)| {
        j != idx
            && other.enabled
            && other.kind == RegionKind::Character
            && other.bbox[1] <= 0.02
            && other.bbox[3] >= 0.98
            && other.bbox[2] > r.bbox[0]
            && r.bbox[2] > other.bbox[0]
            && ((other.bbox[0] + other.bbox[2]) / 2.0 - cy).abs() >= 0.15
    })
}

/// 自动整理底部道具与角色框避让（并修复旧版 S3.74 已压扁的角色框）：
/// - 若存在贴底道具且伸得过高（`y1 < 0.72`），归位为底部全宽条 `[0.74, 0.0, 1.0, 1.0]`；
/// - 有底部道具时，角色底边统一规整到 `0.80`（过大则收、已被压扁则**恢复**到 `0.80`）；
/// - 无底部道具时，若角色被压扁（高度 `< 0.65`），自动恢复至 `y2 = 1.0` 全高；
/// - 上下整宽行分区的叠放构图（约 52% 行高）保持原样，不展开为全高。
pub fn lift_chars_above_bottom_props(params: &mut MultiGenerationParams) {
    let stacked: Vec<bool> = (0..params.regions.len())
        .map(|i| is_stacked_char_row(&params.regions, i))
        .collect();
    let mut touched_bottom_prop = false;
    let mut top_prop = 1.0_f64;
    for r in &mut params.regions {
        if r.enabled && r.kind == RegionKind::Object && r.bbox[2] >= 0.85 {
            if r.bbox[0] < 0.72 {
                r.bbox = clamp_bbox([0.74, 0.0, 1.0, 1.0]);
            }
            top_prop = top_prop.min(r.bbox[0]);
            touched_bottom_prop = true;
        }
    }
    if touched_bottom_prop && top_prop < 0.95 {
        let target_y2 = (top_prop + 0.06).clamp(0.78, 0.95);
        for (i, r) in params.regions.iter_mut().enumerate() {
            if r.enabled && r.kind == RegionKind::Character && !stacked[i] {
                let h = (r.bbox[2] - r.bbox[0]).max(0.0);
                if r.bbox[2] > target_y2 || h < 0.65 {
                    r.bbox[2] = round3(target_y2.max(r.bbox[0] + 0.65).min(1.0));
                    r.bbox = clamp_bbox(r.bbox);
                }
            }
        }
    } else {
        for (i, r) in params.regions.iter_mut().enumerate() {
            if r.enabled
                && r.kind == RegionKind::Character
                && !stacked[i]
                && (r.bbox[2] - r.bbox[0]) < 0.65
            {
                r.bbox[2] = 1.0;
                r.bbox = clamp_bbox(r.bbox);
            }
        }
    }
}

/* ------------------------------------------------------------------ *
 * 从零一键填充（Quick Build）预设与生成器（S3.73 扩充版）
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickCast {
    SoloGirl,
    SoloBoy,
    DuoGirls,
    DuoCouple,
    DuoBoys,
    TrioGirls,
    QuadGirls,
}

impl QuickCast {
    pub const ALL: [QuickCast; 7] = [
        QuickCast::DuoGirls,
        QuickCast::DuoCouple,
        QuickCast::DuoBoys,
        QuickCast::TrioGirls,
        QuickCast::QuadGirls,
        QuickCast::SoloGirl,
        QuickCast::SoloBoy,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            QuickCast::SoloGirl => "单人女",
            QuickCast::SoloBoy => "单人男",
            QuickCast::DuoGirls => "双人女女",
            QuickCast::DuoCouple => "双人男女",
            QuickCast::DuoBoys => "双人男男",
            QuickCast::TrioGirls => "三人合影",
            QuickCast::QuadGirls => "四人合影",
        }
    }

    pub fn count(self) -> usize {
        match self {
            QuickCast::SoloGirl | QuickCast::SoloBoy => 1,
            QuickCast::DuoGirls | QuickCast::DuoCouple | QuickCast::DuoBoys => 2,
            QuickCast::TrioGirls => 3,
            QuickCast::QuadGirls => 4,
        }
    }

    pub fn summary_count_tags(self) -> &'static str {
        match self {
            QuickCast::SoloGirl => "1girl, solo",
            QuickCast::SoloBoy => "1boy, solo",
            QuickCast::DuoGirls => "2girls, yuri",
            QuickCast::DuoCouple => "1girl, 1boy, couple",
            QuickCast::DuoBoys => "2boys, yaoi",
            QuickCast::TrioGirls => "3girls, group portrait",
            QuickCast::QuadGirls => "4girls, group portrait",
        }
    }

    pub fn suggested_aspect(self) -> &'static str {
        match self {
            QuickCast::SoloGirl | QuickCast::SoloBoy => "2:3",
            QuickCast::DuoGirls | QuickCast::DuoCouple | QuickCast::DuoBoys => "4:3",
            QuickCast::TrioGirls => "16:9",
            QuickCast::QuadGirls => "21:9",
        }
    }

    pub fn has_male(self) -> bool {
        matches!(
            self,
            QuickCast::SoloBoy | QuickCast::DuoCouple | QuickCast::DuoBoys
        )
    }

    pub fn is_boy_slot(self, idx: usize) -> bool {
        match self {
            QuickCast::SoloBoy | QuickCast::DuoBoys => true,
            QuickCast::DuoCouple => idx == 0,
            _ => false,
        }
    }
}

pub const QUICK_INTERACTIONS: [(&str, &str, &str, &str, f64, i64); 11] = [
    (
        "并肩看镜头",
        "standing side by side",
        "looking at viewer, gentle smile",
        "looking at viewer, smiling",
        0.0,
        44,
    ),
    (
        "对视微笑",
        "face-to-face",
        "facing right, gentle smile, looking at partner",
        "facing left, smiling softly, looking at partner",
        0.0,
        48,
    ),
    (
        "侧脸亲吻",
        "kiss, lips touching, side view, profile, face-to-face",
        "facing right, profile, eyes closed, leaning forward",
        "facing left, profile, eyes closed, blushing, leaning forward",
        0.0,
        56,
    ),
    (
        "拥抱贴颊",
        "hug, cheek-to-cheek, close together, warm embrace",
        "facing right, embracing partner, eyes closed, peaceful smile",
        "facing left, blushing, smiling brightly, leaning in",
        0.0,
        56,
    ),
    (
        "背后拥抱",
        "hug from behind, intimate, close together",
        "embracing from behind, resting chin on shoulder, smiling",
        "blushing, looking down shyly, hands over arms",
        0.0,
        56,
    ),
    (
        "牵手漫步",
        "walking together, holding hands",
        "walking, gentle smile, looking at partner",
        "walking close, shy smile, looking at viewer",
        0.0,
        48,
    ),
    (
        "靠肩坐着",
        "sitting side by side, head on shoulder, cozy",
        "sitting, calm gentle smile",
        "sitting, leaning head on shoulder, eyes closed, peaceful",
        0.0,
        48,
    ),
    (
        "面对面坐",
        "sitting face-to-face, across table, conversing",
        "sitting, facing right, leaning forward, smiling",
        "sitting, facing left, resting chin on hand, gentle smile",
        0.0,
        48,
    ),
    (
        "背靠背",
        "back-to-back, cool composition",
        "facing left, confident smirk, arms crossed",
        "facing right, calm expression, looking over shoulder",
        0.0,
        40,
    ),
    (
        "背影看景",
        "from behind, standing close together, looking away",
        "back view, hands relaxed, looking ahead",
        "back view, head leaning slightly toward partner",
        0.0,
        48,
    ),
    (
        "递物 / 喂食",
        "sharing food, feeding, close interaction",
        "facing right, holding spoon, gentle smile",
        "facing left, blushing, mouth open slightly, happy",
        0.0,
        52,
    ),
];

pub const QUICK_SHOTS: [(&str, &str); 5] = [
    ("大特写", "extreme close-up, face focus"),
    ("特写", "close-up"),
    ("半身", "upper body"),
    ("七分", "cowboy shot"),
    ("全身", "full body"),
];

pub const QUICK_ANGLES: [(&str, &str); 5] = [
    ("默认机位", ""),
    ("平视", "eye level, straight-on"),
    ("俯视", "from above, high angle"),
    ("仰视", "from below, low angle"),
    ("侧视", "from side, profile"),
];

pub const QUICK_LIGHTINGS: [(&str, &str); 6] = [
    ("默认光影", ""),
    (
        "明亮日光",
        "bright daylight, crisp shadows, natural lighting",
    ),
    (
        "黄金夕阳",
        "golden hour, warm sunset light, glowing rim light",
    ),
    (
        "暖灯室内",
        "warm ambient lamp light, cozy shadows, soft bokeh",
    ),
    ("月夜霓虹", "moonlight, neon glow, cinematic night lighting"),
    (
        "逆光轮廓",
        "backlighting, dramatic rim light, luminous hair",
    ),
];

pub const QUICK_BACKGROUNDS: [(&str, &str); 16] = [
    (
        "夕阳咖啡馆",
        "cozy cafe interior, sunlit window, warm golden bokeh, wooden wall, soft curtains",
    ),
    (
        "阳光窗边",
        "sunlit room by sheer white curtains, floating dust motes, gentle golden rays",
    ),
    (
        "温馨卧室",
        "cozy sunlit bedroom, soft pillows, linen bedding, sheer curtains, warm interior",
    ),
    (
        "校园天台",
        "japanese high school rooftop, chain-link fence, vast blue sky with cumulus clouds",
    ),
    (
        "教室课桌",
        "anime high school classroom, wooden desks, chalkboard, afternoon window light",
    ),
    (
        "樱花公园",
        "blooming cherry blossom park, falling petals, soft blue spring sky, sunny bokeh",
    ),
    (
        "雨夜街道",
        "rainy city street at dusk, glowing shopfronts, wet pavement reflections, neon bokeh",
    ),
    (
        "海边夕阳",
        "sunny ocean beach at sunset, sparkling sea waves, orange and pink sky, distant clouds",
    ),
    (
        "古典图书馆",
        "grand classic library, tall wooden bookshelves, warm desk lamp, dust motes in sunlight",
    ),
    (
        "日式和室",
        "traditional japanese tatami room, shoji sliding doors, warm lantern light, garden view",
    ),
    (
        "温泉浴池",
        "outdoor hot spring onsen, rising steam, bamboo fence, stone rocks, evening lanterns",
    ),
    (
        "森林花海",
        "sun-dappled enchanted forest, blooming wildflowers, dappled light rays, lush greenery",
    ),
    (
        "古风庭院",
        "classical chinese courtyard garden, wooden pavilion, weeping willow, lantern reflection",
    ),
    (
        "霓虹都市",
        "cyberpunk night alley, glowing pink and cyan neon signs, rain-slicked street",
    ),
    (
        "阳台夜景",
        "high-rise balcony overlooking dazzling city night skyline, starry dark blue sky",
    ),
    (
        "极简棚拍",
        "minimalist clean studio backdrop, subtle spotlight rim lighting, soft depth of field",
    ),
];

pub const QUICK_PROPS: [(&str, &str); 5] = [
    ("无道具", ""),
    (
        "木质书桌",
        "wooden desk, open notebook, coffee mug, warm desk lamp",
    ),
    (
        "茶点桌",
        "tiered cake stand with macarons and strawberries, porcelain teapot, lace tablecloth",
    ),
    (
        "花束",
        "bouquet of fresh roses and baby's breath, wrapped in kraft paper",
    ),
    (
        "沙发床沿",
        "plush beige sofa edge, knit throw blanket, soft cushions",
    ),
];

pub const QUICK_ACTION_CHIPS: [(&str, &str); 6] = [
    ("面向右", "facing right"),
    ("面向左", "facing left"),
    ("看镜头", "looking at viewer"),
    ("闭眼", "eyes closed"),
    ("微笑", "smiling"),
    ("脸红", "blushing"),
];

const QUICK_SAMPLE_GIRLS: [(&str, &str); 4] = [
    (
        "红发少女",
        "1girl, crimson red hair, long wavy hair, amber eyes, white ruffled blouse, black ribbon",
    ),
    (
        "蓝发少女",
        "1girl, ice blue hair, short bob hair, emerald green eyes, navy sailor uniform, yellow scarf",
    ),
    (
        "金发少女",
        "1girl, honey blonde hair, side ponytail, blue eyes, cream knit cardigan, pleated skirt",
    ),
    (
        "黑发少女",
        "1girl, jet black hair, long straight hair, violet eyes, dark blazer, red bow tie",
    ),
];

const QUICK_SAMPLE_BOYS: [(&str, &str); 2] = [
    (
        "黑发少年",
        "1boy, dark navy short hair, crisp white dress shirt, rolled sleeves, dark trousers",
    ),
    (
        "银发少年",
        "1boy, silver messy short hair, golden eyes, black turtleneck sweater, grey coat",
    ),
];

const CLEAN_NEGATIVE_BASE: &str = "worst quality, low quality, blurry, jpeg artifacts, bad anatomy, bad hands, extra fingers, missing fingers, extra arms, extra person, multiple views, split screen, comic panel, border, frame, text, watermark, signature";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickBuildConfig {
    pub cast: QuickCast,
    pub interaction_idx: usize,
    pub shot_idx: usize,
    pub angle_idx: usize,
    pub lighting_idx: usize,
    pub background_idx: usize,
    pub custom_background: String,
    pub prop_idx: usize,
    /// 为 `true` 时保留现有角色的外貌特征（`prompt`），只重写结构/场景/行为。
    pub keep_existing_features: bool,
    /// 为 `true` 时给空/新角色填入干净示例外貌；为 `false` 时只填 `1girl`/`1boy` 骨架。
    pub fill_sample_features: bool,
    /// 为 `true` 时同步推荐画幅比例。
    pub sync_aspect: bool,
}

impl Default for QuickBuildConfig {
    fn default() -> Self {
        Self {
            cast: QuickCast::DuoGirls,
            interaction_idx: 1,
            shot_idx: 2,
            angle_idx: 0,
            lighting_idx: 0,
            background_idx: 0,
            custom_background: String::new(),
            prop_idx: 0,
            keep_existing_features: false,
            fill_sample_features: true,
            sync_aspect: true,
        }
    }
}

/// 一键向标签串中追加或移除指定 tag（去重、大小写不敏感）。
pub fn toggle_prompt_tag(current: &str, tag: &str) -> String {
    let target = tag.trim();
    if target.is_empty() {
        return current.to_owned();
    }
    let mut parts: Vec<String> = current
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if let Some(pos) = parts.iter().position(|p| p.eq_ignore_ascii_case(target)) {
        parts.remove(pos);
    } else {
        parts.push(target.to_owned());
    }
    parts.join(", ")
}

/// 根据 `QuickBuildConfig` 一键构建完整干净的多人工作流骨架（保留 `style_prefix` 与 LoRA）。
pub fn apply_quick_build(params: &mut MultiGenerationParams, cfg: &QuickBuildConfig) {
    let (_, inter_tag, act_left, act_right, bridge, feather) =
        QUICK_INTERACTIONS[cfg.interaction_idx.min(QUICK_INTERACTIONS.len() - 1)];
    let (_, shot_tag) = QUICK_SHOTS[cfg.shot_idx.min(QUICK_SHOTS.len() - 1)];
    let (_, angle_tag) = QUICK_ANGLES[cfg.angle_idx.min(QUICK_ANGLES.len() - 1)];
    let (_, light_tag) = QUICK_LIGHTINGS[cfg.lighting_idx.min(QUICK_LIGHTINGS.len() - 1)];
    let (_, bg_preset_tag) = QUICK_BACKGROUNDS[cfg.background_idx.min(QUICK_BACKGROUNDS.len() - 1)];
    let bg_tag = if cfg.custom_background.trim().is_empty() {
        bg_preset_tag
    } else {
        cfg.custom_background.trim()
    };
    let (prop_lbl, prop_tag) = QUICK_PROPS[cfg.prop_idx.min(QUICK_PROPS.len() - 1)];
    let has_prop = !prop_tag.is_empty();

    let count = cfg.cast.count();
    let existing_chars: Vec<MultiRegion> = params
        .regions
        .iter()
        .filter(|r| r.kind == RegionKind::Character)
        .cloned()
        .collect();

    let step = 1.0 / count as f64;
    let overlap = if count > 1 { 0.03 } else { 0.0 };
    // 带底部道具时自动抬高角色框底边，避免道具框压住角色下半身
    let char_y2 = if has_prop { 0.80 } else { 1.0 };
    let mut regions = Vec::with_capacity(count + usize::from(has_prop));
    for i in 0..count {
        let is_boy = cfg.cast.is_boy_slot(i);
        let (default_name, sample_feat) = if is_boy {
            QUICK_SAMPLE_BOYS[i % QUICK_SAMPLE_BOYS.len()]
        } else {
            QUICK_SAMPLE_GIRLS[i % QUICK_SAMPLE_GIRLS.len()]
        };
        let existing = existing_chars.get(i);
        let kept_prompt = existing
            .filter(|_| cfg.keep_existing_features)
            .map(|r| r.prompt.trim())
            .filter(|s| !s.is_empty());
        let name = existing
            .filter(|_| cfg.keep_existing_features)
            .map(|r| r.name.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| default_name.to_owned());
        let prompt = if let Some(p) = kept_prompt {
            if count >= 2 {
                strip_solo_and_count_tags(p)
            } else {
                p.to_owned()
            }
        } else if cfg.fill_sample_features {
            sample_feat.to_owned()
        } else if is_boy {
            "1boy".to_owned()
        } else {
            "1girl".to_owned()
        };
        let action = if count == 1 {
            "looking at viewer, gentle smile".to_owned()
        } else if i == 0 {
            act_left.to_owned()
        } else if i == count - 1 {
            act_right.to_owned()
        } else {
            "looking at viewer, smiling".to_owned()
        };
        let x1 = (step * i as f64 - if i == 0 { 0.0 } else { overlap }).max(0.0);
        let x2 = (step * (i + 1) as f64 + if i + 1 == count { 0.0 } else { overlap }).min(1.0);
        regions.push(MultiRegion {
            id: format!("reg-{}", i + 1),
            kind: RegionKind::Character,
            name,
            prompt,
            action,
            bbox: clamp_bbox([0.0, x1, char_y2, x2]),
            weight: 1.0,
            feather: if count == 1 { 0 } else { feather },
            color: palette_color(i).to_owned(),
            enabled: true,
            lora_name: String::new(),
            lora_strength: 0.85,
        });
    }

    if has_prop {
        regions.push(MultiRegion {
            id: format!("reg-{}", count + 1),
            kind: RegionKind::Object,
            name: prop_lbl.to_owned(),
            prompt: prop_tag.to_owned(),
            action: String::new(),
            bbox: [0.68, 0.14, 1.0, 0.86],
            weight: 0.90,
            feather: 36,
            color: OBJECT_COLOR.to_owned(),
            enabled: true,
            lora_name: String::new(),
            lora_strength: 0.85,
        });
    }

    params.regions = regions;
    params.summary = join_non_empty(&[
        cfg.cast.summary_count_tags(),
        inter_tag,
        shot_tag,
        angle_tag,
        light_tag,
    ]);
    params.schedule.background_prompt = bg_tag.to_owned();
    params.schedule.region_end = DEFAULT_REGION_END;
    params.schedule.bridge_strength = if count == 1 { 0.0 } else { bridge };
    params.schedule.auto_full_bleed = true;

    let mut neg = if params.base.negative_prompt.trim().is_empty() {
        CLEAN_NEGATIVE_BASE.to_owned()
    } else {
        params.base.negative_prompt.clone()
    };
    if cfg.cast.has_male() {
        neg = strip_male_bans(&neg);
    }
    params.base.negative_prompt = neg;

    if cfg.sync_aspect {
        let ratio = ratio_for_moss_aspect(cfg.cast.suggested_aspect());
        let res = params.base.resolution.get_or_insert_with(Default::default);
        res.aspect_ratio = ratio.to_owned();
        params.sync_resolution_canvas();
    }
}

/// 供 `workflow.rs` 或其它调用方使用的空 wildcards 映射。
pub fn empty_wildcards() -> BTreeMap<String, Vec<String>> {
    BTreeMap::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_params_roundtrip_cleanly() {
        let params = default_multi_params();
        let json = serde_json::to_value(&params).unwrap();
        assert!(json.get("regions").is_some());
        assert!(json.get("summary").is_some());
        assert!(json.get("schedule").is_some());
        assert!(json.get("syntaxMode").is_none());
        assert!(json.get("fusionMode").is_none());
        assert!(json.get("characters").is_none());
        let parsed: MultiGenerationParams = serde_json::from_value(json).unwrap();
        assert_eq!(parsed, params);
    }

    #[test]
    fn bbox_drag_supports_all_eight_handles_and_move() {
        let orig = [0.2, 0.2, 0.8, 0.8];
        let moved = apply_bbox_drag(orig, BoxHandle::Move, 0.5, -0.5);
        assert_eq!(moved, [0.0, 0.4, 0.6, 1.0]);

        let n = apply_bbox_drag(orig, BoxHandle::N, 0.0, 0.1);
        assert_eq!(n, [0.3, 0.2, 0.8, 0.8]);

        let se = apply_bbox_drag(orig, BoxHandle::Se, 0.1, 0.1);
        assert_eq!(se, [0.2, 0.2, 0.9, 0.9]);

        let nw = apply_bbox_drag(orig, BoxHandle::Nw, 1.0, 1.0);
        assert!(nw[2] - nw[0] >= MIN_BOX_SIZE - 1e-6);
        assert!(nw[3] - nw[1] >= MIN_BOX_SIZE - 1e-6);
    }

    #[test]
    fn region_masks_snap_outer_edges_and_zero_outer_feather() {
        let a = MultiRegion {
            id: "a".into(),
            kind: RegionKind::Character,
            name: "L".into(),
            prompt: "red hair".into(),
            action: "smiling".into(),
            bbox: [0.04, 0.05, 0.94, 0.50],
            weight: 1.0,
            feather: 48,
            color: "#e17055".into(),
            enabled: true,
            lora_name: String::new(),
            lora_strength: 0.85,
        };
        let b = MultiRegion {
            id: "b".into(),
            kind: RegionKind::Character,
            name: "R".into(),
            prompt: "blue hair".into(),
            action: String::new(),
            bbox: [0.04, 0.50, 0.94, 0.95],
            weight: 1.0,
            feather: 48,
            color: "#60a5fa".into(),
            enabled: true,
            lora_name: String::new(),
            lora_strength: 0.85,
        };
        assert_eq!(a.compiled_prompt(), "red hair, smiling");
        assert_eq!(b.compiled_prompt(), "blue hair");
        let rects = compute_region_mask_rects(&[&a, &b], 1152, 864, true);
        assert_eq!(rects.len(), 2);
        // 左侧贴画布左/上/下边，羽化强制为 0
        assert_eq!(rects[0].x, 0);
        assert_eq!(rects[0].y, 0);
        assert_eq!(rects[0].h, 864);
        assert_eq!(rects[0].feather_left, 0);
        assert_eq!(rects[0].feather_top, 0);
        assert_eq!(rects[0].feather_bottom, 0);
        assert!(rects[0].feather_right > 0);
        // 右侧贴画布右/上/下边，羽化强制为 0
        assert_eq!(rects[1].x + rects[1].w, 1152);
        assert_eq!(rects[1].y, 0);
        assert_eq!(rects[1].h, 864);
        assert_eq!(rects[1].feather_right, 0);
        assert!(rects[1].feather_left > 0);
    }

    #[test]
    fn strip_count_tags_removes_counts_only() {
        let out = strip_count_tags("masterpiece, 2girls, yuri, 3boys, multiple girls, cafe");
        assert_eq!(out, "masterpiece, yuri, cafe");
    }

    #[test]
    fn distribute_characters_even_keeps_objects() {
        let mut p = default_multi_params();
        p.add_region(RegionKind::Object);
        p.distribute_characters_even(3);
        let obj_count = p
            .regions
            .iter()
            .filter(|r| r.kind == RegionKind::Object)
            .count();
        let active_chars = p
            .regions
            .iter()
            .filter(|r| r.kind == RegionKind::Character && r.enabled)
            .count();
        assert_eq!(obj_count, 1);
        assert_eq!(active_chars, 3);
    }

    #[test]
    fn apply_preset_preserves_style_and_loras_and_strips_male_bans() {
        let mut p = default_multi_params();
        p.style_prefix = "artist:my_style".to_owned();
        p.base.negative_prompt = "worst quality, 1boy, male".to_owned();
        let preset = MultiLayoutPreset {
            label: "男女测试".to_owned(),
            category: "男女".to_owned(),
            suggested_aspect: "4:3".to_owned(),
            summary: "1girl, 1boy, walking".to_owned(),
            negative_prompt: String::new(),
            background: "park".to_owned(),
            items: vec![
                MultiLayoutPresetItem {
                    kind: RegionKind::Character,
                    name: "女".to_owned(),
                    prompt: "1girl".to_owned(),
                    action: "smiling".to_owned(),
                    bbox: [0.0, 0.0, 1.0, 0.52],
                    weight: 1.0,
                    feather: 48,
                },
                MultiLayoutPresetItem {
                    kind: RegionKind::Character,
                    name: "男".to_owned(),
                    prompt: "1boy".to_owned(),
                    action: "holding hand".to_owned(),
                    bbox: [0.0, 0.48, 1.0, 1.0],
                    weight: 1.0,
                    feather: 48,
                },
            ],
        };
        assert!(apply_multi_layout_preset(&mut p, &preset));
        assert_eq!(p.style_prefix, "artist:my_style");
        assert!(!p.base.negative_prompt.contains("1boy"));
        assert!(!p.base.negative_prompt.contains("male"));
        assert_eq!(p.schedule.background_prompt, "park");
        assert_eq!(p.regions.len(), 2);
    }

    #[test]
    fn quick_build_couple_sets_facing_bridge_and_strips_male_bans() {
        let mut p = default_multi_params();
        p.style_prefix = "artist:keep_me".to_owned();
        p.base.negative_prompt = "worst quality, 1boy, male".to_owned();
        let cfg = QuickBuildConfig {
            cast: QuickCast::DuoCouple,
            interaction_idx: 2, // 侧脸亲吻
            shot_idx: 2,        // 半身
            angle_idx: 1,       // 平视
            lighting_idx: 2,    // 黄金夕阳
            background_idx: 6,  // 雨夜街道
            custom_background: String::new(),
            prop_idx: 1, // 木质书桌
            keep_existing_features: false,
            fill_sample_features: true,
            sync_aspect: true,
        };
        apply_quick_build(&mut p, &cfg);
        assert_eq!(p.style_prefix, "artist:keep_me");
        assert_eq!(p.regions.len(), 3); // 2 人 + 1 道具
        assert!(p.regions[0].prompt.starts_with("1boy"));
        assert!(p.regions[0].action.contains("facing right"));
        assert!(p.regions[1].prompt.starts_with("1girl"));
        assert!(p.regions[1].action.contains("facing left"));
        assert_eq!(p.regions[2].kind, RegionKind::Object);
        assert!(p.regions[0].bbox[2] <= 0.81);
        assert_eq!(p.schedule.bridge_strength, 0.0);
        assert_eq!(p.schedule.region_end, DEFAULT_REGION_END);
        assert!(!p.base.negative_prompt.contains("1boy"));
        assert!(!p.base.negative_prompt.contains("male"));
        assert!(p.summary.contains("kiss"));
        assert!(p.summary.contains("golden hour"));
        assert!(p.schedule.background_prompt.contains("rainy city street"));
    }

    #[test]
    fn quick_build_keep_features_preserves_user_prompt_and_toggle_tag() {
        let mut p = default_multi_params();
        p.regions[0].prompt = "1girl, solo, purple hair, kimono".to_owned();
        let cfg = QuickBuildConfig {
            cast: QuickCast::DuoGirls,
            interaction_idx: 0,
            shot_idx: 3,
            angle_idx: 0,
            lighting_idx: 0,
            background_idx: 5,
            custom_background: "custom beach".to_owned(),
            prop_idx: 0,
            keep_existing_features: true,
            fill_sample_features: false,
            sync_aspect: false,
        };
        apply_quick_build(&mut p, &cfg);
        // 保留外貌特征时自动去掉多人冲突的 solo
        assert_eq!(p.regions[0].prompt, "1girl, purple hair, kimono");
        assert_eq!(p.schedule.background_prompt, "custom beach");

        let t1 = toggle_prompt_tag("smiling", "facing right");
        assert_eq!(t1, "smiling, facing right");
        let t2 = toggle_prompt_tag(&t1, "Smiling");
        assert_eq!(t2, "facing right");
    }

    #[test]
    fn lint_catches_solo_and_prop_overlap_and_fixes_them() {
        let mut p = default_multi_params();
        p.regions[0].prompt = "1girl, solo, black hair".to_owned();
        p.regions.push(MultiRegion {
            id: "obj".into(),
            kind: RegionKind::Object,
            name: "书桌".into(),
            prompt: "wooden desk".into(),
            action: String::new(),
            bbox: [0.65, 0.0, 1.0, 1.0],
            weight: 0.9,
            feather: 24,
            color: OBJECT_COLOR.into(),
            enabled: true,
            lora_name: String::new(),
            lora_strength: 0.85,
        });
        let issues = multi_lint_issues(&p);
        assert!(issues.iter().any(|i| i.kind == MultiLintKind::SoloInMulti));
        assert!(issues
            .iter()
            .any(|i| i.kind == MultiLintKind::PropOverlapsChars));
        clean_region_conflict_tags(&mut p);
        assert!(!p.regions[0].prompt.contains("solo"));
        lift_chars_above_bottom_props(&mut p);
        assert!(p.regions[0].bbox[2] >= 0.78 && p.regions[0].bbox[2] <= 0.82);
        assert_eq!(p.regions[2].bbox, [0.74, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn fix_all_never_crushes_chars_for_tall_prop_or_overwrites_background() {
        let mut p = default_multi_params();
        p.schedule.background_prompt = "Room".to_owned();
        p.regions.push(MultiRegion {
            id: "desk".into(),
            kind: RegionKind::Object,
            name: "道具 1".into(),
            prompt: "desk".into(),
            action: String::new(),
            bbox: [0.40, 0.51, 1.0, 1.0],
            weight: 0.9,
            feather: 36,
            color: OBJECT_COLOR.into(),
            enabled: true,
            lora_name: String::new(),
            lora_strength: 0.85,
        });
        fix_all_lint_issues(&mut p);
        // 角色高度必须保留 ≥ 78%，不能被压成 46% 窄条
        assert!(p.regions[0].bbox[2] >= 0.78);
        assert!(p.regions[1].bbox[2] >= 0.78);
        // 过高道具被规整为底部全宽条
        assert_eq!(p.regions[2].bbox, [0.74, 0.0, 1.0, 1.0]);
        // 不擅自注入 cozy / soft curtains 覆盖用户背景
        assert_eq!(p.schedule.background_prompt, "Room");
    }

    #[test]
    fn fix_all_recovers_already_crushed_s374_state() {
        let mut p = default_multi_params();
        p.schedule.background_prompt = LEGACY_S374_POISONED_BG.to_owned();
        p.regions[0].bbox = [0.0, 0.0, 0.46, 0.54];
        p.regions[1].bbox = [0.0, 0.46, 0.46, 1.0];
        p.regions.push(MultiRegion {
            id: "desk".into(),
            kind: RegionKind::Object,
            name: "道具 1".into(),
            prompt: "desk".into(),
            action: String::new(),
            bbox: [0.40, 0.51, 1.0, 1.0],
            weight: 0.9,
            feather: 36,
            color: OBJECT_COLOR.into(),
            enabled: true,
            lora_name: String::new(),
            lora_strength: 0.85,
        });
        let issues = multi_lint_issues(&p);
        assert!(issues
            .iter()
            .any(|i| i.kind == MultiLintKind::CrushedCharBox));
        assert!(issues
            .iter()
            .any(|i| i.kind == MultiLintKind::InjectedBlanketBg));
        fix_all_lint_issues(&mut p);
        assert!((p.regions[0].bbox[2] - 0.80).abs() < 0.02);
        assert!((p.regions[1].bbox[2] - 0.80).abs() < 0.02);
        assert_eq!(p.regions[2].bbox, [0.74, 0.0, 1.0, 1.0]);
        assert_eq!(p.schedule.background_prompt, CLEAN_ROOM_BG);
    }

    #[test]
    fn lint_catches_contradictions_schedule_and_fixes_all() {
        let mut p = default_multi_params();
        p.schedule.bridge_strength = 0.2;
        p.schedule.region_end = 0.55;
        p.schedule.background_prompt = "Room".to_owned();
        p.summary = "2girls, yuri, face-to-face, upper body, Room".to_owned();
        p.regions[0].prompt = "1girl, black hair, expressionless".to_owned();
        p.regions[0].action =
            "facing right, gentle smile, looking at partner, Kiss your partner, kneading_(behavior)"
                .to_owned();
        p.regions[1].prompt = "1girl, white hair, eyes closed".to_owned();
        p.regions[1].action =
            "facing left, sitting on the desk, embrace the other person's waist".to_owned();

        let issues = multi_lint_issues(&p);
        for expected in [
            MultiLintKind::BridgeNonZero,
            MultiLintKind::RegionEndLow,
            MultiLintKind::VagueBackground,
            MultiLintKind::ContradictingExpression,
            MultiLintKind::ShotPoseMismatch,
            MultiLintKind::ProseInAction,
        ] {
            assert!(
                issues.iter().any(|i| i.kind == expected),
                "missing expected lint issue: {expected:?}"
            );
        }

        fix_all_lint_issues(&mut p);
        assert_eq!(p.schedule.bridge_strength, 0.0);
        assert_eq!(p.schedule.region_end, 0.65);
        assert!(p.summary.contains("cowboy shot"));
        assert!(!p.summary.contains("upper body"));
        assert!(!p.regions[0].prompt.contains("expressionless"));
        assert!(p.regions[0].action.contains("kissing"));
        assert!(p.regions[0].action.contains("groping"));
        assert!(p.regions[1].action.contains("hugging waist"));
        assert!(p.regions[1].action.contains("sitting on desk"));
        // 一键优化不擅自覆盖用户背景词（避免注入 cozy/curtains 等无关物件）
        assert_eq!(p.schedule.background_prompt, "Room");
    }

    #[test]
    fn cross_character_exclusive_tags_never_leaks_actions() {
        let excl = cross_character_exclusive_tags(
            "Queen, 1girl, black hair, red eyes",
            &[
                "XingMeng, 1girl, white hair, blue eyes, cat ears, kissing, sitting on desk, hugging waist, breast grab, groping, facing left",
            ],
        );
        assert!(excl.contains("white hair"));
        assert!(excl.contains("blue eyes"));
        assert!(excl.contains("cat ears"));
        assert!(excl.contains("animal ears"));
        assert!(excl.contains("kemonomimi"));
        for banned in [
            "XingMeng",
            "1girl",
            "kissing",
            "sitting on desk",
            "hugging waist",
            "breast grab",
            "groping",
            "facing left",
        ] {
            assert!(
                !excl.contains(banned),
                "unexpected leaked tag `{banned}` in `{excl}`"
            );
        }
    }

    #[test]
    fn lint_warns_quality_pitfalls_in_refine_mode() {
        let mut p = default_multi_params();
        p.schedule.region_end = 0.75;
        p.schedule.refine_per_char_lora = true;
        p.schedule.refine_steps = 8;
        p.schedule.refine_denoise = 0.45;
        p.regions[0].lora_name = "SDXL/cs/char_a".to_owned();
        p.regions[0].lora_strength = 0.95;
        p.regions[1].lora_name = "SDXL/cs/char_b".to_owned();
        p.regions[1].lora_strength = 0.91;
        p.base.loras = vec![
            crate::workflow::LoraSelection::new("SDXL/cs/char_a", 0.8),
            crate::workflow::LoraSelection::new("SDXL/cs/char_b", 0.8),
        ];

        let issues = multi_lint_issues(&p);
        for expected in [
            MultiLintKind::RegionEndTooHigh,
            MultiLintKind::TwoPassLowersLikeness,
            MultiLintKind::RefineStepsTooLow,
            MultiLintKind::NoStyleLoraInRefine,
            MultiLintKind::CharLoraStrengthHigh,
        ] {
            assert!(
                issues.iter().any(|i| i.kind == expected),
                "missing expected lint issue: {expected:?}"
            );
        }
        fix_all_lint_issues(&mut p);
        assert_eq!(p.schedule.region_end, 0.65);
        assert_eq!(p.schedule.refine_steps, 14);
        assert_eq!(p.schedule.refine_denoise, 0.50);
        assert_eq!(p.regions[0].lora_strength, 0.80);
        assert_eq!(p.regions[1].lora_strength, 0.80);
    }

    #[test]
    fn builtin_v2_presets_parse_and_cover_categories() {
        let presets = parse_multi_layout_presets(DEFAULT_MULTI_LAYOUT_PRESETS_JSON);
        assert!(presets.len() >= 16);
        for p in &presets {
            assert!(!p.label.trim().is_empty());
            assert!(!p.items.is_empty());
            for item in &p.items {
                let b = clamp_bbox(item.bbox);
                assert!(b[2] > b[0] && b[3] > b[1]);
            }
        }
    }

    #[test]
    fn stacked_char_rows_keep_layout_without_crushed_lint_or_expansion() {
        let mut p = default_multi_params();
        p.regions[0].bbox = [0.0, 0.0, 0.52, 1.0];
        p.regions[1].bbox = [0.48, 0.0, 1.0, 1.0];
        let issues = multi_lint_issues(&p);
        assert!(
            !issues
                .iter()
                .any(|i| i.kind == MultiLintKind::CrushedCharBox),
            "上下整宽行不应报 CrushedCharBox"
        );
        lift_chars_above_bottom_props(&mut p);
        assert_eq!(p.regions[0].bbox, [0.0, 0.0, 0.52, 1.0]);
        assert_eq!(p.regions[1].bbox, [0.48, 0.0, 1.0, 1.0]);

        let mut q = default_multi_params();
        q.regions[0].bbox = [0.0, 0.0, 0.52, 0.52];
        q.regions[1].bbox = [0.0, 0.48, 0.52, 1.0];
        let issues = multi_lint_issues(&q);
        assert!(
            issues
                .iter()
                .any(|i| i.kind == MultiLintKind::CrushedCharBox),
            "非整宽半高框仍应报 CrushedCharBox"
        );
        lift_chars_above_bottom_props(&mut q);
        assert!(q.regions[0].bbox[2] >= 0.99);
    }

    #[test]
    fn nsfw_presets_adapted_from_moss_are_complete_and_partitioned() {
        let presets = parse_multi_layout_presets(DEFAULT_MULTI_LAYOUT_PRESETS_JSON);
        let mf: Vec<&MultiLayoutPreset> = presets
            .iter()
            .filter(|p| p.category == "NSFW·男女")
            .collect();
        let ff: Vec<&MultiLayoutPreset> = presets
            .iter()
            .filter(|p| p.category == "NSFW·女女")
            .collect();
        assert!(mf.len() >= 66, "NSFW·男女 模板不足: {}", mf.len());
        assert!(ff.len() >= 69, "NSFW·女女 模板不足: {}", ff.len());

        let mut checked = 0usize;
        for preset in mf.iter().chain(ff.iter()) {
            checked += 1;
            assert!(preset.label.ends_with("（NSFW）"), "{}", preset.label);
            assert!(!preset.summary.trim().is_empty(), "{}", preset.label);
            assert!(!preset.background.trim().is_empty(), "{}", preset.label);
            assert_eq!(preset.items.len(), 2, "{}", preset.label);
            for item in &preset.items {
                assert_eq!(item.kind, RegionKind::Character, "{}", preset.label);
                assert!(!item.prompt.trim().is_empty(), "{}", preset.label);
                assert!(!item.action.trim().is_empty(), "{}", preset.label);
                assert!(!item.prompt.contains("{CHAR_"), "{}", preset.label);
                assert!(!item.action.contains("{CHAR_"), "{}", preset.label);
                assert!((item.weight - 1.0).abs() < 1e-9, "{}", preset.label);
                assert!((48..=56).contains(&item.feather), "{}", preset.label);
                let b = clamp_bbox(item.bbox);
                assert!(
                    b[2] - b[0] >= 0.5 && b[3] - b[1] >= 0.5,
                    "{} 角色画框过窄: {:?}",
                    preset.label,
                    b
                );
                let is_left_col = (b[1]).abs() < 1e-9 && (b[3] - 0.52).abs() < 1e-9;
                let is_right_col = (b[1] - 0.48).abs() < 1e-9 && (b[3] - 1.0).abs() < 1e-9;
                let is_top_row = (b[0]).abs() < 1e-9 && (b[2] - 0.52).abs() < 1e-9;
                let is_bottom_row = (b[0] - 0.48).abs() < 1e-9 && (b[2] - 1.0).abs() < 1e-9;
                assert!(
                    is_left_col || is_right_col || is_top_row || is_bottom_row,
                    "{} 角色画框非左右列/上下行分区: {:?}",
                    preset.label,
                    b
                );
            }
            assert_ne!(
                preset.items[0].bbox, preset.items[1].bbox,
                "{} 两个角色不能共用同一分区",
                preset.label
            );
            let b0 = clamp_bbox(preset.items[0].bbox);
            let b1 = clamp_bbox(preset.items[1].bbox);
            let lr_pair = (b0[1]).abs() < 1e-9
                && (b0[3] - 0.52).abs() < 1e-9
                && (b1[1] - 0.48).abs() < 1e-9
                && (b1[3] - 1.0).abs() < 1e-9
                || (b1[1]).abs() < 1e-9
                    && (b1[3] - 0.52).abs() < 1e-9
                    && (b0[1] - 0.48).abs() < 1e-9
                    && (b0[3] - 1.0).abs() < 1e-9;
            let tb_pair = (b0[0]).abs() < 1e-9
                && (b0[2] - 0.52).abs() < 1e-9
                && (b1[0] - 0.48).abs() < 1e-9
                && (b1[2] - 1.0).abs() < 1e-9
                || (b1[0]).abs() < 1e-9
                    && (b1[2] - 0.52).abs() < 1e-9
                    && (b0[0] - 0.48).abs() < 1e-9
                    && (b0[2] - 1.0).abs() < 1e-9;
            assert!(
                lr_pair || tb_pair,
                "{} 两个角色必须组成互补的左右列或上下行分区: {:?} / {:?}",
                preset.label,
                b0,
                b1
            );

            let summary_low = preset.summary.to_ascii_lowercase();
            let summary_tags: Vec<&str> = summary_low.split(',').map(str::trim).collect();
            let penetrative = summary_tags
                .iter()
                .any(|t| *t == "vaginal" || *t == "anal" || *t == "pegging");
            if penetrative {
                for tag in ["sex", "moaning", "open mouth"] {
                    assert!(
                        summary_tags.contains(&tag),
                        "{} 缺少多人性行为标签 `{tag}`: {}",
                        preset.label,
                        preset.summary
                    );
                }
                if preset.category == "NSFW·男女" {
                    for tag in ["penis", "pussy"] {
                        assert!(
                            summary_tags.contains(&tag),
                            "{} 缺少 `{tag}`: {}",
                            preset.label,
                            preset.summary
                        );
                    }
                } else {
                    for tag in ["pussy", "dildo"] {
                        assert!(
                            summary_tags.contains(&tag),
                            "{} 缺少 `{tag}`: {}",
                            preset.label,
                            preset.summary
                        );
                    }
                }
                if summary_tags.contains(&"missionary") {
                    assert!(
                        summary_tags.contains(&"legs up"),
                        "{} 传教士缺少 `legs up`: {}",
                        preset.label,
                        preset.summary
                    );
                }
                for item in &preset.items {
                    assert!(
                        !item
                            .action
                            .to_ascii_lowercase()
                            .contains("arms around partner's shoulders"),
                        "{} 行为仍含把脸拉近的环肩动作: {}",
                        preset.label,
                        item.action
                    );
                }
            }
            if preset.category == "NSFW·男女" && penetrative {
                let male = preset
                    .items
                    .iter()
                    .find(|i| i.prompt.to_ascii_lowercase().starts_with("1boy"))
                    .expect("missing male item");
                assert!(
                    male.prompt.to_ascii_lowercase().contains("penis"),
                    "{} 男性角色缺少 penis: {}",
                    preset.label,
                    male.prompt
                );
            }
            if preset.category == "NSFW·女女"
                && (summary_low.contains("strap-on")
                    || summary_low.contains("double dildo")
                    || summary_low.contains("dildo"))
            {
                assert!(
                    summary_tags.contains(&"dildo"),
                    "{} 缺少 dildo: {}",
                    preset.label,
                    preset.summary
                );
                let wearer = preset.items.iter().find(|i| {
                    let p = i.prompt.to_ascii_lowercase();
                    p.contains("strap-on") || p.contains("double dildo")
                });
                if let Some(wearer) = wearer {
                    assert!(
                        wearer.prompt.to_ascii_lowercase().contains("dildo"),
                        "{} 佩戴方缺少 dildo: {}",
                        preset.label,
                        wearer.prompt
                    );
                } else {
                    assert!(
                        preset
                            .items
                            .iter()
                            .any(|i| i.prompt.to_ascii_lowercase().contains("dildo")),
                        "{} 角色描述缺少 dildo: {:?}",
                        preset.label,
                        preset.items.iter().map(|i| &i.prompt).collect::<Vec<_>>()
                    );
                }
            }

            let prompts: Vec<String> = preset
                .items
                .iter()
                .map(|i| i.prompt.trim().to_ascii_lowercase())
                .collect();
            let boys = prompts.iter().filter(|p| p.starts_with("1boy")).count();
            let girls = prompts.iter().filter(|p| p.starts_with("1girl")).count();
            let neg_tokens: Vec<String> = preset
                .negative_prompt
                .split(',')
                .map(|s| s.trim().to_ascii_lowercase())
                .collect();
            if preset.category == "NSFW·男女" {
                assert!(
                    preset.summary.starts_with("1girl, 1boy"),
                    "{}: {}",
                    preset.label,
                    preset.summary
                );
                assert_eq!((boys, girls), (1, 1), "{}", preset.label);
                assert!(
                    !neg_tokens
                        .iter()
                        .any(|t| t == "1boy" || t == "male" || t == "boy"),
                    "{} 男女模板负向禁用男性: {}",
                    preset.label,
                    preset.negative_prompt
                );
            } else {
                assert!(
                    preset.summary.starts_with("2girls"),
                    "{}: {}",
                    preset.label,
                    preset.summary
                );
                assert_eq!((boys, girls), (0, 2), "{}", preset.label);
                assert!(neg_tokens.iter().any(|t| t == "1boy"), "{}", preset.label);
                assert!(neg_tokens.iter().any(|t| t == "male"), "{}", preset.label);
            }

            let mut params = default_multi_params();
            params.style_prefix = "artist:keep_style".to_owned();
            assert!(
                apply_multi_layout_preset(&mut params, preset),
                "{}",
                preset.label
            );
            assert_eq!(params.style_prefix, "artist:keep_style");
            assert_eq!(params.regions.len(), 2);
            assert_eq!(params.schedule.background_prompt, preset.background.trim());
            assert_eq!(params.base.negative_prompt, preset.negative_prompt.trim());
            for issue in multi_lint_issues(&params) {
                assert!(
                    !matches!(
                        issue.kind,
                        MultiLintKind::CrushedCharBox
                            | MultiLintKind::ContradictingExpression
                            | MultiLintKind::ShotPoseMismatch
                            | MultiLintKind::ProseInAction
                            | MultiLintKind::SoloInMulti
                            | MultiLintKind::CountInRegion
                            | MultiLintKind::VagueBackground
                    ),
                    "{} 触发意外 lint: {:?} {}",
                    preset.label,
                    issue.kind,
                    issue.message
                );
            }
        }
        assert!(checked >= 135, "NSFW 模板总数不足: {checked}");
    }
}
