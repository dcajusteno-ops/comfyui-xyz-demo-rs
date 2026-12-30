//! NoobAI 生图工作流与结果解析（对齐 `internal/noobai/{comfy,generation}.go` 的纯逻辑部分）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

use crate::exampleimages::query_escape;
use crate::gojson::go_number_value;

use super::state::{normalize_noobai_resolution, GenImage, GenerationSettings};

pub const GEN_CLIENT_ID: &str = "comfy-studio-noobai";

pub fn now_local() -> OffsetDateTime {
    OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc())
}

/// 与 Anima 造型台一致：按日期分目录（`NoobAI/<YYYY-MM-DD>/ComfyUI`）。
pub fn gen_filename_prefix(now: OffsetDateTime) -> String {
    format!(
        "NoobAI/{:04}-{:02}-{:02}/ComfyUI",
        now.year(),
        now.month() as u8,
        now.day()
    )
}

/// 对齐 Go `time.Now().Format(time.RFC3339)`（本地时区、秒精度）。
pub fn now_rfc3339() -> String {
    let now = now_local();
    let truncated = now.replace_nanosecond(0).unwrap_or(now);
    truncated.format(&Rfc3339).unwrap_or_default()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WfNode {
    pub class_type: String,
    pub inputs: Map<String, Value>,
}

fn node(class_type: &str, inputs: Map<String, Value>) -> WfNode {
    WfNode {
        class_type: class_type.to_owned(),
        inputs,
    }
}

fn link(id: &str, slot: i64) -> Value {
    Value::Array(vec![Value::String(id.to_owned()), Value::from(slot)])
}

/// 生成 ComfyUI API 工作流：
/// CheckpointLoaderSimple → LoraLoader×N → CLIPTextEncode×2 → EmptyLatentImage → KSampler →
///（可选 LatentUpscaleBy + 二次 KSampler）→ VAEDecode → SaveImage。
pub fn build_noobai_workflow(
    settings: &GenerationSettings,
    positive: &str,
    negative: &str,
    seed: i64,
) -> BTreeMap<String, WfNode> {
    let mut nodes: BTreeMap<String, WfNode> = BTreeMap::new();
    let mut checkpoint_inputs = Map::new();
    checkpoint_inputs.insert(
        "ckpt_name".to_owned(),
        Value::String(settings.checkpoint.clone()),
    );
    nodes.insert(
        "1".to_owned(),
        node("CheckpointLoaderSimple", checkpoint_inputs),
    );

    let mut model = link("1", 0);
    let mut clip = link("1", 1);
    let mut node_id: i64 = 2;
    for lora in &settings.loras {
        if lora.disabled || lora.name.trim().is_empty() {
            continue;
        }
        let id = node_id.to_string();
        let mut inputs = Map::new();
        inputs.insert("model".to_owned(), model.clone());
        inputs.insert("clip".to_owned(), clip.clone());
        inputs.insert("lora_name".to_owned(), Value::String(lora.name.clone()));
        inputs.insert("strength_model".to_owned(), go_number_value(lora.strength));
        inputs.insert(
            "strength_clip".to_owned(),
            go_number_value(lora.clip_strength),
        );
        nodes.insert(id.clone(), node("LoraLoader", inputs));
        model = link(&id, 0);
        clip = link(&id, 1);
        node_id += 1;
    }

    let positive_id = node_id.to_string();
    node_id += 1;
    let mut inputs = Map::new();
    inputs.insert("text".to_owned(), Value::String(positive.to_owned()));
    inputs.insert("clip".to_owned(), clip.clone());
    nodes.insert(positive_id.clone(), node("CLIPTextEncode", inputs));

    let negative_id = node_id.to_string();
    node_id += 1;
    let mut inputs = Map::new();
    inputs.insert("text".to_owned(), Value::String(negative.to_owned()));
    inputs.insert("clip".to_owned(), clip.clone());
    nodes.insert(negative_id.clone(), node("CLIPTextEncode", inputs));

    let latent_id = node_id.to_string();
    node_id += 1;
    let mut inputs = Map::new();
    if let Some(resolution) = settings
        .resolution
        .as_ref()
        .map(normalize_noobai_resolution)
    {
        let resolution_id = node_id.to_string();
        node_id += 1;
        let mut resolution_inputs = Map::new();
        resolution_inputs.insert(
            "aspect_ratio".to_owned(),
            Value::String(resolution.aspect_ratio.clone()),
        );
        resolution_inputs.insert("megapixels".to_owned(), Value::from(resolution.megapixels));
        resolution_inputs.insert("multiple".to_owned(), Value::from(resolution.multiple));
        nodes.insert(
            resolution_id.clone(),
            node("ResolutionSelector", resolution_inputs),
        );
        inputs.insert("width".to_owned(), link(&resolution_id, 0));
        inputs.insert("height".to_owned(), link(&resolution_id, 1));
    } else {
        inputs.insert("width".to_owned(), Value::from(settings.width));
        inputs.insert("height".to_owned(), Value::from(settings.height));
    }
    inputs.insert("batch_size".to_owned(), Value::from(1));
    nodes.insert(latent_id.clone(), node("EmptyLatentImage", inputs));

    let sampler_id = node_id.to_string();
    node_id += 1;
    let mut inputs = Map::new();
    inputs.insert("model".to_owned(), model.clone());
    inputs.insert("seed".to_owned(), Value::from(seed));
    inputs.insert("steps".to_owned(), Value::from(settings.steps));
    inputs.insert("cfg".to_owned(), go_number_value(settings.cfg));
    inputs.insert(
        "sampler_name".to_owned(),
        Value::String(settings.sampler.clone()),
    );
    inputs.insert(
        "scheduler".to_owned(),
        Value::String(settings.scheduler.clone()),
    );
    inputs.insert("positive".to_owned(), link(&positive_id, 0));
    inputs.insert("negative".to_owned(), link(&negative_id, 0));
    inputs.insert("latent_image".to_owned(), link(&latent_id, 0));
    inputs.insert("denoise".to_owned(), go_number_value(1.0));
    nodes.insert(sampler_id.clone(), node("KSampler", inputs));
    let mut last_latent = link(&sampler_id, 0);

    if settings.hires_enabled {
        let upscale_id = node_id.to_string();
        node_id += 1;
        let mut inputs = Map::new();
        inputs.insert("samples".to_owned(), last_latent.clone());
        inputs.insert(
            "upscale_method".to_owned(),
            Value::String("bislerp".to_owned()),
        );
        inputs.insert("scale_by".to_owned(), go_number_value(settings.hires_scale));
        nodes.insert(upscale_id.clone(), node("LatentUpscaleBy", inputs));
        let hires_sampler = if settings.hires_sampler.is_empty() {
            settings.sampler.clone()
        } else {
            settings.hires_sampler.clone()
        };
        let hires_id = node_id.to_string();
        node_id += 1;
        let mut inputs = Map::new();
        inputs.insert("model".to_owned(), model.clone());
        inputs.insert("seed".to_owned(), Value::from(seed));
        inputs.insert("steps".to_owned(), Value::from(settings.hires_steps));
        inputs.insert("cfg".to_owned(), go_number_value(settings.cfg));
        inputs.insert("sampler_name".to_owned(), Value::String(hires_sampler));
        inputs.insert(
            "scheduler".to_owned(),
            Value::String(settings.scheduler.clone()),
        );
        inputs.insert("positive".to_owned(), link(&positive_id, 0));
        inputs.insert("negative".to_owned(), link(&negative_id, 0));
        inputs.insert("latent_image".to_owned(), link(&upscale_id, 0));
        inputs.insert(
            "denoise".to_owned(),
            go_number_value(settings.hires_denoise),
        );
        nodes.insert(hires_id.clone(), node("KSampler", inputs));
        last_latent = link(&hires_id, 0);
    }

    let vae_id = node_id.to_string();
    node_id += 1;
    let mut inputs = Map::new();
    inputs.insert("samples".to_owned(), last_latent);
    inputs.insert("vae".to_owned(), link("1", 2));
    nodes.insert(vae_id.clone(), node("VAEDecode", inputs));

    let save_id = node_id.to_string();
    let mut inputs = Map::new();
    inputs.insert("images".to_owned(), link(&vae_id, 0));
    inputs.insert(
        "filename_prefix".to_owned(),
        Value::String(gen_filename_prefix(now_local())),
    );
    nodes.insert(save_id, node("SaveImage", inputs));
    nodes
}

/// 把启用「自动触发」的 LoRA 触发词前置到正向提示词。
pub fn apply_lora_triggers(settings: &GenerationSettings, positive: &str) -> String {
    let mut extras: Vec<String> = Vec::new();
    for lora in &settings.loras {
        if lora.disabled || !lora.auto_trigger || lora.trigger_words.trim().is_empty() {
            continue;
        }
        extras.extend(split_trigger_words(&lora.trigger_words));
    }
    if extras.is_empty() {
        return positive.to_owned();
    }
    let mut existing: std::collections::HashSet<String> = positive
        .split(',')
        .map(|tag| tag.trim().to_lowercase())
        .collect();
    let mut add: Vec<String> = Vec::new();
    for tag in &extras {
        let key = tag.trim().to_lowercase();
        if key.is_empty() || existing.contains(&key) {
            continue;
        }
        existing.insert(key);
        add.push(tag.trim().to_owned());
    }
    if add.is_empty() {
        return positive.to_owned();
    }
    let prefix = add.join(", ");
    if positive.trim().is_empty() {
        return prefix;
    }
    format!("{prefix}, {positive}")
}

pub fn split_trigger_words(value: &str) -> Vec<String> {
    value
        .split([',', '，', '|'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// 对齐 `extractEnum`：`[["a","b"], {...}]` → `["a","b"]`。
pub fn extract_enum(raw: Option<&Value>) -> Vec<String> {
    let Some(Value::Array(list)) = raw else {
        return Vec::new();
    };
    let Some(Value::Array(values)) = list.first() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(values.len());
    for value in values {
        match value.as_str() {
            Some(text) => out.push(text.to_owned()),
            None => return Vec::new(),
        }
    }
    out
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ComfyImageRef {
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub subfolder: String,
    #[serde(rename = "type", default)]
    pub kind: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ComfyOutput {
    #[serde(default)]
    pub images: Vec<ComfyImageRef>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ComfyStatus {
    #[serde(default)]
    pub status_str: String,
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub messages: Vec<Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ComfyHistoryEntry {
    #[serde(default)]
    pub outputs: BTreeMap<String, ComfyOutput>,
    #[serde(default)]
    pub status: ComfyStatus,
}

impl ComfyHistoryEntry {
    /// 从 `status.messages` 中提取 ComfyUI 的执行异常文本。
    pub fn error_message(&self) -> String {
        for raw in &self.status.messages {
            let Some(pair) = raw.as_array() else {
                continue;
            };
            if pair.len() < 2 {
                continue;
            }
            let Some(kind) = pair[0].as_str() else {
                continue;
            };
            if kind != "execution_error" && kind != "execution_interrupted" {
                continue;
            }
            let Some(message) = pair[1].get("exception_message").and_then(Value::as_str) else {
                continue;
            };
            let message = message.trim();
            if !message.is_empty() {
                return message.to_owned();
            }
        }
        String::new()
    }
}

pub fn extract_gen_images(entry: &ComfyHistoryEntry) -> Vec<GenImage> {
    let mut images = Vec::new();
    for output in entry.outputs.values() {
        for image in &output.images {
            if image.filename.is_empty() {
                continue;
            }
            let kind = if image.kind.is_empty() {
                "output".to_owned()
            } else {
                image.kind.clone()
            };
            images.push(GenImage::empty(
                image.filename.clone(),
                image.subfolder.clone(),
                kind,
            ));
        }
    }
    images
}

/// 对齐 Go `url.Values.Encode()`（键按字典序：filename、subfolder、type）。
pub fn gen_image_url(image: &GenImage) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.push(format!("filename={}", query_escape(&image.filename)));
    if !image.subfolder.is_empty() {
        parts.push(format!("subfolder={}", query_escape(&image.subfolder)));
    }
    let kind = if image.kind.is_empty() {
        "output"
    } else {
        &image.kind
    };
    parts.push(format!("type={}", query_escape(kind)));
    format!("/api/gen/image?{}", parts.join("&"))
}

/// 组装负向词：手动输入优先（整体替换，追加词不再生效），否则用抽取结果并追加补充负向词。
pub fn pick_negative(rolled: &str, manual: &str, extra: &str) -> String {
    let trimmed = manual.trim();
    if !trimmed.is_empty() {
        return trimmed.to_owned();
    }
    if extra.is_empty() {
        rolled.to_owned()
    } else if rolled.is_empty() {
        extra.to_owned()
    } else {
        format!("{rolled}, {extra}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nodes_of<'a>(wf: &'a BTreeMap<String, WfNode>, class: &str) -> Vec<&'a WfNode> {
        wf.values()
            .filter(|node| node.class_type == class)
            .collect()
    }

    #[test]
    fn build_workflow_without_lora() {
        let settings = GenerationSettings {
            checkpoint: "demo.safetensors".to_owned(),
            resolution: None,
            ..Default::default()
        };
        let wf = build_noobai_workflow(&settings, "1girl, solo", "lowres, bad", 1234);
        assert_eq!(wf.len(), 7);
        assert_eq!(wf["1"].class_type, "CheckpointLoaderSimple");
        assert_eq!(wf["1"].inputs["ckpt_name"], "demo.safetensors");
        let encoders = nodes_of(&wf, "CLIPTextEncode");
        assert_eq!(encoders.len(), 2);
        let mut texts = std::collections::HashSet::new();
        for encoder in &encoders {
            texts.insert(encoder.inputs["text"].as_str().unwrap().to_owned());
            assert_eq!(encoder.inputs["clip"], serde_json::json!(["1", 1]));
        }
        assert!(texts.contains("1girl, solo"));
        assert!(texts.contains("lowres, bad"));
        let samplers = nodes_of(&wf, "KSampler");
        assert_eq!(samplers.len(), 1);
        assert_eq!(samplers[0].inputs["seed"], 1234);
        assert_eq!(samplers[0].inputs["steps"], settings.steps);
        assert_eq!(samplers[0].inputs["cfg"], 5.5);
        let saves = nodes_of(&wf, "SaveImage");
        assert_eq!(saves.len(), 1);
        assert_eq!(saves[0].inputs["images"], serde_json::json!(["6", 0]));
        assert!(saves[0].inputs["filename_prefix"]
            .as_str()
            .unwrap()
            .starts_with("NoobAI/"));
    }

    #[test]
    fn build_workflow_resolution_selector() {
        use super::super::state::normalize_generation_settings;
        use crate::resolution::{ResolutionParams, RATIO_PHOTO_V};
        let settings = normalize_generation_settings(GenerationSettings {
            checkpoint: "demo.safetensors".to_owned(),
            resolution: Some(ResolutionParams::new(RATIO_PHOTO_V, 0.95, 16)),
            ..Default::default()
        });
        let wf = build_noobai_workflow(&settings, "p", "n", 1);
        assert_eq!(wf.len(), 8);
        let selectors = nodes_of(&wf, "ResolutionSelector");
        assert_eq!(selectors.len(), 1);
        assert_eq!(selectors[0].inputs["aspect_ratio"], "2:3 (Portrait Photo)");
        assert_eq!(selectors[0].inputs["megapixels"], serde_json::json!(0.95));
        assert_eq!(selectors[0].inputs["multiple"], 16);
        let latent = nodes_of(&wf, "EmptyLatentImage");
        assert_eq!(latent.len(), 1);
        assert_eq!(latent[0].inputs["width"], serde_json::json!(["5", 0]));
        assert_eq!(latent[0].inputs["height"], serde_json::json!(["5", 1]));
        assert_eq!(latent[0].inputs["batch_size"], 1);
    }

    #[test]
    fn build_workflow_lora_chain() {
        let settings = GenerationSettings {
            checkpoint: "demo.safetensors".to_owned(),
            resolution: None,
            loras: vec![
                super::super::state::LoraRef {
                    name: "a.safetensors".to_owned(),
                    strength: 0.8,
                    clip_strength: 0.7,
                    trigger_words: String::new(),
                    auto_trigger: false,
                    disabled: false,
                },
                super::super::state::LoraRef {
                    name: "b.safetensors".to_owned(),
                    strength: 0.6,
                    clip_strength: 0.5,
                    trigger_words: String::new(),
                    auto_trigger: false,
                    disabled: false,
                },
            ],
            ..Default::default()
        };
        let wf = build_noobai_workflow(&settings, "p", "n", 7);
        assert_eq!(wf.len(), 9);
        assert_eq!(wf["2"].class_type, "LoraLoader");
        assert_eq!(wf["2"].inputs["model"], serde_json::json!(["1", 0]));
        assert_eq!(wf["2"].inputs["clip"], serde_json::json!(["1", 1]));
        assert_eq!(wf["2"].inputs["strength_model"], 0.8);
        assert_eq!(wf["2"].inputs["strength_clip"], 0.7);
        assert_eq!(wf["3"].inputs["model"], serde_json::json!(["2", 0]));
        assert_eq!(wf["3"].inputs["clip"], serde_json::json!(["2", 1]));
        for encoder in nodes_of(&wf, "CLIPTextEncode") {
            assert_eq!(encoder.inputs["clip"], serde_json::json!(["3", 1]));
        }
    }

    #[test]
    fn build_workflow_hires() {
        let settings = GenerationSettings {
            checkpoint: "demo.safetensors".to_owned(),
            resolution: None,
            hires_enabled: true,
            ..Default::default()
        };
        let wf = build_noobai_workflow(&settings, "p", "n", 42);
        assert_eq!(wf.len(), 9);
        assert_eq!(nodes_of(&wf, "LatentUpscaleBy").len(), 1);
        let samplers = nodes_of(&wf, "KSampler");
        assert_eq!(samplers.len(), 2);
        assert!(samplers
            .iter()
            .any(|s| s.inputs["denoise"] == 0.5 && s.inputs["steps"] == 12));
    }

    #[test]
    fn pick_negative_matches_go() {
        let cases = [
            ("auto", "", "extra", "auto, extra"),
            ("auto", "", "", "auto"),
            ("", "", "extra", "extra"),
            ("auto", "  手动负向  ", "extra", "手动负向"),
            ("", "手动负向", "", "手动负向"),
        ];
        for (rolled, manual, extra, want) in cases {
            assert_eq!(pick_negative(rolled, manual, extra), want);
        }
    }

    #[test]
    fn apply_lora_triggers_matches_go() {
        let settings = GenerationSettings {
            loras: vec![
                super::super::state::LoraRef {
                    name: "a".to_owned(),
                    strength: 0.0,
                    clip_strength: 0.0,
                    trigger_words: "styleA, glitch".to_owned(),
                    auto_trigger: true,
                    disabled: false,
                },
                super::super::state::LoraRef {
                    name: "b".to_owned(),
                    strength: 0.0,
                    clip_strength: 0.0,
                    trigger_words: "styleB".to_owned(),
                    auto_trigger: false,
                    disabled: false,
                },
                super::super::state::LoraRef {
                    name: "c".to_owned(),
                    strength: 0.0,
                    clip_strength: 0.0,
                    trigger_words: "solo|styleC".to_owned(),
                    auto_trigger: true,
                    disabled: false,
                },
            ],
            ..Default::default()
        };
        assert_eq!(
            apply_lora_triggers(&settings, "1girl, solo, styleA"),
            "glitch, styleC, 1girl, solo, styleA"
        );
        assert_eq!(
            apply_lora_triggers(&GenerationSettings::default(), "1girl"),
            "1girl"
        );
    }

    #[test]
    fn history_error_and_images() {
        let entry: ComfyHistoryEntry = serde_json::from_str(
            r#"{"status":{"messages":[["execution_start",{"prompt_id":"x"}],["execution_error",{"exception_message":"[WinError 267] boom\n"}]]}}"#,
        )
        .unwrap();
        assert_eq!(entry.error_message(), "[WinError 267] boom");

        let entry: ComfyHistoryEntry = serde_json::from_str(
            r#"{"outputs":{"9":{"images":[{"filename":"a.png","subfolder":"NoobAI/2026-11-16","type":"output"}]}}}"#,
        )
        .unwrap();
        let images = extract_gen_images(&entry);
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].filename, "a.png");
        assert_eq!(images[0].kind, "output");
        let url = gen_image_url(&images[0]);
        assert!(url.starts_with("/api/gen/image?"));
        assert_eq!(
            url,
            "/api/gen/image?filename=a.png&subfolder=NoobAI%2F2026-11-16&type=output"
        );
    }
}
