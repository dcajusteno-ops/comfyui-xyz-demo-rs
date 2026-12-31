//! MOSS 场景换装（Comfyui-MOSS-Editorial 插件）参数与数据契约。
//!
//! 仅通过 ComfyUI 的 `/mossed/*` 接口与 `MOSSEditorialBuilder` / `MOSSImageControl`
//! 节点交互，不复制插件代码、词库或深度图。插件作者：灵冻不冻、辞雪沐春、Gia；
//! 许可：PolyForm Strict 1.0.0（禁止商业使用、二次包装与再分发）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::resolution::ResolutionParams;
use crate::workflow::BaseGenerationParams;

pub const MOSS_EDITORIAL_DEFAULT_CHARACTER: &str = "miku";
pub const MOSS_EDITORIAL_DEFAULT_MOTIF: &str = "moss_cyborg_neon_eye";
pub const MOSS_EDITORIAL_NO_MOTIF: &str = "__none__";
pub const MOSS_EDITORIAL_KEEP_CHARACTER: &str = "保持母题原样";
pub const MOSS_EDITORIAL_AUTO_COSTUME: &str = "自动（跟随母题）";
pub const MOSS_EDITORIAL_KEEP_COSTUME: &str = "保持母题原样";
pub const MOSS_EDITORIAL_DEFAULT_ART_STYLE: &str = "跟随母题（默认）";
pub const MOSS_EDITORIAL_DEFAULT_OUTPUT_MODE: &str = "中文自然语言";
pub const MOSS_EDITORIAL_OUTPUT_MODES: [&str; 2] = ["MOSS画框JSON", "中文自然语言"];
pub const MOSS_EDITORIAL_POSE_MODES: [&str; 3] = ["精准深度", "宽松深度", "仅转画框"];
pub const MOSS_EDITORIAL_DEFAULT_POSE_MODE: &str = "精准深度";
pub const MOSS_EDITORIAL_POOL_OFF: &str = "关闭";
pub const MOSS_EDITORIAL_CHARACTER_POOLS: [&str; 3] = ["关闭", "收藏角色", "指定作品"];
pub const MOSS_EDITORIAL_SCENE_POOLS: [&str; 3] = ["关闭", "收藏场景", "勾选场景"];
pub const MOSS_DEPTH_LORA_KEY: &str = "moss_image_color_depth_control";
pub const MOSS_DEPTH_LORA_FALLBACK: &str =
    "MOSSLora/Style/moss_image_color_depth_control.safetensors";

