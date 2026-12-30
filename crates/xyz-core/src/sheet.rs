//! 三视图（角色三视图 / character sheet）领域模型（S2.8，对齐 `lib/characterSheet.ts` + `types.ts` 的 `SheetParams`）。
//!
//! 本模块不新增工作流拓扑：Anima 走 `build_anima_prompt`，SDXL 走 `build_default_prompt`/`build_highres_prompt`。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::anima::{AnimaGenerationParams, AnimaStageToggles};
use crate::workflow::{
    build_anima_prompt, build_default_prompt, build_highres_prompt, AnimaCaps,
    BaseGenerationParams, ComfyPrompt, DrawTextParams, HighresParams, Img2ImgParams, LoraSelection,
};

pub const SHEET_LORA_FOLDER: &str = "AnimaLora/三视图";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetLoraSpec {
    pub relative_path: &'static str,
    pub base_model: &'static str,
    pub default_weight: f64,
    pub weight_hint: &'static str,
    pub trigger: &'static [&'static str],
    pub views: &'static [&'static str],
    pub body: &'static [&'static str],
    pub background: &'static [&'static str],
}

pub fn sheet_lora_spec(mode: &str) -> SheetLoraSpec {
    if mode == "sdxl" {
        SheetLoraSpec {
            relative_path: "AnimaLora/三视图/TRcharactersheet-10.safetensors",
            base_model: "Illustrious",
            default_weight: 0.9,
            weight_hint: "推荐 0.8–1.0",
            trigger: &["reference sheet", "character sheet"],
            views: &["multiple views", "front view", "side view", "back view"],
            body: &["full body", "standing"],
            background: &["simple background", "white background"],
        }
    } else {
        SheetLoraSpec {
            relative_path: "AnimaLora/三视图/Character Sheet for Anima.safetensors",
            base_model: "Anima",
            default_weight: 0.7,
            weight_hint: "推荐 0.6–0.8",
            trigger: &["reference sheet", "turnaround"],
            views: &["multiple views", "front view", "side view", "back view"],
            body: &["full body", "standing"],
            background: &["simple background", "white background"],
        }
    }
}

pub const SHEET_DEFAULT_NEGATIVE_ANIMA: &str = "old, early, (lowres, worst quality, low quality), (score_1, score_2, score_3), blurry, text, signature, logo, watermark";
pub const SHEET_DEFAULT_NEGATIVE_SDXL: &str =
    "bad quality, worst quality, worst detail, sketch, censor, text, signature, watermark";
pub const SHEET_DEFAULT_STYLE_ANIMA: &str =
    "(masterpiece, best quality, highres, absurdres, newest), anime coloring";
pub const SHEET_DEFAULT_STYLE_SDXL: &str = "masterpiece, best quality";

pub fn sheet_default_negative(mode: &str) -> &'static str {
    if mode == "sdxl" {
        SHEET_DEFAULT_NEGATIVE_SDXL
    } else {
        SHEET_DEFAULT_NEGATIVE_ANIMA
    }
}

pub fn sheet_default_style(mode: &str) -> &'static str {
    if mode == "sdxl" {
        SHEET_DEFAULT_STYLE_SDXL
    } else {
        SHEET_DEFAULT_STYLE_ANIMA
    }
}

