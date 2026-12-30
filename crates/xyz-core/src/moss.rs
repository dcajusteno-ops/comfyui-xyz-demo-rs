//! Moss-Image 生图领域模型（复刻 `moss-image.json`：UNET / CLIP(`moss_image`) / VAE + LoRA + 提示词分块 + TIPO + SkipLayer + KSampler）。
//!
//! 参数存 `comfyui_moss_params`（camelCase JSON，与其它页签参数同风格）。

use serde::{Deserialize, Serialize};

use crate::moss_editorial::MossEditorialParams;
use crate::prompt_blocks::PromptBlocks;
use crate::tipo::{SkipLayerParams, TipoParams};
use crate::workflow::BaseGenerationParams;

pub const MOSS_DEFAULT_UNET: &str = "moss\\MOSSquid_v06_int8_convrot.safetensors";
pub const MOSS_DEFAULT_WEIGHT_DTYPE: &str = "default";
pub const MOSS_DEFAULT_CLIP: &str = "qwen3.5_9b_w4a8_gptq.safetensors";
pub const MOSS_DEFAULT_CLIP_TYPE: &str = "moss_image";
pub const MOSS_DEFAULT_CLIP_DEVICE: &str = "default";
pub const MOSS_DEFAULT_VAE: &str = "flux2-vae_small.safetensors";
pub const MOSS_DEFAULT_NEGATIVE: &str = "worst quality, bad anatomy, watermark, jpeg artifact";
pub const MOSS_DEFAULT_PREFIX: &str = "moss-image";
pub const MOSS_DEFAULT_SEED: f64 = 592895979334803.0;
pub const MOSS_DEFAULT_WIDTH: i64 = 1024;
pub const MOSS_DEFAULT_HEIGHT: i64 = 1360;
pub const MOSS_DEFAULT_STEPS: i64 = 6;
pub const MOSS_DEFAULT_CFG: f64 = 1.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MossModelStack {
    #[serde(default = "default_unet")]
    pub unet_name: String,
    #[serde(default = "default_weight_dtype")]
    pub weight_dtype: String,
    #[serde(default = "default_clip")]
    pub clip_name: String,
    #[serde(default = "default_clip_type")]
    pub clip_type: String,
    #[serde(default = "default_clip_device")]
    pub clip_device: String,
    #[serde(default = "default_vae")]
    pub vae_name: String,
}

fn default_unet() -> String {
    MOSS_DEFAULT_UNET.to_owned()
}
fn default_weight_dtype() -> String {
    MOSS_DEFAULT_WEIGHT_DTYPE.to_owned()
}
fn default_clip() -> String {
    MOSS_DEFAULT_CLIP.to_owned()
}
fn default_clip_type() -> String {
    MOSS_DEFAULT_CLIP_TYPE.to_owned()
}
fn default_clip_device() -> String {
    MOSS_DEFAULT_CLIP_DEVICE.to_owned()
}
fn default_vae() -> String {
    MOSS_DEFAULT_VAE.to_owned()
}