fn default_character() -> String {
    MOSS_EDITORIAL_DEFAULT_CHARACTER.to_owned()
}
fn default_motif() -> String {
    MOSS_EDITORIAL_DEFAULT_MOTIF.to_owned()
}
fn default_costume() -> String {
    MOSS_EDITORIAL_AUTO_COSTUME.to_owned()
}
fn default_art_style() -> String {
    MOSS_EDITORIAL_DEFAULT_ART_STYLE.to_owned()
}
fn default_output_mode() -> String {
    MOSS_EDITORIAL_DEFAULT_OUTPUT_MODE.to_owned()
}
fn default_pose_mode() -> String {
    MOSS_EDITORIAL_DEFAULT_POSE_MODE.to_owned()
}
fn default_pool() -> String {
    MOSS_EDITORIAL_POOL_OFF.to_owned()
}
fn default_pose_strength() -> f64 {
    0.85
}
fn default_pose_end_percent() -> f64 {
    0.65
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MossEditorialParams {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_character")]
    pub character: String,
    #[serde(default = "default_motif")]
    pub motif: String,
    #[serde(default = "default_costume")]
    pub costume: String,
    #[serde(default)]
    pub item: String,
    #[serde(default)]
    pub override_prompt: String,
    #[serde(default = "default_pool")]
    pub character_pool: String,
    #[serde(default)]
    pub character_work: String,
    #[serde(default = "default_pool")]
    pub scene_pool: String,
    #[serde(default)]
    pub lora_outfit_triggers: bool,
    #[serde(default = "default_output_mode")]
    pub output_mode: String,
    #[serde(default)]
    pub layout_data: String,
    #[serde(default = "default_art_style")]
    pub art_style: String,
    #[serde(default)]
    pub trigger_input: String,
    #[serde(default)]
    pub pose_id: String,
    #[serde(default = "default_pose_mode")]
    pub pose_mode: String,
    #[serde(default)]
    pub pose_align_box: bool,
    #[serde(default = "default_pose_strength")]
    pub pose_strength: f64,
    #[serde(default = "default_pose_end_percent")]
    pub pose_end_percent: f64,
}

impl Default for MossEditorialParams {
    fn default() -> Self {
        Self {
            enabled: false,
            character: default_character(),
            motif: default_motif(),
            costume: default_costume(),
            item: String::new(),
            override_prompt: String::new(),
            character_pool: default_pool(),
            character_work: String::new(),
            scene_pool: default_pool(),
            lora_outfit_triggers: false,
            output_mode: default_output_mode(),
            layout_data: String::new(),
            art_style: default_art_style(),
            trigger_input: String::new(),
            pose_id: String::new(),
            pose_mode: default_pose_mode(),
            pose_align_box: false,
            pose_strength: default_pose_strength(),
            pose_end_percent: default_pose_end_percent(),
        }
    }
}

impl MossEditorialParams {
    pub fn normalize(&mut self) {
        self.character = self.character.trim().to_owned();
        if self.character.is_empty() {
            self.character = default_character();
        }
        self.motif = self.motif.trim().to_owned();
        if self.motif.is_empty() {
            self.motif = default_motif();
        }
        self.costume = self.costume.trim().to_owned();
        if self.costume.is_empty() {
            self.costume = default_costume();
        }
        self.item = self.item.trim().to_owned();
        self.character_work = self.character_work.trim().to_owned();
        self.layout_data = self.layout_data.trim().to_owned();
        self.trigger_input = self.trigger_input.trim().to_owned();
        self.pose_id = self.pose_id.trim().to_owned();
        if !MOSS_EDITORIAL_OUTPUT_MODES.contains(&self.output_mode.as_str()) {
            self.output_mode = default_output_mode();
        }
        if !MOSS_EDITORIAL_POSE_MODES.contains(&self.pose_mode.as_str()) {
            self.pose_mode = default_pose_mode();
        }
        if !MOSS_EDITORIAL_CHARACTER_POOLS.contains(&self.character_pool.as_str()) {
            self.character_pool = default_pool();
        }
        if !MOSS_EDITORIAL_SCENE_POOLS.contains(&self.scene_pool.as_str()) {
            self.scene_pool = default_pool();
        }
        if self.art_style.trim().is_empty() {
            self.art_style = default_art_style();
        } else {
            self.art_style = self.art_style.trim().to_owned();
        }
        if !self.pose_strength.is_finite() {
            self.pose_strength = default_pose_strength();
        }
        self.pose_strength = (self.pose_strength.clamp(0.0, 2.0) * 100.0).round() / 100.0;
        if !self.pose_end_percent.is_finite() {
            self.pose_end_percent = default_pose_end_percent();
        }
        self.pose_end_percent = (self.pose_end_percent.clamp(0.0, 1.0) * 1000.0).round() / 1000.0;
    }

    /// 校验并重置 manifest 中已不存在的 ID（角色留给异步 `/mossed/char` 校验）。
    pub fn validate_against_manifest(&mut self, manifest: &MossManifest) -> bool {
        let before = self.clone();
        self.normalize();
        if self.motif != MOSS_EDITORIAL_NO_MOTIF
            && !manifest.motifs.iter().any(|m| m.id == self.motif)
        {
            if let Some(first) = manifest.motifs.first() {
                self.motif = first.id.clone();
            }
        }
        let known_costume = self.costume == MOSS_EDITORIAL_AUTO_COSTUME
            || self.costume == MOSS_EDITORIAL_KEEP_COSTUME
            || manifest
                .costume_templates
                .iter()
                .any(|t| t.id == self.costume);
        if !known_costume {
            self.costume = default_costume();
        }
        if !manifest.art_styles.is_empty() && !manifest.art_styles.contains(&self.art_style) {
            self.art_style = manifest
                .art_styles
                .first()
                .cloned()
                .unwrap_or_else(default_art_style);
        }
        *self != before
    }

    /// 是否已选定姿势（不论精准/宽松/仅转画框）。
    pub fn pose_active(&self) -> bool {
        !self.pose_id.trim().is_empty()
    }

    /// 是否需要在工作流中插入 `MOSSImageControl` 动作控制节点。
    pub fn uses_pose_control(&self) -> bool {
        self.pose_active() && self.pose_mode != "仅转画框"
    }

    pub fn character_is_keep(&self) -> bool {
        let c = self.character.trim();
        c.is_empty() || c == "keep" || c == MOSS_EDITORIAL_KEEP_CHARACTER
    }

    pub fn motif_is_empty(&self) -> bool {
        let m = self.motif.trim();
        m.is_empty() || m == MOSS_EDITORIAL_NO_MOTIF
    }

    pub fn has_depth_lora(loras: &[crate::workflow::LoraSelection]) -> bool {
        loras
            .iter()
            .any(|lora| lora.active && lora.name.to_ascii_lowercase().contains(MOSS_DEPTH_LORA_KEY))
    }
}

/// ResolutionSelector 宽高比 → MOSS 插件画幅（21:9 回退 16:9，4:5 不在 ResolutionSelector 中）。
pub fn moss_aspect_for_base(base: &BaseGenerationParams) -> &'static str {
    match base.resolution.as_ref() {
        Some(resolution) => resolution.moss_aspect(),
        None => ResolutionParams::from_legacy_size(base.width, base.height).moss_aspect(),
    }
}