/// 三视图专用 Anima 阶段档：基础采样 + CFGZeroStar（关掉两级放大与全部 detailer）。
pub fn sheet_anima_stages() -> AnimaStageToggles {
    AnimaStageToggles {
        img2img: false,
        cfg_zero_star: true,
        refine_pass: false,
        hires_fix_pre: false,
        segs_detailer: false,
        hand_detailer: false,
        nsfw_detailer: false,
        face_detailer: false,
        eyes_detailer: false,
        hires_fix_post: false,
        wildcard_node: false,
        save_image: true,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetLoraRef {
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetLoraWeight {
    #[serde(default = "default_anima_weight")]
    pub anima: f64,
    #[serde(default = "default_sdxl_weight")]
    pub sdxl: f64,
}

fn default_anima_weight() -> f64 {
    0.7
}

fn default_sdxl_weight() -> f64 {
    0.9
}

impl Default for SheetLoraWeight {
    fn default() -> Self {
        Self {
            anima: default_anima_weight(),
            sdxl: default_sdxl_weight(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetLoraConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub weight: SheetLoraWeight,
    #[serde(default = "default_true")]
    pub include_trigger: bool,
    #[serde(default = "default_true")]
    pub include_background: bool,
    #[serde(default, rename = "override")]
    pub override_map: BTreeMap<String, String>,
}

fn default_true() -> bool {
    true
}

impl Default for SheetLoraConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            weight: SheetLoraWeight::default(),
            include_trigger: true,
            include_background: true,
            override_map: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetReference {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub image_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetParams {
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default = "default_subject")]
    pub subject: String,
    #[serde(default)]
    pub character_prompt: String,
    #[serde(default)]
    pub style: BTreeMap<String, String>,
    #[serde(default)]
    pub reference: SheetReference,
    #[serde(default)]
    pub lora: SheetLoraConfig,
    #[serde(default)]
    pub anima: AnimaGenerationParams,
    #[serde(default)]
    pub sdxl: HighresParams,
}

fn default_mode() -> String {
    "anima".to_owned()
}

fn default_subject() -> String {
    "1girl".to_owned()
}

impl Default for SheetParams {
    fn default() -> Self {
        default_sheet_params(
            &AnimaGenerationParams::default(),
            &BaseGenerationParams::default(),
            &HighresParams::default(),
        )
    }
}

/// 对齐 `makeSheetParams`：Anima 与 SDXL 两套参数各自独立，默认 1344×1024、三视图前缀、修复全关。
pub fn default_sheet_params(
    anima: &AnimaGenerationParams,
    sdxl_base: &BaseGenerationParams,
    sdxl_fix: &HighresParams,
) -> SheetParams {
    let mut style = BTreeMap::new();
    style.insert("anima".to_owned(), SHEET_DEFAULT_STYLE_ANIMA.to_owned());
    style.insert("sdxl".to_owned(), SHEET_DEFAULT_STYLE_SDXL.to_owned());

    let mut anima_params = anima.clone();
    anima_params.base.checkpoint.clear();
    anima_params.base.positive_prompt.clear();
    anima_params.base.negative_prompt = SHEET_DEFAULT_NEGATIVE_ANIMA.to_owned();
    anima_params.base.width = 1344;
    anima_params.base.height = 1024;
    anima_params.base.batch_size = 1;
    anima_params.base.filename_prefix = "三视图/%date:yyyy-MM-dd%/ComfyUI".to_owned();
    anima_params.base.loras.clear();
    anima_params.base.draw_text = None;
    anima_params.base.img2img = None;
    anima_params.stages = sheet_anima_stages();
    anima_params.img2img.image_name.clear();

    let mut sdxl = sdxl_fix.clone();
    sdxl.base.checkpoint = sdxl_base.checkpoint.clone();
    sdxl.base.positive_prompt.clear();
    sdxl.base.negative_prompt = SHEET_DEFAULT_NEGATIVE_SDXL.to_owned();
    sdxl.base.width = 1344;
    sdxl.base.height = 1024;
    sdxl.base.batch_size = 1;
    sdxl.base.seed = sdxl_base.seed;
    sdxl.base.randomize_seed = sdxl_base.randomize_seed;
    sdxl.base.steps = sdxl_base.steps;
    sdxl.base.cfg = sdxl_base.cfg;
    sdxl.base.sampler_name = sdxl_base.sampler_name.clone();
    sdxl.base.scheduler = sdxl_base.scheduler.clone();
    sdxl.base.denoise = sdxl_base.denoise;
    sdxl.base.filename_prefix = "三视图/%date:yyyy-MM-dd%/ComfyUI".to_owned();
    sdxl.base.loras.clear();
    sdxl.base.draw_text = None;
    sdxl.base.img2img = Some(Img2ImgParams::default());
    sdxl.enable_upscale = false;
    sdxl.enable_segs_detailer = false;
    sdxl.enable_hand_detailer = false;
    sdxl.enable_face_detailer = false;
    sdxl.enable_eyes_detailer = false;
    sdxl.enable_nsfw_detailer = false;

    SheetParams {
        mode: default_mode(),
        subject: default_subject(),
        character_prompt: String::new(),
        style,
        reference: SheetReference::default(),
        lora: SheetLoraConfig::default(),
        anima: anima_params,
        sdxl,
    }
}

/* ------------------------------------------------------------------ *
 * 提示词拼装
 * ------------------------------------------------------------------ */

pub fn split_prompt_tags(text: &str) -> Vec<String> {
    text.split([',', '，', '\n'])
        .map(|tag| tag.trim())
        .filter(|tag| !tag.is_empty())
        .map(str::to_owned)
        .collect()
}

pub fn dedupe_key(tag: &str) -> String {
    let lowered = tag.to_lowercase().replace('_', " ");
    lowered.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn is_weighted_tag(tag: &str) -> bool {
    let bytes = tag.as_bytes();
    if bytes.len() < 4 {
        return false;
    }
    let open = bytes[0];
    let close = bytes[bytes.len() - 1];
    let matched = (open == b'(' && close == b')') || (open == b'[' && close == b']');
    if !matched {
        return false;
    }
    let inner = &tag[1..tag.len() - 1];
    let Some((_, weight)) = inner.rsplit_once(':') else {
        return false;
    };
    let weight = weight.trim();
    let weight = weight.strip_prefix('-').unwrap_or(weight);
    if weight.is_empty() {
        return false;
    }
    let mut parts = weight.split('.');
    let int_part = parts.next().unwrap_or("");
    let frac_part = parts.next();
    if parts.next().is_some() {
        return false;
    }
    if int_part.is_empty() && frac_part.is_none() {
        return false;
    }
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    digits(int_part)
        && frac_part.is_none_or(digits)
        && !(int_part.is_empty() && frac_part == Some(""))
}

pub struct SheetPromptInput {
    pub mode: String,
    pub subject: String,
    pub character: String,
    pub style: String,
    pub include_trigger: bool,
    pub include_background: bool,
}

pub fn sheet_prompt_input(sheet: &SheetParams) -> SheetPromptInput {
    let lora = &sheet.lora;
    SheetPromptInput {
        mode: sheet.mode.clone(),
        subject: sheet.subject.clone(),
        character: sheet.character_prompt.clone(),
        style: sheet.style.get(&sheet.mode).cloned().unwrap_or_default(),
        include_trigger: lora.enabled && lora.include_trigger,
        include_background: lora.include_background,
    }
}

/// 拼装最终正向提示词：主体 → 触发词(可关) → 视角词 → 体型词 → 背景词(可关) → 角色描述 → 画风。
pub fn compose_sheet_prompt(input: &SheetPromptInput) -> String {
    let spec = sheet_lora_spec(&input.mode);
    let mut fixed: Vec<String> = Vec::new();
    if !input.subject.trim().is_empty() {
        fixed.push(input.subject.trim().to_owned());
    }
    if input.include_trigger {
        fixed.extend(spec.trigger.iter().map(|s| (*s).to_owned()));
    }
    fixed.extend(spec.views.iter().map(|s| (*s).to_owned()));
    fixed.extend(spec.body.iter().map(|s| (*s).to_owned()));
    if input.include_background {
        fixed.extend(spec.background.iter().map(|s| (*s).to_owned()));
    }

    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    let mut push = |raw: &str| {
        let tag = raw.trim();
        if tag.is_empty() {
            return;
        }
        if is_weighted_tag(tag) {
            out.push(tag.to_owned());
            return;
        }
        let key = dedupe_key(tag);
        if key.is_empty() || seen.contains(&key) {
            return;
        }
        seen.push(key);
        out.push(tag.to_owned());
    };
    for tag in &fixed {
        push(tag);
    }
    for tag in split_prompt_tags(&input.character) {
        push(&tag);
    }
    for tag in split_prompt_tags(&input.style) {
        push(&tag);
    }
    out.join(", ")
}

pub fn compose_sheet_prompt_from_params(sheet: &SheetParams) -> String {
    compose_sheet_prompt(&sheet_prompt_input(sheet))
}

/* ------------------------------------------------------------------ *
 * LoRA 定位与注入
 * ------------------------------------------------------------------ */

pub fn normalize_lora_key(name: &str) -> String {
    let trimmed = name.trim().replace('/', "\\");
    let lowered = trimmed.to_lowercase();
    for ext in [".safetensors", ".pt", ".ckpt", ".bin"] {
        if let Some(stripped) = lowered.strip_suffix(ext) {
            return stripped.to_owned();
        }
    }
    lowered
}

pub fn upsert_sheet_lora(loras: &[LoraSelection], selection: LoraSelection) -> Vec<LoraSelection> {
    let key = normalize_lora_key(&selection.name);
    let base = key.rsplit('\\').next().unwrap_or(&key).to_owned();
    let index = loras.iter().position(|lora| {
        let lora_key = normalize_lora_key(&lora.name);
        let lora_base = lora_key.rsplit('\\').next().unwrap_or(&lora_key);
        lora_key == key || lora_base == base
    });
    let mut patch = selection;
    patch.active = true;
    match index {
        None => {
            let mut next = Vec::with_capacity(loras.len() + 1);
            next.push(patch);
            next.extend(loras.iter().cloned());
            next
        }
        Some(index) => {
            let mut next = loras.to_vec();
            let existing = &mut next[index];
            existing.name = patch.name;
            if patch.display_name.is_some() {
                existing.display_name = patch.display_name;
            }
            existing.strength = patch.strength;
            existing.clip_strength = patch.clip_strength;
            existing.active = true;
            if patch.file_path.is_some() {
                existing.file_path = patch.file_path;
            }
            if patch.sha256.is_some() {
                existing.sha256 = patch.sha256;
            }
            if patch.preview_url.is_some() {
                existing.preview_url = patch.preview_url;
            }
            next
        }
    }
}

/// `/comfy/api/lm/loras/list` 返回的条目（只取三视图需要的字段）。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SheetLoraItem {
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub model_name: Option<String>,
    #[serde(default)]
    pub file_path: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub preview_url: Option<String>,
    #[serde(default)]
    pub base_model: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SheetLoraResolution {
    pub reference: SheetLoraRef,
    pub matched: bool,
}

pub fn resolve_sheet_lora(
    mode: &str,
    items: &[SheetLoraItem],
    override_name: Option<&str>,
) -> SheetLoraResolution {
    let spec = sheet_lora_spec(mode);
    let wanted = override_name
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(spec.relative_path);
    let wanted_key = normalize_lora_key(wanted);
    let wanted_base = wanted_key
        .rsplit('\\')
        .next()
        .unwrap_or(&wanted_key)
        .to_owned();

    let mut best: Option<(&SheetLoraItem, u8)> = None;
    for item in items {
        if item.file_name.is_empty() {
            continue;
        }
        let full_key = normalize_lora_key(&match &item.folder {
            Some(folder) if !folder.is_empty() => format!("{folder}/{}", item.file_name),
            _ => item.file_name.clone(),
        });
        let file_key = normalize_lora_key(&item.file_name);
        let mut rank: Option<u8> = None;
        if full_key == wanted_key {
            rank = Some(0);
        } else if file_key == wanted_base {
            rank = Some(1);
        } else if let Some(file_path) = &item.file_path {
            let path_key = normalize_lora_key(file_path);
            if path_key == wanted_key || path_key.ends_with(&format!("\\{wanted_key}")) {
                rank = Some(2);
            }
        }
        if let Some(rank) = rank {
            if best.is_none_or(|(_, best_rank)| rank < best_rank) {
                best = Some((item, rank));
            }
        }
    }

    match best {
        Some((item, _)) => {
            let name = match &item.folder {
                Some(folder) if !folder.is_empty() => format!("{folder}/{}", item.file_name),
                _ => item.file_name.clone(),
            };
            let display_name = item
                .model_name
                .clone()
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| item.file_name.clone());
            SheetLoraResolution {
                reference: SheetLoraRef {
                    name,
                    display_name: Some(display_name),
                    file_path: item.file_path.clone(),
                    sha256: item.sha256.clone(),
                    preview_url: item.preview_url.clone(),
                },
                matched: true,
            }
        }
        None => SheetLoraResolution {
            reference: SheetLoraRef {
                name: wanted.to_owned(),
                display_name: wanted.rsplit(['\\', '/']).next().map(str::to_owned),
                file_path: None,
                sha256: None,
                preview_url: None,
            },
            matched: false,
        },
    }
}

pub fn matches_lora_family(family: &str, item: &SheetLoraItem) -> bool {
    let text = format!(
        "{} {}",
        item.base_model.clone().unwrap_or_default(),
        item.file_name
    )
    .to_lowercase();
    if family == "anima" {
        text.contains("anima")
    } else {
        ["illustrious", "noob", "sdxl", "stable diffusion xl", "pony"]
            .iter()
            .any(|needle| text.contains(needle))
    }
}

pub fn sheet_lora_candidates(mode: &str, items: &[SheetLoraItem]) -> Vec<SheetLoraItem> {
    items
        .iter()
        .filter(|item| {
            matches_lora_family(mode, item)
                && (item.file_name.to_lowercase().contains("sheet")
                    || item.file_name.contains("三视图"))
        })
        .cloned()
        .collect()
}

fn with_sheet_lora(
    loras: &[LoraSelection],
    sheet: &SheetParams,
    reference: Option<&SheetLoraRef>,
) -> Vec<LoraSelection> {
    let Some(reference) = reference else {
        return loras.to_vec();
    };
    if !sheet.lora.enabled {
        return loras.to_vec();
    }
    let spec = sheet_lora_spec(&sheet.mode);
    let weight = if sheet.mode == "sdxl" {
        sheet.lora.weight.sdxl
    } else {
        sheet.lora.weight.anima
    };
    let weight = if weight.is_finite() {
        weight
    } else {
        spec.default_weight
    };
    let mut selection = LoraSelection::new(reference.name.clone(), weight);
    selection.display_name = reference.display_name.clone();
    selection.file_path = reference.file_path.clone();
    selection.sha256 = reference.sha256.clone();
    selection.preview_url = reference.preview_url.clone();
    upsert_sheet_lora(loras, selection)
}

/* ------------------------------------------------------------------ *
 * 组装成既有 builder 的入参
 * ------------------------------------------------------------------ */

pub fn sheet_has_reference(sheet: &SheetParams) -> bool {
    sheet.reference.enabled && !sheet.reference.image_name.is_empty()
}

pub fn to_sheet_anima_params(
    sheet: &SheetParams,
    lora_ref: Option<&SheetLoraRef>,
    draw_text: Option<DrawTextParams>,
) -> AnimaGenerationParams {
    let base = &sheet.anima;
    let has_reference = sheet_has_reference(sheet);
    let mut params = base.clone();
    params.base.checkpoint.clear();
    params.base.positive_prompt = compose_sheet_prompt_from_params(sheet);
    params.stages.img2img = has_reference;
    params.img2img.image_name = sheet.reference.image_name.clone();
    params.base.loras = with_sheet_lora(&base.base.loras, sheet, lora_ref);
    params.base.draw_text = draw_text;
    params.base.prompt_blocks = None;
    params.base.tipo = None;
    params
}

pub fn to_sheet_sdxl_params(
    sheet: &SheetParams,
    lora_ref: Option<&SheetLoraRef>,
    draw_text: Option<DrawTextParams>,
) -> HighresParams {
    let base = &sheet.sdxl;
    let has_reference = sheet_has_reference(sheet);
    let mut params = base.clone();
    params.base.positive_prompt = compose_sheet_prompt_from_params(sheet);
    let fit = base
        .base
        .img2img
        .as_ref()
        .map(|i| i.fit.clone())
        .unwrap_or_else(|| "stretch".to_owned());
    let upscale_method = base
        .base
        .img2img
        .as_ref()
        .map(|i| i.upscale_method.clone())
        .unwrap_or_else(|| "lanczos".to_owned());
    params.base.img2img = Some(Img2ImgParams {
        enabled: has_reference,
        image_name: sheet.reference.image_name.clone(),
        fit,
        upscale_method,
        keep_proportion: None,
        crop_position: None,
        mask_name: None,
    });
    params.base.loras = with_sheet_lora(&base.base.loras, sheet, lora_ref);
    params.base.draw_text = draw_text;
    params.base.prompt_blocks = None;
    params.base.tipo = None;
    params
}

pub fn sheet_sdxl_fix_enabled(params: &HighresParams) -> bool {
    params.enable_upscale
        || params.enable_segs_detailer
        || params.enable_hand_detailer
        || params.enable_face_detailer
        || params.enable_eyes_detailer
        || params.enable_nsfw_detailer
}

/// 生成入口：按模式分发到既有 builder，不新增工作流拓扑。
pub fn build_sheet_prompt(
    sheet: &SheetParams,
    lora_ref: Option<&SheetLoraRef>,
    draw_text: Option<DrawTextParams>,
    wildcards: &BTreeMap<String, Vec<String>>,
    caps: AnimaCaps,
) -> ComfyPrompt {
    if sheet.mode == "anima" {
        let params = to_sheet_anima_params(sheet, lora_ref, draw_text);
        return build_anima_prompt(&params, &BTreeMap::new(), caps);
    }
    let params = to_sheet_sdxl_params(sheet, lora_ref, draw_text);
    if sheet_sdxl_fix_enabled(&params) {
        build_highres_prompt(&params, wildcards)
    } else {
        build_default_prompt(&params.base, wildcards)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_sheet_params_match_make_sheet_params() {
        let sheet = SheetParams::default();
        assert_eq!(sheet.mode, "anima");
        assert_eq!(sheet.subject, "1girl");
        assert_eq!(sheet.character_prompt, "");
        assert_eq!(sheet.style["anima"], SHEET_DEFAULT_STYLE_ANIMA);
        assert_eq!(sheet.style["sdxl"], SHEET_DEFAULT_STYLE_SDXL);
        assert!(!sheet.reference.enabled);
        assert!(sheet.lora.enabled);
        assert_eq!(sheet.lora.weight.anima, 0.7);
        assert_eq!(sheet.lora.weight.sdxl, 0.9);
        assert!(sheet.lora.include_trigger);
        assert!(sheet.lora.include_background);
        assert!(sheet.lora.override_map.is_empty());
        assert_eq!(sheet.anima.base.checkpoint, "");
        assert_eq!(
            sheet.anima.base.negative_prompt,
            SHEET_DEFAULT_NEGATIVE_ANIMA
        );
        assert_eq!(sheet.anima.base.width, 1344);
        assert_eq!(sheet.anima.base.height, 1024);
        assert_eq!(sheet.anima.base.batch_size, 1);
        assert_eq!(
            sheet.anima.base.filename_prefix,
            "三视图/%date:yyyy-MM-dd%/ComfyUI"
        );
        assert!(sheet.anima.base.loras.is_empty());
        assert!(sheet.anima.base.draw_text.is_none());
        assert!(sheet.anima.base.img2img.is_none());
        assert!(sheet.anima.stages.cfg_zero_star);
        assert!(!sheet.anima.stages.hires_fix_pre);
        assert!(!sheet.anima.stages.hires_fix_post);
        assert!(!sheet.anima.stages.segs_detailer);
        assert!(sheet.anima.stages.save_image);
        assert_eq!(sheet.sdxl.base.width, 1344);
        assert_eq!(sheet.sdxl.base.height, 1024);
        assert_eq!(sheet.sdxl.base.negative_prompt, SHEET_DEFAULT_NEGATIVE_SDXL);
        assert_eq!(
            sheet.sdxl.base.filename_prefix,
            "三视图/%date:yyyy-MM-dd%/ComfyUI"
        );
        assert!(!sheet.sdxl.enable_upscale);
        assert!(!sheet.sdxl.enable_face_detailer);
        assert!(!sheet_sdxl_fix_enabled(&sheet.sdxl));
    }

    #[test]
    fn params_round_trip_json() {
        let sheet = SheetParams::default();
        let value = serde_json::to_value(&sheet).unwrap();
        assert_eq!(value["mode"], "anima");
        assert_eq!(value["subject"], "1girl");
        assert_eq!(value["characterPrompt"], "");
        assert_eq!(value["style"]["anima"], SHEET_DEFAULT_STYLE_ANIMA);
        assert_eq!(value["reference"]["enabled"], false);
        assert_eq!(value["lora"]["weight"]["anima"], 0.7);
        assert_eq!(value["lora"]["override"], serde_json::json!({}));
        assert_eq!(value["anima"]["width"], 1344);
        assert_eq!(value["sdxl"]["width"], 1344);
        let parsed: SheetParams = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, sheet);
    }

    #[test]
    fn compose_prompt_orders_and_dedupes() {
        let mut sheet = SheetParams {
            subject: "1girl".to_owned(),
            character_prompt: "silver hair, blue eyes, 1girl, (silver hair:1.2)".to_owned(),
            ..Default::default()
        };
        sheet.style.insert(
            "anima".to_owned(),
            "masterpiece, best quality, silver_hair".to_owned(),
        );
        let prompt = compose_sheet_prompt_from_params(&sheet);
        assert_eq!(
            prompt,
            "1girl, reference sheet, turnaround, multiple views, front view, side view, back view, full body, standing, simple background, white background, silver hair, blue eyes, (silver hair:1.2), masterpiece, best quality"
        );

        sheet.lora.include_trigger = false;
        sheet.lora.include_background = false;
        let prompt = compose_sheet_prompt_from_params(&sheet);
        assert!(!prompt.contains("turnaround"));
        assert!(!prompt.contains("white background"));
        assert!(prompt.contains("multiple views"));

        sheet.lora.enabled = false;
        let prompt = compose_sheet_prompt_from_params(&sheet);
        assert!(!prompt.contains("reference sheet"));
        assert!(prompt.contains("multiple views"));
    }

    #[test]
    fn weighted_tag_detection() {
        assert!(is_weighted_tag("(word:1.2)"));
        assert!(is_weighted_tag("[word:0.8]"));
        assert!(is_weighted_tag("(word:-1)"));
        assert!(!is_weighted_tag("(word)"));
        assert!(!is_weighted_tag("word:1.2"));
        assert!(!is_weighted_tag("(a:1.2.3)"));
        assert!(!is_weighted_tag("(a:)"));
        assert!(!is_weighted_tag("(a:b)"));
    }

    #[test]
    fn lora_resolution_prefers_exact_then_basename_then_path() {
        let items = vec![
            SheetLoraItem {
                file_name: "Character Sheet for Anima.safetensors".to_owned(),
                folder: Some("AnimaLora/三视图".to_owned()),
                model_name: Some("Character Sheet for Anima".to_owned()),
                file_path: Some("F:/ComfyUI/models/loras/AnimaLora/三视图/Character Sheet for Anima.safetensors".to_owned()),
                sha256: Some("abc".to_owned()),
                preview_url: None,
                base_model: Some("Anima".to_owned()),
            },
            SheetLoraItem {
                file_name: "TRcharactersheet-10.safetensors".to_owned(),
                folder: Some("AnimaLora/三视图".to_owned()),
                model_name: None,
                file_path: None,
                sha256: None,
                preview_url: None,
                base_model: Some("Illustrious".to_owned()),
            },
        ];
        let anima = resolve_sheet_lora("anima", &items, None);
        assert!(anima.matched);
        assert_eq!(
            anima.reference.name,
            "AnimaLora/三视图/Character Sheet for Anima.safetensors"
        );
        assert_eq!(
            anima.reference.display_name.as_deref(),
            Some("Character Sheet for Anima")
        );
        assert_eq!(anima.reference.sha256.as_deref(), Some("abc"));

        let sdxl = resolve_sheet_lora("sdxl", &items, None);
        assert!(sdxl.matched);
        assert_eq!(
            sdxl.reference.name,
            "AnimaLora/三视图/TRcharactersheet-10.safetensors"
        );
        assert_eq!(
            sdxl.reference.display_name.as_deref(),
            Some("TRcharactersheet-10.safetensors")
        );

        let fallback = resolve_sheet_lora("anima", &[], None);
        assert!(!fallback.matched);
        assert_eq!(
            fallback.reference.name,
            "AnimaLora/三视图/Character Sheet for Anima.safetensors"
        );
        assert_eq!(
            fallback.reference.display_name.as_deref(),
            Some("Character Sheet for Anima.safetensors")
        );

        let override_res =
            resolve_sheet_lora("anima", &items, Some("TRcharactersheet-10.safetensors"));
        assert!(override_res.matched);
        assert_eq!(
            override_res.reference.name,
            "AnimaLora/三视图/TRcharactersheet-10.safetensors"
        );
    }

    #[test]
    fn lora_candidates_filter_by_family_and_name() {
        let items = vec![
            SheetLoraItem {
                file_name: "Character Sheet for Anima.safetensors".to_owned(),
                base_model: Some("Anima".to_owned()),
                ..Default::default()
            },
            SheetLoraItem {
                file_name: "TRcharactersheet-10.safetensors".to_owned(),
                base_model: Some("Illustrious".to_owned()),
                ..Default::default()
            },
            SheetLoraItem {
                file_name: "style.safetensors".to_owned(),
                base_model: Some("Anima".to_owned()),
                ..Default::default()
            },
        ];
        let anima = sheet_lora_candidates("anima", &items);
        assert_eq!(anima.len(), 1);
        assert_eq!(anima[0].file_name, "Character Sheet for Anima.safetensors");
        let sdxl = sheet_lora_candidates("sdxl", &items);
        assert_eq!(sdxl.len(), 1);
        assert_eq!(sdxl[0].file_name, "TRcharactersheet-10.safetensors");
    }

    #[test]
    fn upsert_sheet_lora_replaces_same_name_or_basename() {
        let existing = vec![LoraSelection::new(
            "AnimaLora/三视图/Character Sheet for Anima.safetensors",
            0.5,
        )];
        let updated = upsert_sheet_lora(
            &existing,
            LoraSelection::new("Character Sheet for Anima.safetensors", 0.8),
        );
        assert_eq!(updated.len(), 1);
        assert_eq!(updated[0].strength, 0.8);
        assert_eq!(updated[0].clip_strength, 0.8);
        assert!(updated[0].active);

        let added = upsert_sheet_lora(&existing, LoraSelection::new("other.safetensors", 1.0));
        assert_eq!(added.len(), 2);
        assert_eq!(added[0].name, "other.safetensors");
        assert_eq!(added[1].name, existing[0].name);
    }

    #[test]
    fn to_sheet_params_injects_lora_and_reference() {
        let mut sheet = SheetParams {
            character_prompt: "silver hair".to_owned(),
            ..Default::default()
        };
        sheet.reference.enabled = true;
        sheet.reference.image_name = "ref.png".to_owned();
        let lora_ref = SheetLoraRef {
            name: "AnimaLora/三视图/Character Sheet for Anima.safetensors".to_owned(),
            display_name: Some("Character Sheet for Anima".to_owned()),
            ..Default::default()
        };
        let anima = to_sheet_anima_params(&sheet, Some(&lora_ref), None);
        assert!(anima.stages.img2img);
        assert_eq!(anima.img2img.image_name, "ref.png");
        assert_eq!(anima.base.loras.len(), 1);
        assert_eq!(anima.base.loras[0].strength, 0.7);
        assert!(anima
            .base
            .positive_prompt
            .starts_with("1girl, reference sheet, turnaround"));
        assert!(anima.base.positive_prompt.ends_with(
            "silver hair, (masterpiece, best quality, highres, absurdres, newest), anime coloring"
        ));

        sheet.mode = "sdxl".to_owned();
        let sdxl = to_sheet_sdxl_params(&sheet, Some(&lora_ref), None);
        let img2img = sdxl.base.img2img.clone().unwrap();
        assert!(img2img.enabled);
        assert_eq!(img2img.image_name, "ref.png");
        assert_eq!(img2img.fit, "stretch");
        assert_eq!(img2img.upscale_method, "lanczos");
        assert!(img2img.mask_name.is_none());
        assert_eq!(sdxl.base.loras.len(), 1);
        assert_eq!(sdxl.base.loras[0].strength, 0.9);

        sheet.lora.enabled = false;
        sheet.mode = "anima".to_owned();
        let anima = to_sheet_anima_params(&sheet, Some(&lora_ref), None);
        assert!(anima.base.loras.is_empty());
        assert!(!anima.base.positive_prompt.contains("reference sheet"));
    }

    #[test]
    fn build_sheet_prompt_dispatches_by_mode_and_fix_toggle() {
        let mut sheet = SheetParams::default();
        sheet.anima.model_stack.unet_name = "anima-turbo.safetensors".to_owned();
        sheet.anima.model_stack.clip_name = "qwen.safetensors".to_owned();
        sheet.anima.model_stack.vae_name = "qwen_vae.safetensors".to_owned();
        let prompt = build_sheet_prompt(&sheet, None, None, &BTreeMap::new(), AnimaCaps::default());
        assert_eq!(prompt["1"].class_type, "UNETLoader");
        assert_eq!(
            prompt["42"].inputs["text"],
            compose_sheet_prompt_from_params(&sheet)
        );
        assert_eq!(prompt["999_save"].inputs["images"], json!(["48", 0]));
        assert!(!prompt.contains_key("25"));

        sheet.mode = "sdxl".to_owned();
        sheet.sdxl.base.checkpoint = "model.safetensors".to_owned();
        let prompt = build_sheet_prompt(&sheet, None, None, &BTreeMap::new(), AnimaCaps::default());
        assert_eq!(prompt["1"].class_type, "CheckpointLoaderSimple");
        assert_eq!(
            prompt["3"].inputs["text"],
            compose_sheet_prompt_from_params(&sheet)
        );
        assert_eq!(prompt["999_save"].inputs["images"], json!(["7", 0]));

        sheet.sdxl.enable_face_detailer = true;
        let prompt = build_sheet_prompt(&sheet, None, None, &BTreeMap::new(), AnimaCaps::default());
        assert_eq!(prompt["1"].class_type, "CheckpointLoaderSimple");
        assert!(prompt
            .values()
            .any(|node| node.class_type == "FaceDetailer"));
        assert!(prompt.contains_key("base_vae_decode"));
    }
}