impl Default for MossModelStack {
    fn default() -> Self {
        Self {
            unet_name: default_unet(),
            weight_dtype: default_weight_dtype(),
            clip_name: default_clip(),
            clip_type: default_clip_type(),
            clip_device: default_clip_device(),
            vae_name: default_vae(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MossGenerationParams {
    #[serde(flatten)]
    pub base: BaseGenerationParams,
    #[serde(default)]
    pub model_stack: MossModelStack,
    #[serde(default)]
    pub skip_layer: SkipLayerParams,
    #[serde(default)]
    pub editorial: MossEditorialParams,
}

impl Default for MossGenerationParams {
    fn default() -> Self {
        let base = BaseGenerationParams {
            checkpoint: String::new(),
            positive_prompt: String::new(),
            negative_prompt: MOSS_DEFAULT_NEGATIVE.to_owned(),
            width: MOSS_DEFAULT_WIDTH,
            height: MOSS_DEFAULT_HEIGHT,
            resolution: None,
            batch_size: 1,
            seed: MOSS_DEFAULT_SEED,
            randomize_seed: true,
            steps: MOSS_DEFAULT_STEPS,
            cfg: MOSS_DEFAULT_CFG,
            sampler_name: "euler_ancestral".to_owned(),
            scheduler: "simple".to_owned(),
            denoise: 1.0,
            filename_prefix: MOSS_DEFAULT_PREFIX.to_owned(),
            filename_suffix: None,
            loras: Vec::new(),
            draw_text: None,
            img2img: None,
            prompt_blocks: Some(PromptBlocks::default()),
            tipo: Some(TipoParams::default()),
        };
        Self {
            base,
            model_stack: MossModelStack::default(),
            skip_layer: SkipLayerParams::default(),
            editorial: MossEditorialParams::default(),
        }
    }
}

impl MossGenerationParams {
    /// 读盘后归一化：夹取数值、确保分块与 TIPO 配置存在（Moss 工作流默认启用分块 + TIPO）。
    pub fn normalize(&mut self) {
        if self.base.prompt_blocks.is_none() {
            self.base.prompt_blocks = Some(PromptBlocks::default());
        }
        if self.base.tipo.is_none() {
            self.base.tipo = Some(TipoParams::default());
        }
        if let Some(tipo) = self.base.tipo.as_mut() {
            tipo.clamp();
        }
        if self.base.tipo_enabled() {
            self.base.ensure_prompt_blocks();
        }
        self.skip_layer.clamp();
        self.editorial.normalize();
        self.base.width = self.base.width.clamp(64, 16384);
        self.base.height = self.base.height.clamp(64, 16384);
        self.base.ensure_resolution();
        self.base.steps = self.base.steps.clamp(1, 200);
        self.base.cfg = self.base.cfg.clamp(0.0, 30.0);
        self.base.batch_size = self.base.batch_size.clamp(1, 64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_moss_workflow() {
        let params = MossGenerationParams::default();
        assert_eq!(
            params.model_stack.unet_name,
            "moss\\MOSSquid_v06_int8_convrot.safetensors"
        );
        assert_eq!(params.model_stack.weight_dtype, "default");
        assert_eq!(
            params.model_stack.clip_name,
            "qwen3.5_9b_w4a8_gptq.safetensors"
        );
        assert_eq!(params.model_stack.clip_type, "moss_image");
        assert_eq!(params.model_stack.clip_device, "default");
        assert_eq!(params.model_stack.vae_name, "flux2-vae_small.safetensors");
        assert_eq!(params.base.width, 1024);
        assert_eq!(params.base.height, 1360);
        assert_eq!(params.base.steps, 6);
        assert_eq!(params.base.cfg, 1.0);
        assert_eq!(params.base.sampler_name, "euler_ancestral");
        assert_eq!(params.base.scheduler, "simple");
        assert_eq!(params.base.denoise, 1.0);
        assert_eq!(
            params.base.negative_prompt,
            "worst quality, bad anatomy, watermark, jpeg artifact"
        );
        assert_eq!(params.base.filename_prefix, "moss-image");
        assert_eq!(params.base.seed, 592895979334803.0);
        assert!(params.base.randomize_seed);
        assert!(params.base.loras.is_empty());
        assert!(params.base.draw_text.is_none());
        assert!(params.base.img2img.is_none());
        let blocks = params.base.prompt_blocks.as_ref().unwrap();
        assert!(blocks.enabled);
        let tipo = params.base.tipo.as_ref().unwrap();
        assert!(tipo.enabled);
        assert!(params.skip_layer.enabled);
        assert_eq!(params.skip_layer.single_layers, "22");
        assert!(params.skip_layer.double_layers.is_empty());
    }

    #[test]
    fn json_roundtrip_and_normalize_repairs_missing_layers() {
        let params = MossGenerationParams::default();
        let value = serde_json::to_value(&params).unwrap();
        assert_eq!(value["modelStack"]["clipType"], "moss_image");
        assert_eq!(value["skipLayer"]["singleLayers"], "22");
        assert_eq!(value["promptBlocks"]["enabled"], true);
        assert_eq!(value["tipo"]["enabled"], true);
        assert_eq!(value["positivePrompt"], "");
        let parsed: MossGenerationParams = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, params);

        let mut partial: MossGenerationParams = serde_json::from_value(serde_json::json!({
            "positivePrompt": "1girl",
            "width": 2,
            "tipo": {"temperature": 99.0}
        }))
        .unwrap();
        assert!(partial.base.prompt_blocks.is_none());
        assert_eq!(partial.base.width, 2);
        partial.normalize();
        assert!(partial.base.prompt_blocks.is_some());
        assert_eq!(partial.base.tipo.as_ref().unwrap().temperature, 2.0);
        assert!(partial.base.resolution.is_some());
        assert_eq!(
            (partial.base.width, partial.base.height),
            partial.base.resolved_size()
        );
        assert_eq!(partial.model_stack.unet_name, MOSS_DEFAULT_UNET);
    }
}
