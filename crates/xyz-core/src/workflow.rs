//! 生成工作流构造（S2.3，对齐 `src/lib/workflowBuilders.ts` 的默认生图 + `dynamicPrompt.ts` + `seed.ts`）。
//!
//! 参数结构体与前端 `comfyui_default_params`（ui-state）JSON 完全一致（camelCase），可交替读写。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::anima::{anima_upscale_target_size, AnimaGenerationParams};
use crate::moss::{MossGenerationParams, MOSS_DEFAULT_PREFIX};
use crate::multi::MultiGenerationParams;
use crate::prompt_blocks::PromptBlocks;
use crate::resolution::ResolutionParams;
use crate::tipo::{tipo_output_index, TipoParams};

pub const MAX_SEED: f64 = 9007199254740991.0; // 2^53 - 1

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoraSelection {
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default)]
    pub strength: f64,
    #[serde(default)]
    pub clip_strength: f64,
    #[serde(default = "default_true")]
    pub active: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch_name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trigger_words: Vec<String>,
}

impl LoraSelection {
    pub fn new(name: impl Into<String>, strength: f64) -> Self {
        Self {
            name: name.into(),
            display_name: None,
            strength,
            clip_strength: strength,
            active: true,
            file_path: None,
            sha256: None,
            preview_url: None,
            patch_name: None,
            trigger_words: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Img2ImgParams {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub image_name: String,
    #[serde(default = "default_fit")]
    pub fit: String,
    #[serde(default = "default_upscale_method")]
    pub upscale_method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_proportion: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop_position: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_name: Option<String>,
}

fn default_fit() -> String {
    "stretch".to_owned()
}

fn default_upscale_method() -> String {
    "lanczos".to_owned()
}

impl Default for Img2ImgParams {
    fn default() -> Self {
        Self {
            enabled: false,
            image_name: String::new(),
            fit: default_fit(),
            upscale_method: default_upscale_method(),
            keep_proportion: None,
            crop_position: None,
            mask_name: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandwritingParams {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub image_name: String,
    #[serde(default)]
    pub mask_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_height: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WatermarkBakeConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub image_name: String,
    #[serde(default)]
    pub mask_name: String,
    #[serde(default = "default_watermark_font_size")]
    pub font_size: f64,
    #[serde(default = "default_watermark_color")]
    pub color: String,
    #[serde(default = "default_watermark_opacity")]
    pub opacity: f64,
    #[serde(default = "default_watermark_position")]
    pub position: String,
    #[serde(default = "default_watermark_margin")]
    pub margin: f64,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_height: Option<f64>,
}

fn default_watermark_font_size() -> f64 {
    32.0
}
fn default_watermark_color() -> String {
    "#FFFFFF".to_owned()
}
fn default_watermark_opacity() -> f64 {
    60.0
}
fn default_watermark_position() -> String {
    "bottom-right".to_owned()
}
fn default_watermark_margin() -> f64 {
    24.0
}

impl Default for WatermarkBakeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            text: String::new(),
            image_name: String::new(),
            mask_name: String::new(),
            font_size: default_watermark_font_size(),
            color: default_watermark_color(),
            opacity: default_watermark_opacity(),
            position: default_watermark_position(),
            margin: default_watermark_margin(),
            rotation: 0.0,
            render_width: None,
            render_height: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawTextParams {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub font: String,
    #[serde(default = "default_text_size")]
    pub size: f64,
    #[serde(default = "default_white")]
    pub color: String,
    #[serde(default = "default_transparent")]
    pub background_color: String,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default)]
    pub max_width: f64,
    #[serde(default)]
    pub line_spacing: f64,
    #[serde(default)]
    pub letter_spacing: f64,
    #[serde(default)]
    pub glow_blur: f64,
    #[serde(default = "default_white")]
    pub glow_color: String,
    #[serde(default = "default_shadow_distance")]
    pub shadow_distance: f64,
    #[serde(default = "default_shadow_blur")]
    pub shadow_blur: f64,
    #[serde(default = "default_black")]
    pub shadow_color: String,
    #[serde(default = "default_left")]
    pub horizontal_align: String,
    #[serde(default = "default_top")]
    pub vertical_align: String,
    #[serde(default)]
    pub offset_x: f64,
    #[serde(default)]
    pub offset_y: f64,
    #[serde(default = "default_ltr")]
    pub direction: String,
    #[serde(default)]
    pub rotation: f64,
    #[serde(default)]
    pub stroke_width: f64,
    #[serde(default = "default_transparent")]
    pub stroke_color: String,
    #[serde(default = "default_white")]
    pub color2: String,
    #[serde(default = "default_gradient_colors")]
    pub gradient_colors: Vec<String>,
    #[serde(default = "default_none")]
    pub gradient_direction: String,
    #[serde(default)]
    pub gradient_angle: f64,
    #[serde(default = "default_horizontal")]
    pub layout_direction: String,
    #[serde(default = "default_none")]
    pub decoration: String,
    #[serde(default = "default_true")]
    pub sync_with_image: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handwriting: Option<HandwritingParams>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watermark: Option<WatermarkBakeConfig>,
}

fn default_true() -> bool {
    true
}
fn default_text_size() -> f64 {
    56.0
}
fn default_white() -> String {
    "#FFFFFF".to_owned()
}
fn default_black() -> String {
    "#000000".to_owned()
}
fn default_transparent() -> String {
    "#00000000".to_owned()
}
fn default_shadow_distance() -> f64 {
    5.0
}
fn default_shadow_blur() -> f64 {
    3.0
}
fn default_left() -> String {
    "left".to_owned()
}
fn default_top() -> String {
    "top".to_owned()
}
fn default_ltr() -> String {
    "ltr".to_owned()
}
fn default_none() -> String {
    "none".to_owned()
}
fn default_horizontal() -> String {
    "horizontal".to_owned()
}
fn default_gradient_colors() -> Vec<String> {
    vec!["#FFFFFF".to_owned(), "#000000".to_owned()]
}

impl Default for DrawTextParams {
    fn default() -> Self {
        Self {
            enabled: false,
            text: "测试文本".to_owned(),
            font: String::new(),
            size: default_text_size(),
            color: default_white(),
            background_color: default_transparent(),
            width: 0.0,
            height: 0.0,
            max_width: 0.0,
            line_spacing: 0.0,
            letter_spacing: 0.0,
            glow_blur: 0.0,
            glow_color: default_white(),
            shadow_distance: default_shadow_distance(),
            shadow_blur: default_shadow_blur(),
            shadow_color: default_black(),
            horizontal_align: default_left(),
            vertical_align: default_top(),
            offset_x: 0.0,
            offset_y: 0.0,
            direction: default_ltr(),
            rotation: 0.0,
            stroke_width: 0.0,
            stroke_color: default_transparent(),
            color2: default_white(),
            gradient_colors: default_gradient_colors(),
            gradient_direction: default_none(),
            gradient_angle: 0.0,
            layout_direction: default_horizontal(),
            decoration: default_none(),
            sync_with_image: true,
            sync_mode: None,
            handwriting: None,
            watermark: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaseGenerationParams {
    #[serde(default)]
    pub checkpoint: String,
    #[serde(default)]
    pub positive_prompt: String,
    #[serde(default)]
    pub negative_prompt: String,
    #[serde(default = "default_width")]
    pub width: i64,
    #[serde(default = "default_height")]
    pub height: i64,
    /// ResolutionSelector 参数（宽高比 / 百万像素 / 倍数）；`None` 表示旧数据或字面量宽高路径。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<ResolutionParams>,
    #[serde(default = "default_batch")]
    pub batch_size: i64,
    #[serde(default = "default_seed")]
    pub seed: f64,
    #[serde(default = "default_true")]
    pub randomize_seed: bool,
    #[serde(default = "default_steps")]
    pub steps: i64,
    #[serde(default = "default_cfg")]
    pub cfg: f64,
    #[serde(default = "default_sampler")]
    pub sampler_name: String,
    #[serde(default = "default_scheduler")]
    pub scheduler: String,
    #[serde(default = "default_denoise")]
    pub denoise: f64,
    #[serde(default = "default_prefix")]
    pub filename_prefix: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filename_suffix: Option<String>,
    #[serde(default)]
    pub loras: Vec<LoraSelection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draw_text: Option<DrawTextParams>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub img2img: Option<Img2ImgParams>,
    /// 正向提示词分块（提示词 / 要求词 / 质量词 / LoRA 触发词 / 画师串）；`None` 表示从未启用。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_blocks: Option<PromptBlocks>,
    /// TIPO 提示词优化配置；`None` 表示从未启用。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo: Option<TipoParams>,
}

fn default_width() -> i64 {
    832
}
fn default_height() -> i64 {
    1216
}
fn default_batch() -> i64 {
    1
}
fn default_seed() -> f64 {
    42.0
}
fn default_steps() -> i64 {
    20
}
fn default_cfg() -> f64 {
    7.0
}
fn default_sampler() -> String {
    "euler_ancestral".to_owned()
}
fn default_scheduler() -> String {
    "simple".to_owned()
}
fn default_denoise() -> f64 {
    1.0
}
fn default_prefix() -> String {
    "默认生图/%date:yyyy-MM-dd%/ComfyUI".to_owned()
}

impl Default for BaseGenerationParams {
    fn default() -> Self {
        Self {
            checkpoint: "anything-v5-PrtRE.safetensors".to_owned(),
            positive_prompt: String::new(),
            negative_prompt: String::new(),
            width: default_width(),
            height: default_height(),
            resolution: None,
            batch_size: default_batch(),
            seed: default_seed(),
            randomize_seed: true,
            steps: default_steps(),
            cfg: default_cfg(),
            sampler_name: default_sampler(),
            scheduler: default_scheduler(),
            denoise: default_denoise(),
            filename_prefix: default_prefix(),
            filename_suffix: None,
            loras: Vec::new(),
            draw_text: Some(DrawTextParams::default()),
            img2img: Some(Img2ImgParams::default()),
            prompt_blocks: None,
            tipo: None,
        }
    }
}

impl BaseGenerationParams {
    pub fn blocks_enabled(&self) -> bool {
        self.prompt_blocks
            .as_ref()
            .is_some_and(|blocks| blocks.enabled)
    }

    pub fn tipo_enabled(&self) -> bool {
        self.tipo.as_ref().is_some_and(|tipo| tipo.enabled)
    }

    /// 确保存在 ResolutionSelector 参数：旧数据按宽高迁移，随后把派生尺寸同步回 `width`/`height`。
    pub fn ensure_resolution(&mut self) -> bool {
        let original = self.resolution.clone();
        let mut params = original
            .clone()
            .unwrap_or_else(|| ResolutionParams::from_legacy_size(self.width, self.height));
        params.normalize();
        let (width, height) = params.size();
        let changed =
            original.as_ref() != Some(&params) || self.width != width || self.height != height;
        self.width = width;
        self.height = height;
        self.resolution = Some(params);
        changed
    }

    /// 当前生效的派生尺寸；未启用 ResolutionSelector 时返回字面量 `width`/`height`。
    pub fn resolved_size(&self) -> (i64, i64) {
        self.resolution
            .as_ref()
            .map(|resolution| resolution.size())
            .unwrap_or((self.width, self.height))
    }

    /// 同步派生尺寸回 `width`/`height`（修改 `resolution` 后调用）。
    pub fn sync_resolution_size(&mut self) {
        if let Some(resolution) = self.resolution.as_mut() {
            resolution.normalize();
            let (width, height) = resolution.size();
            self.width = width;
            self.height = height;
        }
    }

    /// 清除 ResolutionSelector（回退字面量宽高，如 XYZ 轴直接指定 width/height 时）。
    pub fn clear_resolution_keep_size(&mut self) {
        let (width, height) = self.resolved_size();
        self.width = width;
        self.height = height;
        self.resolution = None;
    }

    /// 分块开启时返回「提示词」块内容，否则返回正向提示词（用于外部追加类写入）。
    pub fn positive_edit_text(&self) -> String {
        match self.prompt_blocks.as_ref().filter(|blocks| blocks.enabled) {
            Some(blocks) => blocks.prompt.clone(),
            None => self.positive_prompt.clone(),
        }
    }

    /// 写入 `positive_edit_text` 的结果：分块开启时写回「提示词」块并重新拼接。
    pub fn set_positive_edit_text(&mut self, text: String) {
        if let Some(blocks) = self.prompt_blocks.as_mut().filter(|blocks| blocks.enabled) {
            blocks.prompt = text;
            self.positive_prompt = blocks.compose();
        } else {
            self.positive_prompt = text;
        }
    }

    /// 整段替换正向提示词：分块开启时全部写入「提示词」块并清空其余块。
    pub fn replace_positive(&mut self, text: String) {
        if let Some(blocks) = self.prompt_blocks.as_mut().filter(|blocks| blocks.enabled) {
            blocks.replace_with(&text);
            self.positive_prompt = blocks.compose();
        } else {
            self.positive_prompt = text;
        }
    }

    /// LoRA 触发词写入目标：分块开启时是「LoRA 触发词」块，否则是正向提示词。
    pub fn lora_triggers_edit_text(&self) -> String {
        match self.prompt_blocks.as_ref().filter(|blocks| blocks.enabled) {
            Some(blocks) => blocks.lora_triggers.clone(),
            None => self.positive_prompt.clone(),
        }
    }

    pub fn set_lora_triggers_edit_text(&mut self, text: String) {
        if let Some(blocks) = self.prompt_blocks.as_mut().filter(|blocks| blocks.enabled) {
            blocks.lora_triggers = text;
            self.positive_prompt = blocks.compose();
        } else {
            self.positive_prompt = text;
        }
    }

    /// 确保分块输入开启（TIPO 的 `tags` 来自分块拼接）：首次开启时用当前正向提示词初始化「提示词」块；
    /// 若关闭期间正向提示词被外部改过，则按同步规则并入分块，避免覆盖外部修改。
    pub fn ensure_prompt_blocks(&mut self) {
        if self.blocks_enabled() {
            return;
        }
        let positive = self.positive_prompt.clone();
        let blocks = self
            .prompt_blocks
            .get_or_insert_with(|| PromptBlocks::from_prompt(&positive));
        blocks.enabled = true;
        if blocks.compose().is_empty() {
            if !positive.trim().is_empty() {
                blocks.sync_from_prompt(&positive);
            }
        } else if blocks.is_stale(&positive) {
            blocks.sync_from_prompt(&positive);
        }
        self.positive_prompt = blocks.compose();
    }

    /// 外部功能改写了 `positive_prompt` 后，把差异并入分块并让 `positive_prompt = compose()`。
    pub fn sync_prompt_blocks(&mut self) {
        let Some(blocks) = self.prompt_blocks.as_mut().filter(|blocks| blocks.enabled) else {
            return;
        };
        let current = self.positive_prompt.clone();
        blocks.sync_from_prompt(&current);
        self.positive_prompt = blocks.compose();
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WfMeta {
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WfNode {
    pub class_type: String,
    pub inputs: Map<String, Value>,
    #[serde(rename = "_meta", skip_serializing_if = "Option::is_none")]
    pub meta: Option<WfMeta>,
}

pub type ComfyPrompt = BTreeMap<String, WfNode>;

fn node(class_type: &str, title: &str, inputs: Value) -> WfNode {
    WfNode {
        class_type: class_type.to_owned(),
        inputs: inputs.as_object().cloned().unwrap_or_default(),
        meta: Some(WfMeta {
            title: title.to_owned(),
        }),
    }
}

fn link(id: &str, slot: i64) -> Value {
    json!([id, slot])
}

pub const RESOLUTION_NODE_ID: &str = "resolution";

/// 插入 `ResolutionSelector` 节点并返回 `(width 连线, height 连线)`；未启用时返回 `None`。
pub fn insert_resolution_selector(
    prompt: &mut ComfyPrompt,
    base: &BaseGenerationParams,
) -> Option<(Value, Value)> {
    let resolution = base.resolution.as_ref()?.normalized();
    prompt.insert(
        RESOLUTION_NODE_ID.to_owned(),
        node(
            "ResolutionSelector",
            "分辨率选择器",
            json!({
                "aspect_ratio": resolution.aspect_ratio,
                "megapixels": resolution.megapixels,
                "multiple": resolution.multiple,
            }),
        ),
    );
    Some((link(RESOLUTION_NODE_ID, 0), link(RESOLUTION_NODE_ID, 1)))
}

/* ------------------------------------------------------------------ *
 * 种子与动态提示词（seed.ts / dynamicPrompt.ts）
 * ------------------------------------------------------------------ */

/// 把 UI 上的 seed 解析成实际下发的种子（`randomizeSeed` 或非有限数 → 随机）。
pub fn resolve_seed(seed: f64, randomize_seed: bool) -> i64 {
    if randomize_seed || !seed.is_finite() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let mixed = (nanos ^ (nanos >> 32) ^ (std::process::id() as u128) << 17) as u64;
        return (mixed % (MAX_SEED as u64)) as i64;
    }
    seed.max(0.0).floor() as i64
}

/// mulberry32 确定性伪随机数生成器（与 `dynamicPrompt.ts` 一致）。
pub struct Mulberry32 {
    a: u32,
}

impl Mulberry32 {
    pub fn new(seed: u32) -> Self {
        Self { a: seed }
    }

    pub fn next_f64(&mut self) -> f64 {
        self.a = self.a.wrapping_add(0x6d2b_79f5);
        let mut t = self.a;
        t = (t ^ (t >> 15)).wrapping_mul(1 | t);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
}

/// FNV-1a 风格字符串 → 32 位种子（按 UTF-16 码元，对齐 JS `charCodeAt`）。
pub fn hash_seed(input: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for unit in input.encode_utf16() {
        h ^= unit as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

fn pick_one<'a>(options: &'a [String], rng: &mut Mulberry32) -> &'a str {
    if options.is_empty() {
        return "";
    }
    let idx = (rng.next_f64() * options.len() as f64).floor() as usize;
    options[idx.min(options.len() - 1)].as_str()
}

/// 展开 `{a|b|c}` 随机多选（不支持嵌套；`\{` / `\}` 为字面量转义）。
pub fn resolve_choices(text: &str, rng: &mut Mulberry32) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '\\' && i + 1 < chars.len() {
            out.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if ch == '{' {
            if let Some(rel) = chars[i + 1..].iter().position(|c| *c == '}') {
                let close = i + 1 + rel;
                let inner: String = chars[i + 1..close].iter().collect();
                let parts: Vec<String> = inner.split('|').map(str::to_owned).collect();
                if parts.len() >= 2 {
                    out.push_str(pick_one(&parts, rng));
                    i = close + 1;
                    continue;
                }
                let literal: String = chars[i..=close].iter().collect();
                out.push_str(&literal);
                i = close + 1;
                continue;
            }
            out.push(ch);
            i += 1;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn is_wildcard_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-' || ('\u{4e00}'..='\u{9fa5}').contains(&c)
}

/// 展开 `__name__` 通配符引用；名字缺失时保留原文。
pub fn resolve_wildcards(
    text: &str,
    rng: &mut Mulberry32,
    registry: &BTreeMap<String, Vec<String>>,
) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '_' && i + 1 < chars.len() && chars[i + 1] == '_' {
            let mut j = i + 2;
            while j < chars.len() && is_wildcard_char(chars[j]) {
                if chars[j] == '_' && j + 1 < chars.len() && chars[j + 1] == '_' {
                    break;
                }
                j += 1;
            }
            if j + 1 < chars.len() && chars[j] == '_' && chars[j + 1] == '_' && j > i + 2 {
                let name: String = chars[i + 2..j].iter().collect();
                match registry.get(&name) {
                    Some(list) if !list.is_empty() => out.push_str(pick_one(list, rng)),
                    _ => {
                        let literal: String = chars[i..=j + 1].iter().collect();
                        out.push_str(&literal);
                    }
                }
                i = j + 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// 完整展开：先 `{...}` 多选，再 `__name__` 通配符；同 seed 同输入必得同结果。
pub fn resolve_dynamic_prompt(
    text: &str,
    seed: i64,
    registry: &BTreeMap<String, Vec<String>>,
) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut rng = Mulberry32::new(hash_seed(&seed.to_string()));
    let after_choices = resolve_choices(text, &mut rng);
    resolve_wildcards(&after_choices, &mut rng, registry)
}

/* ------------------------------------------------------------------ *
 * LoRA 语法与输出前缀
 * ------------------------------------------------------------------ */

pub fn format_lora_name(name: &str, with_extension: bool) -> String {
    let trimmed = name.trim();
    let mut final_name = trimmed.replace('/', "\\");
    let lower = final_name.to_ascii_lowercase();
    let has_ext = [".safetensors", ".pt", ".ckpt", ".bin"]
        .iter()
        .any(|ext| lower.ends_with(ext));
    if with_extension {
        if !has_ext {
            final_name.push_str(".safetensors");
        }
    } else if has_ext {
        for ext in [".safetensors", ".pt", ".ckpt", ".bin"] {
            if lower.ends_with(ext) {
                let cut = final_name.len() - ext.len();
                final_name.truncate(cut);
                break;
            }
        }
    }
    final_name
}

pub fn format_strength(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        let text = format!("{value:.2}");
        let trimmed = text.trim_end_matches('0').trim_end_matches('.');
        trimmed.to_owned()
    }
}

pub fn build_lora_syntax(loras: &[LoraSelection], with_extension: bool) -> String {
    loras
        .iter()
        .filter(|lora| lora.active && !lora.name.trim().is_empty())
        .map(|lora| {
            let final_name = format_lora_name(&lora.name, with_extension);
            format!("<lora:{final_name}:{}>", format_strength(lora.strength))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn format_date(date: time::OffsetDateTime, format: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = format.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let rest: String = chars[i..].iter().collect();
        if rest.starts_with("yyyy") {
            out.push_str(&format!("{:04}", date.year()));
            i += 4;
        } else if rest.starts_with("MM") {
            out.push_str(&format!("{:02}", u8::from(date.month())));
            i += 2;
        } else if rest.starts_with("dd") {
            out.push_str(&format!("{:02}", date.day()));
            i += 2;
        } else if rest.starts_with("hh") {
            out.push_str(&format!("{:02}", date.hour()));
            i += 2;
        } else if rest.starts_with("mm") {
            out.push_str(&format!("{:02}", date.minute()));
            i += 2;
        } else if rest.starts_with("ss") {
            out.push_str(&format!("{:02}", date.second()));
            i += 2;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// 输出前缀：`%date:格式%` 展开 + 非法字符替换 + 可选后缀（对齐 `outputPrefix`）。
pub fn output_prefix(prefix: &str, fallback: &str, suffix: Option<&str>) -> String {
    let raw = if prefix.trim().is_empty() {
        fallback
    } else {
        prefix.trim()
    };
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    let mut expanded = String::new();
    let mut rest = raw;
    while let Some(start) = rest.find("%date") {
        expanded.push_str(&rest[..start]);
        let after = &rest[start + 5..];
        if let Some(after_colon) = after.strip_prefix(':') {
            if let Some(end) = after_colon.find('%') {
                let fmt = &after_colon[..end];
                expanded.push_str(&format_date(now, fmt));
                rest = &after_colon[end + 1..];
                continue;
            }
        }
        if let Some(after_pct) = after.strip_prefix('%') {
            expanded.push_str(&format_date(now, "yyyyMMddhhmmss"));
            rest = after_pct;
            continue;
        }
        expanded.push_str("%date");
        rest = after;
    }
    expanded.push_str(rest);
    let mut base = expanded
        .split(['\\', '/'])
        .map(|segment| {
            segment
                .chars()
                .map(|c| if "<>:\"|?*".contains(c) { '_' } else { c })
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("/");
    if let Some(suffix) = suffix {
        let safe: String = suffix
            .chars()
            .map(|c| {
                if "<>:\"/\\|?*\n\r\t".contains(c) {
                    '_'
                } else {
                    c
                }
            })
            .take(50)
            .collect();
        let safe = safe.trim();
        if !safe.is_empty() {
            base = format!("{base}_{safe}");
        }
    }
    base
}

/* ------------------------------------------------------------------ *
 * 默认生图工作流
 * ------------------------------------------------------------------ */

fn sampler_inputs(
    params: &BaseGenerationParams,
    model: Value,
    positive: Value,
    negative: Value,
    latent: Value,
    seed: i64,
) -> Value {
    json!({
        "seed": seed,
        "steps": params.steps,
        "cfg": params.cfg,
        "sampler_name": params.sampler_name,
        "scheduler": params.scheduler,
        "denoise": params.denoise,
        "model": model,
        "positive": positive,
        "negative": negative,
        "latent_image": latent,
    })
}

fn build_lora_list(loras: &[LoraSelection]) -> Value {
    let list: Vec<Value> = loras
        .iter()
        .filter(|lora| lora.active && !lora.name.trim().is_empty())
        .map(|lora| {
            json!({
                "name": format_lora_name(&lora.name, false),
                "strength": lora.strength,
                "clipStrength": lora.clip_strength,
                "active": true,
                "expanded": false,
                "selected": false,
                "locked": false,
            })
        })
        .collect();
    json!({ "__value__": list })
}

pub const TIPO_NODE_ID: &str = "tipo";
pub const TIPO_PREVIEW_NODE_ID: &str = "tipo_preview";

/// 插入 TIPO 提示词优化节点（`z-tipo-extension` 的 `TIPO`），返回 (节点 id, 选中输出口索引)。
/// `tags` 可以是字面量字符串或上游 STRING 连线（如 Anima 的 ImpactWildcardProcessor 输出）。
pub fn insert_tipo_node(
    prompt: &mut ComfyPrompt,
    tags: Value,
    base_width: i64,
    base_height: i64,
    tipo: &TipoParams,
) -> (String, i64) {
    let (width, height) = tipo.resolve_size(base_width, base_height);
    prompt.insert(
        TIPO_NODE_ID.to_owned(),
        node(
            "TIPO",
            "TIPO 提示词优化",
            json!({
                "tags": tags,
                "nl_prompt": tipo.nl_prompt,
                "ban_tags": tipo.ban_tags,
                "tipo_model": tipo.tipo_model,
                "format": tipo.format,
                "width": width,
                "height": height,
                "temperature": tipo.temperature,
                "top_p": tipo.top_p,
                "min_p": tipo.min_p,
                "top_k": tipo.top_k,
                "tag_length": tipo.tag_length,
                "nl_length": tipo.nl_length,
                "seed": tipo.resolved_seed(),
                "device": tipo.device,
            }),
        ),
    );
    (TIPO_NODE_ID.to_owned(), tipo_output_index(&tipo.output))
}

/// 可选预览输出：把 TIPO 输出接到 `ShowText|pysssss`，结果文本会显示在输出面板（需本机安装该节点）。
pub fn insert_tipo_preview_node(prompt: &mut ComfyPrompt, source: (&str, i64)) {
    prompt.insert(
        TIPO_PREVIEW_NODE_ID.to_owned(),
        node(
            "ShowText|pysssss",
            "优化后提示词预览",
            json!({ "text": link(source.0, source.1) }),
        ),
    );
}

fn insert_draw_text_node_sized(
    prompt: &mut ComfyPrompt,
    params: &BaseGenerationParams,
    input_image: (String, i64),
    next_id: i64,
    base_width: Value,
    base_height: Value,
) -> (String, i64) {
    let Some(draw) = params.draw_text.as_ref().filter(|d| d.enabled) else {
        return input_image;
    };
    let text = draw.text.trim();
    if text.is_empty() {
        return input_image;
    }
    let id = next_id.to_string();
    let width = if draw.sync_with_image {
        base_width
    } else {
        json!(draw.width)
    };
    let height = if draw.sync_with_image {
        base_height
    } else {
        json!(draw.height)
    };
    prompt.insert(
        id.clone(),
        node(
            "DrawTextAdvanced",
            "Draw Text",
            json!({
                "text": text,
                "font": draw.font,
                "size": draw.size,
                "color": draw.color,
                "background_color": draw.background_color,
                "width": width,
                "height": height,
                "max_width": draw.max_width,
                "line_spacing": draw.line_spacing,
                "letter_spacing": draw.letter_spacing,
                "glow_blur": draw.glow_blur,
                "glow_color": draw.glow_color,
                "shadow_distance": draw.shadow_distance,
                "shadow_blur": draw.shadow_blur,
                "shadow_color": draw.shadow_color,
                "horizontal_align": draw.horizontal_align,
                "vertical_align": draw.vertical_align,
                "offset_x": draw.offset_x,
                "offset_y": draw.offset_y,
                "direction": draw.direction,
                "rotation": draw.rotation,
                "stroke_width": draw.stroke_width,
                "stroke_color": draw.stroke_color,
                "color_2": draw.color2,
                "gradient_colors": draw.gradient_colors.join(","),
                "gradient_direction": draw.gradient_direction,
                "gradient_angle": draw.gradient_angle,
                "layout_direction": draw.layout_direction,
                "decoration": draw.decoration,
                "img_composite": link(&input_image.0, input_image.1),
            }),
        ),
    );
    (id, 0)
}

#[allow(clippy::too_many_arguments)]
fn insert_layer_node(
    prompt: &mut ComfyPrompt,
    prefix: &str,
    title: &str,
    image_name: &str,
    mask_name: &str,
    input_image: (String, i64),
    width: Value,
    height: Value,
) -> (String, i64) {
    prompt.insert(
        format!("{prefix}_load"),
        node("LoadImage", title, json!({ "image": image_name })),
    );
    prompt.insert(
        format!("{prefix}_scale"),
        node(
            "ImageScale",
            &format!("{title}缩放"),
            json!({
                "image": link(&format!("{prefix}_load"), 0),
                "upscale_method": "lanczos",
                "width": width,
                "height": height,
                "crop": "disabled",
            }),
        ),
    );
    prompt.insert(
        format!("{prefix}_maskload"),
        node(
            "LoadImage",
            &format!("{title}遮罩"),
            json!({ "image": mask_name }),
        ),
    );
    prompt.insert(
        format!("{prefix}_maskscale"),
        node(
            "ImageScale",
            &format!("{title}遮罩缩放"),
            json!({
                "image": link(&format!("{prefix}_maskload"), 0),
                "upscale_method": "lanczos",
                "width": width,
                "height": height,
                "crop": "disabled",
            }),
        ),
    );
    prompt.insert(
        format!("{prefix}_mask"),
        node(
            "ImageToMask",
            &format!("{title}遮罩通道"),
            json!({ "image": link(&format!("{prefix}_maskscale"), 0), "channel": "red" }),
        ),
    );
    prompt.insert(
        format!("{prefix}_mix"),
        node(
            "ImageCompositeMasked",
            &format!("{title}叠加"),
            json!({
                "destination": link(&input_image.0, input_image.1),
                "source": link(&format!("{prefix}_scale"), 0),
                "x": 0,
                "y": 0,
                "resize_source": false,
                "mask": link(&format!("{prefix}_mask"), 0),
            }),
        ),
    );
    (format!("{prefix}_mix"), 0)
}

fn insert_handwriting_node_sized(
    prompt: &mut ComfyPrompt,
    params: &BaseGenerationParams,
    input_image: (String, i64),
    width: Value,
    height: Value,
) -> (String, i64) {
    let Some(hw) = params
        .draw_text
        .as_ref()
        .and_then(|d| d.handwriting.as_ref())
        .filter(|hw| hw.enabled && !hw.image_name.is_empty() && !hw.mask_name.is_empty())
    else {
        return input_image;
    };
    insert_layer_node(
        prompt,
        "hw",
        "手写层",
        &hw.image_name,
        &hw.mask_name,
        input_image,
        width,
        height,
    )
}

fn insert_watermark_node_sized(
    prompt: &mut ComfyPrompt,
    params: &BaseGenerationParams,
    input_image: (String, i64),
    width: Value,
    height: Value,
) -> (String, i64) {
    let Some(wm) = params
        .draw_text
        .as_ref()
        .and_then(|d| d.watermark.as_ref())
        .filter(|wm| {
            wm.enabled
                && !wm.image_name.is_empty()
                && !wm.mask_name.is_empty()
                && !wm.text.trim().is_empty()
        })
    else {
        return input_image;
    };
    insert_layer_node(
        prompt,
        "wm",
        "自动水印层",
        &wm.image_name,
        &wm.mask_name,
        input_image,
        width,
        height,
    )
}

fn img2img_latent_sized(
    prompt: &mut ComfyPrompt,
    params: &BaseGenerationParams,
    vae: Value,
    width: Value,
    height: Value,
) -> Option<(String, i64)> {
    let img2img = params
        .img2img
        .as_ref()
        .filter(|i| i.enabled && !i.image_name.is_empty())?;
    prompt.insert(
        "i2i_load".to_owned(),
        node(
            "LoadImage",
            "加载参考图",
            json!({ "image": img2img.image_name }),
        ),
    );
    prompt.insert(
        "i2i_scale".to_owned(),
        node(
            "ImageScale",
            "缩放参考图",
            json!({
                "image": link("i2i_load", 0),
                "upscale_method": img2img.upscale_method,
                "width": width,
                "height": height,
                "crop": if img2img.fit == "crop" { "center" } else { "disabled" },
            }),
        ),
    );
    if let Some(mask_name) = img2img.mask_name.as_deref().filter(|m| !m.is_empty()) {
        prompt.insert(
            "i2i_mask_load".to_owned(),
            node(
                "LoadImageMask",
                "加载重绘遮罩",
                json!({ "image": mask_name, "channel": "red" }),
            ),
        );
        prompt.insert(
            "i2i_encode".to_owned(),
            node(
                "VAEEncodeForInpaint",
                "局部重绘 VAE 编码",
                json!({
                    "pixels": link("i2i_scale", 0),
                    "mask": link("i2i_mask_load", 0),
                    "vae": vae,
                    "grow_mask_by": 6,
                }),
            ),
        );
    } else {
        prompt.insert(
            "i2i_encode".to_owned(),
            node(
                "VAEEncode",
                "参考图 VAE 编码",
                json!({ "pixels": link("i2i_scale", 0), "vae": vae }),
            ),
        );
    }
    let mut latent = ("i2i_encode".to_owned(), 0);
    if params.batch_size > 1 {
        prompt.insert(
            "i2i_repeat".to_owned(),
            node(
                "RepeatLatentBatch",
                "复制参考图 latent（批量）",
                json!({ "samples": link(&latent.0, latent.1), "amount": params.batch_size.min(64) }),
            ),
        );
        latent = ("i2i_repeat".to_owned(), 0);
    }
    Some(latent)
}

/// 默认生图工作流（对齐 `buildDefaultPrompt`）。
pub fn build_default_prompt(
    params: &BaseGenerationParams,
    wildcards: &BTreeMap<String, Vec<String>>,
) -> ComfyPrompt {
    let resolved_seed = resolve_seed(params.seed, params.randomize_seed);
    let positive_prompt = resolve_dynamic_prompt(&params.positive_prompt, resolved_seed, wildcards);
    let negative_prompt = resolve_dynamic_prompt(&params.negative_prompt, resolved_seed, wildcards);
    let lora_syntax = build_lora_syntax(&params.loras, true);
    let full_positive = if lora_syntax.is_empty() {
        positive_prompt
    } else if positive_prompt.trim().is_empty() {
        lora_syntax
    } else {
        format!("{lora_syntax}\n{positive_prompt}")
    };

    let mut prompt: ComfyPrompt = BTreeMap::new();
    let resolution_refs = insert_resolution_selector(&mut prompt, params);
    let (res_w, res_h) = resolution_refs
        .clone()
        .unwrap_or_else(|| (json!(params.width), json!(params.height)));
    let (base_w, base_h) = params.resolved_size();
    prompt.insert(
        "1".to_owned(),
        node(
            "CheckpointLoaderSimple",
            "Load Checkpoint",
            json!({ "ckpt_name": params.checkpoint }),
        ),
    );
    prompt.insert(
        "2".to_owned(),
        node(
            "Lora Loader (LoraManager)",
            "Lora Loader (LoraManager)",
            json!({
                "model": link("1", 0),
                "clip": link("1", 1),
                "text": build_lora_syntax(&params.loras, false),
                "loras": build_lora_list(&params.loras),
                "__lm_autocomplete_meta_text": { "version": 1, "textWidgetName": "text" },
            }),
        ),
    );
    let positive_text = if let Some(tipo) = params.tipo.as_ref().filter(|tipo| tipo.enabled) {
        let (id, slot) = insert_tipo_node(&mut prompt, json!(full_positive), base_w, base_h, tipo);
        link(&id, slot)
    } else {
        json!(full_positive)
    };
    prompt.insert(
        "3".to_owned(),
        node(
            "CLIPTextEncode",
            "正向提示词",
            json!({ "clip": link("2", 1), "text": positive_text }),
        ),
    );
    prompt.insert(
        "4".to_owned(),
        node(
            "CLIPTextEncode",
            "反向提示词",
            json!({ "clip": link("2", 1), "text": negative_prompt }),
        ),
    );
    prompt.insert(
        "5".to_owned(),
        node(
            "EmptyLatentImage",
            "空 Latent",
            json!({
                "width": res_w.clone(),
                "height": res_h.clone(),
                "batch_size": params.batch_size,
            }),
        ),
    );
    prompt.insert(
        "6".to_owned(),
        node(
            "KSampler",
            "KSampler",
            sampler_inputs(
                params,
                link("2", 0),
                link("3", 0),
                link("4", 0),
                link("5", 0),
                resolved_seed,
            ),
        ),
    );
    prompt.insert(
        "7".to_owned(),
        node(
            "VAEDecode",
            "VAE Decode",
            json!({ "samples": link("6", 0), "vae": link("1", 2) }),
        ),
    );

    if let Some(latent) = img2img_latent_sized(
        &mut prompt,
        params,
        link("1", 2),
        res_w.clone(),
        res_h.clone(),
    ) {
        prompt.remove("5");
        if let Some(ksampler) = prompt.get_mut("6") {
            ksampler
                .inputs
                .insert("latent_image".to_owned(), link(&latent.0, latent.1));
        }
    }

    let mut final_image = insert_draw_text_node_sized(
        &mut prompt,
        params,
        ("7".to_owned(), 0),
        8,
        res_w.clone(),
        res_h.clone(),
    );
    final_image = insert_handwriting_node_sized(
        &mut prompt,
        params,
        final_image,
        res_w.clone(),
        res_h.clone(),
    );
    final_image = insert_watermark_node_sized(&mut prompt, params, final_image, res_w, res_h);

    prompt.insert(
        "999_save".to_owned(),
        node(
            "SaveImage",
            "Save Image",
            json!({
                "images": link(&final_image.0, final_image.1),
                "filename_prefix": output_prefix(
                    &params.filename_prefix,
                    "%date:yyyy-MM-dd%/ComfyUI",
                    params.filename_suffix.as_deref(),
                ),
            }),
        ),
    );
    prompt
}

/* ------------------------------------------------------------------ *
 * Moss-Image 工作流（复刻 moss-image.json 有效链路）
 * ------------------------------------------------------------------ */

/// Moss-Image 工作流：UNETLoader → CLIPLoader(moss_image) → VAELoader → Lora Loader (LoraManager)
/// → 可选 TIPO 提示词优化 → CLIPTextEncode 正/反向 → 可选 SkipLayerGuidanceDiTSimple → KSampler
/// → VAEDecode → SaveImage。
///
/// 正向提示词分块在 Rust 侧按工作流顺序拼成 `positive_prompt`（画师串 → LoRA 触发词 → 提示词 →
/// 要求词 → 质量词，`, ` 分隔，空块跳过），直接写入 `TIPO.tags`（关闭 TIPO 时写入 `CLIPTextEncode.text`）。
/// `show_text` 为真且启用 TIPO 时额外挂一个 `ShowText|pysssss` 预览节点（需本机安装）。
pub fn build_moss_prompt(
    params: &MossGenerationParams,
    wildcards: &BTreeMap<String, Vec<String>>,
    show_text: bool,
) -> ComfyPrompt {
    let base = &params.base;
    let resolved_seed = resolve_seed(base.seed, base.randomize_seed);
    let positive_prompt = resolve_dynamic_prompt(&base.positive_prompt, resolved_seed, wildcards);
    let negative_prompt = resolve_dynamic_prompt(&base.negative_prompt, resolved_seed, wildcards);
    let stack = &params.model_stack;

    let mut prompt: ComfyPrompt = BTreeMap::new();
    let resolution_refs = insert_resolution_selector(&mut prompt, base);
    let (res_w, res_h) = resolution_refs
        .clone()
        .unwrap_or_else(|| (json!(base.width), json!(base.height)));
    let (base_w, base_h) = base.resolved_size();
    prompt.insert(
        "1".to_owned(),
        node(
            "UNETLoader",
            "UNet加载器",
            json!({
                "unet_name": stack.unet_name,
                "weight_dtype": stack.weight_dtype,
            }),
        ),
    );
    prompt.insert(
        "2".to_owned(),
        node(
            "CLIPLoader",
            "加载CLIP",
            json!({
                "clip_name": stack.clip_name,
                "type": stack.clip_type,
                "device": stack.clip_device,
            }),
        ),
    );
    prompt.insert(
        "3".to_owned(),
        node(
            "VAELoader",
            "加载VAE",
            json!({ "vae_name": stack.vae_name }),
        ),
    );
    prompt.insert(
        "4".to_owned(),
        node(
            "Lora Loader (LoraManager)",
            "Lora Loader (LoraManager)",
            json!({
                "model": link("1", 0),
                "clip": link("2", 0),
                "text": build_lora_syntax(&base.loras, false),
                "loras": build_lora_list(&base.loras),
                "__lm_autocomplete_meta_text": { "version": 1, "textWidgetName": "text" },
            }),
        ),
    );

    let editorial = &params.editorial;
    let pose_control_active = editorial.enabled && editorial.uses_pose_control();
    let positive_text = if pose_control_active {
        // 方案 A：姿势控制与提示词解耦——MOSSEditorialBuilder 仅借用 depth_map / strength 输出，
        // 覆盖提示词固定传入 Moss 主页面正向提示词（100% 由用户控制，禁用随机池）。
        let aspect = crate::moss_editorial::moss_aspect_for_base(base);
        let seed32 = resolved_seed.rem_euclid(1i64 << 32);
        // 插件母题为必填枚举，用户清空场景时传默认占位（覆盖提示词仍 100% 使用用户主输入框）
        let motif_for_node = if editorial.motif_is_empty() {
            crate::moss_editorial::MOSS_EDITORIAL_DEFAULT_MOTIF
        } else {
            editorial.motif.as_str()
        };
        prompt.insert(
            "editorial".to_owned(),
            node(
                "MOSSEditorialBuilder",
                "MOSS 姿势深度源",
                json!({
                    "随机种子": seed32,
                    "每次重随机": base.randomize_seed,
                    "角色": editorial.character,
                    "母题": motif_for_node,
                    "画幅": aspect,
                    "服装": editorial.costume,
                    "单品": editorial.item,
                    "覆盖提示词": positive_prompt,
                    "角色随机池": "关闭",
                    "角色随机作品": "",
                    "场景随机池": "关闭",
                    "LORA服装触发词": false,
                    "输出模式": editorial.output_mode,
                    "画框布局数据": "",
                    "画布宽度": res_w.clone(),
                    "画布高度": res_h.clone(),
                    "姿势参考": editorial.pose_id,
                    "姿势模式": editorial.pose_mode,
                    "姿势对齐人物框": editorial.pose_align_box,
                    "姿势控制强度": editorial.pose_strength,
                    "画面风格": editorial.art_style,
                    "触发词输入": "",
                }),
            ),
        );
        if show_text {
            prompt.insert(
                "editorial_preview".to_owned(),
                node(
                    "ShowText|pysssss",
                    "姿势控制提示词预览",
                    json!({ "text": link("editorial", 0) }),
                ),
            );
        }
        link("editorial", 0)
    } else if let Some(tipo) = base.tipo.as_ref().filter(|tipo| tipo.enabled) {
        let (id, slot) =
            insert_tipo_node(&mut prompt, json!(positive_prompt), base_w, base_h, tipo);
        if show_text {
            insert_tipo_preview_node(&mut prompt, (&id, slot));
        }
        link(&id, slot)
    } else {
        json!(positive_prompt)
    };
    prompt.insert(
        "5".to_owned(),
        node(
            "CLIPTextEncode",
            "正向提示词",
            json!({ "clip": link("4", 1), "text": positive_text }),
        ),
    );
    prompt.insert(
        "6".to_owned(),
        node(
            "CLIPTextEncode",
            "反向提示词",
            json!({ "clip": link("4", 1), "text": negative_prompt }),
        ),
    );

    let model_ref = if params.skip_layer.is_active() {
        prompt.insert(
            "7".to_owned(),
            node(
                "SkipLayerGuidanceDiTSimple",
                "Uncond skip (empty = off)",
                json!({
                    "model": link("4", 0),
                    "double_layers": params.skip_layer.double_layers,
                    "single_layers": params.skip_layer.single_layers,
                    "start_percent": params.skip_layer.start_percent,
                    "end_percent": params.skip_layer.end_percent,
                }),
            ),
        );
        link("7", 0)
    } else {
        link("4", 0)
    };
    prompt.insert(
        "8".to_owned(),
        node(
            "EmptyLatentImage",
            "空Latent图像",
            json!({
                "width": res_w,
                "height": res_h,
                "batch_size": base.batch_size,
            }),
        ),
    );
    let (positive_cond, negative_cond) = if pose_control_active {
        prompt.insert(
            "pose_control".to_owned(),
            node(
                "MOSSImageControl",
                "MOSS 姿势深度控制",
                json!({
                    "positive": link("5", 0),
                    "negative": link("6", 0),
                    "vae": link("3", 0),
                    "strength": link("editorial", 4),
                    "start_percent": 0.0,
                    "end_percent": editorial.pose_end_percent,
                    "depth_map": link("editorial", 3),
                }),
            ),
        );
        (link("pose_control", 0), link("pose_control", 1))
    } else {
        (link("5", 0), link("6", 0))
    };
    prompt.insert(
        "9".to_owned(),
        node(
            "KSampler",
            "K采样器",
            sampler_inputs(
                base,
                model_ref,
                positive_cond,
                negative_cond,
                link("8", 0),
                resolved_seed,
            ),
        ),
    );
    prompt.insert(
        "10".to_owned(),
        node(
            "VAEDecode",
            "VAE解码",
            json!({ "samples": link("9", 0), "vae": link("3", 0) }),
        ),
    );
    let mut final_image = insert_draw_text_node_sized(
        &mut prompt,
        base,
        ("10".to_owned(), 0),
        28,
        res_w.clone(),
        res_h.clone(),
    );
    final_image =
        insert_handwriting_node_sized(&mut prompt, base, final_image, res_w.clone(), res_h.clone());
    final_image = insert_watermark_node_sized(&mut prompt, base, final_image, res_w, res_h);
    prompt.insert(
        "999_save".to_owned(),
        node(
            "SaveImage",
            "保存图像",
            json!({
                "images": link(&final_image.0, final_image.1),
                "filename_prefix": output_prefix(
                    &base.filename_prefix,
                    MOSS_DEFAULT_PREFIX,
                    base.filename_suffix.as_deref(),
                ),
            }),
        ),
    );
    prompt
}

/* ------------------------------------------------------------------ *
 * 多人画框工作流 v2（MOSS 式分层数据模型 + 零串味两阶段 SDXL 分区条件）
 * ------------------------------------------------------------------ */

/// 多人画框工作流 v2：
/// - 内置 `LoraLoader` 链（无 `PCLazyLoraLoader` `/` 静默失效陷阱）。
/// - `<= 1` 个启用区域：单节点 `CLIPTextEncode`（零额外开销）。
/// - `2+` 个启用区域：
///   - 前段 `0.0 .. region_end`（默认 `0.55`）：各分区烘焙 `style + summary(去人数词) + background`，
///     经 `SolidMask + MaskComposite + FeatherMask(外边缘=0) + ConditioningSetMask(default)` 锁位；
///     若存在互补未覆盖区域且有 `background_prompt`，补 `complement = full - union` 背景遮罩；
///     仅当 `bridge_strength > 0` 时附加全局弱桥接（默认 `0.0`，实测最快 `17.48s` 且零串味）。
///   - 后段 `region_end .. 1.0`：**仅**使用不含角色私有特征的共享 `global_text` 统一光影/接缝，
///     彻底消除 S3.67 后段拼入全量角色词导致的服饰/发色串味（如水手领渗到白衬衫上）。
pub fn build_multi_prompt(
    params: &MultiGenerationParams,
    wildcards: &BTreeMap<String, Vec<String>>,
) -> ComfyPrompt {
    let base = &params.base;
    let resolved_seed = resolve_seed(base.seed, base.randomize_seed);
    let style_prefix = resolve_dynamic_prompt(&params.style_prefix, resolved_seed, wildcards);
    let summary = resolve_dynamic_prompt(&params.summary, resolved_seed, wildcards);
    let background =
        resolve_dynamic_prompt(&params.schedule.background_prompt, resolved_seed, wildcards);
    let negative_prompt = resolve_dynamic_prompt(&base.negative_prompt, resolved_seed, wildcards);
    let negative_text = if negative_prompt.trim().is_empty() {
        " ".to_owned()
    } else {
        negative_prompt
    };

    let global_text = crate::multi::join_non_empty(&[&style_prefix, &summary, &background]);
    let global_text_or_space = if global_text.is_empty() {
        " ".to_owned()
    } else {
        global_text.clone()
    };

    let mut active_regions: Vec<(&crate::multi::MultiRegion, String)> = params
        .regions
        .iter()
        .filter(|r| r.enabled)
        .filter_map(|r| {
            let combined = r.compiled_prompt();
            let text = resolve_dynamic_prompt(&combined, resolved_seed, wildcards);
            let trimmed = text.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some((r, trimmed.to_owned()))
            }
        })
        .collect();
    active_regions.sort_by_key(|(r, _)| r.kind.order());

    let mut prompt: ComfyPrompt = BTreeMap::new();
    let resolution_refs = insert_resolution_selector(&mut prompt, base);
    let (res_w, res_h) = resolution_refs
        .clone()
        .unwrap_or_else(|| (json!(base.width), json!(base.height)));
    prompt.insert(
        "1".to_owned(),
        node(
            "CheckpointLoaderSimple",
            "Load Checkpoint",
            json!({ "ckpt_name": base.checkpoint }),
        ),
    );

    let mut model_ref = link("1", 0);
    let mut clip_ref = link("1", 1);

    let refine_char_loras: Vec<String> =
        if params.schedule.refine_per_char_lora && active_regions.len() >= 2 {
            active_regions
                .iter()
                .filter(|(r, _)| {
                    r.kind == crate::multi::RegionKind::Character && !r.lora_name.trim().is_empty()
                })
                .map(|(r, _)| format_lora_name(&r.lora_name, true).to_ascii_lowercase())
                .collect()
        } else {
            Vec::new()
        };
    let refine_active = !refine_char_loras.is_empty();

    let active_loras: Vec<&LoraSelection> = base
        .loras
        .iter()
        .filter(|l| l.active && !l.name.trim().is_empty())
        // 开启分角色精修时，自动从 Pass 1 全局链跳过已绑定给某角色的专属 LoRA，避免双角色互串
        .filter(|l| {
            !refine_active
                || !refine_char_loras
                    .contains(&format_lora_name(&l.name, true).to_ascii_lowercase())
        })
        .collect();
    for (idx, lora) in active_loras.iter().enumerate() {
        let node_id = if idx == 0 {
            "25".to_owned()
        } else {
            format!("25_{idx}")
        };
        let strength_model = if lora.strength.is_finite() {
            lora.strength
        } else {
            1.0
        };
        let strength_clip = if lora.clip_strength.is_finite() {
            lora.clip_strength
        } else {
            strength_model
        };
        prompt.insert(
            node_id.clone(),
            node(
                "LoraLoader",
                "Load LoRA",
                json!({
                    "model": model_ref,
                    "clip": clip_ref,
                    "lora_name": format_lora_name(&lora.name, true),
                    "strength_model": strength_model,
                    "strength_clip": strength_clip,
                }),
            ),
        );
        model_ref = link(&node_id, 0);
        clip_ref = link(&node_id, 1);
    }
    let style_model_ref = model_ref.clone();
    let style_clip_ref = clip_ref.clone();

    let mut refine_targets: Vec<(usize, Value)> = Vec::new();
    let mut char_mask_refs: Vec<(usize, Value)> = Vec::new();

    let final_positive = if active_regions.len() <= 1 {
        let combined = if let Some((_, reg_text)) = active_regions.first() {
            crate::multi::join_non_empty(&[&global_text, reg_text])
        } else {
            global_text.clone()
        };
        prompt.insert(
            "3".to_owned(),
            node(
                "CLIPTextEncode",
                "全局/单人正向编码",
                json!({
                    "clip": clip_ref.clone(),
                    "text": if combined.is_empty() { " " } else { &combined },
                }),
            ),
        );
        link("3", 0)
    } else {
        let (canvas_w_i, canvas_h_i) = base.resolved_size();
        let canvas_w = canvas_w_i.max(16);
        let canvas_h = canvas_h_i.max(16);
        let region_end = params.schedule.region_end.clamp(0.20, 0.90);
        let bridge_strength = params.schedule.bridge_strength.clamp(0.0, 0.60);
        let base_for_region = crate::multi::strip_count_tags(&global_text);
        let base_for_env = crate::multi::join_non_empty(&[&style_prefix, &background]);
        let active_char_count = active_regions
            .iter()
            .filter(|(r, _)| r.kind == crate::multi::RegionKind::Character)
            .count();

        prompt.insert(
            "3".to_owned(),
            node(
                "CLIPTextEncode",
                "共享场景与画风编码",
                json!({
                    "clip": clip_ref.clone(),
                    "text": global_text_or_space,
                }),
            ),
        );

        let region_refs: Vec<&crate::multi::MultiRegion> =
            active_regions.iter().map(|(r, _)| *r).collect();
        let masks = crate::multi::compute_region_mask_rects(
            &region_refs,
            canvas_w,
            canvas_h,
            params.schedule.auto_full_bleed,
        );

        let mut region_cond: Option<Value> = None;
        let mut union_mask: Option<Value> = None;
        let mut has_full_coverage_region = false;

        for (idx, ((layer, text), rect)) in active_regions.iter().zip(masks.iter()).enumerate() {
            if rect.x == 0 && rect.y == 0 && rect.w >= canvas_w && rect.h >= canvas_h {
                has_full_coverage_region = true;
            }
            let prefix = format!("r{idx}");
            // 多人模式下自动剥离单个角色分区里误填的 `solo` / `2girls` 等冲突词
            let clean_text =
                if active_char_count >= 2 && layer.kind == crate::multi::RegionKind::Character {
                    crate::multi::strip_solo_and_count_tags(text)
                } else {
                    text.clone()
                };
            // 道具/局部背景仅烘焙画风+环境词，不混入共享场景里的人物互动/景别词（防“yuri desk”污染）
            let region_base = if layer.kind == crate::multi::RegionKind::Character {
                &base_for_region
            } else {
                &base_for_env
            };
            let baked_text = if region_base.is_empty() {
                clean_text
            } else if clean_text.is_empty() {
                region_base.clone()
            } else {
                format!("{region_base}, {clean_text}")
            };
            let weight = if layer.weight.is_finite() {
                layer.weight.clamp(0.0, 2.0)
            } else {
                1.0
            };

            let cond_id = format!("{prefix}_cond");
            let box_id = format!("{prefix}_box");
            let base_id = format!("{prefix}_base");
            let mask_id = format!("{prefix}_mask");
            let set_id = format!("{prefix}_set");

            prompt.insert(
                cond_id.clone(),
                node(
                    "CLIPTextEncode",
                    &format!("{}分区: {}", layer.kind.label_zh(), layer.name),
                    json!({ "clip": clip_ref.clone(), "text": baked_text }),
                ),
            );
            prompt.insert(
                box_id.clone(),
                node(
                    "SolidMask",
                    "分区遮罩",
                    json!({ "value": 1.0, "width": rect.w, "height": rect.h }),
                ),
            );
            prompt.insert(
                base_id.clone(),
                node(
                    "SolidMask",
                    "画布底 Mask",
                    json!({ "value": 0.0, "width": canvas_w, "height": canvas_h }),
                ),
            );
            prompt.insert(
                mask_id.clone(),
                node(
                    "MaskComposite",
                    "合成区域 Mask",
                    json!({
                        "destination": link(&base_id, 0),
                        "source": link(&box_id, 0),
                        "x": rect.x,
                        "y": rect.y,
                        "operation": "add",
                    }),
                ),
            );
            let mask_ref = if rect.feather_left > 0
                || rect.feather_right > 0
                || rect.feather_top > 0
                || rect.feather_bottom > 0
            {
                let feather_id = format!("{prefix}_feather");
                prompt.insert(
                    feather_id.clone(),
                    node(
                        "FeatherMask",
                        "内侧无缝羽化",
                        json!({
                            "mask": link(&mask_id, 0),
                            "left": rect.feather_left,
                            "top": rect.feather_top,
                            "right": rect.feather_right,
                            "bottom": rect.feather_bottom,
                        }),
                    ),
                );
                link(&feather_id, 0)
            } else {
                link(&mask_id, 0)
            };

            union_mask = Some(match union_mask {
                None => mask_ref.clone(),
                Some(prev) => {
                    let uid = format!("{prefix}_union");
                    prompt.insert(
                        uid.clone(),
                        node(
                            "MaskComposite",
                            "累计覆盖 Mask",
                            json!({
                                "destination": prev,
                                "source": mask_ref.clone(),
                                "x": 0,
                                "y": 0,
                                "operation": "add",
                            }),
                        ),
                    );
                    link(&uid, 0)
                }
            });

            prompt.insert(
                set_id.clone(),
                node(
                    "ConditioningSetMask",
                    "应用分区条件",
                    json!({
                        "conditioning": link(&cond_id, 0),
                        "mask": mask_ref.clone(),
                        "strength": weight,
                        "set_cond_area": "default",
                    }),
                ),
            );
            if layer.kind == crate::multi::RegionKind::Character {
                char_mask_refs.push((idx, mask_ref.clone()));
                if refine_active && !layer.lora_name.trim().is_empty() {
                    refine_targets.push((idx, mask_ref));
                }
            }

            region_cond = Some(match region_cond {
                None => link(&set_id, 0),
                Some(prev) => {
                    let comb_id = format!("{prefix}_combine");
                    prompt.insert(
                        comb_id.clone(),
                        node(
                            "ConditioningCombine",
                            "合并分区条件",
                            json!({ "conditioning_1": prev, "conditioning_2": link(&set_id, 0) }),
                        ),
                    );
                    link(&comb_id, 0)
                }
            });
        }

        // 若有互补背景需求且未全覆盖，补一张 `full - union` 背景遮罩，避免背景压过角色权重
        let mut stage1_ref = region_cond.unwrap_or_else(|| link("3", 0));
        // 用 16×16 网格判定所有分区是否已覆盖画布（含「上排双人 + 底部全宽道具」布局），
        // 避免全覆盖时仍生成全零 `bg_comp_mask`，白白多跑第 4 路 UNet 条件拖慢 ~25%。
        let canvas_fully_covered = !masks.is_empty() && {
            let mut covered = 0usize;
            let total = 16usize * 16usize;
            for gy in 0..16 {
                let py = ((gy as f64 + 0.5) / 16.0 * canvas_h as f64) as i64;
                for gx in 0..16 {
                    let px = ((gx as f64 + 0.5) / 16.0 * canvas_w as f64) as i64;
                    if masks
                        .iter()
                        .any(|m| px >= m.x && px < m.x + m.w && py >= m.y && py < m.y + m.h)
                    {
                        covered += 1;
                    }
                }
            }
            covered * 100 >= total * 98
        };
        if !background.trim().is_empty() && !has_full_coverage_region && !canvas_fully_covered {
            if let Some(u_mask) = union_mask {
                let bg_text = crate::multi::join_non_empty(&[&style_prefix, &background]);
                prompt.insert(
                    "bg_cond".to_owned(),
                    node(
                        "CLIPTextEncode",
                        "互补背景编码",
                        json!({ "clip": clip_ref.clone(), "text": bg_text }),
                    ),
                );
                prompt.insert(
                    "bg_full".to_owned(),
                    node(
                        "SolidMask",
                        "全画幅底 Mask",
                        json!({ "value": 1.0, "width": canvas_w, "height": canvas_h }),
                    ),
                );
                prompt.insert(
                    "bg_comp_mask".to_owned(),
                    node(
                        "MaskComposite",
                        "互补背景遮罩",
                        json!({
                            "destination": link("bg_full", 0),
                            "source": u_mask,
                            "x": 0,
                            "y": 0,
                            "operation": "subtract",
                        }),
                    ),
                );
                prompt.insert(
                    "bg_set".to_owned(),
                    node(
                        "ConditioningSetMask",
                        "应用互补背景",
                        json!({
                            "conditioning": link("bg_cond", 0),
                            "mask": link("bg_comp_mask", 0),
                            "strength": 1.0,
                            "set_cond_area": "default",
                        }),
                    ),
                );
                prompt.insert(
                    "bg_combine".to_owned(),
                    node(
                        "ConditioningCombine",
                        "合并互补背景",
                        json!({
                            "conditioning_1": link("bg_set", 0),
                            "conditioning_2": stage1_ref,
                        }),
                    ),
                );
                stage1_ref = link("bg_combine", 0);
            }
        }

        if bridge_strength > 0.001 {
            prompt.insert(
                "g_mask".to_owned(),
                node(
                    "SolidMask",
                    "全画幅桥接 Mask",
                    json!({ "value": 1.0, "width": canvas_w, "height": canvas_h }),
                ),
            );
            prompt.insert(
                "g_sm".to_owned(),
                node(
                    "ConditioningSetMask",
                    "弱化全画幅桥接",
                    json!({
                        "conditioning": link("3", 0),
                        "mask": link("g_mask", 0),
                        "strength": bridge_strength,
                        "set_cond_area": "default",
                    }),
                ),
            );
            prompt.insert(
                "comb_regions".to_owned(),
                node(
                    "ConditioningCombine",
                    "桥接+分区条件",
                    json!({
                        "conditioning_1": link("g_sm", 0),
                        "conditioning_2": stage1_ref,
                    }),
                ),
            );
            stage1_ref = link("comb_regions", 0);
        }

        prompt.insert(
            "ts_reg".to_owned(),
            node(
                "ConditioningSetTimestepRange",
                "分区锁位阶段",
                json!({
                    "conditioning": stage1_ref,
                    "start": 0.0,
                    "end": region_end,
                }),
            ),
        );
        prompt.insert(
            "ts_glb".to_owned(),
            node(
                "ConditioningSetTimestepRange",
                "共享光影融合精修",
                json!({
                    "conditioning": link("3", 0),
                    "start": region_end,
                    "end": 1.0,
                }),
            ),
        );
        prompt.insert(
            "final_pos".to_owned(),
            node(
                "ConditioningCombine",
                "合并两阶段条件",
                json!({
                    "conditioning_1": link("ts_reg", 0),
                    "conditioning_2": link("ts_glb", 0),
                }),
            ),
        );
        link("final_pos", 0)
    };

    prompt.insert(
        "7".to_owned(),
        node(
            "CLIPTextEncode",
            "多人负向编码",
            json!({
                "clip": clip_ref.clone(),
                "text": negative_text,
            }),
        ),
    );

    // Pass 1 分区负向隔离：将其他角色独有的外貌特征（如猫耳/发色/瞳色）直接压到当前角色框负向，
    // 防止兽耳/发色在 Pass 1 就串到人脸框外（零额外耗时，同时惠及单步与两步模式）。
    let final_negative = if char_mask_refs.len() >= 2 {
        let char_features: Vec<(usize, &str)> = active_regions
            .iter()
            .enumerate()
            .filter(|(_, (r, _))| r.kind == crate::multi::RegionKind::Character)
            .map(|(i, (r, _))| (i, r.prompt.as_str()))
            .collect();
        let mut neg_region_cond: Option<Value> = None;
        let mut any_excl = false;
        for (r_idx, m_ref) in &char_mask_refs {
            let (layer, _) = &active_regions[*r_idx];
            let others: Vec<&str> = char_features
                .iter()
                .filter(|(i, _)| *i != *r_idx)
                .map(|(_, t)| *t)
                .collect();
            let excl = crate::multi::cross_character_exclusive_tags(&layer.prompt, &others);
            if !excl.is_empty() {
                any_excl = true;
            }
            let r_neg_text = crate::multi::join_non_empty(&[&negative_text, &excl]);
            let nc_id = format!("r{r_idx}_neg_cond");
            let ns_id = format!("r{r_idx}_neg_set");
            prompt.insert(
                nc_id.clone(),
                node(
                    "CLIPTextEncode",
                    &format!("角色负向隔离: {}", layer.name),
                    json!({
                        "clip": clip_ref.clone(),
                        "text": r_neg_text,
                    }),
                ),
            );
            prompt.insert(
                ns_id.clone(),
                node(
                    "ConditioningSetMask",
                    &format!("应用负向隔离: {}", layer.name),
                    json!({
                        "conditioning": link(&nc_id, 0),
                        "mask": m_ref.clone(),
                        "strength": 1.0,
                        "set_cond_area": "default",
                    }),
                ),
            );
            neg_region_cond = Some(match neg_region_cond {
                None => link(&ns_id, 0),
                Some(prev) => {
                    let comb_id = format!("neg_comb_{r_idx}");
                    prompt.insert(
                        comb_id.clone(),
                        node(
                            "ConditioningCombine",
                            "合并分区负向隔离",
                            json!({
                                "conditioning_1": prev,
                                "conditioning_2": link(&ns_id, 0),
                            }),
                        ),
                    );
                    link(&comb_id, 0)
                }
            });
        }
        if any_excl {
            if let Some(nrc) = neg_region_cond {
                let reg_end = if params.schedule.region_end.is_finite() {
                    params.schedule.region_end.clamp(0.20, 0.90)
                } else {
                    crate::multi::DEFAULT_REGION_END
                };
                prompt.insert(
                    "neg_ts_reg".to_owned(),
                    node(
                        "ConditioningSetTimestepRange",
                        "分区负向隔离阶段",
                        json!({
                            "conditioning": nrc,
                            "start": 0.0,
                            "end": reg_end,
                        }),
                    ),
                );
                prompt.insert(
                    "neg_ts_glb".to_owned(),
                    node(
                        "ConditioningSetTimestepRange",
                        "共享融合负向",
                        json!({
                            "conditioning": link("7", 0),
                            "start": reg_end,
                            "end": 1.0,
                        }),
                    ),
                );
                prompt.insert(
                    "final_neg".to_owned(),
                    node(
                        "ConditioningCombine",
                        "合并两阶段负向",
                        json!({
                            "conditioning_1": link("neg_ts_reg", 0),
                            "conditioning_2": link("neg_ts_glb", 0),
                        }),
                    ),
                );
                link("final_neg", 0)
            } else {
                link("7", 0)
            }
        } else {
            link("7", 0)
        }
    } else {
        link("7", 0)
    };

    prompt.insert(
        "22".to_owned(),
        node(
            "ResolutionMasterSimplify",
            "Resolution Master Simplify",
            json!({ "width": res_w.clone(), "height": res_h.clone() }),
        ),
    );
    prompt.insert(
        "9".to_owned(),
        node(
            "EmptyLatentImage",
            "空 Latent",
            json!({
                "width": link("22", 0),
                "height": link("22", 1),
                "batch_size": base.batch_size,
            }),
        ),
    );
    prompt.insert(
        "4".to_owned(),
        node(
            "KSampler",
            "KSampler",
            sampler_inputs(
                base,
                model_ref,
                final_positive,
                final_negative,
                link("9", 0),
                resolved_seed,
            ),
        ),
    );

    prompt.insert(
        "10".to_owned(),
        node(
            "VAEDecode",
            "VAE Decode",
            json!({ "samples": link("4", 0), "vae": link("1", 2) }),
        ),
    );

    let mut final_image_src: (String, i64) = ("10".to_owned(), 0);
    if refine_active && !refine_targets.is_empty() {
        // 按画框左边缘 x1 排序，确保最左侧检测到的人脸对应最左侧角色框
        refine_targets.sort_by(|(a, _), (b, _)| {
            active_regions[*a].0.bbox[1].total_cmp(&active_regions[*b].0.bbox[1])
        });
        let refine_denoise = if params.schedule.refine_denoise.is_finite() {
            params.schedule.refine_denoise.clamp(0.25, 0.70)
        } else {
            0.45
        };
        let refine_steps = params.schedule.refine_steps.clamp(8, 28);
        let target_count = refine_targets.len() as i64;
        // 仅用角色外貌/服装字段（`r.prompt`）计算跨角色互斥负向，绝不把 `r.action` 互动/姿势词误塞进另一角色负向
        let all_char_features: Vec<(usize, String)> = active_regions
            .iter()
            .enumerate()
            .filter(|(_, (r, _))| r.kind == crate::multi::RegionKind::Character)
            .map(|(i, (r, _))| (i, r.prompt.clone()))
            .collect();

        prompt.insert(
            "p2_det".to_owned(),
            node(
                "UltralyticsDetectorProvider",
                "人脸检测器",
                json!({ "model_name": "bbox/face_yolov9c.pt" }),
            ),
        );
        prompt.insert(
            "p2_segs".to_owned(),
            node(
                "BboxDetectorSEGS",
                "检测角色人脸",
                json!({
                    "bbox_detector": link("p2_det", 0),
                    "image": link("10", 0),
                    "threshold": 0.35,
                    "dilation": 16,
                    "crop_factor": 1.65,
                    "drop_size": 30,
                    "labels": "all",
                }),
            ),
        );
        prompt.insert(
            "p2_top".to_owned(),
            node(
                "ImpactSEGSOrderedFilter",
                "选取最大人脸",
                json!({
                    "segs": link("p2_segs", 0),
                    "target": "area(=w*h)",
                    "order": true,
                    "take_start": 0,
                    "take_count": target_count,
                }),
            ),
        );

        for (seq, (r_idx, _mask_ref)) in refine_targets.into_iter().enumerate() {
            let (layer, raw_text) = &active_regions[r_idx];
            let p = format!("p2_{seq}");
            let ls = if layer.lora_strength.is_finite() {
                layer.lora_strength.clamp(0.0, 1.5)
            } else {
                0.85
            };
            let lora_id = format!("{p}_lora");
            let seg_id = format!("{p}_seg");
            let pos_id = format!("{p}_pos");
            let neg_id = format!("{p}_neg");
            let det_id = format!("{p}_detailer");

            prompt.insert(
                seg_id.clone(),
                node(
                    "ImpactSEGSOrderedFilter",
                    &format!("锁定第 {} 张脸(左→右)", seq + 1),
                    json!({
                        "segs": link("p2_top", 0),
                        "target": "x1",
                        "order": false,
                        "take_start": seq as i64,
                        "take_count": 1,
                    }),
                ),
            );
            prompt.insert(
                lora_id.clone(),
                node(
                    "LoraLoader",
                    &format!("分角色 LoRA: {}", layer.name),
                    json!({
                        "model": style_model_ref.clone(),
                        "clip": style_clip_ref.clone(),
                        "lora_name": format_lora_name(&layer.lora_name, true),
                        "strength_model": ls,
                        "strength_clip": ls,
                    }),
                ),
            );
            let char_only = crate::multi::strip_interaction_for_solo_refine(raw_text);
            let p2_text = crate::multi::join_non_empty(&[&style_prefix, &background, &char_only]);
            let other_prompts: Vec<&str> = all_char_features
                .iter()
                .filter(|(i, _)| *i != r_idx)
                .map(|(_, t)| t.as_str())
                .collect();
            let excl = crate::multi::cross_character_exclusive_tags(&layer.prompt, &other_prompts);
            let p2_neg = crate::multi::join_non_empty(&[&negative_text, &excl]);
            prompt.insert(
                pos_id.clone(),
                node(
                    "CLIPTextEncode",
                    &format!("精修正向: {}", layer.name),
                    json!({
                        "clip": link(&lora_id, 1),
                        "text": if p2_text.is_empty() { " " } else { &p2_text },
                    }),
                ),
            );
            prompt.insert(
                neg_id.clone(),
                node(
                    "CLIPTextEncode",
                    &format!("精修负向: {}", layer.name),
                    json!({
                        "clip": link(&lora_id, 1),
                        "text": if p2_neg.is_empty() { " " } else { &p2_neg },
                    }),
                ),
            );
            prompt.insert(
                det_id.clone(),
                node(
                    "DetailerForEach",
                    &format!("人脸 LoRA 精修: {}", layer.name),
                    json!({
                        "image": link(&final_image_src.0, final_image_src.1),
                        "segs": link(&seg_id, 0),
                        "model": link(&lora_id, 0),
                        "clip": link(&lora_id, 1),
                        "vae": link("1", 2),
                        "guide_size": 512,
                        "guide_size_for": true,
                        "max_size": 1024,
                        "seed": (resolved_seed.saturating_add(seq as i64 + 1)) % (MAX_SEED as i64),
                        "steps": refine_steps,
                        "cfg": base.cfg,
                        "sampler_name": base.sampler_name,
                        "scheduler": base.scheduler,
                        "positive": link(&pos_id, 0),
                        "negative": link(&neg_id, 0),
                        "denoise": refine_denoise,
                        "feather": 10,
                        "noise_mask": true,
                        "force_inpaint": true,
                        "wildcard": "",
                        "cycle": 1,
                        "noise_mask_feather": 10,
                    }),
                ),
            );
            final_image_src = (det_id, 0);
        }
    }

    if let Some(latent) = img2img_latent_sized(
        &mut prompt,
        base,
        link("1", 2),
        link("22", 0),
        link("22", 1),
    ) {
        prompt.remove("9");
        if let Some(ksampler) = prompt.get_mut("4") {
            ksampler
                .inputs
                .insert("latent_image".to_owned(), link(&latent.0, latent.1));
        }
    }

    let mut final_image =
        insert_draw_text_node_sized(&mut prompt, base, final_image_src, 28, res_w, res_h);
    final_image =
        insert_handwriting_node_sized(&mut prompt, base, final_image, link("22", 0), link("22", 1));
    final_image =
        insert_watermark_node_sized(&mut prompt, base, final_image, link("22", 0), link("22", 1));
    prompt.insert(
        "999_save".to_owned(),
        node(
            "SaveImage",
            "Save Image",
            json!({
                "images": link(&final_image.0, final_image.1),
                "filename_prefix": output_prefix(
                    &base.filename_prefix,
                    "多人/%date:yyyy-MM-dd%/ComfyUI",
                    base.filename_suffix.as_deref(),
                ),
            }),
        ),
    );
    prompt
}

/* ------------------------------------------------------------------ *
 * Anima 工作流（对齐 buildAnimaPrompt）
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnimaCaps {
    pub use_easy_hires_fix: bool,
    pub use_image_resize_kjv2: bool,
}

impl Default for AnimaCaps {
    fn default() -> Self {
        Self {
            use_easy_hires_fix: true,
            use_image_resize_kjv2: true,
        }
    }
}

struct AnimaUpscaleSpec<'a> {
    image: (String, i64),
    vae: Value,
    model_name: &'a str,
    rescale_method: &'a str,
    percent: f64,
    input_width: i64,
    input_height: i64,
    target_width: i64,
    target_height: i64,
    title: &'a str,
    use_easy_hires_fix: bool,
}

fn insert_anima_upscale(
    prompt: &mut ComfyPrompt,
    next_id: &mut i64,
    upscale_loader_id: &mut Option<String>,
    spec: AnimaUpscaleSpec<'_>,
) -> (String, i64) {
    let id = next_id.to_string();
    *next_id += 1;
    if spec.use_easy_hires_fix {
        prompt.insert(
            id.clone(),
            node(
                "easy hiresFix",
                spec.title,
                json!({
                    "model_name": spec.model_name,
                    "rescale_after_model": true,
                    "rescale_method": spec.rescale_method,
                    "rescale": "by percentage",
                    "percent": spec.percent,
                    "width": spec.input_width,
                    "height": spec.input_height,
                    "longer_side": spec.input_width.max(spec.input_height),
                    "crop": "disabled",
                    "image_output": "Hide",
                    "link_id": 0,
                    "save_prefix": "ComfyUI",
                    "image": link(&spec.image.0, spec.image.1),
                    "vae": spec.vae,
                }),
            ),
        );
        return (id, 1);
    }
    let loader_id = match upscale_loader_id {
        Some(existing) => existing.clone(),
        None => {
            let loader_id = next_id.to_string();
            *next_id += 1;
            prompt.insert(
                loader_id.clone(),
                node(
                    "UpscaleModelLoader",
                    "放大模型加载器",
                    json!({ "model_name": spec.model_name }),
                ),
            );
            *upscale_loader_id = Some(loader_id.clone());
            loader_id
        }
    };
    let upscale_id = next_id.to_string();
    *next_id += 1;
    prompt.insert(
        upscale_id.clone(),
        node(
            "ImageUpscaleWithModel",
            &format!("{}（模型放大）", spec.title),
            json!({
                "upscale_model": link(&loader_id, 0),
                "image": link(&spec.image.0, spec.image.1),
            }),
        ),
    );
    let scale_id = next_id.to_string();
    *next_id += 1;
    prompt.insert(
        scale_id.clone(),
        node(
            "ImageScale",
            spec.title,
            json!({
                "image": link(&upscale_id, 0),
                "upscale_method": spec.rescale_method,
                "width": spec.target_width,
                "height": spec.target_height,
                "crop": "disabled",
            }),
        ),
    );
    (scale_id, 0)
}

/// Anima 工作流（对齐 `buildAnimaPrompt`）：UNET/CLIP/VAE 模型栈 + LoRA → CFGZeroStar →
/// 提示词 → 图生图/空 latent → 基础采样 → 二次精修 → VAE 解码 → 放大① → 修复链 → 放大② →
/// 对比 → 文字/手写/水印 → 保存/预览。
pub fn build_anima_prompt(
    params: &AnimaGenerationParams,
    wildcards: &BTreeMap<String, Vec<String>>,
    caps: AnimaCaps,
) -> ComfyPrompt {
    let stages = &params.stages;
    let base = &params.base;
    let resolved_seed = resolve_seed(base.seed, base.randomize_seed);
    let refine_seed = if params.refine.sync_seed_with_base {
        resolved_seed
    } else {
        resolve_seed(0.0, true)
    };
    let positive_prompt = resolve_dynamic_prompt(&base.positive_prompt, resolved_seed, wildcards);
    let negative_prompt = resolve_dynamic_prompt(&base.negative_prompt, resolved_seed, wildcards);

    let mut prompt: ComfyPrompt = BTreeMap::new();
    let resolution_refs = insert_resolution_selector(&mut prompt, base);
    let (res_w, res_h) = resolution_refs
        .clone()
        .unwrap_or_else(|| (json!(base.width), json!(base.height)));
    let (base_w, base_h) = base.resolved_size();
    prompt.insert(
        "1".to_owned(),
        node(
            "UNETLoader",
            "UNet加载器",
            json!({
                "unet_name": params.model_stack.unet_name,
                "weight_dtype": params.model_stack.weight_dtype,
            }),
        ),
    );
    prompt.insert(
        "17".to_owned(),
        node(
            "CLIPLoader",
            "加载CLIP",
            json!({
                "clip_name": params.model_stack.clip_name,
                "type": params.model_stack.clip_type,
                "device": "default",
            }),
        ),
    );
    prompt.insert(
        "22".to_owned(),
        node(
            "VAELoader",
            "加载VAE",
            json!({ "vae_name": params.model_stack.vae_name }),
        ),
    );
    prompt.insert(
        "54".to_owned(),
        node(
            "Lora Loader (LoraManager)",
            "Lora Loader (LoraManager)",
            json!({
                "model": link("1", 0),
                "clip": link("17", 0),
                "text": build_lora_syntax(&base.loras, false),
                "loras": build_lora_list(&base.loras),
                "__lm_autocomplete_meta_text": { "version": 1, "textWidgetName": "text" },
            }),
        ),
    );

    let clip_ref = link("54", 1);
    let vae_ref = link("22", 0);
    let mut model_ref = link("54", 0);
    if stages.cfg_zero_star {
        prompt.insert(
            "49".to_owned(),
            node(
                "CFGZeroStar",
                "CFGZeroStar",
                json!({ "model": link("54", 0) }),
            ),
        );
        model_ref = link("49", 0);
    }

    if stages.wildcard_node {
        let wildcard_inputs = |text: &str| {
            json!({
                "wildcard_text": text,
                "populated_text": text,
                "mode": "populate",
                "seed": resolved_seed,
                "Select to add LoRA": "Select the LoRA to add to the text",
                "Select to add Wildcard": "Select the Wildcard to add to the text",
            })
        };
        prompt.insert(
            "3".to_owned(),
            node(
                "ImpactWildcardProcessor",
                "POSITIVE",
                wildcard_inputs(&positive_prompt),
            ),
        );
        prompt.insert(
            "4".to_owned(),
            node(
                "ImpactWildcardProcessor",
                "NEGATIVE",
                wildcard_inputs(&negative_prompt),
            ),
        );
    }
    let mut positive_text = if stages.wildcard_node {
        link("3", 0)
    } else {
        json!(positive_prompt)
    };
    if let Some(tipo) = base.tipo.as_ref().filter(|tipo| tipo.enabled) {
        let (id, slot) = insert_tipo_node(&mut prompt, positive_text, base_w, base_h, tipo);
        positive_text = link(&id, slot);
    }
    prompt.insert(
        "42".to_owned(),
        node(
            "CLIPTextEncode",
            "CLIP Text Encode (Positive Prompt)",
            json!({
                "text": positive_text,
                "clip": clip_ref,
            }),
        ),
    );
    prompt.insert(
        "45".to_owned(),
        node(
            "CLIPTextEncode",
            "CLIP Text Encode (Negative Prompt)",
            json!({
                "text": if stages.wildcard_node { link("4", 0) } else { json!(negative_prompt) },
                "clip": clip_ref,
            }),
        ),
    );

    let mut nominal_width = base_w as f64;
    let mut nominal_height = base_h as f64;
    let use_img2img = stages.img2img && !params.img2img.image_name.is_empty();
    let latent_ref: (String, i64) = if use_img2img {
        prompt.insert(
            "0".to_owned(),
            node(
                "LoadImage",
                "加载图像",
                json!({ "image": params.img2img.image_name }),
            ),
        );
        if caps.use_image_resize_kjv2 {
            let mut inputs = serde_json::Map::new();
            inputs.insert("image".to_owned(), link("0", 0));
            inputs.insert("width".to_owned(), res_w.clone());
            inputs.insert("height".to_owned(), res_h.clone());
            inputs.insert(
                "upscale_method".to_owned(),
                json!(params.img2img.upscale_method),
            );
            if let Some(keep) = &params.img2img.keep_proportion {
                inputs.insert("keep_proportion".to_owned(), json!(keep));
            }
            inputs.insert("pad_color".to_owned(), json!("0, 0, 0"));
            if let Some(crop) = &params.img2img.crop_position {
                inputs.insert("crop_position".to_owned(), json!(crop));
            }
            inputs.insert("divisible_by".to_owned(), json!(8));
            inputs.insert("device".to_owned(), json!("cpu"));
            prompt.insert(
                "32".to_owned(),
                node("ImageResizeKJv2", "Resize Image v2", Value::Object(inputs)),
            );
        } else {
            prompt.insert(
                "32".to_owned(),
                node(
                    "ImageScale",
                    "缩放参考图",
                    json!({
                        "image": link("0", 0),
                        "upscale_method": params.img2img.upscale_method,
                        "width": res_w.clone(),
                        "height": res_h.clone(),
                        "crop": "disabled",
                    }),
                ),
            );
        }
        prompt.insert(
            "34".to_owned(),
            node(
                "VAEEncode",
                "VAE编码",
                json!({ "pixels": link("32", 0), "vae": vae_ref }),
            ),
        );
        ("34".to_owned(), 0)
    } else {
        prompt.insert(
            "46".to_owned(),
            node(
                "EmptyLatentImage",
                "空Latent图像",
                json!({
                    "width": res_w.clone(),
                    "height": res_h.clone(),
                    "batch_size": base.batch_size,
                }),
            ),
        );
        ("46".to_owned(), 0)
    };

    prompt.insert(
        "5".to_owned(),
        node(
            "KSampler",
            "K采样器（基础生成）",
            json!({
                "seed": resolved_seed,
                "steps": base.steps,
                "cfg": base.cfg,
                "sampler_name": base.sampler_name,
                "scheduler": base.scheduler,
                "denoise": base.denoise,
                "model": model_ref,
                "positive": link("42", 0),
                "negative": link("45", 0),
                "latent_image": link(&latent_ref.0, latent_ref.1),
            }),
        ),
    );

    let mut last_latent = ("5".to_owned(), 0);
    if stages.refine_pass {
        prompt.insert(
            "25".to_owned(),
            node(
                "KSampler",
                "K采样器（二次精修）",
                json!({
                    "seed": refine_seed,
                    "steps": params.refine.steps,
                    "cfg": params.refine.cfg,
                    "sampler_name": params.refine.sampler_name,
                    "scheduler": params.refine.scheduler,
                    "denoise": params.refine.denoise,
                    "model": model_ref,
                    "positive": link("42", 0),
                    "negative": link("45", 0),
                    "latent_image": link("5", 0),
                }),
            ),
        );
        last_latent = ("25".to_owned(), 0);
    }

    prompt.insert(
        "48".to_owned(),
        node(
            "VAEDecode",
            "VAE解码",
            json!({ "samples": link(&last_latent.0, last_latent.1), "vae": vae_ref }),
        ),
    );

    let decoded_image = ("48".to_owned(), 0);
    let mut current_image = decoded_image.clone();
    let mut next_id = 60i64;
    let mut upscale_loader_id: Option<String> = None;

    if stages.hires_fix_pre {
        let (target_w, target_h) =
            anima_upscale_target_size(nominal_width, nominal_height, params.hires.pre_percent);
        let target_w = target_w as i64;
        let target_h = target_h as i64;
        current_image = insert_anima_upscale(
            &mut prompt,
            &mut next_id,
            &mut upscale_loader_id,
            AnimaUpscaleSpec {
                image: current_image.clone(),
                vae: vae_ref.clone(),
                model_name: &params.hires.model_name,
                rescale_method: &params.hires.rescale_method,
                percent: params.hires.pre_percent,
                input_width: nominal_width as i64,
                input_height: nominal_height as i64,
                target_width: target_w,
                target_height: target_h,
                title: "高清放大①",
                use_easy_hires_fix: caps.use_easy_hires_fix,
            },
        );
        nominal_width = target_w as f64;
        nominal_height = target_h as f64;
    }

    let mut detailer_stages: Vec<DetailerStage<'_>> = Vec::new();
    if stages.segs_detailer {
        detailer_stages.push(DetailerStage {
            key: "segs",
            detector: &params.face_detector,
            params: &params.segs_detailer,
            detailer_title: "全图修复 (SEGS)",
            detector_title: "全图检测器",
        });
    }
    if stages.hand_detailer {
        detailer_stages.push(DetailerStage {
            key: "hand",
            detector: &params.hand_detector,
            params: &params.hand_detailer,
            detailer_title: "手部修复",
            detector_title: "手部检测器",
        });
    }
    if stages.nsfw_detailer {
        detailer_stages.push(DetailerStage {
            key: "nsfw",
            detector: &params.nsfw_detector,
            params: &params.nsfw_detailer,
            detailer_title: "NSFW修复",
            detector_title: "NSFW检测器",
        });
    }
    if stages.face_detailer {
        detailer_stages.push(DetailerStage {
            key: "face",
            detector: &params.face_detector,
            params: &params.face_detailer,
            detailer_title: "脸部修复",
            detector_title: "脸部检测器",
        });
    }
    if stages.eyes_detailer {
        detailer_stages.push(DetailerStage {
            key: "eyes",
            detector: &params.eyes_detector,
            params: &params.eyes_detailer,
            detailer_title: "眼部修复",
            detector_title: "眼部检测器",
        });
    }
    if !detailer_stages.is_empty() {
        let chain_input = current_image.clone();
        let diff_id = next_id.to_string();
        next_id += 1;
        prompt.insert(
            diff_id.clone(),
            node(
                "DifferentialDiffusion",
                "差异扩散DifferentialDiffusion",
                json!({ "strength": 1, "model": model_ref }),
            ),
        );
        let detailer_model = link(&diff_id, 0);
        let (image, next) = append_detailer_chain(
            &mut prompt,
            &detailer_stages,
            chain_input.clone(),
            detailer_model.clone(),
            detailer_model,
            clip_ref.clone(),
            vae_ref.clone(),
            link("42", 0),
            link("45", 0),
            next_id,
            nominal_width as i64,
            nominal_height as i64,
            true,
            Some(if stages.hires_fix_pre {
                "高清放大图像"
            } else {
                "基础生成图像"
            }),
            &[chain_input],
        );
        current_image = image;
        next_id = next;
    }

    if stages.hires_fix_post {
        let (target_w, target_h) =
            anima_upscale_target_size(nominal_width, nominal_height, params.hires.post_percent);
        current_image = insert_anima_upscale(
            &mut prompt,
            &mut next_id,
            &mut upscale_loader_id,
            AnimaUpscaleSpec {
                image: current_image.clone(),
                vae: vae_ref.clone(),
                model_name: &params.hires.model_name,
                rescale_method: &params.hires.rescale_method,
                percent: params.hires.post_percent,
                input_width: nominal_width as i64,
                input_height: nominal_height as i64,
                target_width: target_w as i64,
                target_height: target_h as i64,
                title: "高清放大②",
                use_easy_hires_fix: caps.use_easy_hires_fix,
            },
        );
    }

    if current_image.0 != decoded_image.0 {
        let compare_id = next_id.to_string();
        next_id += 1;
        prompt.insert(
            compare_id,
            node(
                "Image Comparer (rgthree)",
                "生成结果 对比",
                json!({
                    "image_a": link(&decoded_image.0, decoded_image.1),
                    "image_b": link(&current_image.0, current_image.1),
                }),
            ),
        );
    }

    let (final_width, final_height) = if stages.hires_fix_post {
        let (w, h) =
            anima_upscale_target_size(nominal_width, nominal_height, params.hires.post_percent);
        (w as i64, h as i64)
    } else {
        (nominal_width as i64, nominal_height as i64)
    };

    let mut final_image = insert_draw_text_node_sized(
        &mut prompt,
        base,
        current_image,
        next_id,
        res_w.clone(),
        res_h.clone(),
    );
    final_image = insert_handwriting_node_sized(
        &mut prompt,
        base,
        final_image,
        json!(final_width),
        json!(final_height),
    );
    final_image = insert_watermark_node_sized(
        &mut prompt,
        base,
        final_image,
        json!(final_width),
        json!(final_height),
    );

    let prefix = output_prefix(
        &base.filename_prefix,
        "Anima/%date:yyyy-MM-dd%/ComfyUI",
        base.filename_suffix.as_deref(),
    );
    if stages.save_image {
        prompt.insert(
            "999_save".to_owned(),
            node(
                "SaveImage",
                "保存图像",
                json!({
                    "images": link(&final_image.0, final_image.1),
                    "filename_prefix": prefix,
                }),
            ),
        );
    } else {
        prompt.insert(
            "998_preview".to_owned(),
            node(
                "PreviewImage",
                "预览图像",
                json!({ "images": link(&final_image.0, final_image.1) }),
            ),
        );
    }
    prompt
}

/* ------------------------------------------------------------------ *
 * 高清修复工作流（对齐 buildHighresPrompt + detailerChain）
 * ------------------------------------------------------------------ */

fn num(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 9.0e15 {
        json!(value as i64)
    } else {
        json!(value)
    }
}

fn default_guide_size() -> f64 {
    1024.0
}
fn default_max_size() -> f64 {
    1400.0
}
fn default_detailer_steps() -> f64 {
    20.0
}
fn default_detailer_cfg() -> f64 {
    7.0
}
fn default_feather() -> f64 {
    5.0
}
fn default_bbox_threshold() -> f64 {
    0.5
}
fn default_bbox_dilation() -> f64 {
    10.0
}
fn default_bbox_crop_factor() -> f64 {
    3.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailerParams {
    #[serde(default = "default_guide_size")]
    pub guide_size: f64,
    #[serde(default = "default_max_size")]
    pub max_size: f64,
    #[serde(default = "default_detailer_steps")]
    pub steps: f64,
    #[serde(default = "default_detailer_cfg")]
    pub cfg: f64,
    #[serde(default)]
    pub denoise: f64,
    #[serde(default = "default_feather")]
    pub feather: f64,
    #[serde(default = "default_bbox_threshold")]
    pub bbox_threshold: f64,
    #[serde(default = "default_bbox_dilation")]
    pub bbox_dilation: f64,
    #[serde(default = "default_bbox_crop_factor")]
    pub bbox_crop_factor: f64,
    #[serde(default = "default_sampler")]
    pub sampler_name: String,
    #[serde(default = "default_scheduler")]
    pub scheduler: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noise_mask_feather: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tiled_encode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tiled_decode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inpaint_model: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sam_detection_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sam_dilation: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sam_threshold: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sam_mask_hint_threshold: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sam_mask_hint_use_negative: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drop_size: Option<f64>,
}

impl DetailerParams {
    pub fn new(denoise: f64) -> Self {
        Self {
            guide_size: default_guide_size(),
            max_size: default_max_size(),
            steps: default_detailer_steps(),
            cfg: default_detailer_cfg(),
            denoise,
            feather: default_feather(),
            bbox_threshold: default_bbox_threshold(),
            bbox_dilation: default_bbox_dilation(),
            bbox_crop_factor: default_bbox_crop_factor(),
            sampler_name: default_sampler(),
            scheduler: default_scheduler(),
            prompt: None,
            noise_mask_feather: None,
            tiled_encode: None,
            tiled_decode: None,
            inpaint_model: None,
            sam_detection_hint: None,
            sam_dilation: None,
            sam_threshold: None,
            sam_mask_hint_threshold: None,
            sam_mask_hint_use_negative: None,
            drop_size: None,
        }
    }
}

impl Default for DetailerParams {
    fn default() -> Self {
        Self::new(0.25)
    }
}

fn default_highres_upscale_method() -> String {
    "nearest-exact".to_owned()
}
fn default_scale_by() -> f64 {
    1.5
}
fn default_highres_seed() -> f64 {
    43.0
}
fn default_highres_steps() -> i64 {
    20
}
fn default_highres_cfg() -> f64 {
    8.0
}
fn default_highres_denoise() -> f64 {
    0.58
}
fn default_hand_detector() -> String {
    "bbox/hand_yolov8s.pt".to_owned()
}
fn default_face_detector() -> String {
    "bbox/face_yolov8m.pt".to_owned()
}
fn default_eyes_detector() -> String {
    "bbox/Eyeful_v2-Individual.pt".to_owned()
}
fn default_nsfw_detector() -> String {
    "segm/ntd11_anime_nsfw_segm_v5-variant1.pt".to_owned()
}
fn default_hand_detailer() -> DetailerParams {
    DetailerParams::new(0.38)
}
fn default_face_detailer() -> DetailerParams {
    DetailerParams::new(0.25)
}
fn default_eyes_detailer() -> DetailerParams {
    DetailerParams::new(0.24)
}
fn default_nsfw_detailer() -> DetailerParams {
    DetailerParams::new(0.3)
}
fn default_segs_detailer() -> DetailerParams {
    let mut segs = DetailerParams::new(0.24);
    segs.steps = 18.0;
    segs.cfg = 6.0;
    segs.guide_size = 512.0;
    segs.max_size = 1024.0;
    segs
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HighresParams {
    #[serde(flatten)]
    pub base: BaseGenerationParams,
    #[serde(default = "default_true")]
    pub enable_upscale: bool,
    #[serde(default)]
    pub enable_segs_detailer: bool,
    #[serde(default)]
    pub enable_hand_detailer: bool,
    #[serde(default)]
    pub enable_face_detailer: bool,
    #[serde(default)]
    pub enable_eyes_detailer: bool,
    #[serde(default)]
    pub enable_nsfw_detailer: bool,
    #[serde(default = "default_highres_upscale_method")]
    pub upscale_method: String,
    #[serde(default = "default_scale_by")]
    pub scale_by: f64,
    #[serde(default = "default_highres_seed")]
    pub highres_seed: f64,
    #[serde(default = "default_true")]
    pub sync_highres_seed: bool,
    #[serde(default = "default_true")]
    pub randomize_highres_seed: bool,
    #[serde(default = "default_highres_steps")]
    pub highres_steps: i64,
    #[serde(default = "default_highres_cfg")]
    pub highres_cfg: f64,
    #[serde(default = "default_highres_denoise")]
    pub highres_denoise: f64,
    #[serde(default = "default_hand_detector")]
    pub hand_detector: String,
    #[serde(default = "default_face_detector")]
    pub face_detector: String,
    #[serde(default = "default_eyes_detector")]
    pub eyes_detector: String,
    #[serde(default = "default_nsfw_detector")]
    pub nsfw_detector: String,
    #[serde(default = "default_hand_detailer")]
    pub hand_detailer: DetailerParams,
    #[serde(default = "default_face_detailer")]
    pub face_detailer: DetailerParams,
    #[serde(default = "default_eyes_detailer")]
    pub eyes_detailer: DetailerParams,
    #[serde(default = "default_nsfw_detailer")]
    pub nsfw_detailer: DetailerParams,
    #[serde(default = "default_segs_detailer")]
    pub segs_detailer: DetailerParams,
}

impl Default for HighresParams {
    fn default() -> Self {
        Self {
            base: BaseGenerationParams {
                filename_prefix: "高清修复/%date:yyyy-MM-dd%/ComfyUI".to_owned(),
                ..BaseGenerationParams::default()
            },
            enable_upscale: true,
            enable_segs_detailer: false,
            enable_hand_detailer: false,
            enable_face_detailer: false,
            enable_eyes_detailer: false,
            enable_nsfw_detailer: false,
            upscale_method: default_highres_upscale_method(),
            scale_by: default_scale_by(),
            highres_seed: default_highres_seed(),
            sync_highres_seed: true,
            randomize_highres_seed: true,
            highres_steps: default_highres_steps(),
            highres_cfg: default_highres_cfg(),
            highres_denoise: default_highres_denoise(),
            hand_detector: default_hand_detector(),
            face_detector: default_face_detector(),
            eyes_detector: default_eyes_detector(),
            nsfw_detector: default_nsfw_detector(),
            hand_detailer: default_hand_detailer(),
            face_detailer: default_face_detailer(),
            eyes_detailer: default_eyes_detailer(),
            nsfw_detailer: default_nsfw_detailer(),
            segs_detailer: default_segs_detailer(),
        }
    }
}

pub struct DetailerStage<'a> {
    pub key: &'static str,
    pub detector: &'a str,
    pub params: &'a DetailerParams,
    pub detailer_title: &'a str,
    pub detector_title: &'a str,
}

#[allow(clippy::too_many_arguments)]
fn face_detailer_node(
    detailer: &DetailerParams,
    image: Value,
    model: Value,
    clip: Value,
    vae: Value,
    positive: Value,
    negative: Value,
    detector_id: &str,
    is_segm: bool,
    sam_model: Option<Value>,
    title: &str,
) -> WfNode {
    let mut inputs = serde_json::Map::new();
    inputs.insert("image".to_owned(), image);
    inputs.insert("model".to_owned(), model);
    inputs.insert("clip".to_owned(), clip);
    inputs.insert("vae".to_owned(), vae);
    inputs.insert("guide_size".to_owned(), num(detailer.guide_size));
    inputs.insert("guide_size_for".to_owned(), json!(true));
    inputs.insert("max_size".to_owned(), num(detailer.max_size));
    inputs.insert("seed".to_owned(), json!(resolve_seed(0.0, true)));
    inputs.insert("steps".to_owned(), num(detailer.steps));
    inputs.insert("cfg".to_owned(), num(detailer.cfg));
    inputs.insert("sampler_name".to_owned(), json!(detailer.sampler_name));
    inputs.insert("scheduler".to_owned(), json!(detailer.scheduler));
    inputs.insert("positive".to_owned(), positive);
    inputs.insert("negative".to_owned(), negative);
    inputs.insert("denoise".to_owned(), num(detailer.denoise));
    inputs.insert("feather".to_owned(), num(detailer.feather));
    inputs.insert("noise_mask".to_owned(), json!(true));
    inputs.insert("force_inpaint".to_owned(), json!(true));
    inputs.insert("bbox_threshold".to_owned(), num(detailer.bbox_threshold));
    inputs.insert("bbox_dilation".to_owned(), num(detailer.bbox_dilation));
    inputs.insert(
        "bbox_crop_factor".to_owned(),
        num(detailer.bbox_crop_factor),
    );
    inputs.insert(
        "sam_detection_hint".to_owned(),
        json!(detailer
            .sam_detection_hint
            .clone()
            .unwrap_or_else(|| "center-1".to_owned())),
    );
    inputs.insert(
        "sam_dilation".to_owned(),
        num(detailer.sam_dilation.unwrap_or(0.0)),
    );
    inputs.insert(
        "sam_threshold".to_owned(),
        num(detailer.sam_threshold.unwrap_or(0.93)),
    );
    inputs.insert("sam_bbox_expansion".to_owned(), json!(0));
    inputs.insert(
        "sam_mask_hint_threshold".to_owned(),
        num(detailer.sam_mask_hint_threshold.unwrap_or(0.7)),
    );
    inputs.insert(
        "sam_mask_hint_use_negative".to_owned(),
        json!(detailer
            .sam_mask_hint_use_negative
            .clone()
            .unwrap_or_else(|| "False".to_owned())),
    );
    inputs.insert(
        "drop_size".to_owned(),
        num(detailer.drop_size.unwrap_or(10.0)),
    );
    inputs.insert("bbox_detector".to_owned(), link(detector_id, 0));
    inputs.insert(
        "wildcard".to_owned(),
        json!(detailer.prompt.clone().unwrap_or_default()),
    );
    inputs.insert("cycle".to_owned(), json!(1));
    if let Some(value) = detailer.noise_mask_feather {
        inputs.insert("noise_mask_feather".to_owned(), num(value));
    }
    if let Some(value) = detailer.tiled_encode {
        inputs.insert("tiled_encode".to_owned(), json!(value));
    }
    if let Some(value) = detailer.tiled_decode {
        inputs.insert("tiled_decode".to_owned(), json!(value));
    }
    if let Some(value) = detailer.inpaint_model {
        inputs.insert("inpaint_model".to_owned(), json!(value));
    }
    if is_segm {
        inputs.insert("segm_detector_opt".to_owned(), link(detector_id, 1));
    } else if let Some(sam) = sam_model {
        inputs.insert("sam_model_opt".to_owned(), sam);
    }
    WfNode {
        class_type: "FaceDetailer".to_owned(),
        inputs,
        meta: Some(WfMeta {
            title: title.to_owned(),
        }),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn append_detailer_chain(
    prompt: &mut ComfyPrompt,
    stages: &[DetailerStage<'_>],
    image: (String, i64),
    model: Value,
    diffusion_model: Value,
    clip: Value,
    vae: Value,
    positive: Value,
    negative: Value,
    mut next_id: i64,
    segs_mask_width: i64,
    segs_mask_height: i64,
    pre_diffused_model: bool,
    leading_preview_title: Option<&str>,
    already_previewed_refs: &[(String, i64)],
) -> ((String, i64), i64) {
    let mut current_image = image;
    if let Some(title) = leading_preview_title {
        let preview_id = next_id.to_string();
        next_id += 1;
        prompt.insert(
            preview_id,
            node(
                "PreviewImage",
                title,
                json!({ "images": link(&current_image.0, current_image.1) }),
            ),
        );
    }
    let mut sam_model_id: Option<String> = None;
    for stage in stages {
        if !already_previewed_refs
            .iter()
            .any(|(id, _)| id == &current_image.0)
        {
            let preview_id = next_id.to_string();
            next_id += 1;
            prompt.insert(
                preview_id,
                node(
                    "PreviewImage",
                    &format!("进入{}前", stage.detailer_title),
                    json!({ "images": link(&current_image.0, current_image.1) }),
                ),
            );
        }
        if stage.key == "segs" {
            let p = stage.params;
            let solid_id = next_id.to_string();
            next_id += 1;
            prompt.insert(
                solid_id.clone(),
                node(
                    "SolidMask",
                    "全图蒙版",
                    json!({ "value": 1, "width": segs_mask_width, "height": segs_mask_height }),
                ),
            );
            let mask_to_segs_id = next_id.to_string();
            next_id += 1;
            prompt.insert(
                mask_to_segs_id.clone(),
                node(
                    "MaskToSEGS",
                    "MASK to SEGS",
                    json!({
                        "combined": false,
                        "crop_factor": 1,
                        "bbox_fill": false,
                        "drop_size": 10,
                        "contour_fill": false,
                        "mask": link(&solid_id, 0),
                    }),
                ),
            );
            let mut segs_model_ref = model.clone();
            if !pre_diffused_model {
                let diff_id = next_id.to_string();
                next_id += 1;
                prompt.insert(
                    diff_id.clone(),
                    node(
                        "DifferentialDiffusion",
                        "差异扩散",
                        json!({ "strength": 1, "model": diffusion_model.clone() }),
                    ),
                );
                segs_model_ref = link(&diff_id, 0);
            }
            let segs_detailer_id = next_id.to_string();
            next_id += 1;
            prompt.insert(
                segs_detailer_id.clone(),
                node(
                    "DetailerForEach",
                    stage.detailer_title,
                    json!({
                        "guide_size": num(p.guide_size),
                        "guide_size_for": true,
                        "max_size": num(p.max_size),
                        "seed": resolve_seed(0.0, true),
                        "steps": num(p.steps),
                        "cfg": num(p.cfg),
                        "sampler_name": p.sampler_name,
                        "scheduler": p.scheduler,
                        "denoise": num(p.denoise),
                        "feather": num(p.feather),
                        "noise_mask": true,
                        "force_inpaint": true,
                        "wildcard": p.prompt.clone().unwrap_or_default(),
                        "cycle": 1,
                        "inpaint_model": p.inpaint_model.unwrap_or(false),
                        "noise_mask_feather": num(p.noise_mask_feather.unwrap_or(32.0)),
                        "tiled_encode": p.tiled_encode.unwrap_or(false),
                        "tiled_decode": p.tiled_decode.unwrap_or(false),
                        "image": link(&current_image.0, current_image.1),
                        "segs": link(&mask_to_segs_id, 0),
                        "model": segs_model_ref,
                        "clip": clip.clone(),
                        "vae": vae.clone(),
                        "positive": positive.clone(),
                        "negative": negative.clone(),
                    }),
                ),
            );
            current_image = (segs_detailer_id, 0);
            continue;
        }
        let detector_id = next_id.to_string();
        next_id += 1;
        let detailer_id = next_id.to_string();
        next_id += 1;
        prompt.insert(
            detector_id.clone(),
            node(
                "UltralyticsDetectorProvider",
                stage.detector_title,
                json!({ "model_name": stage.detector }),
            ),
        );
        let sam_model = if stage.detector.contains("segm") {
            None
        } else {
            let id = sam_model_id.get_or_insert_with(|| {
                let id = next_id.to_string();
                next_id += 1;
                prompt.insert(
                    id.clone(),
                    node(
                        "SAMLoader",
                        "SAM 加载器",
                        json!({ "model_name": "sam_vit_b_01ec64.pth", "device_mode": "AUTO" }),
                    ),
                );
                id
            });
            Some(link(id, 0))
        };
        let detailer_node = face_detailer_node(
            stage.params,
            link(&current_image.0, current_image.1),
            model.clone(),
            clip.clone(),
            vae.clone(),
            positive.clone(),
            negative.clone(),
            &detector_id,
            stage.detector.contains("segm"),
            sam_model,
            stage.detailer_title,
        );
        prompt.insert(detailer_id.clone(), detailer_node);
        current_image = (detailer_id, 0);
    }
    (current_image, next_id)
}

/// 高清修复工作流（对齐 `buildHighresPrompt`）。
pub fn build_highres_prompt(
    params: &HighresParams,
    wildcards: &BTreeMap<String, Vec<String>>,
) -> ComfyPrompt {
    let base = &params.base;
    let base_seed = resolve_seed(base.seed, base.randomize_seed);
    let highres_seed = if params.sync_highres_seed {
        base_seed
    } else {
        resolve_seed(params.highres_seed, params.randomize_highres_seed)
    };
    let positive_prompt = resolve_dynamic_prompt(&base.positive_prompt, base_seed, wildcards);
    let negative_prompt = resolve_dynamic_prompt(&base.negative_prompt, base_seed, wildcards);

    let mut prompt: ComfyPrompt = BTreeMap::new();
    let resolution_refs = insert_resolution_selector(&mut prompt, base);
    let (res_w, res_h) = resolution_refs
        .clone()
        .unwrap_or_else(|| (json!(base.width), json!(base.height)));
    let (base_w, base_h) = base.resolved_size();
    prompt.insert(
        "1".to_owned(),
        node(
            "CheckpointLoaderSimple",
            "Load Checkpoint",
            json!({ "ckpt_name": base.checkpoint }),
        ),
    );
    prompt.insert(
        "2".to_owned(),
        node(
            "Lora Loader (LoraManager)",
            "Lora Loader (LoraManager)",
            json!({
                "model": link("1", 0),
                "clip": link("1", 1),
                "text": build_lora_syntax(&base.loras, false),
                "loras": build_lora_list(&base.loras),
                "__lm_autocomplete_meta_text": { "version": 1, "textWidgetName": "text" },
            }),
        ),
    );
    let positive_text = if let Some(tipo) = base.tipo.as_ref().filter(|tipo| tipo.enabled) {
        let (id, slot) =
            insert_tipo_node(&mut prompt, json!(positive_prompt), base_w, base_h, tipo);
        link(&id, slot)
    } else {
        json!(positive_prompt)
    };
    prompt.insert(
        "3".to_owned(),
        node(
            "CLIPTextEncode",
            "正向提示词",
            json!({ "clip": link("2", 1), "text": positive_text }),
        ),
    );
    prompt.insert(
        "4".to_owned(),
        node(
            "CLIPTextEncode",
            "反向提示词",
            json!({ "clip": link("2", 1), "text": negative_prompt }),
        ),
    );
    prompt.insert(
        "5".to_owned(),
        node(
            "EmptyLatentImage",
            "空 Latent",
            json!({
                "width": res_w.clone(),
                "height": res_h.clone(),
                "batch_size": base.batch_size,
            }),
        ),
    );
    prompt.insert(
        "6".to_owned(),
        node(
            "KSampler",
            "基础采样",
            sampler_inputs(
                base,
                link("2", 0),
                link("3", 0),
                link("4", 0),
                link("5", 0),
                base_seed,
            ),
        ),
    );
    prompt.insert(
        "base_vae_decode".to_owned(),
        node(
            "VAEDecode",
            "基础图像解码",
            json!({ "samples": link("6", 0), "vae": link("1", 2) }),
        ),
    );

    if let Some(latent) = img2img_latent_sized(
        &mut prompt,
        base,
        link("1", 2),
        res_w.clone(),
        res_h.clone(),
    ) {
        prompt.remove("5");
        if let Some(ksampler) = prompt.get_mut("6") {
            ksampler
                .inputs
                .insert("latent_image".to_owned(), link(&latent.0, latent.1));
        }
    }

    let enable_upscale = params.enable_upscale;
    if enable_upscale {
        prompt.insert(
            "7".to_owned(),
            node(
                "LatentUpscaleBy",
                "Latent 高清放大",
                json!({
                    "samples": link("6", 0),
                    "upscale_method": params.upscale_method,
                    "scale_by": num(params.scale_by),
                }),
            ),
        );
        prompt.insert(
            "8".to_owned(),
            node(
                "KSampler",
                "高清修复采样",
                json!({
                    "seed": highres_seed,
                    "steps": params.highres_steps,
                    "cfg": num(params.highres_cfg),
                    "sampler_name": base.sampler_name,
                    "scheduler": base.scheduler,
                    "denoise": num(params.highres_denoise),
                    "model": link("2", 0),
                    "positive": link("3", 0),
                    "negative": link("4", 0),
                    "latent_image": link("7", 0),
                }),
            ),
        );
        prompt.insert(
            "9".to_owned(),
            node(
                "VAEDecode",
                "高清修复 VAE Decode",
                json!({ "samples": link("8", 0), "vae": link("1", 2) }),
            ),
        );
    }

    let mut current_image: (String, i64) = if enable_upscale {
        ("9".to_owned(), 0)
    } else {
        ("base_vae_decode".to_owned(), 0)
    };
    let mut next_id = 10;
    let mut stages: Vec<DetailerStage<'_>> = Vec::new();
    if params.enable_segs_detailer {
        stages.push(DetailerStage {
            key: "segs",
            detector: &params.face_detector,
            params: &params.segs_detailer,
            detailer_title: "全图修复 (SEGS)",
            detector_title: "全图检测器",
        });
    }
    if params.enable_face_detailer {
        stages.push(DetailerStage {
            key: "face",
            detector: &params.face_detector,
            params: &params.face_detailer,
            detailer_title: "脸部修复",
            detector_title: "脸部检测器",
        });
    }
    if params.enable_eyes_detailer {
        stages.push(DetailerStage {
            key: "eyes",
            detector: &params.eyes_detector,
            params: &params.eyes_detailer,
            detailer_title: "眼部修复",
            detector_title: "眼部检测器",
        });
    }
    if params.enable_nsfw_detailer {
        stages.push(DetailerStage {
            key: "nsfw",
            detector: &params.nsfw_detector,
            params: &params.nsfw_detailer,
            detailer_title: "NSFW修复",
            detector_title: "NSFW检测器",
        });
    }
    if params.enable_hand_detailer {
        stages.push(DetailerStage {
            key: "hand",
            detector: &params.hand_detector,
            params: &params.hand_detailer,
            detailer_title: "手部修复",
            detector_title: "手部检测器",
        });
    }
    let scaled_width = if enable_upscale {
        (base_w as f64 * params.scale_by).round() as i64
    } else {
        base_w
    };
    let scaled_height = if enable_upscale {
        (base_h as f64 * params.scale_by).round() as i64
    } else {
        base_h
    };
    if !stages.is_empty() {
        let leading = if enable_upscale {
            "高清放大图像"
        } else {
            "基础生成图像"
        };
        let already = vec![("9".to_owned(), 0), ("base_vae_decode".to_owned(), 0)];
        let (image, next) = append_detailer_chain(
            &mut prompt,
            &stages,
            current_image,
            link("2", 0),
            link("2", 0),
            link("2", 1),
            link("1", 2),
            link("3", 0),
            link("4", 0),
            next_id,
            scaled_width,
            scaled_height,
            false,
            Some(leading),
            &already,
        );
        current_image = image;
        next_id = next;
    }

    let compare_id = next_id.to_string();
    next_id += 1;
    prompt.insert(
        compare_id,
        node(
            "Image Comparer (rgthree)",
            "生成结果 对比",
            json!({
                "image_a": link("base_vae_decode", 0),
                "image_b": link(&current_image.0, current_image.1),
            }),
        ),
    );

    let mut final_image = insert_draw_text_node_sized(
        &mut prompt,
        base,
        current_image,
        next_id,
        res_w.clone(),
        res_h.clone(),
    );
    next_id += 2;
    final_image = insert_handwriting_node_sized(
        &mut prompt,
        base,
        final_image,
        json!(scaled_width),
        json!(scaled_height),
    );
    final_image = insert_watermark_node_sized(
        &mut prompt,
        base,
        final_image,
        json!(scaled_width),
        json!(scaled_height),
    );
    prompt.insert(
        next_id.to_string(),
        node(
            "SaveImage",
            "Save Image",
            json!({
                "images": link(&final_image.0, final_image.1),
                "filename_prefix": output_prefix(
                    &base.filename_prefix,
                    "高清修复/%date:yyyy-MM-dd%/ComfyUI",
                    base.filename_suffix.as_deref(),
                ),
            }),
        ),
    );
    prompt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lora_name_and_syntax() {
        assert_eq!(format_lora_name("a/b", true), "a\\b.safetensors");
        assert_eq!(
            format_lora_name("a\\b.safetensors", true),
            "a\\b.safetensors"
        );
        assert_eq!(format_lora_name("a/b.safetensors", false), "a\\b");
        assert_eq!(format_strength(1.0), "1");
        assert_eq!(format_strength(0.75), "0.75");
        assert_eq!(format_strength(0.5), "0.5");
        let loras = vec![
            LoraSelection::new("style/a", 0.8),
            LoraSelection {
                active: false,
                ..LoraSelection::new("off", 1.0)
            },
        ];
        assert_eq!(
            build_lora_syntax(&loras, true),
            "<lora:style\\a.safetensors:0.8>"
        );
        assert_eq!(build_lora_syntax(&loras, false), "<lora:style\\a:0.8>");
    }

    #[test]
    fn seed_resolution() {
        assert_eq!(resolve_seed(42.9, false), 42);
        assert_eq!(resolve_seed(-5.0, false), 0);
        let random = resolve_seed(42.0, true);
        assert!((0..=MAX_SEED as i64).contains(&random));
    }

    #[test]
    fn dynamic_prompt_is_deterministic() {
        let mut registry = BTreeMap::new();
        registry.insert(
            "color".to_owned(),
            vec!["red".to_owned(), "blue".to_owned()],
        );
        let text = "{a|b|c} __color__ __missing__";
        let first = resolve_dynamic_prompt(text, 42, &registry);
        let second = resolve_dynamic_prompt(text, 42, &registry);
        assert_eq!(first, second);
        assert!(first.contains("__missing__"));
        assert!(first.starts_with('a') || first.starts_with('b') || first.starts_with('c'));
        assert!(
            first.contains("red") || first.contains("blue"),
            "first={first:?}"
        );
    }

    #[test]
    fn choices_handle_escapes_and_literals() {
        let mut rng = Mulberry32::new(1);
        let picked = resolve_choices("\\{x\\} {only} {a|b}", &mut rng);
        assert!(
            picked == "{x} {only} a" || picked == "{x} {only} b",
            "picked={picked:?}"
        );
    }

    #[test]
    fn hash_seed_matches_js_utf16() {
        // FNV-1a of "42": h=2166136261; h^=52; h*=16777619; h^=50; h*=16777619
        let mut h: u32 = 2166136261;
        for unit in "42".encode_utf16() {
            h ^= unit as u32;
            h = h.wrapping_mul(16777619);
        }
        assert_eq!(hash_seed("42"), h);
    }

    #[test]
    fn default_prompt_structure() {
        let params = BaseGenerationParams {
            checkpoint: "model.safetensors".to_owned(),
            positive_prompt: "1girl".to_owned(),
            negative_prompt: "lowres".to_owned(),
            seed: 123.0,
            randomize_seed: false,
            loras: vec![LoraSelection::new("style", 0.8)],
            ..BaseGenerationParams::default()
        };
        let prompt = build_default_prompt(&params, &BTreeMap::new());
        assert_eq!(prompt.len(), 8);
        assert_eq!(prompt["1"].class_type, "CheckpointLoaderSimple");
        assert_eq!(prompt["1"].inputs["ckpt_name"], "model.safetensors");
        assert_eq!(prompt["2"].class_type, "Lora Loader (LoraManager)");
        assert_eq!(prompt["2"].inputs["text"], "<lora:style:0.8>");
        assert_eq!(
            prompt["3"].inputs["text"],
            "<lora:style.safetensors:0.8>\n1girl"
        );
        assert_eq!(prompt["4"].inputs["text"], "lowres");
        assert_eq!(prompt["5"].inputs["width"], 832);
        assert_eq!(prompt["6"].inputs["seed"], 123);
        assert_eq!(prompt["6"].inputs["latent_image"], json!(["5", 0]));
        assert_eq!(prompt["999_save"].class_type, "SaveImage");
        assert_eq!(prompt["999_save"].inputs["images"], json!(["7", 0]));
        assert!(prompt["999_save"].inputs["filename_prefix"]
            .as_str()
            .unwrap()
            .starts_with("默认生图/"));
        assert_eq!(prompt["6"].meta.as_ref().unwrap().title, "KSampler");
    }

    #[test]
    fn img2img_replaces_empty_latent() {
        let params = BaseGenerationParams {
            randomize_seed: false,
            batch_size: 2,
            img2img: Some(Img2ImgParams {
                enabled: true,
                image_name: "ref.png".to_owned(),
                ..Img2ImgParams::default()
            }),
            ..BaseGenerationParams::default()
        };
        let prompt = build_default_prompt(&params, &BTreeMap::new());
        assert!(!prompt.contains_key("5"));
        assert_eq!(prompt["i2i_load"].class_type, "LoadImage");
        assert_eq!(prompt["i2i_encode"].class_type, "VAEEncode");
        assert_eq!(prompt["i2i_repeat"].inputs["amount"], 2);
        assert_eq!(prompt["6"].inputs["latent_image"], json!(["i2i_repeat", 0]));
    }

    #[test]
    fn inpaint_uses_mask_node() {
        let params = BaseGenerationParams {
            randomize_seed: false,
            img2img: Some(Img2ImgParams {
                enabled: true,
                image_name: "ref.png".to_owned(),
                mask_name: Some("mask.png".to_owned()),
                fit: "crop".to_owned(),
                ..Img2ImgParams::default()
            }),
            ..BaseGenerationParams::default()
        };
        let prompt = build_default_prompt(&params, &BTreeMap::new());
        assert_eq!(prompt["i2i_scale"].inputs["crop"], "center");
        assert_eq!(prompt["i2i_encode"].class_type, "VAEEncodeForInpaint");
        assert_eq!(prompt["i2i_mask_load"].inputs["channel"], "red");
    }

    #[test]
    fn draw_text_and_layers_chain() {
        let draw = DrawTextParams {
            enabled: true,
            text: "Hello".to_owned(),
            handwriting: Some(HandwritingParams {
                enabled: true,
                image_name: "hw.png".to_owned(),
                mask_name: "hw_mask.png".to_owned(),
                drawn_width: None,
                drawn_height: None,
            }),
            watermark: Some(WatermarkBakeConfig {
                enabled: true,
                text: "wm".to_owned(),
                image_name: "wm.png".to_owned(),
                mask_name: "wm_mask.png".to_owned(),
                ..Default::default()
            }),
            ..DrawTextParams::default()
        };
        let params = BaseGenerationParams {
            randomize_seed: false,
            draw_text: Some(draw),
            ..BaseGenerationParams::default()
        };
        let prompt = build_default_prompt(&params, &BTreeMap::new());
        assert_eq!(prompt["8"].class_type, "DrawTextAdvanced");
        assert_eq!(prompt["8"].inputs["img_composite"], json!(["7", 0]));
        assert_eq!(prompt["hw_mix"].inputs["destination"], json!(["8", 0]));
        assert_eq!(prompt["wm_mix"].inputs["destination"], json!(["hw_mix", 0]));
        assert_eq!(prompt["999_save"].inputs["images"], json!(["wm_mix", 0]));
    }

    #[test]
    fn empty_draw_text_is_skipped() {
        let draw = DrawTextParams {
            enabled: true,
            text: "   ".to_owned(),
            ..DrawTextParams::default()
        };
        let params = BaseGenerationParams {
            randomize_seed: false,
            draw_text: Some(draw),
            ..BaseGenerationParams::default()
        };
        let prompt = build_default_prompt(&params, &BTreeMap::new());
        assert!(!prompt.contains_key("8"));
        assert_eq!(prompt["999_save"].inputs["images"], json!(["7", 0]));
    }

    #[test]
    fn output_prefix_expands_date_and_sanitizes() {
        let out = output_prefix("a:b/%date:yyyy%/c", "fallback", Some("x/y"));
        assert!(out.starts_with("a_b/20"), "{out}");
        assert!(out.ends_with("/c_x_y"), "{out}");
        assert_eq!(output_prefix("  ", "fallback", None), "fallback");
    }

    #[test]
    fn params_roundtrip_json() {
        let params = BaseGenerationParams::default();
        let value = serde_json::to_value(&params).unwrap();
        assert_eq!(value["width"], 832);
        assert_eq!(value["randomizeSeed"], true);
        assert_eq!(value["samplerName"], "euler_ancestral");
        assert_eq!(value["img2img"]["fit"], "stretch");
        assert_eq!(value["drawText"]["syncWithImage"], true);
        let back: BaseGenerationParams = serde_json::from_value(value).unwrap();
        assert_eq!(back, params);
        // 旧数据缺字段时用默认值补齐
        let partial: BaseGenerationParams =
            serde_json::from_value(json!({"checkpoint": "x"})).unwrap();
        assert_eq!(partial.width, 832);
        assert_eq!(partial.steps, 20);
    }
}

#[cfg(test)]
mod highres_tests {
    use super::*;

    fn params() -> HighresParams {
        HighresParams {
            base: BaseGenerationParams {
                checkpoint: "model.safetensors".to_owned(),
                positive_prompt: "1girl".to_owned(),
                negative_prompt: "lowres".to_owned(),
                seed: 123.0,
                randomize_seed: false,
                filename_prefix: "高清修复/%date:yyyy-MM-dd%/ComfyUI".to_owned(),
                ..BaseGenerationParams::default()
            },
            ..HighresParams::default()
        }
    }

    #[test]
    fn highres_defaults_roundtrip() {
        let defaults = HighresParams::default();
        assert!(defaults.enable_upscale);
        assert!(!defaults.enable_face_detailer);
        assert_eq!(defaults.upscale_method, "nearest-exact");
        assert_eq!(defaults.scale_by, 1.5);
        assert_eq!(defaults.highres_steps, 20);
        assert_eq!(defaults.highres_cfg, 8.0);
        assert_eq!(defaults.highres_denoise, 0.58);
        assert_eq!(defaults.face_detailer.denoise, 0.25);
        assert_eq!(defaults.segs_detailer.steps, 18.0);
        assert_eq!(defaults.segs_detailer.guide_size, 512.0);
        assert_eq!(
            defaults.base.filename_prefix,
            "高清修复/%date:yyyy-MM-dd%/ComfyUI"
        );
        let value = serde_json::to_value(&defaults).unwrap();
        assert_eq!(value["enableUpscale"], true);
        assert_eq!(value["scaleBy"], 1.5);
        assert_eq!(value["faceDetailer"]["guideSize"], 1024.0);
        assert!(value["faceDetailer"].get("prompt").is_none());
        let restored: HighresParams = serde_json::from_value(value).unwrap();
        assert_eq!(restored, defaults);
        let partial: HighresParams = serde_json::from_value(json!({"checkpoint": "x"})).unwrap();
        assert_eq!(partial.base.checkpoint, "x");
        assert!(partial.enable_upscale);
        assert_eq!(partial.highres_cfg, 8.0);
    }

    #[test]
    fn highres_prompt_upscale_structure() {
        let prompt = build_highres_prompt(&params(), &BTreeMap::new());
        assert_eq!(prompt["1"].class_type, "CheckpointLoaderSimple");
        assert_eq!(prompt["2"].class_type, "Lora Loader (LoraManager)");
        assert_eq!(prompt["3"].inputs["text"], "1girl");
        assert_eq!(prompt["4"].inputs["text"], "lowres");
        assert_eq!(prompt["6"].inputs["seed"], 123);
        assert_eq!(prompt["6"].inputs["latent_image"], json!(["5", 0]));
        assert_eq!(prompt["base_vae_decode"].class_type, "VAEDecode");
        assert_eq!(prompt["7"].class_type, "LatentUpscaleBy");
        assert_eq!(prompt["7"].inputs["scale_by"], 1.5);
        assert_eq!(prompt["7"].inputs["upscale_method"], "nearest-exact");
        assert_eq!(prompt["8"].class_type, "KSampler");
        assert_eq!(prompt["8"].inputs["seed"], 123);
        assert_eq!(prompt["8"].inputs["steps"], 20);
        assert_eq!(prompt["8"].inputs["cfg"], 8);
        assert_eq!(prompt["8"].inputs["denoise"], 0.58);
        assert_eq!(prompt["8"].inputs["latent_image"], json!(["7", 0]));
        assert_eq!(prompt["9"].class_type, "VAEDecode");
        assert_eq!(prompt["10"].class_type, "Image Comparer (rgthree)");
        assert_eq!(
            prompt["10"].inputs["image_a"],
            json!(["base_vae_decode", 0])
        );
        assert_eq!(prompt["10"].inputs["image_b"], json!(["9", 0]));
        assert_eq!(prompt["13"].class_type, "SaveImage");
        assert_eq!(prompt["13"].inputs["images"], json!(["9", 0]));
        assert!(prompt["13"].inputs["filename_prefix"]
            .as_str()
            .unwrap()
            .starts_with("高清修复/"));
        assert_eq!(prompt.len(), 12);
    }

    #[test]
    fn highres_prompt_without_upscale_skips_upscale_nodes() {
        let mut p = params();
        p.enable_upscale = false;
        let prompt = build_highres_prompt(&p, &BTreeMap::new());
        assert!(!prompt.contains_key("7"));
        assert!(!prompt.contains_key("8"));
        assert!(!prompt.contains_key("9"));
        assert_eq!(
            prompt["10"].inputs["image_b"],
            json!(["base_vae_decode", 0])
        );
        assert_eq!(prompt["13"].inputs["images"], json!(["base_vae_decode", 0]));
    }

    #[test]
    fn highres_detailer_chain_orders_stages_and_allocates_ids() {
        let mut p = params();
        p.enable_face_detailer = true;
        p.enable_hand_detailer = true;
        let prompt = build_highres_prompt(&p, &BTreeMap::new());
        assert_eq!(prompt["10"].class_type, "PreviewImage");
        assert_eq!(prompt["10"].meta.as_ref().unwrap().title, "高清放大图像");
        assert_eq!(prompt["11"].class_type, "UltralyticsDetectorProvider");
        assert_eq!(prompt["11"].inputs["model_name"], "bbox/face_yolov8m.pt");
        assert_eq!(prompt["12"].class_type, "FaceDetailer");
        assert_eq!(prompt["12"].inputs["bbox_detector"], json!(["11", 0]));
        assert_eq!(prompt["12"].inputs["sam_model_opt"], json!(["13", 0]));
        assert_eq!(prompt["12"].inputs["guide_size"], 1024);
        assert_eq!(prompt["12"].inputs["denoise"], 0.25);
        assert_eq!(prompt["12"].inputs["wildcard"], "");
        assert_eq!(prompt["13"].class_type, "SAMLoader");
        assert_eq!(prompt["14"].class_type, "PreviewImage");
        assert_eq!(prompt["14"].meta.as_ref().unwrap().title, "进入手部修复前");
        assert_eq!(prompt["15"].inputs["model_name"], "bbox/hand_yolov8s.pt");
        assert_eq!(prompt["16"].class_type, "FaceDetailer");
        assert_eq!(prompt["16"].inputs["image"], json!(["12", 0]));
        assert_eq!(prompt["16"].inputs["sam_model_opt"], json!(["13", 0]));
        assert_eq!(prompt["17"].class_type, "Image Comparer (rgthree)");
        assert_eq!(prompt["17"].inputs["image_b"], json!(["16", 0]));
        assert_eq!(prompt["20"].class_type, "SaveImage");
        assert_eq!(prompt["20"].inputs["images"], json!(["16", 0]));
    }

    #[test]
    fn highres_segs_stage_uses_diffusion_and_scaled_mask() {
        let mut p = params();
        p.enable_segs_detailer = true;
        let prompt = build_highres_prompt(&p, &BTreeMap::new());
        assert_eq!(prompt["11"].class_type, "SolidMask");
        assert_eq!(prompt["11"].inputs["width"], 1248);
        assert_eq!(prompt["11"].inputs["height"], 1824);
        assert_eq!(prompt["12"].class_type, "MaskToSEGS");
        assert_eq!(prompt["13"].class_type, "DifferentialDiffusion");
        assert_eq!(prompt["14"].class_type, "DetailerForEach");
        assert_eq!(prompt["14"].inputs["model"], json!(["13", 0]));
        assert_eq!(prompt["14"].inputs["segs"], json!(["12", 0]));
        assert_eq!(prompt["14"].inputs["steps"], 18);
        assert_eq!(prompt["14"].inputs["cfg"], 6);
        assert_eq!(prompt["14"].inputs["guide_size"], 512);
        assert_eq!(prompt["14"].inputs["noise_mask_feather"], 32);
        assert_eq!(prompt["15"].class_type, "Image Comparer (rgthree)");
        assert_eq!(prompt["15"].inputs["image_b"], json!(["14", 0]));
    }

    #[test]
    fn highres_layers_use_scaled_size() {
        let mut p = params();
        let draw = DrawTextParams {
            enabled: true,
            text: "hello".to_owned(),
            handwriting: Some(HandwritingParams {
                enabled: true,
                image_name: "hw.png".to_owned(),
                mask_name: "hw_mask.png".to_owned(),
                drawn_width: None,
                drawn_height: None,
            }),
            watermark: Some(WatermarkBakeConfig {
                enabled: true,
                image_name: "wm.png".to_owned(),
                mask_name: "wm_mask.png".to_owned(),
                text: "wm".to_owned(),
                ..Default::default()
            }),
            ..DrawTextParams::default()
        };
        p.base.draw_text = Some(draw);
        let prompt = build_highres_prompt(&p, &BTreeMap::new());
        assert_eq!(prompt["11"].class_type, "DrawTextAdvanced");
        assert_eq!(prompt["11"].inputs["width"], 832);
        assert_eq!(prompt["11"].inputs["img_composite"], json!(["9", 0]));
        assert_eq!(prompt["hw_scale"].inputs["width"], 1248);
        assert_eq!(prompt["hw_scale"].inputs["height"], 1824);
        assert_eq!(prompt["wm_scale"].inputs["width"], 1248);
        assert_eq!(prompt["wm_scale"].inputs["height"], 1824);
        assert_eq!(prompt["13"].inputs["images"], json!(["wm_mix", 0]));
    }

    #[test]
    fn highres_img2img_replaces_latent() {
        let mut p = params();
        p.base.img2img = Some(Img2ImgParams {
            enabled: true,
            image_name: "ref.png".to_owned(),
            ..Img2ImgParams::default()
        });
        let prompt = build_highres_prompt(&p, &BTreeMap::new());
        assert!(!prompt.contains_key("5"));
        assert_eq!(prompt["6"].inputs["latent_image"], json!(["i2i_encode", 0]));
        assert_eq!(prompt["7"].inputs["samples"], json!(["6", 0]));
    }

    #[test]
    fn highres_seed_sync_and_randomize() {
        let mut p = params();
        p.sync_highres_seed = false;
        p.randomize_highres_seed = false;
        p.highres_seed = 77.0;
        let prompt = build_highres_prompt(&p, &BTreeMap::new());
        assert_eq!(prompt["8"].inputs["seed"], 77);
        p.sync_highres_seed = true;
        let prompt = build_highres_prompt(&p, &BTreeMap::new());
        assert_eq!(prompt["8"].inputs["seed"], 123);
    }
}

#[cfg(test)]
mod multi_tests {
    use super::*;
    use crate::multi::{default_multi_params, MultiRegion, RegionKind};

    fn params() -> MultiGenerationParams {
        let mut p = default_multi_params();
        p.base.checkpoint = "model.safetensors".to_owned();
        p.base.negative_prompt = "lowres".to_owned();
        p.base.seed = 123.0;
        p.base.randomize_seed = false;
        p.style_prefix.clear();
        p.schedule.background_prompt.clear();
        p
    }

    #[test]
    fn multi_prompt_builds_zero_bleed_two_stage_graph() {
        let mut p = params();
        p.summary = "city, 2girls".to_owned();
        p.regions[0].prompt = "1girl, red hair, white blouse".to_owned();
        p.regions[0].action.clear();
        p.regions[0].weight = 1.1;
        p.regions[1].prompt = "1girl, blue hair, sailor uniform".to_owned();
        p.regions[1].action.clear();
        p.base.loras = vec![LoraSelection::new("style", 0.8)];
        let prompt = build_multi_prompt(&p, &BTreeMap::new());

        assert_eq!(prompt["1"].class_type, "CheckpointLoaderSimple");
        assert_eq!(prompt["25"].class_type, "LoraLoader");
        assert_eq!(prompt["25"].inputs["lora_name"], "style.safetensors");
        // Stage 2 只用共享场景词，绝不混拼角色服饰防串味
        assert_eq!(prompt["3"].inputs["text"], "city, 2girls");
        assert!(!prompt.contains_key("3_full"));
        // 默认 bridge_strength = 0.0，无多余桥接节点
        assert!(!prompt.contains_key("g_sm"));
        assert_eq!(prompt["r0_set"].class_type, "ConditioningSetMask");
        assert_eq!(prompt["r0_set"].inputs["strength"], 1.1);
        assert_eq!(
            prompt["r0_cond"].inputs["text"],
            "city, 1girl, red hair, white blouse"
        );
        assert_eq!(
            prompt["r1_cond"].inputs["text"],
            "city, 1girl, blue hair, sailor uniform"
        );
        assert_eq!(prompt["r0_feather"].inputs["left"], 0);
        assert_eq!(prompt["r1_feather"].inputs["right"], 0);
        assert_eq!(prompt["ts_reg"].inputs["start"], 0.0);
        assert_eq!(prompt["ts_reg"].inputs["end"], p.schedule.region_end);
        assert_eq!(prompt["ts_glb"].inputs["start"], p.schedule.region_end);
        assert_eq!(prompt["ts_glb"].inputs["end"], 1.0);
        assert_eq!(prompt["4"].inputs["positive"], json!(["final_pos", 0]));
        assert_eq!(prompt["999_save"].class_type, "SaveImage");
    }

    #[test]
    fn multi_prompt_adds_bridge_when_requested() {
        let mut p = params();
        p.summary = "2girls, hug".to_owned();
        p.schedule.bridge_strength = 0.25;
        let prompt = build_multi_prompt(&p, &BTreeMap::new());
        assert_eq!(prompt["g_sm"].class_type, "ConditioningSetMask");
        assert_eq!(prompt["g_sm"].inputs["strength"], 0.25);
    }

    #[test]
    fn multi_prompt_adds_complement_background_when_regions_do_not_fill_canvas() {
        let mut p = params();
        p.style_prefix = "masterpiece".to_owned();
        p.schedule.background_prompt = "sunlit room".to_owned();
        p.schedule.auto_full_bleed = false;
        p.regions = vec![
            MultiRegion {
                id: "a".into(),
                kind: RegionKind::Character,
                name: "A".into(),
                prompt: "1girl, red hair".into(),
                action: String::new(),
                bbox: [0.2, 0.1, 0.8, 0.45],
                weight: 1.0,
                feather: 24,
                color: "#e17055".into(),
                enabled: true,
                lora_name: String::new(),
                lora_strength: 0.85,
            },
            MultiRegion {
                id: "b".into(),
                kind: RegionKind::Character,
                name: "B".into(),
                prompt: "1girl, blue hair".into(),
                action: String::new(),
                bbox: [0.2, 0.55, 0.8, 0.9],
                weight: 1.0,
                feather: 24,
                color: "#60a5fa".into(),
                enabled: true,
                lora_name: String::new(),
                lora_strength: 0.85,
            },
        ];
        let prompt = build_multi_prompt(&p, &BTreeMap::new());
        assert_eq!(prompt["bg_comp_mask"].class_type, "MaskComposite");
        assert_eq!(prompt["bg_comp_mask"].inputs["operation"], "subtract");
        assert_eq!(prompt["bg_cond"].inputs["text"], "masterpiece, sunlit room");
    }

    #[test]
    fn multi_prompt_object_region_excludes_summary_tags() {
        let mut p = params();
        p.style_prefix = "masterpiece".to_owned();
        p.summary = "2girls, yuri, kissing, face-to-face, upper body".to_owned();
        p.schedule.background_prompt = "cozy sunlit room".to_owned();
        p.regions.push(MultiRegion {
            id: "desk".into(),
            kind: RegionKind::Object,
            name: "书桌".into(),
            prompt: "wooden desk".into(),
            action: String::new(),
            bbox: [0.74, 0.0, 1.0, 1.0],
            weight: 0.9,
            feather: 24,
            color: "#f59e0b".into(),
            enabled: true,
            lora_name: String::new(),
            lora_strength: 0.85,
        });
        let prompt = build_multi_prompt(&p, &BTreeMap::new());
        // r2 是 Object（排序在 Character 后）
        let desk_text = prompt["r2_cond"].inputs["text"].as_str().unwrap_or("");
        assert_eq!(desk_text, "masterpiece, cozy sunlit room, wooden desk");
        assert!(!desk_text.contains("yuri"));
        assert!(!desk_text.contains("kissing"));
        assert!(!desk_text.contains("upper body"));
        // 双人全高 + 底部全宽道具已覆盖 100% 画布，不再生成冗余的第 4 路 bg_set 分支
        assert!(!prompt.contains_key("bg_set"));
    }

    #[test]
    fn multi_prompt_skips_bg_set_for_two_chars_plus_bottom_prop() {
        let mut p = params();
        p.style_prefix = "masterpiece".to_owned();
        p.summary = "2girls, face-to-face".to_owned();
        p.schedule.background_prompt = "indoor room, window".to_owned();
        p.regions[0].bbox = [0.0, 0.0, 0.80, 0.54];
        p.regions[1].bbox = [0.0, 0.46, 0.80, 1.0];
        p.regions.push(MultiRegion {
            id: "desk".into(),
            kind: RegionKind::Object,
            name: "书桌".into(),
            prompt: "desk".into(),
            action: String::new(),
            bbox: [0.74, 0.0, 1.0, 1.0],
            weight: 0.9,
            feather: 36,
            color: "#f59e0b".into(),
            enabled: true,
            lora_name: String::new(),
            lora_strength: 0.85,
        });
        let prompt = build_multi_prompt(&p, &BTreeMap::new());
        assert!(!prompt.contains_key("bg_set"));
        assert!(!prompt.contains_key("bg_comp_mask"));
    }

    #[test]
    fn multi_prompt_two_pass_isolates_character_loras() {
        let mut p = params();
        p.style_prefix = "masterpiece".to_owned();
        p.summary = "2girls, yuri, kissing, face-to-face".to_owned();
        p.schedule.background_prompt = "indoor room".to_owned();
        p.schedule.refine_per_char_lora = true;
        p.schedule.refine_denoise = 0.45;
        p.schedule.refine_steps = 14;
        p.base.loras = vec![
            LoraSelection::new("style_only", 0.4),
            LoraSelection::new("char_a", 0.8),
            LoraSelection::new("char_b", 0.8),
        ];
        p.regions[0].prompt = "1girl, black hair".to_owned();
        p.regions[0].action = "facing right, kissing, breast grab, groping".to_owned();
        p.regions[0].lora_name = "char_a".to_owned();
        p.regions[0].lora_strength = 0.85;
        p.regions[1].prompt = "1girl, white hair".to_owned();
        p.regions[1].action = "facing left, kissing, sitting on desk, hugging waist".to_owned();
        p.regions[1].lora_name = "char_b".to_owned();
        p.regions[1].lora_strength = 0.80;

        let prompt = build_multi_prompt(&p, &BTreeMap::new());
        // Pass 1 全局链仅挂载画风 LoRA，自动排除 char_a / char_b
        assert_eq!(prompt["25"].inputs["lora_name"], "style_only.safetensors");
        assert!(!prompt.contains_key("25_1"));
        assert!(!prompt.contains_key("25_2"));
        // Pass 2 两个角色各自从画风节点 25 分叉，互不串联
        assert_eq!(prompt["p2_0_lora"].inputs["model"], json!(["25", 0]));
        assert_eq!(
            prompt["p2_0_lora"].inputs["lora_name"],
            "char_a.safetensors"
        );
        assert_eq!(prompt["p2_1_lora"].inputs["model"], json!(["25", 0]));
        assert_eq!(
            prompt["p2_1_lora"].inputs["lora_name"],
            "char_b.safetensors"
        );
        // Pass 2 正向词不含 yuri/kissing/face-to-face，且负向自动排除另一角色独有词
        let p2a = prompt["p2_0_pos"].inputs["text"].as_str().unwrap_or("");
        assert!(p2a.contains("black hair"));
        assert!(!p2a.contains("yuri"));
        assert!(!p2a.contains("kissing"));
        let p2a_neg = prompt["p2_0_neg"].inputs["text"].as_str().unwrap_or("");
        assert!(p2a_neg.contains("white hair"));
        let p2b_neg = prompt["p2_1_neg"].inputs["text"].as_str().unwrap_or("");
        assert!(p2b_neg.contains("black hair"));
        for banned in [
            "kissing",
            "hugging waist",
            "breast grab",
            "groping",
            "sitting on desk",
        ] {
            assert!(
                !p2a_neg.contains(banned),
                "p2_0_neg leaked action tag `{banned}`: {p2a_neg}"
            );
            assert!(
                !p2b_neg.contains(banned),
                "p2_1_neg leaked action tag `{banned}`: {p2b_neg}"
            );
        }
        // 人脸检测精修链 10 -> p2_0_detailer -> p2_1_detailer -> 999_save
        assert_eq!(prompt["p2_det"].class_type, "UltralyticsDetectorProvider");
        assert_eq!(prompt["p2_0_detailer"].inputs["image"], json!(["10", 0]));
        assert_eq!(
            prompt["p2_1_detailer"].inputs["image"],
            json!(["p2_0_detailer", 0])
        );
        assert_eq!(
            prompt["999_save"].inputs["images"],
            json!(["p2_1_detailer", 0])
        );
        // Pass 1 分区负向隔离同样生效，且不泄漏动作词
        assert_eq!(prompt["4"].inputs["negative"], json!(["final_neg", 0]));
        let r0_neg = prompt["r0_neg_cond"].inputs["text"].as_str().unwrap_or("");
        assert!(r0_neg.contains("white hair"));
        assert!(!r0_neg.contains("kissing"));
        let r1_neg = prompt["r1_neg_cond"].inputs["text"].as_str().unwrap_or("");
        assert!(r1_neg.contains("black hair"));
        assert!(!r1_neg.contains("breast grab"));
    }

    #[test]
    fn multi_prompt_single_pass_also_gets_regional_negative() {
        let mut p = params();
        p.schedule.refine_per_char_lora = false;
        p.regions[0].prompt = "1girl, black hair, red eyes".to_owned();
        p.regions[0].action = "facing right, eyes closed, kissing".to_owned();
        p.regions[1].prompt = "1girl, white hair, blue eyes, cat ears, cat tail".to_owned();
        p.regions[1].action = "facing left, smiling, kissing".to_owned();
        let prompt = build_multi_prompt(&p, &BTreeMap::new());
        assert_eq!(prompt["4"].inputs["negative"], json!(["final_neg", 0]));
        let r0_neg = prompt["r0_neg_cond"].inputs["text"].as_str().unwrap_or("");
        assert!(r0_neg.contains("cat ears"));
        assert!(r0_neg.contains("animal ears"));
        assert!(r0_neg.contains("kemonomimi"));
        assert!(r0_neg.contains("white hair"));
        assert!(!r0_neg.contains("kissing"));
        assert_eq!(prompt["neg_ts_reg"].inputs["end"], p.schedule.region_end);
    }

    #[test]
    fn multi_prompt_prepends_style_prefix_and_preserves_across_presets() {
        let mut p = params();
        p.style_prefix = "artist:ze_style".to_owned();
        p.summary = "city, 2girls".to_owned();
        p.regions[0].prompt = "1girl, black hair".to_owned();
        p.regions[1].prompt = "1girl, silver hair".to_owned();
        let prompt = build_multi_prompt(&p, &BTreeMap::new());
        assert_eq!(prompt["3"].inputs["text"], "artist:ze_style, city, 2girls");
        let presets = crate::multi::load_multi_layout_presets(std::path::Path::new(
            "nonexistent-presets-file.json",
        ));
        if let Some(first) = presets.first() {
            crate::multi::apply_multi_layout_preset(&mut p, first);
            assert_eq!(p.style_prefix, "artist:ze_style");
        }
    }

    #[test]
    fn multi_prompt_builds_from_adapted_nsfw_presets() {
        let presets = crate::multi::load_multi_layout_presets(std::path::Path::new(
            "nonexistent-presets-file.json",
        ));
        let mf = presets
            .iter()
            .find(|p| p.label == "男女传教士（NSFW）")
            .expect("missing NSFW·男女 preset");
        let ff = presets
            .iter()
            .find(|p| p.label == "女女假阳具传教士（NSFW）")
            .expect("missing NSFW·女女 preset");
        for (preset, expect_neg_boy, expect_global) in [(mf, false, "hetero"), (ff, true, "yuri")] {
            let mut p = params();
            p.style_prefix = "artist:ze_style".to_owned();
            assert!(crate::multi::apply_multi_layout_preset(&mut p, preset));
            let prompt = build_multi_prompt(&p, &BTreeMap::new());
            assert!(prompt.contains_key("r0_cond"));
            assert!(prompt.contains_key("r1_cond"));
            assert!(prompt.contains_key("r0_neg_cond"));
            assert!(prompt.contains_key("r1_neg_cond"));
            let neg_text = prompt["7"].inputs["text"].as_str().unwrap_or_default();
            assert_eq!(neg_text.contains("1boy"), expect_neg_boy);
            let pos0 = prompt["r0_cond"].inputs["text"]
                .as_str()
                .unwrap_or_default();
            assert!(pos0.starts_with("artist:ze_style, "));
            assert!(pos0.contains(expect_global));
            assert!(!pos0.contains("1girl, 1boy") && !pos0.contains("2girls"));
        }
    }

    #[test]
    fn multi_prompt_single_region_uses_plain_clip_encode() {
        let mut p = params();
        p.summary = "portrait".to_owned();
        p.regions.truncate(1);
        p.regions[0].prompt = "1girl, black hair".to_owned();
        p.regions[0].action = "smiling".to_owned();
        p.base.loras = vec![LoraSelection::new("SDXL/cs/zhe_style", 0.4)];
        let prompt = build_multi_prompt(&p, &BTreeMap::new());
        assert_eq!(prompt["25"].class_type, "LoraLoader");
        assert_eq!(
            prompt["25"].inputs["lora_name"],
            "SDXL\\cs\\zhe_style.safetensors"
        );
        assert_eq!(
            prompt["3"].inputs["text"],
            "portrait, 1girl, black hair, smiling"
        );
        assert!(!prompt.contains_key("r0_mask"));
        assert!(!prompt.contains_key("ts_reg"));
        assert_eq!(prompt["4"].inputs["positive"], json!(["3", 0]));
    }

    #[test]
    fn multi_prompt_empty_negative_uses_space() {
        let mut p = params();
        p.base.negative_prompt.clear();
        let prompt = build_multi_prompt(&p, &BTreeMap::new());
        assert_eq!(prompt["7"].inputs["text"], " ");
    }

    #[test]
    fn multi_prompt_img2img_uses_resolution_links() {
        let mut p = params();
        p.base.img2img = Some(Img2ImgParams {
            enabled: true,
            image_name: "ref.png".to_owned(),
            ..Img2ImgParams::default()
        });
        let prompt = build_multi_prompt(&p, &BTreeMap::new());
        assert!(!prompt.contains_key("9"));
        assert_eq!(prompt["i2i_scale"].inputs["width"], json!(["22", 0]));
        assert_eq!(prompt["i2i_scale"].inputs["height"], json!(["22", 1]));
        assert_eq!(prompt["i2i_scale"].inputs["crop"], "disabled");
        assert_eq!(prompt["4"].inputs["latent_image"], json!(["i2i_encode", 0]));
    }

    #[test]
    fn multi_prompt_layers_use_resolution_links() {
        let mut p = params();
        let mut draw = DrawTextParams {
            enabled: true,
            text: "hi".to_owned(),
            ..DrawTextParams::default()
        };
        draw.handwriting = Some(HandwritingParams {
            enabled: true,
            image_name: "hw.png".to_owned(),
            mask_name: "hw_mask.png".to_owned(),
            drawn_width: None,
            drawn_height: None,
        });
        draw.watermark = Some(WatermarkBakeConfig {
            enabled: true,
            text: "wm".to_owned(),
            image_name: "wm.png".to_owned(),
            mask_name: "wm_mask.png".to_owned(),
            ..Default::default()
        });
        p.base.draw_text = Some(draw);
        let prompt = build_multi_prompt(&p, &BTreeMap::new());
        assert_eq!(prompt["28"].class_type, "DrawTextAdvanced");
        assert_eq!(prompt["28"].inputs["img_composite"], json!(["10", 0]));
        assert_eq!(prompt["28"].inputs["width"], json!(["resolution", 0]));
        assert_eq!(prompt["28"].inputs["height"], json!(["resolution", 1]));
        assert_eq!(prompt["hw_scale"].inputs["width"], json!(["22", 0]));
        assert_eq!(prompt["hw_scale"].inputs["height"], json!(["22", 1]));
        assert_eq!(prompt["hw_mix"].inputs["destination"], json!(["28", 0]));
        assert_eq!(prompt["wm_scale"].inputs["width"], json!(["22", 0]));
        assert_eq!(prompt["wm_mix"].inputs["destination"], json!(["hw_mix", 0]));
        assert_eq!(prompt["999_save"].inputs["images"], json!(["wm_mix", 0]));
    }

    #[test]
    fn multi_prompt_resolves_dynamic_prompts() {
        let mut p = params();
        p.summary = "a __color__ b".to_owned();
        p.regions.truncate(1);
        p.regions[0].prompt = "{x|y} __color__".to_owned();
        p.regions[0].action.clear();
        let mut registry = BTreeMap::new();
        registry.insert("color".to_owned(), vec!["red".to_owned()]);
        let prompt = build_multi_prompt(&p, &registry);
        let text = prompt["3"].inputs["text"].as_str().unwrap();
        assert!(text.starts_with("a red b, "), "{text:?}");
        assert!(text.ends_with(" red"), "{text:?}");
        assert!(text.contains(", x red") || text.contains(", y red"));
    }
}

#[cfg(test)]
mod anima_tests {
    use super::*;
    use crate::anima::{anima_stage_preset, AnimaGenerationParams};

    fn params() -> AnimaGenerationParams {
        let mut p = AnimaGenerationParams::default();
        p.base.seed = 123.0;
        p.base.randomize_seed = false;
        p.base.positive_prompt = "1girl".to_owned();
        p.base.negative_prompt = "lowres".to_owned();
        p.model_stack.unet_name = "anima-turbo.safetensors".to_owned();
        p.model_stack.clip_name = "qwen_3_06b.safetensors".to_owned();
        p.model_stack.vae_name = "qwen_image_vae.safetensors".to_owned();
        p.hires.model_name = "4x-UltraSharp.pth".to_owned();
        p
    }

    #[test]
    fn anima_prompt_full_chain() {
        let mut p = params();
        p.base.loras = vec![LoraSelection::new("style", 0.8)];
        let prompt = build_anima_prompt(&p, &BTreeMap::new(), AnimaCaps::default());

        assert_eq!(prompt["1"].class_type, "UNETLoader");
        assert_eq!(prompt["1"].inputs["unet_name"], "anima-turbo.safetensors");
        assert_eq!(prompt["1"].inputs["weight_dtype"], "default");
        assert_eq!(prompt["17"].class_type, "CLIPLoader");
        assert_eq!(prompt["17"].inputs["clip_name"], "qwen_3_06b.safetensors");
        assert_eq!(prompt["17"].inputs["type"], "stable_diffusion");
        assert_eq!(prompt["17"].inputs["device"], "default");
        assert_eq!(prompt["22"].class_type, "VAELoader");
        assert_eq!(
            prompt["22"].inputs["vae_name"],
            "qwen_image_vae.safetensors"
        );
        assert_eq!(prompt["54"].class_type, "Lora Loader (LoraManager)");
        assert_eq!(prompt["54"].inputs["model"], json!(["1", 0]));
        assert_eq!(prompt["54"].inputs["clip"], json!(["17", 0]));
        assert_eq!(prompt["54"].inputs["text"], "<lora:style:0.8>");
        assert_eq!(prompt["49"].class_type, "CFGZeroStar");
        assert_eq!(prompt["49"].inputs["model"], json!(["54", 0]));
        assert_eq!(prompt["42"].class_type, "CLIPTextEncode");
        assert_eq!(prompt["42"].inputs["text"], "1girl");
        assert_eq!(prompt["42"].inputs["clip"], json!(["54", 1]));
        assert_eq!(prompt["45"].inputs["text"], "lowres");
        assert_eq!(prompt["46"].class_type, "EmptyLatentImage");
        assert_eq!(prompt["46"].inputs["width"], 1024);
        assert_eq!(prompt["46"].inputs["height"], 1536);
        assert_eq!(prompt["46"].inputs["batch_size"], 1);
        assert_eq!(prompt["5"].class_type, "KSampler");
        assert_eq!(prompt["5"].inputs["seed"], 123);
        assert_eq!(prompt["5"].inputs["steps"], 8);
        assert_eq!(prompt["5"].inputs["cfg"], 1.0);
        assert_eq!(prompt["5"].inputs["sampler_name"], "er_sde");
        assert_eq!(prompt["5"].inputs["scheduler"], "simple");
        assert_eq!(prompt["5"].inputs["denoise"], 1.0);
        assert_eq!(prompt["5"].inputs["model"], json!(["49", 0]));
        assert_eq!(prompt["5"].inputs["positive"], json!(["42", 0]));
        assert_eq!(prompt["5"].inputs["negative"], json!(["45", 0]));
        assert_eq!(prompt["5"].inputs["latent_image"], json!(["46", 0]));
        assert_eq!(prompt["25"].class_type, "KSampler");
        assert_eq!(prompt["25"].inputs["seed"], 123);
        assert_eq!(prompt["25"].inputs["steps"], 16);
        assert_eq!(prompt["25"].inputs["cfg"], 1.0);
        assert_eq!(prompt["25"].inputs["denoise"], 0.2);
        assert_eq!(prompt["25"].inputs["latent_image"], json!(["5", 0]));
        assert_eq!(prompt["48"].class_type, "VAEDecode");
        assert_eq!(prompt["48"].inputs["samples"], json!(["25", 0]));
        assert_eq!(prompt["48"].inputs["vae"], json!(["22", 0]));

        assert_eq!(prompt["60"].class_type, "easy hiresFix");
        assert_eq!(prompt["60"].inputs["model_name"], "4x-UltraSharp.pth");
        assert_eq!(prompt["60"].inputs["percent"], 50.0);
        assert_eq!(prompt["60"].inputs["width"], 1024);
        assert_eq!(prompt["60"].inputs["height"], 1536);
        assert_eq!(prompt["60"].inputs["longer_side"], 1536);
        assert_eq!(prompt["60"].inputs["image"], json!(["48", 0]));
        assert_eq!(prompt["60"].inputs["vae"], json!(["22", 0]));
        assert_eq!(prompt["60"].inputs["rescale"], "by percentage");
        assert_eq!(prompt["60"].inputs["image_output"], "Hide");
        assert_eq!(prompt["61"].class_type, "DifferentialDiffusion");
        assert_eq!(prompt["61"].inputs["model"], json!(["49", 0]));
        assert_eq!(prompt["62"].class_type, "PreviewImage");
        assert_eq!(prompt["62"].meta.as_ref().unwrap().title, "高清放大图像");
        assert_eq!(prompt["63"].class_type, "SolidMask");
        assert_eq!(prompt["63"].inputs["width"], 2048);
        assert_eq!(prompt["63"].inputs["height"], 3072);
        assert_eq!(prompt["64"].class_type, "MaskToSEGS");
        assert_eq!(prompt["65"].class_type, "DetailerForEach");
        assert_eq!(prompt["65"].inputs["image"], json!(["60", 1]));
        assert_eq!(prompt["65"].inputs["model"], json!(["61", 0]));
        assert_eq!(prompt["65"].inputs["segs"], json!(["64", 0]));
        assert_eq!(prompt["65"].inputs["wildcard"], "");
        assert_eq!(prompt["66"].class_type, "PreviewImage");
        assert_eq!(prompt["66"].meta.as_ref().unwrap().title, "进入手部修复前");
        assert_eq!(prompt["67"].class_type, "UltralyticsDetectorProvider");
        assert_eq!(prompt["67"].inputs["model_name"], "bbox/hand_yolov9c.pt");
        assert_eq!(prompt["68"].class_type, "FaceDetailer");
        assert_eq!(prompt["68"].inputs["image"], json!(["65", 0]));
        assert_eq!(prompt["68"].inputs["wildcard"], "hand, perfect hands");
        assert_eq!(prompt["68"].inputs["bbox_threshold"], 0.5);
        assert_eq!(prompt["68"].inputs["sam_model_opt"], json!(["69", 0]));
        assert_eq!(prompt["69"].class_type, "SAMLoader");
        assert_eq!(prompt["70"].meta.as_ref().unwrap().title, "进入NSFW修复前");
        assert_eq!(
            prompt["71"].inputs["model_name"],
            "segm/ntd11_anime_nsfw_segm_v5-variant1.pt"
        );
        assert_eq!(prompt["72"].class_type, "FaceDetailer");
        assert_eq!(prompt["72"].inputs["wildcard"], "nsfw");
        assert_eq!(prompt["72"].inputs["bbox_threshold"], 0.44);
        assert_eq!(prompt["73"].meta.as_ref().unwrap().title, "进入脸部修复前");
        assert_eq!(prompt["74"].inputs["model_name"], "bbox/face_yolov9c.pt");
        assert_eq!(
            prompt["75"].inputs["wildcard"],
            "{face|face, detailed face}"
        );
        assert_eq!(prompt["75"].inputs["bbox_threshold"], 0.4);
        assert_eq!(prompt["75"].inputs["sam_model_opt"], json!(["69", 0]));
        assert_eq!(prompt["76"].class_type, "PreviewImage");
        assert_eq!(prompt["76"].meta.as_ref().unwrap().title, "进入眼部修复前");
        assert_eq!(
            prompt["77"].inputs["model_name"],
            "bbox/Eyeful_v2-Individual.pt"
        );
        assert_eq!(
            prompt["78"].inputs["wildcard"],
            "{eyes|eyes, detailed eyes}"
        );
        assert_eq!(prompt["78"].inputs["bbox_threshold"], 0.38);
        assert_eq!(prompt["78"].inputs["sam_model_opt"], json!(["69", 0]));

        assert_eq!(prompt["79"].class_type, "easy hiresFix");
        assert_eq!(prompt["79"].inputs["percent"], 50.0);
        assert_eq!(prompt["79"].inputs["width"], 2048);
        assert_eq!(prompt["79"].inputs["height"], 3072);
        assert_eq!(prompt["79"].inputs["longer_side"], 3072);
        assert_eq!(prompt["79"].inputs["image"], json!(["78", 0]));
        assert_eq!(prompt["80"].class_type, "Image Comparer (rgthree)");
        assert_eq!(prompt["80"].inputs["image_a"], json!(["48", 0]));
        assert_eq!(prompt["80"].inputs["image_b"], json!(["79", 1]));
        assert_eq!(prompt["999_save"].class_type, "SaveImage");
        assert_eq!(prompt["999_save"].inputs["images"], json!(["79", 1]));
        assert!(prompt["999_save"].inputs["filename_prefix"]
            .as_str()
            .unwrap()
            .starts_with("Anima/"));
        assert_eq!(prompt.len(), 33);
    }

    #[test]
    fn anima_prompt_turbo_preset_skips_stages() {
        let mut p = params();
        p.stages = anima_stage_preset("turbo");
        let prompt = build_anima_prompt(&p, &BTreeMap::new(), AnimaCaps::default());
        assert!(!prompt.contains_key("25"));
        assert_eq!(prompt["48"].inputs["samples"], json!(["5", 0]));
        assert_eq!(prompt["60"].class_type, "easy hiresFix");
        assert_eq!(prompt["60"].inputs["image"], json!(["48", 0]));
        assert_eq!(prompt["60"].inputs["width"], 1024);
        assert_eq!(prompt["60"].inputs["height"], 1536);
        assert_eq!(prompt["61"].class_type, "Image Comparer (rgthree)");
        assert_eq!(prompt["61"].inputs["image_b"], json!(["60", 1]));
        assert_eq!(prompt["999_save"].inputs["images"], json!(["60", 1]));
        assert_eq!(prompt.len(), 13);
    }

    #[test]
    fn anima_prompt_img2img_uses_resize_node() {
        let mut p = params();
        p.stages = anima_stage_preset("turbo");
        p.stages.img2img = true;
        p.img2img.image_name = "ref.png".to_owned();
        let prompt = build_anima_prompt(&p, &BTreeMap::new(), AnimaCaps::default());
        assert_eq!(prompt["0"].class_type, "LoadImage");
        assert_eq!(prompt["0"].inputs["image"], "ref.png");
        assert_eq!(prompt["32"].class_type, "ImageResizeKJv2");
        assert_eq!(prompt["32"].inputs["image"], json!(["0", 0]));
        assert_eq!(prompt["32"].inputs["width"], 1024);
        assert_eq!(prompt["32"].inputs["height"], 1536);
        assert_eq!(prompt["32"].inputs["upscale_method"], "nearest-exact");
        assert_eq!(prompt["32"].inputs["keep_proportion"], "pad_edge");
        assert_eq!(prompt["32"].inputs["pad_color"], "0, 0, 0");
        assert_eq!(prompt["32"].inputs["crop_position"], "center");
        assert_eq!(prompt["32"].inputs["divisible_by"], 8);
        assert_eq!(prompt["32"].inputs["device"], "cpu");
        assert_eq!(prompt["34"].class_type, "VAEEncode");
        assert_eq!(prompt["34"].inputs["pixels"], json!(["32", 0]));
        assert_eq!(prompt["34"].inputs["vae"], json!(["22", 0]));
        assert_eq!(prompt["5"].inputs["latent_image"], json!(["34", 0]));
        assert!(!prompt.contains_key("46"));
    }

    #[test]
    fn anima_prompt_caps_fallback_uses_core_nodes() {
        let mut p = params();
        p.stages = anima_stage_preset("turbo");
        p.stages.img2img = true;
        p.img2img.image_name = "ref.png".to_owned();
        let caps = AnimaCaps {
            use_easy_hires_fix: false,
            use_image_resize_kjv2: false,
        };
        let prompt = build_anima_prompt(&p, &BTreeMap::new(), caps);
        assert_eq!(prompt["32"].class_type, "ImageScale");
        assert_eq!(prompt["32"].inputs["crop"], "disabled");
        assert_eq!(prompt["61"].class_type, "UpscaleModelLoader");
        assert_eq!(prompt["61"].inputs["model_name"], "4x-UltraSharp.pth");
        assert_eq!(prompt["62"].class_type, "ImageUpscaleWithModel");
        assert_eq!(prompt["62"].inputs["upscale_model"], json!(["61", 0]));
        assert_eq!(prompt["62"].inputs["image"], json!(["48", 0]));
        assert_eq!(prompt["63"].class_type, "ImageScale");
        assert_eq!(prompt["63"].inputs["width"], 2048);
        assert_eq!(prompt["63"].inputs["height"], 3072);
        assert_eq!(prompt["63"].inputs["upscale_method"], "lanczos");
        assert_eq!(prompt["64"].class_type, "Image Comparer (rgthree)");
        assert_eq!(prompt["64"].inputs["image_b"], json!(["63", 0]));
        assert_eq!(prompt["999_save"].inputs["images"], json!(["63", 0]));
    }

    #[test]
    fn anima_prompt_wildcard_node_and_preview() {
        let mut p = params();
        p.stages = anima_stage_preset("turbo");
        p.stages.wildcard_node = true;
        p.stages.save_image = false;
        let prompt = build_anima_prompt(&p, &BTreeMap::new(), AnimaCaps::default());
        assert_eq!(prompt["3"].class_type, "ImpactWildcardProcessor");
        assert_eq!(prompt["3"].inputs["wildcard_text"], "1girl");
        assert_eq!(prompt["3"].inputs["populated_text"], "1girl");
        assert_eq!(prompt["3"].inputs["mode"], "populate");
        assert_eq!(prompt["3"].inputs["seed"], 123);
        assert_eq!(prompt["4"].inputs["wildcard_text"], "lowres");
        assert_eq!(prompt["42"].inputs["text"], json!(["3", 0]));
        assert_eq!(prompt["45"].inputs["text"], json!(["4", 0]));
        assert_eq!(prompt["998_preview"].class_type, "PreviewImage");
        assert_eq!(prompt["998_preview"].inputs["images"], json!(["60", 1]));
        assert!(!prompt.contains_key("999_save"));
    }

    #[test]
    fn anima_prompt_layers_use_final_size() {
        let mut p = params();
        p.stages = anima_stage_preset("turbo");
        let mut draw = DrawTextParams {
            enabled: true,
            text: "hi".to_owned(),
            ..DrawTextParams::default()
        };
        draw.handwriting = Some(HandwritingParams {
            enabled: true,
            image_name: "hw.png".to_owned(),
            mask_name: "hw_mask.png".to_owned(),
            drawn_width: None,
            drawn_height: None,
        });
        draw.watermark = Some(WatermarkBakeConfig {
            enabled: true,
            text: "wm".to_owned(),
            image_name: "wm.png".to_owned(),
            mask_name: "wm_mask.png".to_owned(),
            ..Default::default()
        });
        p.base.draw_text = Some(draw);
        let prompt = build_anima_prompt(&p, &BTreeMap::new(), AnimaCaps::default());
        assert_eq!(prompt["62"].class_type, "DrawTextAdvanced");
        assert_eq!(prompt["62"].inputs["img_composite"], json!(["60", 1]));
        assert_eq!(prompt["62"].inputs["width"], 1024);
        assert_eq!(prompt["62"].inputs["height"], 1536);
        assert_eq!(prompt["hw_scale"].inputs["width"], 2048);
        assert_eq!(prompt["hw_scale"].inputs["height"], 3072);
        assert_eq!(prompt["hw_mix"].inputs["destination"], json!(["62", 0]));
        assert_eq!(prompt["wm_scale"].inputs["width"], 2048);
        assert_eq!(prompt["wm_scale"].inputs["height"], 3072);
        assert_eq!(prompt["wm_mix"].inputs["destination"], json!(["hw_mix", 0]));
        assert_eq!(prompt["999_save"].inputs["images"], json!(["wm_mix", 0]));
    }

    fn moss_params() -> MossGenerationParams {
        let mut params = MossGenerationParams::default();
        let blocks = params.base.prompt_blocks.as_mut().unwrap();
        blocks.artists = "wlop".to_owned();
        blocks.lora_triggers = "firefly_(afterflare)_(honkai:_star_rail)".to_owned();
        blocks.prompt = "silver hair, blue eyes".to_owned();
        blocks.requirement = "standing, night".to_owned();
        blocks.quality = "masterpiece, best quality".to_owned();
        params.base.positive_prompt = blocks.compose();
        params
    }

    #[test]
    fn moss_prompt_matches_workflow_graph() {
        let mut params = moss_params();
        params.base.seed = 592895979334803.0;
        params.base.randomize_seed = false;
        params.base.loras = vec![LoraSelection::new("MOSSLora/style", 0.8)];
        let prompt = build_moss_prompt(&params, &BTreeMap::new(), true);

        assert_eq!(prompt["1"].class_type, "UNETLoader");
        assert_eq!(
            prompt["1"].inputs["unet_name"],
            "moss\\MOSSquid_v06_int8_convrot.safetensors"
        );
        assert_eq!(prompt["1"].inputs["weight_dtype"], "default");
        assert_eq!(prompt["2"].class_type, "CLIPLoader");
        assert_eq!(
            prompt["2"].inputs["clip_name"],
            "qwen3.5_9b_w4a8_gptq.safetensors"
        );
        assert_eq!(prompt["2"].inputs["type"], "moss_image");
        assert_eq!(prompt["2"].inputs["device"], "default");
        assert_eq!(prompt["3"].class_type, "VAELoader");
        assert_eq!(
            prompt["3"].inputs["vae_name"],
            "flux2-vae_small.safetensors"
        );
        assert_eq!(prompt["4"].class_type, "Lora Loader (LoraManager)");
        assert_eq!(prompt["4"].inputs["model"], json!(["1", 0]));
        assert_eq!(prompt["4"].inputs["clip"], json!(["2", 0]));
        assert_eq!(prompt["4"].inputs["text"], "<lora:MOSSLora\\style:0.8>");

        assert_eq!(prompt["tipo"].class_type, "TIPO");
        assert_eq!(
            prompt["tipo"].inputs["tags"],
            "wlop, firefly_(afterflare)_(honkai:_star_rail), silver hair, blue eyes, standing, night, masterpiece, best quality"
        );
        assert_eq!(
            prompt["tipo"].inputs["tipo_model"],
            "KBlueLeaf/TIPO-v2.1-1B-A200M | TIPO-v2.1-1B-A200M-f16.gguf"
        );
        assert_eq!(prompt["tipo"].inputs["width"], 1024);
        assert_eq!(prompt["tipo"].inputs["height"], 1360);
        assert_eq!(prompt["tipo"].inputs["temperature"], 0.5);
        assert_eq!(prompt["tipo"].inputs["top_p"], 0.95);
        assert_eq!(prompt["tipo"].inputs["min_p"], 0.05);
        assert_eq!(prompt["tipo"].inputs["top_k"], 80);
        assert_eq!(prompt["tipo"].inputs["tag_length"], "short");
        assert_eq!(prompt["tipo"].inputs["nl_length"], "short");
        assert_eq!(prompt["tipo"].inputs["seed"], 1044);
        assert_eq!(prompt["tipo"].inputs["device"], "cpu");
        assert_eq!(prompt["tipo"].inputs["nl_prompt"], "");
        assert_eq!(prompt["tipo"].inputs["ban_tags"], "");
        assert_eq!(
            prompt["tipo"].inputs["format"],
            "<|special|>,\n<|characters|>, <|copyrights|>,\n<|artist|>,\n\n<|general|>,\n\n<|extended|>.\n\n<|quality|>, <|meta|>, <|rating|>"
        );

        assert_eq!(prompt["tipo_preview"].class_type, "ShowText|pysssss");
        assert_eq!(prompt["tipo_preview"].inputs["text"], json!(["tipo", 0]));

        assert_eq!(prompt["5"].class_type, "CLIPTextEncode");
        assert_eq!(prompt["5"].inputs["clip"], json!(["4", 1]));
        assert_eq!(prompt["5"].inputs["text"], json!(["tipo", 0]));
        assert_eq!(prompt["6"].class_type, "CLIPTextEncode");
        assert_eq!(prompt["6"].inputs["clip"], json!(["4", 1]));
        assert_eq!(
            prompt["6"].inputs["text"],
            "worst quality, bad anatomy, watermark, jpeg artifact"
        );

        assert_eq!(prompt["7"].class_type, "SkipLayerGuidanceDiTSimple");
        assert_eq!(prompt["7"].inputs["model"], json!(["4", 0]));
        assert_eq!(prompt["7"].inputs["double_layers"], "");
        assert_eq!(prompt["7"].inputs["single_layers"], "22");
        assert_eq!(prompt["7"].inputs["start_percent"], 0.0);
        assert_eq!(prompt["7"].inputs["end_percent"], 1.0);

        assert_eq!(prompt["8"].class_type, "EmptyLatentImage");
        assert_eq!(prompt["8"].inputs["width"], 1024);
        assert_eq!(prompt["8"].inputs["height"], 1360);
        assert_eq!(prompt["8"].inputs["batch_size"], 1);

        assert_eq!(prompt["9"].class_type, "KSampler");
        assert_eq!(prompt["9"].inputs["seed"], 592895979334803i64);
        assert_eq!(prompt["9"].inputs["steps"], 6);
        assert_eq!(prompt["9"].inputs["cfg"], 1.0);
        assert_eq!(prompt["9"].inputs["sampler_name"], "euler_ancestral");
        assert_eq!(prompt["9"].inputs["scheduler"], "simple");
        assert_eq!(prompt["9"].inputs["denoise"], 1.0);
        assert_eq!(prompt["9"].inputs["model"], json!(["7", 0]));
        assert_eq!(prompt["9"].inputs["positive"], json!(["5", 0]));
        assert_eq!(prompt["9"].inputs["negative"], json!(["6", 0]));
        assert_eq!(prompt["9"].inputs["latent_image"], json!(["8", 0]));

        assert_eq!(prompt["10"].class_type, "VAEDecode");
        assert_eq!(prompt["10"].inputs["samples"], json!(["9", 0]));
        assert_eq!(prompt["10"].inputs["vae"], json!(["3", 0]));
        assert_eq!(prompt["999_save"].class_type, "SaveImage");
        assert_eq!(prompt["999_save"].inputs["images"], json!(["10", 0]));
        assert_eq!(prompt["999_save"].inputs["filename_prefix"], "moss-image");
        assert_eq!(prompt.len(), 13);
    }

    #[test]
    fn moss_prompt_tipo_and_skip_layer_off_fallbacks() {
        let mut params = moss_params();
        params.base.randomize_seed = false;
        params.base.seed = 42.0;
        if let Some(tipo) = params.base.tipo.as_mut() {
            tipo.enabled = false;
        }
        params.skip_layer.enabled = false;
        let prompt = build_moss_prompt(&params, &BTreeMap::new(), true);
        assert!(!prompt.contains_key("tipo"));
        assert!(!prompt.contains_key("tipo_preview"));
        assert!(!prompt.contains_key("7"));
        let expected = params.base.prompt_blocks.as_ref().unwrap().compose();
        assert_eq!(prompt["5"].inputs["text"], json!(expected));
        assert_eq!(prompt["9"].inputs["model"], json!(["4", 0]));
        assert_eq!(prompt.len(), 10);

        // SkipLayer 开关打开但层号全空 → 节点等价关闭，不插入
        let mut empty_layers = moss_params();
        empty_layers.skip_layer.single_layers = " ".to_owned();
        let prompt = build_moss_prompt(&empty_layers, &BTreeMap::new(), false);
        assert!(!prompt.contains_key("7"));
        assert_eq!(prompt["9"].inputs["model"], json!(["4", 0]));
        // show_text=false 时不挂预览节点
        assert!(!prompt.contains_key("tipo_preview"));
    }

    #[test]
    fn moss_prompt_tipo_output_and_custom_size() {
        let mut params = moss_params();
        if let Some(tipo) = params.base.tipo.as_mut() {
            tipo.output = "nl_prompt".to_owned();
            tipo.size_mode = "custom".to_owned();
            tipo.width = 512;
            tipo.height = 768;
            tipo.randomize_seed = false;
            tipo.seed = 777.0;
            tipo.nl_prompt = "a girl under moonlight".to_owned();
            tipo.ban_tags = "nsfw, text".to_owned();
            tipo.device = "cuda".to_owned();
        }
        let prompt = build_moss_prompt(&params, &BTreeMap::new(), false);
        assert_eq!(prompt["5"].inputs["text"], json!(["tipo", 5]));
        assert_eq!(prompt["tipo"].inputs["width"], 512);
        assert_eq!(prompt["tipo"].inputs["height"], 768);
        assert_eq!(prompt["tipo"].inputs["seed"], 777);
        assert_eq!(prompt["tipo"].inputs["nl_prompt"], "a girl under moonlight");
        assert_eq!(prompt["tipo"].inputs["ban_tags"], "nsfw, text");
        assert_eq!(prompt["tipo"].inputs["device"], "cuda");
        // TIPO 自定义宽高不影响出图尺寸
        assert_eq!(prompt["8"].inputs["width"], 1024);
        assert_eq!(prompt["8"].inputs["height"], 1360);
    }

    #[test]
    fn moss_prompt_resolves_dynamic_prompt_and_prefix() {
        let mut params = moss_params();
        params.base.positive_prompt = "1girl, {red|blue} hair".to_owned();
        params.base.prompt_blocks = None;
        params.base.seed = 7.0;
        params.base.randomize_seed = false;
        params.base.filename_prefix = "my-moss".to_owned();
        let prompt = build_moss_prompt(&params, &BTreeMap::new(), false);
        let tags = prompt["tipo"].inputs["tags"].as_str().unwrap();
        assert!(
            tags == "1girl, red hair" || tags == "1girl, blue hair",
            "{tags}"
        );
        assert_eq!(prompt["999_save"].inputs["filename_prefix"], "my-moss");
    }

    #[test]
    fn default_and_highres_insert_tipo_when_enabled() {
        let mut base = BaseGenerationParams {
            positive_prompt: "1girl, solo".to_owned(),
            seed: 7.0,
            randomize_seed: false,
            tipo: Some(TipoParams::default()),
            ..BaseGenerationParams::default()
        };
        let prompt = build_default_prompt(&base, &BTreeMap::new());
        assert_eq!(prompt["tipo"].class_type, "TIPO");
        assert_eq!(prompt["tipo"].inputs["tags"], "1girl, solo");
        assert_eq!(prompt["tipo"].inputs["width"], 832);
        assert_eq!(prompt["tipo"].inputs["height"], 1216);
        assert_eq!(prompt["3"].inputs["text"], json!(["tipo", 0]));
        assert!(!prompt.contains_key("tipo_preview"));

        // 关闭 TIPO → 原工作流不变
        base.tipo.as_mut().unwrap().enabled = false;
        let plain = build_default_prompt(&base, &BTreeMap::new());
        assert!(!plain.contains_key("tipo"));
        assert_eq!(plain["3"].inputs["text"], json!("1girl, solo"));

        // 高清修复同理
        let mut highres = HighresParams {
            base: base.clone(),
            ..HighresParams::default()
        };
        highres.base.tipo = Some(TipoParams::default());
        let prompt = build_highres_prompt(&highres, &BTreeMap::new());
        assert_eq!(prompt["tipo"].class_type, "TIPO");
        assert_eq!(prompt["tipo"].inputs["tags"], "1girl, solo");
        assert_eq!(prompt["3"].inputs["text"], json!(["tipo", 0]));
        highres.base.tipo = None;
        let plain = build_highres_prompt(&highres, &BTreeMap::new());
        assert!(!plain.contains_key("tipo"));
        assert_eq!(plain["3"].inputs["text"], json!("1girl, solo"));
    }

    #[test]
    fn anima_inserts_tipo_before_positive_clip_encode() {
        let mut p = params();
        p.stages = anima_stage_preset("turbo");
        p.base.tipo = Some(TipoParams::default());
        p.base.width = 1024;
        p.base.height = 1536;
        let prompt = build_anima_prompt(&p, &BTreeMap::new(), AnimaCaps::default());
        assert_eq!(prompt["tipo"].class_type, "TIPO");
        assert_eq!(prompt["tipo"].inputs["tags"], "1girl");
        assert_eq!(prompt["tipo"].inputs["width"], 1024);
        assert_eq!(prompt["tipo"].inputs["height"], 1536);
        assert_eq!(prompt["42"].inputs["text"], json!(["tipo", 0]));

        // 开 wildcard 节点：TIPO.tags 接 ImpactWildcardProcessor 输出，CLIP 再接 TIPO
        p.stages.wildcard_node = true;
        let prompt = build_anima_prompt(&p, &BTreeMap::new(), AnimaCaps::default());
        assert_eq!(prompt["tipo"].inputs["tags"], json!(["3", 0]));
        assert_eq!(prompt["42"].inputs["text"], json!(["tipo", 0]));

        // 关闭 TIPO → 原链路
        p.base.tipo = None;
        let prompt = build_anima_prompt(&p, &BTreeMap::new(), AnimaCaps::default());
        assert!(!prompt.contains_key("tipo"));
        assert_eq!(prompt["42"].inputs["text"], json!(["3", 0]));
    }

    #[test]
    fn base_params_blocks_helpers_sync_positive_prompt() {
        let mut base = BaseGenerationParams {
            positive_prompt: "1girl, solo".to_owned(),
            ..BaseGenerationParams::default()
        };
        assert!(!base.blocks_enabled());
        assert_eq!(base.positive_edit_text(), "1girl, solo");
        base.set_positive_edit_text("1girl, solo, smile".to_owned());
        assert_eq!(base.positive_prompt, "1girl, solo, smile");

        base.prompt_blocks = Some(PromptBlocks::from_prompt(&base.positive_prompt));
        assert!(base.blocks_enabled());
        assert_eq!(base.positive_edit_text(), "1girl, solo, smile");
        base.set_positive_edit_text("1girl".to_owned());
        assert_eq!(base.positive_prompt, "1girl");
        assert_eq!(base.prompt_blocks.as_ref().unwrap().prompt, "1girl");

        // LoRA 触发词写入「LoRA 触发词」块并重新拼接
        base.set_lora_triggers_edit_text("trigger_a".to_owned());
        assert_eq!(base.positive_prompt, "trigger_a, 1girl");
        assert_eq!(base.lora_triggers_edit_text(), "trigger_a");

        // 外部写入整段提示词后同步
        base.positive_prompt = "trigger_a, 1girl, sunset".to_owned();
        base.sync_prompt_blocks();
        assert_eq!(base.positive_prompt, "trigger_a, 1girl, sunset");
        assert_eq!(base.prompt_blocks.as_ref().unwrap().prompt, "1girl, sunset");
        assert_eq!(
            base.prompt_blocks.as_ref().unwrap().lora_triggers,
            "trigger_a"
        );

        base.replace_positive("new".to_owned());
        assert_eq!(base.positive_prompt, "new");
        assert_eq!(base.prompt_blocks.as_ref().unwrap().prompt, "new");
        assert!(base
            .prompt_blocks
            .as_ref()
            .unwrap()
            .lora_triggers
            .is_empty());
    }

    #[test]
    fn old_base_params_json_without_new_keys_deserializes() {
        let parsed: BaseGenerationParams = serde_json::from_value(json!({
            "checkpoint": "model.safetensors",
            "positivePrompt": "1girl",
            "negativePrompt": "lowres",
            "width": 512,
            "height": 768,
            "steps": 20,
            "cfg": 7.0
        }))
        .unwrap();
        assert!(parsed.prompt_blocks.is_none());
        assert!(parsed.tipo.is_none());
        assert_eq!(parsed.positive_prompt, "1girl");
        let value = serde_json::to_value(&parsed).unwrap();
        assert!(value.get("promptBlocks").is_none());
        assert!(value.get("tipo").is_none());
    }

    #[test]
    fn moss_editorial_wires_builder_and_skips_tipo() {
        use crate::moss_editorial::MossEditorialParams;
        use crate::resolution::{ResolutionParams, RATIO_STANDARD_V};
        let mut params = moss_params();
        params.base.seed = 592895979334803.0;
        params.base.randomize_seed = false;
        params.base.resolution = Some(ResolutionParams::new(RATIO_STANDARD_V, 1.33, 16));
        params.base.positive_prompt = "用户自定义正向提示词".to_owned();
        params.base.tipo = None;
        params.editorial = MossEditorialParams {
            enabled: true,
            character: "miku".to_owned(),
            motif: "moss_cyborg_neon_eye".to_owned(),
            costume: "tailored_suit".to_owned(),
            item: "lib:ol_denim_tee".to_owned(),
            pose_id: String::new(),
            output_mode: "中文自然语言".to_owned(),
            art_style: "90年代复古动画".to_owned(),
            ..Default::default()
        };
        // 未选择姿势时，不插入 MOSSEditorialBuilder / MOSSImageControl，直接使用用户主输入框提示词
        let prompt = build_moss_prompt(&params, &BTreeMap::new(), true);
        assert!(!prompt.contains_key("editorial"));
        assert!(!prompt.contains_key("editorial_preview"));
        assert!(!prompt.contains_key("pose_control"));
        assert_eq!(prompt["5"].inputs["text"], "用户自定义正向提示词");
        assert_eq!(prompt["9"].inputs["positive"], json!(["5", 0]));
        assert_eq!(prompt["9"].inputs["negative"], json!(["6", 0]));
        assert_eq!(prompt["999_save"].inputs["images"], json!(["10", 0]));
    }

    #[test]
    fn moss_editorial_pose_control_modes() {
        use crate::moss_editorial::MossEditorialParams;
        use crate::resolution::{ResolutionParams, RATIO_STANDARD_V};
        let mut params = moss_params();
        params.base.seed = 42.0;
        params.base.randomize_seed = false;
        params.base.positive_prompt = "手写纯净提示词".to_owned();
        params.base.resolution = Some(ResolutionParams::new(RATIO_STANDARD_V, 1.33, 16));
        params.editorial = MossEditorialParams {
            enabled: true,
            pose_id: "full_sexy_P001_front".to_owned(),
            pose_mode: "精准深度".to_owned(),
            pose_align_box: true,
            pose_strength: 0.85,
            pose_end_percent: 0.65,
            ..Default::default()
        };
        let prompt = build_moss_prompt(&params, &BTreeMap::new(), false);
        assert!(!prompt.contains_key("editorial_preview"));
        assert!(!prompt.contains_key("tipo"));
        assert_eq!(prompt["editorial"].class_type, "MOSSEditorialBuilder");
        assert_eq!(prompt["editorial"].inputs["覆盖提示词"], "手写纯净提示词");
        assert_eq!(prompt["editorial"].inputs["角色随机池"], "关闭");
        assert_eq!(prompt["editorial"].inputs["场景随机池"], "关闭");
        assert_eq!(prompt["editorial"].inputs["姿势对齐人物框"], true);
        assert_eq!(prompt["editorial"].inputs["姿势控制强度"], 0.85);
        assert_eq!(prompt["pose_control"].class_type, "MOSSImageControl");
        let pc = &prompt["pose_control"].inputs;
        assert_eq!(pc["positive"], json!(["5", 0]));
        assert_eq!(pc["negative"], json!(["6", 0]));
        assert_eq!(pc["vae"], json!(["3", 0]));
        assert_eq!(pc["depth_map"], json!(["editorial", 3]));
        assert_eq!(pc["strength"], json!(["editorial", 4]));
        assert_eq!(pc["start_percent"], 0.0);
        assert_eq!(pc["end_percent"], 0.65);
        assert_eq!(prompt["9"].inputs["positive"], json!(["pose_control", 0]));
        assert_eq!(prompt["9"].inputs["negative"], json!(["pose_control", 1]));

        // 「仅转画框」旁路深度控制，不插入 MOSSEditorialBuilder / MOSSImageControl，直用用户提示词
        params.base.tipo = None;
        params.editorial.pose_mode = "仅转画框".to_owned();
        let prompt = build_moss_prompt(&params, &BTreeMap::new(), false);
        assert!(!prompt.contains_key("editorial"));
        assert!(!prompt.contains_key("pose_control"));
        assert_eq!(prompt["5"].inputs["text"], "手写纯净提示词");
        assert_eq!(prompt["9"].inputs["positive"], json!(["5", 0]));
        assert_eq!(prompt["9"].inputs["negative"], json!(["6", 0]));
    }

    #[test]
    fn moss_editorial_text_chain_and_aspect_fallback() {
        use crate::moss_editorial::MossEditorialParams;
        use crate::resolution::{ResolutionParams, RATIO_ULTRAWIDE_H};
        let mut params = moss_params();
        params.base.seed = 7.0;
        params.base.randomize_seed = false;
        params.base.positive_prompt = "海报提示词".to_owned();
        params.base.resolution = Some(ResolutionParams::new(RATIO_ULTRAWIDE_H, 1.0, 16));
        params.editorial = MossEditorialParams {
            enabled: true,
            pose_id: "full_sexy_P001_front".to_owned(),
            pose_mode: "精准深度".to_owned(),
            ..Default::default()
        };
        let mut draw = DrawTextParams {
            enabled: true,
            text: "hi".to_owned(),
            ..DrawTextParams::default()
        };
        draw.sync_with_image = true;
        draw.handwriting = Some(HandwritingParams {
            enabled: true,
            image_name: "hw.png".to_owned(),
            mask_name: "hw_mask.png".to_owned(),
            drawn_width: None,
            drawn_height: None,
        });
        draw.watermark = Some(WatermarkBakeConfig {
            enabled: true,
            text: "wm".to_owned(),
            image_name: "wm.png".to_owned(),
            mask_name: "wm_mask.png".to_owned(),
            ..Default::default()
        });
        params.base.draw_text = Some(draw);
        let prompt = build_moss_prompt(&params, &BTreeMap::new(), false);
        assert_eq!(prompt["editorial"].inputs["画幅"], "16:9");
        assert_eq!(prompt["28"].class_type, "DrawTextAdvanced");
        assert_eq!(prompt["28"].inputs["img_composite"], json!(["10", 0]));
        assert_eq!(prompt["28"].inputs["width"], json!(["resolution", 0]));
        assert_eq!(prompt["28"].inputs["height"], json!(["resolution", 1]));
        assert_eq!(prompt["hw_mix"].inputs["destination"], json!(["28", 0]));
        assert_eq!(prompt["wm_mix"].inputs["destination"], json!(["hw_mix", 0]));
        assert_eq!(prompt["999_save"].inputs["images"], json!(["wm_mix", 0]));

        params.base.resolution = None;
        params.base.width = 1024;
        params.base.height = 1360;
        let prompt = build_moss_prompt(&params, &BTreeMap::new(), false);
        assert!(!prompt.contains_key("resolution"));
        assert_eq!(prompt["editorial"].inputs["画幅"], "3:4");
        assert_eq!(prompt["editorial"].inputs["画布宽度"], 1024);
        assert_eq!(prompt["editorial"].inputs["画布高度"], 1360);
        assert_eq!(prompt["28"].inputs["width"], 1024);
        assert_eq!(prompt["28"].inputs["height"], 1360);
    }

    #[test]
    fn ensure_prompt_blocks_seeds_from_prompt_and_keeps_external_edits() {
        let mut base = BaseGenerationParams {
            positive_prompt: "1girl, solo".to_owned(),
            ..Default::default()
        };
        base.ensure_prompt_blocks();
        assert!(base.blocks_enabled());
        assert_eq!(base.positive_prompt, "1girl, solo");
        let blocks = base.prompt_blocks.as_ref().unwrap();
        assert_eq!(blocks.prompt, "1girl, solo");

        // 关闭分块后外部改了正向提示词：再次开启时同步进分块而不是覆盖外部修改
        base.prompt_blocks.as_mut().unwrap().enabled = false;
        base.positive_prompt = "1girl, solo, sunset".to_owned();
        base.ensure_prompt_blocks();
        assert!(base.blocks_enabled());
        assert_eq!(base.positive_prompt, "1girl, solo, sunset");
        assert_eq!(
            base.prompt_blocks.as_ref().unwrap().prompt,
            "1girl, solo, sunset"
        );

        // 已开启时为空操作
        base.prompt_blocks.as_mut().unwrap().quality = "masterpiece".to_owned();
        base.positive_prompt = "1girl, solo, sunset, masterpiece".to_owned();
        base.ensure_prompt_blocks();
        assert_eq!(base.prompt_blocks.as_ref().unwrap().quality, "masterpiece");
    }
}

#[cfg(test)]
mod resolution_workflow_tests {
    use super::*;

    #[test]
    fn default_and_highres_wire_resolution_selector() {
        let mut base = BaseGenerationParams::default();
        assert!(base.ensure_resolution());
        assert_eq!((base.width, base.height), (816, 1216));
        let prompt = build_default_prompt(&base, &BTreeMap::new());
        assert_eq!(prompt["resolution"].class_type, "ResolutionSelector");
        assert_eq!(
            prompt["resolution"].inputs["aspect_ratio"],
            "2:3 (Portrait Photo)"
        );
        assert_eq!(prompt["resolution"].inputs["megapixels"], 0.95);
        assert_eq!(prompt["resolution"].inputs["multiple"], 16);
        assert_eq!(prompt["5"].inputs["width"], json!(["resolution", 0]));
        assert_eq!(prompt["5"].inputs["height"], json!(["resolution", 1]));

        base.img2img = Some(Img2ImgParams {
            enabled: true,
            image_name: "ref.png".to_owned(),
            ..Img2ImgParams::default()
        });
        let prompt = build_default_prompt(&base, &BTreeMap::new());
        assert!(!prompt.contains_key("5"));
        assert_eq!(
            prompt["i2i_scale"].inputs["width"],
            json!(["resolution", 0])
        );
        assert_eq!(
            prompt["i2i_scale"].inputs["height"],
            json!(["resolution", 1])
        );

        let mut highres = HighresParams::default();
        highres.base.ensure_resolution();
        let prompt = build_highres_prompt(&highres, &BTreeMap::new());
        assert_eq!(prompt["resolution"].class_type, "ResolutionSelector");
        assert_eq!(prompt["5"].inputs["width"], json!(["resolution", 0]));
        assert_eq!(prompt["5"].inputs["height"], json!(["resolution", 1]));

        // 未启用 ResolutionSelector 的旧参数仍走字面量宽高
        let legacy = BaseGenerationParams::default();
        let prompt = build_default_prompt(&legacy, &BTreeMap::new());
        assert!(!prompt.contains_key("resolution"));
        assert_eq!(prompt["5"].inputs["width"], 832);
        assert_eq!(prompt["5"].inputs["height"], 1216);
    }

    #[test]
    fn multi_and_anima_wire_resolution_selector() {
        let mut multi = MultiGenerationParams::default();
        multi.ensure_resolution();
        multi.regions[0].prompt = "1girl".to_owned();
        let (mw, mh) = multi.base.resolved_size();
        assert_eq!((multi.canvas_width, multi.canvas_height), (mw, mh));
        let prompt = build_multi_prompt(&multi, &BTreeMap::new());
        assert_eq!(prompt["resolution"].class_type, "ResolutionSelector");
        assert_eq!(prompt["22"].inputs["width"], json!(["resolution", 0]));
        assert_eq!(prompt["22"].inputs["height"], json!(["resolution", 1]));
        assert_eq!(prompt["3"].class_type, "CLIPTextEncode");

        let mut anima = AnimaGenerationParams::default();
        anima.base.ensure_resolution();
        let prompt = build_anima_prompt(&anima, &BTreeMap::new(), AnimaCaps::default());
        assert_eq!(prompt["resolution"].class_type, "ResolutionSelector");
        assert_eq!(prompt["46"].inputs["width"], json!(["resolution", 0]));
        assert_eq!(prompt["46"].inputs["height"], json!(["resolution", 1]));

        anima.stages.img2img = true;
        anima.img2img.image_name = "ref.png".to_owned();
        let prompt = build_anima_prompt(&anima, &BTreeMap::new(), AnimaCaps::default());
        assert!(!prompt.contains_key("46"));
        assert_eq!(prompt["32"].inputs["width"], json!(["resolution", 0]));
        assert_eq!(prompt["32"].inputs["height"], json!(["resolution", 1]));
    }

    #[test]
    fn moss_wires_resolution_selector_and_legacy_clear() {
        let mut moss = MossGenerationParams::default();
        moss.normalize();
        assert_eq!((moss.base.width, moss.base.height), (1024, 1360));
        let prompt = build_moss_prompt(&moss, &BTreeMap::new(), false);
        assert_eq!(prompt["resolution"].class_type, "ResolutionSelector");
        assert_eq!(
            prompt["resolution"].inputs["aspect_ratio"],
            "3:4 (Portrait Standard)"
        );
        assert_eq!(prompt["resolution"].inputs["megapixels"], 1.33);
        assert_eq!(prompt["8"].inputs["width"], json!(["resolution", 0]));
        assert_eq!(prompt["8"].inputs["height"], json!(["resolution", 1]));
        assert_eq!(prompt["tipo"].inputs["width"], 1024);
        assert_eq!(prompt["tipo"].inputs["height"], 1360);

        let mut base = BaseGenerationParams::default();
        base.ensure_resolution();
        base.clear_resolution_keep_size();
        assert!(base.resolution.is_none());
        assert_eq!((base.width, base.height), (816, 1216));
    }
}