/// 画框上下文 key：`motif|char|aspect|costume|item|lora|pose_id|pose_mode|art_style`。
pub fn layout_context_key(params: &MossEditorialParams, aspect: &str) -> String {
    [
        params.motif.as_str(),
        params.character.as_str(),
        aspect,
        params.costume.as_str(),
        params.item.as_str(),
        if params.lora_outfit_triggers {
            "1"
        } else {
            "0"
        },
        params.pose_id.as_str(),
        params.pose_mode.as_str(),
        params.art_style.as_str(),
    ]
    .join("|")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MossLayoutContext {
    #[serde(default)]
    pub motif: String,
    #[serde(default)]
    pub char: String,
    #[serde(default)]
    pub costume: String,
    #[serde(default)]
    pub item: String,
    #[serde(default)]
    pub lora: bool,
}

/// 写回 `画框布局数据` 的 JSON 字符串（带 `_ctx_key` / `_ctx`，bbox 保持 `[y1,x1,y2,x2]`）。
pub fn layout_data_json(layout: &MossLayout, params: &MossEditorialParams, aspect: &str) -> String {
    let mut value = serde_json::to_value(layout).unwrap_or_else(|_| serde_json::json!({}));
    if let Some(obj) = value.as_object_mut() {
        obj.insert(
            "_ctx_key".to_owned(),
            serde_json::Value::String(layout_context_key(params, aspect)),
        );
        obj.insert(
            "_ctx".to_owned(),
            serde_json::to_value(MossLayoutContext {
                motif: params.motif.clone(),
                char: params.character.clone(),
                costume: params.costume.clone(),
                item: params.item.clone(),
                lora: params.lora_outfit_triggers,
            })
            .unwrap_or(serde_json::Value::Null),
        );
    }
    serde_json::to_string(&value).unwrap_or_default()
}

/// 生成一个可直接编辑的空白画框布局（独立于插件运行，带背景框与人物框）。
pub fn default_blank_layout(aspect: &str) -> MossLayout {
    MossLayout {
        aspect: aspect.to_owned(),
        canvas: "single".to_owned(),
        summary: String::new(),
        items: vec![
            MossLayoutItem {
                id: "bg_1".to_owned(),
                label: "object".to_owned(),
                caption: "背景环境".to_owned(),
                text: String::new(),
                bbox: [0.0, 0.0, 1.0, 1.0],
            },
            MossLayoutItem {
                id: "char_1".to_owned(),
                label: "character".to_owned(),
                caption: "画面主体人物".to_owned(),
                text: String::new(),
                bbox: [0.12, 0.22, 0.94, 0.78],
            },
        ],
        ..Default::default()
    }
}

/// 把归一化 `[y1, x1, y2, x2]` 画框编译为 MOSS 原生 `abs_centralized` `yxyx` JSON 提示词。
/// 坐标公式：`y_abs = round((y - 0.5) * height)`、`x_abs = round((x - 0.5) * width)`。
pub fn compile_layout_json(layout: &MossLayout, width: i64, height: i64) -> String {
    let w = width.max(64) as f64;
    let h = height.max(64) as f64;
    let mut items = Vec::with_capacity(layout.items.len());
    for item in &layout.items {
        let mut y1 = item.bbox[0].clamp(0.0, 1.0);
        let mut x1 = item.bbox[1].clamp(0.0, 1.0);
        let mut y2 = item.bbox[2].clamp(0.0, 1.0);
        let mut x2 = item.bbox[3].clamp(0.0, 1.0);
        if y1 > y2 {
            std::mem::swap(&mut y1, &mut y2);
        }
        if x1 > x2 {
            std::mem::swap(&mut x1, &mut x2);
        }
        let bbox_abs = [
            ((y1 - 0.5) * h).round() as i64,
            ((x1 - 0.5) * w).round() as i64,
            ((y2 - 0.5) * h).round() as i64,
            ((x2 - 0.5) * w).round() as i64,
        ];
        let label = match item.label.trim() {
            "character" => "character",
            "text" => "text",
            _ => "object",
        };
        let mut obj = serde_json::Map::new();
        obj.insert("label".to_owned(), serde_json::json!(label));
        obj.insert("caption".to_owned(), serde_json::json!(item.caption.trim()));
        if label == "text" && !item.text.trim().is_empty() {
            obj.insert("text".to_owned(), serde_json::json!(item.text.trim()));
        }
        obj.insert("bbox".to_owned(), serde_json::json!(bbox_abs));
        items.push(serde_json::Value::Object(obj));
    }
    let mut summary = serde_json::Map::new();
    summary.insert(
        "caption".to_owned(),
        serde_json::json!(layout.summary.trim()),
    );
    let canvas = if layout.canvas.trim().is_empty() {
        "single"
    } else {
        layout.canvas.trim()
    };
    let mut root = serde_json::Map::new();
    root.insert("summary".to_owned(), serde_json::Value::Object(summary));
    root.insert("canvas".to_owned(), serde_json::json!(canvas));
    if !layout.meta.is_empty() {
        root.insert("meta".to_owned(), serde_json::json!(layout.meta));
    }
    if !layout.palette.is_empty() {
        root.insert("palette".to_owned(), serde_json::json!(layout.palette));
    }
    root.insert("items".to_owned(), serde_json::Value::Array(items));
    root.insert(
        "bbox_coord_space".to_owned(),
        serde_json::json!("abs_centralized"),
    );
    root.insert("bbox_format".to_owned(), serde_json::json!("yxyx"));
    serde_json::to_string(&serde_json::Value::Object(root)).unwrap_or_default()
}

fn bbox_position_zh(bbox: [f64; 4]) -> &'static str {
    let [y1, x1, y2, x2] = bbox;
    let w = (x2 - x1).abs();
    let h = (y2 - y1).abs();
    if w >= 0.85 && h >= 0.85 {
        return "全画幅";
    }
    let cx = (x1 + x2) * 0.5;
    let cy = (y1 + y2) * 0.5;
    let horiz = if cx < 0.36 {
        "左"
    } else if cx > 0.64 {
        "右"
    } else {
        ""
    };
    let vert = if cy < 0.36 {
        "上"
    } else if cy > 0.64 {
        "下"
    } else {
        ""
    };
    match (horiz, vert) {
        ("", "") => "画面中央",
        ("左", "") => "画面左侧",
        ("右", "") => "画面右侧",
        ("", "上") => "画面上方",
        ("", "下") => "画面下方",
        ("左", "上") => "左上角",
        ("右", "上") => "右上角",
        ("左", "下") => "左下角",
        ("右", "下") => "右下角",
        _ => "画面中央",
    }
}

