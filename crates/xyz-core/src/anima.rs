//! Anima 生图领域模型（S2.7，对齐 `types.ts` 的 `AnimaGenerationParams`、`constants/index.ts` 的阶段表、
//! `lib/paramBuilders.ts` 的 `makeAnimaParams`/`makeAnimaDetailerParams`）。
//!
//! 参数 JSON 与前端 `comfyui_anima_params` 完全一致（camelCase），可交替读写。

use serde::{Deserialize, Serialize};

use crate::workflow::{BaseGenerationParams, DetailerParams, Img2ImgParams};

pub const ANIMA_UPSCALE_MODEL_SCALE: f64 = 4.0;
pub const ANIMA_RESOLUTION_WARN_EDGE: f64 = 3000.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimaModelStack {
    #[serde(default)]
    pub unet_name: String,
    #[serde(default = "default_weight_dtype")]
    pub weight_dtype: String,
    #[serde(default)]
    pub clip_name: String,
    #[serde(default = "default_clip_type")]
    pub clip_type: String,
    #[serde(default)]
    pub vae_name: String,
}

fn default_weight_dtype() -> String {
    "default".to_owned()
}

fn default_clip_type() -> String {
    "stable_diffusion".to_owned()
}

impl Default for AnimaModelStack {
    fn default() -> Self {
        Self {
            unet_name: String::new(),
            weight_dtype: default_weight_dtype(),
            clip_name: String::new(),
            clip_type: default_clip_type(),
            vae_name: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimaStageToggles {
    #[serde(default = "default_true")]
    pub img2img: bool,
    #[serde(default = "default_true")]
    pub cfg_zero_star: bool,
    #[serde(default = "default_true")]
    pub refine_pass: bool,
    #[serde(default = "default_true")]
    pub hires_fix_pre: bool,
    #[serde(default = "default_true")]
    pub segs_detailer: bool,
    #[serde(default = "default_true")]
    pub hand_detailer: bool,
    #[serde(default = "default_true")]
    pub nsfw_detailer: bool,
    #[serde(default = "default_true")]
    pub face_detailer: bool,
    #[serde(default = "default_true")]
    pub eyes_detailer: bool,
    #[serde(default = "default_true")]
    pub hires_fix_post: bool,
    #[serde(default)]
    pub wildcard_node: bool,
    #[serde(default = "default_true")]
    pub save_image: bool,
}

fn default_true() -> bool {
    true
}

impl Default for AnimaStageToggles {
    fn default() -> Self {
        Self {
            img2img: true,
            cfg_zero_star: true,
            refine_pass: true,
            hires_fix_pre: true,
            segs_detailer: true,
            hand_detailer: true,
            nsfw_detailer: true,
            face_detailer: true,
            eyes_detailer: true,
            hires_fix_post: true,
            wildcard_node: false,
            save_image: true,
        }
    }
}

impl AnimaStageToggles {
    pub fn get(&self, key: &str) -> bool {
        match key {
            "img2img" => self.img2img,
            "cfgZeroStar" => self.cfg_zero_star,
            "refinePass" => self.refine_pass,
            "hiresFixPre" => self.hires_fix_pre,
            "segsDetailer" => self.segs_detailer,
            "handDetailer" => self.hand_detailer,
            "nsfwDetailer" => self.nsfw_detailer,
            "faceDetailer" => self.face_detailer,
            "eyesDetailer" => self.eyes_detailer,
            "hiresFixPost" => self.hires_fix_post,
            "wildcardNode" => self.wildcard_node,
            "saveImage" => self.save_image,
            _ => false,
        }
    }

    pub fn set(&mut self, key: &str, value: bool) {
        match key {
            "img2img" => self.img2img = value,
            "cfgZeroStar" => self.cfg_zero_star = value,
            "refinePass" => self.refine_pass = value,
            "hiresFixPre" => self.hires_fix_pre = value,
            "segsDetailer" => self.segs_detailer = value,
            "handDetailer" => self.hand_detailer = value,
            "nsfwDetailer" => self.nsfw_detailer = value,
            "faceDetailer" => self.face_detailer = value,
            "eyesDetailer" => self.eyes_detailer = value,
            "hiresFixPost" => self.hires_fix_post = value,
            "wildcardNode" => self.wildcard_node = value,
            "saveImage" => self.save_image = value,
            _ => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimaHiresParams {
    #[serde(default)]
    pub model_name: String,
    #[serde(default = "default_rescale_method")]
    pub rescale_method: String,
    #[serde(default = "default_percent")]
    pub pre_percent: f64,
    #[serde(default = "default_percent")]
    pub post_percent: f64,
}

fn default_rescale_method() -> String {
    "lanczos".to_owned()
}

fn default_percent() -> f64 {
    50.0
}

impl Default for AnimaHiresParams {
    fn default() -> Self {
        Self {
            model_name: String::new(),
            rescale_method: default_rescale_method(),
            pre_percent: default_percent(),
            post_percent: default_percent(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimaRefineParams {
    #[serde(default = "default_refine_steps")]
    pub steps: i64,
    #[serde(default = "default_refine_cfg")]
    pub cfg: f64,
    #[serde(default = "default_refine_denoise")]
    pub denoise: f64,
    #[serde(default = "default_refine_sampler")]
    pub sampler_name: String,
    #[serde(default = "default_refine_scheduler")]
    pub scheduler: String,
    #[serde(default = "default_true")]
    pub sync_seed_with_base: bool,
}

fn default_refine_steps() -> i64 {
    16
}

fn default_refine_cfg() -> f64 {
    1.0
}

fn default_refine_denoise() -> f64 {
    0.2
}

fn default_refine_sampler() -> String {
    "er_sde".to_owned()
}

fn default_refine_scheduler() -> String {
    "simple".to_owned()
}

impl Default for AnimaRefineParams {
    fn default() -> Self {
        Self {
            steps: default_refine_steps(),
            cfg: default_refine_cfg(),
            denoise: default_refine_denoise(),
            sampler_name: default_refine_sampler(),
            scheduler: default_refine_scheduler(),
            sync_seed_with_base: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnimaGenerationParams {
    #[serde(flatten)]
    pub base: BaseGenerationParams,
    #[serde(default)]
    pub model_stack: AnimaModelStack,
    #[serde(default)]
    pub stages: AnimaStageToggles,
    #[serde(default = "default_anima_img2img")]
    pub img2img: Img2ImgParams,
    #[serde(default)]
    pub hires: AnimaHiresParams,
    #[serde(default)]
    pub refine: AnimaRefineParams,
    #[serde(default = "default_anima_hand_detailer")]
    pub hand_detailer: DetailerParams,
    #[serde(default = "default_anima_face_detailer")]
    pub face_detailer: DetailerParams,
    #[serde(default = "default_anima_eyes_detailer")]
    pub eyes_detailer: DetailerParams,
    #[serde(default = "default_anima_nsfw_detailer")]
    pub nsfw_detailer: DetailerParams,
    #[serde(default = "default_anima_segs_detailer")]
    pub segs_detailer: DetailerParams,
    #[serde(default = "default_anima_hand_detector")]
    pub hand_detector: String,
    #[serde(default = "default_anima_face_detector")]
    pub face_detector: String,
    #[serde(default = "default_anima_eyes_detector")]
    pub eyes_detector: String,
    #[serde(default = "default_anima_nsfw_detector")]
    pub nsfw_detector: String,
}

fn default_anima_img2img() -> Img2ImgParams {
    Img2ImgParams {
        enabled: true,
        image_name: String::new(),
        fit: "stretch".to_owned(),
        upscale_method: "nearest-exact".to_owned(),
        keep_proportion: Some("pad_edge".to_owned()),
        crop_position: Some("center".to_owned()),
        mask_name: None,
    }
}

fn default_anima_hand_detector() -> String {
    "bbox/hand_yolov9c.pt".to_owned()
}

fn default_anima_face_detector() -> String {
    "bbox/face_yolov9c.pt".to_owned()
}

fn default_anima_eyes_detector() -> String {
    "bbox/Eyeful_v2-Individual.pt".to_owned()
}

fn default_anima_nsfw_detector() -> String {
    "segm/ntd11_anime_nsfw_segm_v5-variant1.pt".to_owned()
}

/// 对齐 `makeAnimaDetailerParams`：guide 512 / max 1536 / 16 步 / cfg 6 / er_sde / feather 16 /
/// bbox_dilation 8 / crop 2.5 / sam_detection_hint none / sam_dilation 4 / drop_size 16 / noise_mask_feather 64。
pub fn anima_detailer_params(denoise: f64) -> DetailerParams {
    DetailerParams {
        guide_size: 512.0,
        max_size: 1536.0,
        steps: 16.0,
        cfg: 6.0,
        denoise,
        feather: 16.0,
        bbox_threshold: 0.5,
        bbox_dilation: 8.0,
        bbox_crop_factor: 2.5,
        sampler_name: "er_sde".to_owned(),
        scheduler: "simple".to_owned(),
        prompt: None,
        noise_mask_feather: Some(64.0),
        tiled_encode: Some(false),
        tiled_decode: Some(false),
        inpaint_model: Some(false),
        sam_detection_hint: Some("none".to_owned()),
        sam_dilation: Some(4.0),
        sam_threshold: Some(0.9),
        sam_mask_hint_threshold: Some(0.7),
        sam_mask_hint_use_negative: Some("False".to_owned()),
        drop_size: Some(16.0),
    }
}

fn default_anima_hand_detailer() -> DetailerParams {
    let mut detailer = anima_detailer_params(0.4);
    detailer.bbox_threshold = 0.5;
    detailer.prompt = Some("hand, perfect hands".to_owned());
    detailer
}

fn default_anima_face_detailer() -> DetailerParams {
    let mut detailer = anima_detailer_params(0.26);
    detailer.bbox_threshold = 0.4;
    detailer.prompt = Some("{face|face, detailed face}".to_owned());
    detailer
}

fn default_anima_eyes_detailer() -> DetailerParams {
    let mut detailer = anima_detailer_params(0.24);
    detailer.bbox_threshold = 0.38;
    detailer.prompt = Some("{eyes|eyes, detailed eyes}".to_owned());
    detailer
}

fn default_anima_nsfw_detailer() -> DetailerParams {
    let mut detailer = anima_detailer_params(0.3);
    detailer.bbox_threshold = 0.44;
    detailer.prompt = Some("nsfw".to_owned());
    detailer
}

fn default_anima_segs_detailer() -> DetailerParams {
    let mut detailer = anima_detailer_params(0.24);
    detailer.steps = 18.0;
    detailer.cfg = 6.0;
    detailer.guide_size = 512.0;
    detailer.max_size = 1024.0;
    detailer.feather = 5.0;
    detailer.noise_mask_feather = Some(32.0);
    detailer
}

impl Default for AnimaGenerationParams {
    fn default() -> Self {
        let base = BaseGenerationParams {
            checkpoint: String::new(),
            positive_prompt: String::new(),
            negative_prompt: String::new(),
            width: 1024,
            height: 1536,
            steps: 8,
            cfg: 1.0,
            sampler_name: "er_sde".to_owned(),
            scheduler: "simple".to_owned(),
            denoise: 1.0,
            filename_prefix: "Anima/%date:yyyy-MM-dd%/ComfyUI".to_owned(),
            img2img: None,
            ..BaseGenerationParams::default()
        };
        Self {
            base,
            model_stack: AnimaModelStack::default(),
            stages: AnimaStageToggles::default(),
            img2img: default_anima_img2img(),
            hires: AnimaHiresParams::default(),
            refine: AnimaRefineParams::default(),
            hand_detailer: default_anima_hand_detailer(),
            face_detailer: default_anima_face_detailer(),
            eyes_detailer: default_anima_eyes_detailer(),
            nsfw_detailer: default_anima_nsfw_detailer(),
            segs_detailer: default_anima_segs_detailer(),
            hand_detector: default_anima_hand_detector(),
            face_detector: default_anima_face_detector(),
            eyes_detector: default_anima_eyes_detector(),
            nsfw_detector: default_anima_nsfw_detector(),
        }
    }
}

/// 阶段开关的展示标签与次序（UI 顺序固定；生成顺序另见 `build_anima_prompt`）。
pub const ANIMA_STAGE_META: [(&str, &str); 12] = [
    ("img2img", "图生图"),
    ("cfgZeroStar", "CFGZeroStar"),
    ("refinePass", "二次精修"),
    ("hiresFixPre", "放大①"),
    ("segsDetailer", "全图修复"),
    ("handDetailer", "手部修复"),
    ("faceDetailer", "脸部修复"),
    ("eyesDetailer", "眼部修复"),
    ("nsfwDetailer", "NSFW修复"),
    ("hiresFixPost", "放大②"),
    ("wildcardNode", "通配符节点"),
    ("saveImage", "保存图像"),
];

pub fn anima_stage_cost(key: &str) -> f64 {
    match key {
        "img2img" => 0.05,
        "cfgZeroStar" => 0.0,
        "refinePass" => 0.4,
        "hiresFixPre" => 0.2,
        "segsDetailer" => 2.2,
        "handDetailer" => 0.15,
        "nsfwDetailer" => 0.15,
        "faceDetailer" => 0.15,
        "eyesDetailer" => 0.15,
        "hiresFixPost" => 0.8,
        _ => 0.0,
    }
}

pub const ANIMA_PRESET_IDS: [&str; 4] = ["full", "refine", "standard", "turbo"];

pub fn anima_preset_labels() -> [(&'static str, &'static str, &'static str); 5] {
    [
        (
            "full",
            "完整复刻",
            "阶段全开，1:1 对齐原工作流结构（输出可能到 4096×6144）",
        ),
        ("refine", "精修", "完整复刻去掉 NSFW 修复与图生图"),
        (
            "standard",
            "标准",
            "基础 + 二次精修 + 手/脸/眼 + 放大②，输出约 2048×3072",
        ),
        (
            "turbo",
            "极速直出",
            "基础采样 + 放大②，适合试词、扫种子与 XYZ 批量",
        ),
        ("custom", "自定义", "手动勾选阶段开关"),
    ]
}

pub fn anima_stage_preset(id: &str) -> AnimaStageToggles {
    let full = AnimaStageToggles::default();
    match id {
        "refine" => AnimaStageToggles {
            img2img: false,
            nsfw_detailer: false,
            ..full
        },
        "standard" => AnimaStageToggles {
            img2img: false,
            cfg_zero_star: true,
            refine_pass: true,
            hires_fix_pre: false,
            segs_detailer: false,
            hand_detailer: true,
            nsfw_detailer: false,
            face_detailer: true,
            eyes_detailer: true,
            hires_fix_post: true,
            wildcard_node: false,
            save_image: true,
        },
        "turbo" => AnimaStageToggles {
            img2img: false,
            cfg_zero_star: true,
            refine_pass: false,
            hires_fix_pre: false,
            segs_detailer: false,
            hand_detailer: false,
            nsfw_detailer: false,
            face_detailer: false,
            eyes_detailer: false,
            hires_fix_post: true,
            wildcard_node: false,
            save_image: true,
        },
        _ => full,
    }
}

pub fn match_anima_preset(stages: &AnimaStageToggles) -> &'static str {
    for id in ANIMA_PRESET_IDS {
        let preset = anima_stage_preset(id);
        if ANIMA_STAGE_META
            .iter()
            .all(|(key, _)| preset.get(key) == stages.get(key))
        {
            return id;
        }
    }
    "custom"
}

/// 「放大一次」之后的标称像素尺寸（仅用于估算与降级路径取目标尺寸）。
pub fn anima_upscale_nominal(size: f64, percent: f64) -> f64 {
    ((size * percent * ANIMA_UPSCALE_MODEL_SCALE) / 100.0)
        .round()
        .max(1.0)
}

pub fn anima_upscale_target_size(width: f64, height: f64, percent: f64) -> (f64, f64) {
    (
        anima_upscale_nominal(width, percent),
        anima_upscale_nominal(height, percent),
    )
}

#[derive(Debug, Clone, PartialEq)]
pub struct AnimaPreview {
    pub width: f64,
    pub height: f64,
    pub chain_label: String,
    pub cost: f64,
    pub warn: bool,
}

pub fn anima_preview(params: &AnimaGenerationParams) -> AnimaPreview {
    let stages = &params.stages;
    let mut width = params.base.width as f64;
    let mut height = params.base.height as f64;
    let mut chain: Vec<String> = Vec::new();
    let ratio =
        |percent: f64| (percent / 100.0 * ANIMA_UPSCALE_MODEL_SCALE * 100.0).round() / 100.0;
    if stages.hires_fix_pre {
        width = anima_upscale_nominal(width, params.hires.pre_percent);
        height = anima_upscale_nominal(height, params.hires.pre_percent);
        chain.push(format!("×{:.2}", ratio(params.hires.pre_percent)));
    }
    if stages.hires_fix_post {
        width = anima_upscale_nominal(width, params.hires.post_percent);
        height = anima_upscale_nominal(height, params.hires.post_percent);
        chain.push(format!("×{:.2}", ratio(params.hires.post_percent)));
    }
    let mut cost = 1.0;
    for (key, _) in ANIMA_STAGE_META {
        if stages.get(key) {
            cost += anima_stage_cost(key);
        }
    }
    AnimaPreview {
        width,
        height,
        chain_label: if chain.is_empty() {
            "无放大".to_owned()
        } else {
            chain.join(" → ")
        },
        cost: (cost * 100.0).round() / 100.0,
        warn: width.max(height) > ANIMA_RESOLUTION_WARN_EDGE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_make_anima_params() {
        let params = AnimaGenerationParams::default();
        assert_eq!(params.base.checkpoint, "");
        assert_eq!(params.base.width, 1024);
        assert_eq!(params.base.height, 1536);
        assert_eq!(params.base.steps, 8);
        assert_eq!(params.base.cfg, 1.0);
        assert_eq!(params.base.sampler_name, "er_sde");
        assert_eq!(params.base.scheduler, "simple");
        assert_eq!(params.base.denoise, 1.0);
        assert_eq!(
            params.base.filename_prefix,
            "Anima/%date:yyyy-MM-dd%/ComfyUI"
        );
        assert_eq!(params.model_stack.weight_dtype, "default");
        assert_eq!(params.model_stack.clip_type, "stable_diffusion");
        assert!(params.img2img.enabled);
        assert_eq!(params.img2img.upscale_method, "nearest-exact");
        assert_eq!(params.img2img.keep_proportion.as_deref(), Some("pad_edge"));
        assert_eq!(params.img2img.crop_position.as_deref(), Some("center"));
        assert_eq!(params.hires.rescale_method, "lanczos");
        assert_eq!(params.hires.pre_percent, 50.0);
        assert_eq!(params.hires.post_percent, 50.0);
        assert_eq!(params.refine.steps, 16);
        assert_eq!(params.refine.cfg, 1.0);
        assert_eq!(params.refine.denoise, 0.2);
        assert_eq!(params.refine.sampler_name, "er_sde");
        assert!(params.refine.sync_seed_with_base);
        assert_eq!(params.hand_detector, "bbox/hand_yolov9c.pt");
        assert_eq!(params.face_detector, "bbox/face_yolov9c.pt");
        assert_eq!(params.eyes_detector, "bbox/Eyeful_v2-Individual.pt");
        assert_eq!(
            params.nsfw_detector,
            "segm/ntd11_anime_nsfw_segm_v5-variant1.pt"
        );
        assert_eq!(params.hand_detailer.denoise, 0.4);
        assert_eq!(
            params.hand_detailer.prompt.as_deref(),
            Some("hand, perfect hands")
        );
        assert_eq!(params.face_detailer.denoise, 0.26);
        assert_eq!(params.face_detailer.bbox_threshold, 0.4);
        assert_eq!(
            params.face_detailer.prompt.as_deref(),
            Some("{face|face, detailed face}")
        );
        assert_eq!(params.eyes_detailer.denoise, 0.24);
        assert_eq!(params.eyes_detailer.bbox_threshold, 0.38);
        assert_eq!(params.nsfw_detailer.denoise, 0.3);
        assert_eq!(params.nsfw_detailer.bbox_threshold, 0.44);
        assert_eq!(params.nsfw_detailer.prompt.as_deref(), Some("nsfw"));
        assert_eq!(params.segs_detailer.denoise, 0.24);
        assert_eq!(params.segs_detailer.steps, 18.0);
        assert_eq!(params.segs_detailer.cfg, 6.0);
        assert_eq!(params.segs_detailer.guide_size, 512.0);
        assert_eq!(params.segs_detailer.max_size, 1024.0);
        assert_eq!(params.segs_detailer.feather, 5.0);
        assert_eq!(params.segs_detailer.noise_mask_feather, Some(32.0));
        assert_eq!(params.face_detailer.noise_mask_feather, Some(64.0));
        assert_eq!(
            params.face_detailer.sam_detection_hint.as_deref(),
            Some("none")
        );
        assert_eq!(params.face_detailer.drop_size, Some(16.0));
    }

    #[test]
    fn stages_default_full_and_presets_match() {
        let stages = AnimaStageToggles::default();
        assert!(stages.img2img);
        assert!(stages.cfg_zero_star);
        assert!(stages.refine_pass);
        assert!(stages.hires_fix_pre);
        assert!(stages.segs_detailer);
        assert!(stages.hand_detailer);
        assert!(stages.nsfw_detailer);
        assert!(stages.face_detailer);
        assert!(stages.eyes_detailer);
        assert!(stages.hires_fix_post);
        assert!(!stages.wildcard_node);
        assert!(stages.save_image);
        assert_eq!(match_anima_preset(&stages), "full");
        assert_eq!(match_anima_preset(&anima_stage_preset("refine")), "refine");
        assert_eq!(
            match_anima_preset(&anima_stage_preset("standard")),
            "standard"
        );
        assert_eq!(match_anima_preset(&anima_stage_preset("turbo")), "turbo");
        let mut custom = stages.clone();
        custom.save_image = false;
        assert_eq!(match_anima_preset(&custom), "custom");
        assert_eq!(ANIMA_STAGE_META.len(), 12);
        assert_eq!(ANIMA_STAGE_META[0], ("img2img", "图生图"));
        assert_eq!(ANIMA_STAGE_META[11], ("saveImage", "保存图像"));
        assert_eq!(anima_stage_cost("segsDetailer"), 2.2);
        assert_eq!(anima_stage_cost("saveImage"), 0.0);
    }

    #[test]
    fn params_round_trip_flat_json() {
        let params = AnimaGenerationParams::default();
        let value = serde_json::to_value(&params).unwrap();
        assert_eq!(value["width"], 1024);
        assert_eq!(value["checkpoint"], "");
        assert_eq!(value["modelStack"]["weightDtype"], "default");
        assert_eq!(value["stages"]["cfgZeroStar"], true);
        assert_eq!(value["stages"]["wildcardNode"], false);
        assert_eq!(value["hires"]["prePercent"], 50.0);
        assert_eq!(value["refine"]["syncSeedWithBase"], true);
        assert_eq!(value["img2img"]["keepProportion"], "pad_edge");
        assert_eq!(value["handDetailer"]["noiseMaskFeather"], 64.0);
        let parsed: AnimaGenerationParams = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, params);
    }

    #[test]
    fn preview_estimates_upscale_chain_and_cost() {
        let mut params = AnimaGenerationParams::default();
        let preview = anima_preview(&params);
        assert_eq!(preview.width, 4096.0);
        assert_eq!(preview.height, 6144.0);
        assert_eq!(preview.chain_label, "×2.00 → ×2.00");
        assert!(preview.warn);
        assert_eq!(preview.cost, 5.25);

        params.stages = anima_stage_preset("turbo");
        let preview = anima_preview(&params);
        assert_eq!(preview.width, 2048.0);
        assert_eq!(preview.height, 3072.0);
        assert_eq!(preview.chain_label, "×2.00");
        assert_eq!(preview.cost, 1.8);

        params.stages.hires_fix_post = false;
        let preview = anima_preview(&params);
        assert_eq!(preview.width, 1024.0);
        assert_eq!(preview.height, 1536.0);
        assert_eq!(preview.chain_label, "无放大");
        assert!(!preview.warn);
        assert_eq!(preview.cost, 1.0);
    }

    #[test]
    fn upscale_nominal_rounds_and_clamps() {
        assert_eq!(anima_upscale_nominal(1024.0, 50.0), 2048.0);
        assert_eq!(anima_upscale_nominal(832.0, 50.0), 1664.0);
        assert_eq!(anima_upscale_nominal(1024.0, 1.0), 41.0);
        assert_eq!(anima_upscale_nominal(1.0, 0.0), 1.0);
        assert_eq!(
            anima_upscale_target_size(1024.0, 1536.0, 50.0),
            (2048.0, 3072.0)
        );
    }
}