/// 把画框布局编译为可直接编辑的中文自然语言纯文本提示词（保留全局描述、空间位置与文字内容）。
pub fn compile_layout_plain_text(layout: &MossLayout) -> String {
    let mut parts: Vec<String> = Vec::new();
    let summary = layout.summary.trim();
    if !summary.is_empty() {
        parts.push(summary.to_owned());
    }
    // 按「物体/背景 → 人物 → 文字」输出，更符合自然语言生图习惯
    let mut objects = Vec::new();
    let mut chars = Vec::new();
    let mut texts = Vec::new();
    for item in &layout.items {
        let cap = item.caption.trim();
        let pos = bbox_position_zh(item.bbox);
        match item.label.trim() {
            "character" => {
                if !cap.is_empty() {
                    chars.push(if pos == "全画幅" {
                        cap.to_owned()
                    } else {
                        format!("{pos}：{cap}")
                    });
                }
            }
            "text" => {
                let txt = item.text.trim();
                if !txt.is_empty() && !cap.is_empty() {
                    texts.push(format!("在{pos}渲染文字「{txt}」，样式为{cap}"));
                } else if !txt.is_empty() {
                    texts.push(format!("在{pos}渲染文字「{txt}」"));
                } else if !cap.is_empty() {
                    texts.push(format!("在{pos}绘制文字：{cap}"));
                }
            }
            _ => {
                if !cap.is_empty() {
                    objects.push(if pos == "全画幅" {
                        cap.to_owned()
                    } else {
                        format!("{pos}放置：{cap}")
                    });
                }
            }
        }
    }
    parts.extend(objects);
    parts.extend(chars);
    parts.extend(texts);
    parts.join("\n\n")
}

/// 解析已有的 MOSS 画框 JSON（兼容 `abs_centralized` 与 `[0, 1]` 归一化坐标）。
pub fn parse_layout_json(text: &str, width: i64, height: i64) -> Option<MossLayout> {
    let trimmed = text.trim();
    if !trimmed.starts_with('{') {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(trimmed).ok()?;
    let obj = value.as_object()?;
    if !obj.contains_key("summary") && !obj.contains_key("items") {
        return None;
    }
    let w = width.max(64) as f64;
    let h = height.max(64) as f64;
    let summary = match obj.get("summary") {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Object(s)) => s
            .get("caption")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned(),
        _ => String::new(),
    };
    let canvas = obj
        .get("canvas")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("single")
        .to_owned();
    let meta = obj
        .get("meta")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let palette = obj
        .get("palette")
        .and_then(serde_json::Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let declared_abs = obj
        .get("bbox_coord_space")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|s| s == "abs_centralized");
    let raw_items = obj
        .get("items")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut items = Vec::with_capacity(raw_items.len());
    for (idx, raw) in raw_items.into_iter().enumerate() {
        let Some(item_obj) = raw.as_object() else {
            continue;
        };
        let label = item_obj
            .get("label")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("object")
            .to_owned();
        let caption = item_obj
            .get("caption")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned();
        let text_val = item_obj
            .get("text")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("")
            .to_owned();
        let coords = item_obj
            .get("bbox")
            .and_then(serde_json::Value::as_array)
            .filter(|a| a.len() == 4)
            .and_then(|a| {
                Some([
                    a[0].as_f64()?,
                    a[1].as_f64()?,
                    a[2].as_f64()?,
                    a[3].as_f64()?,
                ])
            })
            .unwrap_or([0.0, 0.0, 1.0, 1.0]);
        let is_abs = declared_abs || coords.iter().any(|c| *c < 0.0 || *c > 1.0);
        let mut bbox = if is_abs {
            [
                (coords[0] / h + 0.5).clamp(0.0, 1.0),
                (coords[1] / w + 0.5).clamp(0.0, 1.0),
                (coords[2] / h + 0.5).clamp(0.0, 1.0),
                (coords[3] / w + 0.5).clamp(0.0, 1.0),
            ]
        } else {
            [
                coords[0].clamp(0.0, 1.0),
                coords[1].clamp(0.0, 1.0),
                coords[2].clamp(0.0, 1.0),
                coords[3].clamp(0.0, 1.0),
            ]
        };
        if bbox[0] > bbox[2] {
            bbox.swap(0, 2);
        }
        if bbox[1] > bbox[3] {
            bbox.swap(1, 3);
        }
        items.push(MossLayoutItem {
            id: format!("box_{}", idx + 1),
            label,
            caption,
            text: text_val,
            bbox,
        });
    }
    Some(MossLayout {
        canvas,
        meta,
        palette,
        summary,
        items,
        ..Default::default()
    })
}

/// `/mossed/build` 不应用覆盖提示词 / 触发词 / 随机池：预览侧按节点语义补上覆盖与触发词合并。
pub fn apply_preview_overrides(
    assembled: &str,
    override_prompt: &str,
    trigger_input: &str,
) -> String {
    let mut text = {
        let override_text = override_prompt.trim();
        if override_text.is_empty() {
            assembled.trim().to_owned()
        } else {
            override_text.to_owned()
        }
    };
    let trig = trigger_input.trim();
    if !trig.is_empty() && !text.is_empty() {
        if text.starts_with('{') && text.ends_with('}') {
            if let Ok(mut obj) = serde_json::from_str::<serde_json::Value>(&text) {
                if obj.is_object() {
                    let cap = obj
                        .get("summary")
                        .and_then(|s| s.get("caption"))
                        .and_then(|c| c.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_owned();
                    let merged = if cap.is_empty() {
                        trig.to_owned()
                    } else {
                        format!("{trig}, {cap}")
                    };
                    if let Some(summary) = obj.get_mut("summary").and_then(|s| s.as_object_mut()) {
                        summary.insert("caption".to_owned(), serde_json::Value::String(merged));
                        text = serde_json::to_string(&obj).unwrap_or(text);
                    } else {
                        text = format!("{trig}, {text}");
                    }
                }
            } else {
                text = format!("{trig}, {text}");
            }
        } else {
            text = format!("{trig}, {text}");
        }
    }
    text
}

fn default_bbox() -> [f64; 4] {
    [0.0, 0.0, 1.0, 1.0]
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossFacet {
    #[serde(default, alias = "id")]
    pub key: String,
    #[serde(default)]
    pub zh: String,
    #[serde(default)]
    pub count: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossMotif {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub zh: String,
    #[serde(default)]
    pub thumb: String,
    #[serde(default)]
    pub v: i64,
    #[serde(default)]
    pub words: i64,
    #[serde(default)]
    pub paras: i64,
    #[serde(default)]
    pub aspect: String,
    #[serde(default)]
    pub ratio: String,
    #[serde(default)]
    pub branch: String,
    #[serde(default)]
    pub shot: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub genre: String,
    #[serde(default)]
    pub series: String,
    #[serde(default, rename = "ref")]
    pub reference: String,
    #[serde(default)]
    pub reactions: i64,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub recommend_char: String,
    #[serde(default)]
    pub seasons: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossCostumeTemplate {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub zh: String,
    #[serde(default)]
    pub desc: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossManifest {
    #[serde(default)]
    pub tags: Vec<MossFacet>,
    #[serde(default)]
    pub genres: Vec<MossFacet>,
    #[serde(default)]
    pub series: Vec<MossFacet>,
    #[serde(default)]
    pub shots: Vec<MossFacet>,
    #[serde(default)]
    pub seasons: Vec<MossFacet>,
    #[serde(default)]
    pub costume_templates: Vec<MossCostumeTemplate>,
    #[serde(default)]
    pub motifs: Vec<MossMotif>,
    #[serde(default)]
    pub aspects: Vec<String>,
    #[serde(default)]
    pub art_styles: Vec<String>,
    #[serde(default)]
    pub auto: String,
    #[serde(default)]
    pub keep: String,
    #[serde(default)]
    pub anima: bool,
}

impl MossManifest {
    pub fn motif(&self, id: &str) -> Option<&MossMotif> {
        self.motifs.iter().find(|m| m.id == id)
    }

    pub fn costume_zh(&self, id: &str) -> String {
        self.costume_templates
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.zh.clone())
            .unwrap_or_else(|| id.to_owned())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossCharacter {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub zh: String,
    #[serde(default)]
    pub work: String,
    #[serde(default)]
    pub work_en: String,
    #[serde(default)]
    pub work_zh: String,
    #[serde(default)]
    pub thumb: String,
    #[serde(default)]
    pub accent: String,
    #[serde(default)]
    pub pop: i64,
    #[serde(default)]
    pub local: bool,
    #[serde(default)]
    pub n_outfits: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossWork {
    #[serde(default)]
    pub en: String,
    #[serde(default)]
    pub zh: String,
    #[serde(default)]
    pub count: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossCharsResponse {
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub offset: i64,
    #[serde(default)]
    pub items: Vec<MossCharacter>,
    #[serde(default)]
    pub works: Vec<MossWork>,
    #[serde(default)]
    pub fav: Vec<String>,
    #[serde(default)]
    pub anima: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossOutfit {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub zh: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub tags_zh: Vec<String>,
    #[serde(default)]
    pub level: i64,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub season: String,
    #[serde(default)]
    pub cat: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossOutfitsResponse {
    #[serde(default)]
    pub character: Vec<MossOutfit>,
    #[serde(default)]
    pub library: Vec<MossOutfit>,
    #[serde(default)]
    pub categories: Vec<MossFacet>,
    #[serde(default)]
    pub seasons: Vec<MossFacet>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossPose {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub code: String,
    #[serde(default)]
    pub series: String,
    #[serde(default)]
    pub series_zh: String,
    #[serde(default)]
    pub cat: String,
    #[serde(default)]
    pub cat_zh: String,
    #[serde(default)]
    pub angle: String,
    #[serde(default)]
    pub angle_zh: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub name_zh: String,
    #[serde(default)]
    pub thumb: String,
    #[serde(default)]
    pub full: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossPoseFacets {
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub scoped_total: i64,
    #[serde(default)]
    pub credit: String,
    #[serde(default)]
    pub source_url: String,
    #[serde(default)]
    pub series: Vec<MossFacet>,
    #[serde(default)]
    pub angles: Vec<MossFacet>,
    #[serde(default)]
    pub cats: Vec<MossFacet>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossPosesResponse {
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub offset: i64,
    #[serde(default)]
    pub items: Vec<MossPose>,
    #[serde(default)]
    pub facets: MossPoseFacets,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossBuildResponse {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub log: Vec<String>,
    #[serde(default)]
    pub outfit_tags: Vec<String>,
    #[serde(default)]
    pub words: i64,
    #[serde(default)]
    pub paras: i64,
    #[serde(default)]
    pub pct: serde_json::Value,
    #[serde(default)]
    pub issues: Vec<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MossLayoutItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub caption: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default = "default_bbox")]
    pub bbox: [f64; 4],
}

impl Default for MossLayoutItem {
    fn default() -> Self {
        Self {
            id: String::new(),
            label: "object".to_owned(),
            caption: String::new(),
            text: String::new(),
            bbox: default_bbox(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossLayout {
    #[serde(default)]
    pub motif_id: String,
    #[serde(default)]
    pub motif_zh: String,
    #[serde(default)]
    pub char_key: String,
    #[serde(default)]
    pub aspect: String,
    #[serde(default)]
    pub canvas: String,
    #[serde(default)]
    pub meta: Vec<String>,
    #[serde(default)]
    pub palette: Vec<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub items: Vec<MossLayoutItem>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossLayoutResponse {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub layout: Option<MossLayout>,
    #[serde(default)]
    pub width: i64,
    #[serde(default)]
    pub height: i64,
    #[serde(default)]
    pub log: Vec<String>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossFavs {
    #[serde(default)]
    pub characters: Vec<String>,
    #[serde(default)]
    pub costumes: Vec<String>,
    #[serde(default)]
    pub motifs: Vec<String>,
    #[serde(default)]
    pub works: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossPickResponse {
    #[serde(default)]
    pub motif: Vec<String>,
    #[serde(default)]
    pub count: i64,
    #[serde(default)]
    pub last: serde_json::Value,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossLocksResponse {
    #[serde(default)]
    pub locks: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MossMotifAspectResponse {
    #[serde(default)]
    pub aspects: BTreeMap<String, String>,
    #[serde(default)]
    pub count: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editorial_defaults_and_normalize() {
        let mut params = MossEditorialParams::default();
        assert!(!params.enabled);
        assert_eq!(params.character, "miku");
        assert_eq!(params.motif, MOSS_EDITORIAL_DEFAULT_MOTIF);
        assert_eq!(params.costume, MOSS_EDITORIAL_AUTO_COSTUME);
        assert_eq!(params.output_mode, "中文自然语言");
        assert_eq!(params.pose_mode, "精准深度");
        assert_eq!(params.pose_strength, 0.85);
        assert_eq!(params.pose_end_percent, 0.65);
        assert!(!params.uses_pose_control());

        params.character = "  ".to_owned();
        params.costume = String::new();
        params.output_mode = "bad".to_owned();
        params.pose_mode = "bad".to_owned();
        params.pose_strength = 99.0;
        params.pose_end_percent = -1.0;
        params.pose_id = "pose1".to_owned();
        params.normalize();
        assert_eq!(params.character, "miku");
        assert_eq!(params.costume, MOSS_EDITORIAL_AUTO_COSTUME);
        assert_eq!(params.output_mode, "中文自然语言");
        assert_eq!(params.pose_mode, "精准深度");
        assert_eq!(params.pose_strength, 2.0);
        assert_eq!(params.pose_end_percent, 0.0);
        assert!(params.uses_pose_control());
        params.pose_mode = "仅转画框".to_owned();
        assert!(!params.uses_pose_control());
    }

    #[test]
    fn editorial_serializes_camel_case_and_migrates_missing_fields() {
        let params = MossEditorialParams {
            enabled: true,
            pose_id: "full_sexy_P001_front".to_owned(),
            pose_strength: 1.25,
            ..Default::default()
        };
        let value = serde_json::to_value(&params).unwrap();
        assert_eq!(value["poseId"], "full_sexy_P001_front");
        assert_eq!(value["poseStrength"], 1.25);
        assert_eq!(value["outputMode"], "中文自然语言");
        assert_eq!(value["loraOutfitTriggers"], false);
        let parsed: MossEditorialParams =
            serde_json::from_value(serde_json::json!({"enabled": true})).unwrap();
        assert_eq!(parsed.character, "miku");
        assert_eq!(parsed.pose_mode, "精准深度");
        assert_eq!(parsed.pose_strength, 0.85);
    }

    #[test]
    fn validate_against_manifest_resets_unknown_ids() {
        let manifest = MossManifest {
            motifs: vec![MossMotif {
                id: "moss_first".to_owned(),
                ..Default::default()
            }],
            costume_templates: vec![MossCostumeTemplate {
                id: "tailored_suit".to_owned(),
                ..Default::default()
            }],
            art_styles: vec![
                "跟随母题（默认）".to_owned(),
                "真人 Cosplay · 写实摄影".to_owned(),
            ],
            ..Default::default()
        };
        let mut params = MossEditorialParams {
            motif: "gone".to_owned(),
            costume: "gone".to_owned(),
            art_style: "gone".to_owned(),
            ..Default::default()
        };
        assert!(params.validate_against_manifest(&manifest));
        assert_eq!(params.motif, "moss_first");
        assert_eq!(params.costume, MOSS_EDITORIAL_AUTO_COSTUME);
        assert_eq!(params.art_style, "跟随母题（默认）");
        params.costume = "tailored_suit".to_owned();
        params.motif = "moss_first".to_owned();
        params.art_style = "真人 Cosplay · 写实摄影".to_owned();
        assert!(!params.validate_against_manifest(&manifest));
    }

    #[test]
    fn layout_context_key_and_json_include_context() {
        let params = MossEditorialParams {
            motif: "m1".to_owned(),
            character: "c1".to_owned(),
            costume: "tailored_suit".to_owned(),
            item: "lib:x".to_owned(),
            lora_outfit_triggers: true,
            pose_id: "p1".to_owned(),
            pose_mode: "宽松深度".to_owned(),
            art_style: "90年代复古动画".to_owned(),
            ..Default::default()
        };
        let key = layout_context_key(&params, "3:4");
        assert_eq!(
            key,
            "m1|c1|3:4|tailored_suit|lib:x|1|p1|宽松深度|90年代复古动画"
        );
        let layout = MossLayout {
            motif_id: "m1".to_owned(),
            items: vec![MossLayoutItem {
                id: "char_main".to_owned(),
                label: "character".to_owned(),
                caption: "cap".to_owned(),
                bbox: [0.1, 0.2, 0.9, 0.8],
                ..Default::default()
            }],
            ..Default::default()
        };
        let data = layout_data_json(&layout, &params, "3:4");
        let parsed: serde_json::Value = serde_json::from_str(&data).unwrap();
        assert_eq!(parsed["_ctx_key"], key);
        assert_eq!(parsed["_ctx"]["motif"], "m1");
        assert_eq!(parsed["_ctx"]["char"], "c1");
        assert_eq!(parsed["_ctx"]["lora"], true);
        assert_eq!(
            parsed["items"][0]["bbox"],
            serde_json::json!([0.1, 0.2, 0.9, 0.8])
        );
    }

    #[test]
    fn preview_overrides_merge_trigger_into_json_caption_and_plain_text() {
        let json_text = r#"{"summary":{"caption":"画面描述"},"items":[]}"#;
        let merged = apply_preview_overrides(json_text, "", "triggerA, triggerB");
        let parsed: serde_json::Value = serde_json::from_str(&merged).unwrap();
        assert_eq!(parsed["summary"]["caption"], "triggerA, triggerB, 画面描述");
        let overridden = apply_preview_overrides(json_text, "  my prompt  ", "");
        assert_eq!(overridden, "my prompt");
        let plain = apply_preview_overrides("中文自然语言描述", "", "trig");
        assert_eq!(plain, "trig, 中文自然语言描述");
        let empty_caption =
            apply_preview_overrides(r#"{"summary":{"caption":""},"items":[]}"#, "", "trig");
        let parsed: serde_json::Value = serde_json::from_str(&empty_caption).unwrap();
        assert_eq!(parsed["summary"]["caption"], "trig");
    }

    #[test]
    fn depth_lora_detection_and_aspect_mapping() {
        use crate::workflow::LoraSelection;
        let loras = vec![LoraSelection::new(
            "MOSSLora/Style/moss_image_color_depth_control.safetensors",
            1.0,
        )];
        assert!(MossEditorialParams::has_depth_lora(&loras));
        let mut disabled = loras.clone();
        disabled[0].active = false;
        assert!(!MossEditorialParams::has_depth_lora(&disabled));
        let base = BaseGenerationParams {
            resolution: Some(ResolutionParams::new("21:9 (Ultrawide)", 1.0, 16)),
            ..Default::default()
        };
        assert_eq!(moss_aspect_for_base(&base), "16:9");
        let base = BaseGenerationParams {
            resolution: Some(ResolutionParams::new("3:4 (Portrait Standard)", 1.33, 16)),
            ..Default::default()
        };
        assert_eq!(moss_aspect_for_base(&base), "3:4");
    }

    #[test]
    fn outfits_categories_accept_id_alias_and_layout_keeps_text() {
        let outfits: MossOutfitsResponse = serde_json::from_value(serde_json::json!({
            "character": [{"id": "default", "zh": "原作", "tags": ["necktie"], "tags_zh": ["领带"]}],
            "library": [{"id": "ol_knit", "zh": "针织", "cat": "casual", "season": "winter", "tags_zh": ["白色毛衣"]}],
            "categories": [{"id": "casual", "zh": "日常"}],
            "seasons": [{"id": "winter", "zh": "冬"}]
        }))
        .unwrap();
        assert_eq!(outfits.categories[0].key, "casual");
        assert_eq!(outfits.categories[0].zh, "日常");
        assert_eq!(outfits.seasons[0].key, "winter");
        assert_eq!(outfits.library[0].tags_zh, vec!["白色毛衣"]);

        let layout: MossLayout = serde_json::from_value(serde_json::json!({
            "summary": "全局",
            "items": [{"id": "t1", "label": "text", "caption": "标题描述", "text": "自定义标题", "bbox": [0.05, 0.15, 0.17, 0.85]}]
        }))
        .unwrap();
        assert_eq!(layout.items[0].text, "自定义标题");
        let value = serde_json::to_value(&layout).unwrap();
        assert_eq!(value["items"][0]["text"], "自定义标题");
        let params = MossEditorialParams::default();
        let data = layout_data_json(&layout, &params, "3:4");
        assert!(data.contains("\"text\":\"自定义标题\""));
    }

    #[test]
    fn parse_live_shaped_api_payloads() {
        let manifest: MossManifest = serde_json::from_value(serde_json::json!({
            "motifs": [{"id": "m1", "zh": "场景", "aspect": "portrait", "ratio": "2:3", "tags": ["night"]}],
            "costume_templates": [{"id": "tailored_suit", "zh": "利落西装式"}],
            "aspects": ["9:16", "3:4"],
            "art_styles": ["跟随母题（默认）"],
            "auto": "自动（跟随母题）",
            "keep": "保持母题原样",
            "anima": true
        }))
        .unwrap();
        assert_eq!(manifest.motifs[0].zh, "场景");
        assert!(manifest.anima);
        let chars: MossCharsResponse = serde_json::from_value(serde_json::json!({
            "total": 2535, "offset": 0,
            "items": [{"id": "miku", "zh": "初音未来", "work": "Vocaloid", "thumb": "thumbs/miku.webp", "n_outfits": 2}],
            "works": [{"en": "Vocaloid", "zh": "VOCALOID", "count": 12}],
            "fav": ["miku"], "anima": true
        }))
        .unwrap();
        assert_eq!(chars.items[0].n_outfits, 2);
        let poses: MossPosesResponse = serde_json::from_value(serde_json::json!({
            "total": 1439, "offset": 0,
            "items": [{"id": "p1", "code": "P001", "name_zh": "站姿"}],
            "facets": {"total": 1439, "series": [{"key": "s", "zh": "系列", "count": 2}], "angles": [], "cats": []}
        }))
        .unwrap();
        assert_eq!(poses.items[0].name_zh, "站姿");
        assert_eq!(poses.facets.series[0].count, 2);
        let layout: MossLayoutResponse = serde_json::from_value(serde_json::json!({
            "ok": true, "width": 768, "height": 1360,
            "layout": {"motif_id": "m1", "items": [{"id": "a", "label": "character", "caption": "c", "bbox": [0.1, 0.2, 0.9, 0.8]}]},
            "log": ["x"]
        }))
        .unwrap();
        assert_eq!(layout.layout.unwrap().items[0].bbox, [0.1, 0.2, 0.9, 0.8]);
    }

    #[test]
    fn compile_and_parse_layout_json_abs_centralized_yxyx() {
        let layout = MossLayout {
            summary: "公园草坪野餐".to_owned(),
            canvas: "single".to_owned(),
            meta: vec!["日常".to_owned()],
            palette: vec!["#F8D48E".to_owned()],
            items: vec![
                MossLayoutItem {
                    id: "bg".to_owned(),
                    label: "object".to_owned(),
                    caption: "背景草地".to_owned(),
                    text: String::new(),
                    bbox: [0.0, 0.0, 1.0, 1.0],
                },
                MossLayoutItem {
                    id: "t1".to_owned(),
                    label: "text".to_owned(),
                    caption: "标题".to_owned(),
                    text: "HELLO".to_owned(),
                    bbox: [0.25, 0.25, 0.75, 0.75],
                },
            ],
            ..Default::default()
        };
        let compiled = compile_layout_json(&layout, 880, 1184);
        let v: serde_json::Value = serde_json::from_str(&compiled).unwrap();
        assert_eq!(v["bbox_coord_space"], "abs_centralized");
        assert_eq!(v["bbox_format"], "yxyx");
        assert_eq!(v["summary"]["caption"], "公园草坪野餐");
        assert_eq!(
            v["items"][0]["bbox"],
            serde_json::json!([-592, -440, 592, 440])
        );
        assert_eq!(v["items"][1]["text"], "HELLO");
        assert_eq!(
            v["items"][1]["bbox"],
            serde_json::json!([-296, -220, 296, 220])
        );

        let parsed = parse_layout_json(&compiled, 880, 1184).unwrap();
        assert_eq!(parsed.summary, "公园草坪野餐");
        assert_eq!(parsed.meta, vec!["日常"]);
        assert_eq!(parsed.items.len(), 2);
        assert_eq!(parsed.items[0].bbox, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(parsed.items[1].text, "HELLO");
        assert!((parsed.items[1].bbox[0] - 0.25).abs() < 0.002);
        assert!((parsed.items[1].bbox[3] - 0.75).abs() < 0.002);
    }

    #[test]
    fn parse_layout_json_accepts_normalized_and_rejects_plain_text() {
        assert!(parse_layout_json("一个女孩在草地上", 880, 1184).is_none());
        let parsed = parse_layout_json(
            r#"{"summary":"测试","items":[{"label":"character","caption":"女孩","bbox":[0.1,0.2,0.9,0.8]}]}"#,
            880,
            1184,
        )
        .unwrap();
        assert_eq!(parsed.items[0].bbox, [0.1, 0.2, 0.9, 0.8]);
        assert_eq!(parsed.items[0].label, "character");
    }

    #[test]
    fn compile_layout_plain_text_preserves_summary_positions_and_text() {
        let layout = MossLayout {
            summary: "日系清透插画".to_owned(),
            items: vec![
                MossLayoutItem {
                    id: "bg".to_owned(),
                    label: "object".to_owned(),
                    caption: "夏日海边与白云".to_owned(),
                    text: String::new(),
                    bbox: [0.0, 0.0, 1.0, 1.0],
                },
                MossLayoutItem {
                    id: "c1".to_owned(),
                    label: "character".to_owned(),
                    caption: "银发少女微笑".to_owned(),
                    text: String::new(),
                    bbox: [0.1, 0.2, 0.9, 0.8],
                },
                MossLayoutItem {
                    id: "t1".to_owned(),
                    label: "text".to_owned(),
                    caption: "手写体，纯白，黑色粗描边".to_owned(),
                    text: "你好，世界".to_owned(),
                    bbox: [0.74, 0.06, 0.85, 0.28],
                },
            ],
            ..Default::default()
        };
        let plain = compile_layout_plain_text(&layout);
        assert!(plain.contains("日系清透插画"));
        assert!(plain.contains("夏日海边与白云"));
        assert!(plain.contains("画面中央：银发少女微笑"));
        assert!(plain.contains("在左下角渲染文字「你好，世界」，样式为手写体，纯白，黑色粗描边"));
        assert!(!plain.contains("bbox_coord_space"));
    }
}
