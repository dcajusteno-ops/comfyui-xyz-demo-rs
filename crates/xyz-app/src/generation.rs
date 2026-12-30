//! S2.3 生成核心：提交工作流 → WS 进度/预览 → history 结果解析（对齐 `comfyClient.runPrompt` / `comfyResult.ts`）。

use std::sync::mpsc::Sender;
use std::time::Duration;

use egui::ColorImage;
use futures_util::StreamExt;
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;
use xyz_core::workflow::ComfyPrompt;

use crate::state::AppEvent;

#[derive(Debug, Clone, PartialEq)]
pub struct JobImage {
    pub filename: String,
    pub subfolder: String,
    pub kind: String,
    pub path: String,
    pub node_title: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JobMeta {
    pub label: String,
    pub width: i64,
    pub height: i64,
    pub steps: i64,
    pub seed: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JobResult {
    pub prompt_id: String,
    pub images: Vec<JobImage>,
    pub texts: Vec<String>,
    pub meta: Option<JobMeta>,
}

impl JobResult {
    pub fn title(&self) -> String {
        let Some(meta) = &self.meta else {
            return self.prompt_id.chars().take(8).collect();
        };
        let mut parts = vec![meta.label.clone()];
        if meta.width > 0 && meta.height > 0 {
            parts.push(format!("{}×{}", meta.width, meta.height));
        }
        if meta.steps > 0 {
            parts.push(format!("{} 步", meta.steps));
            parts.push(format!("seed {}", meta.seed));
        }
        parts.join(" · ")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DatasetCaps {
    pub save_text: bool,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub checkpoints: Vec<String>,
    pub samplers: Vec<String>,
    pub schedulers: Vec<String>,
    pub upscale_methods: Vec<String>,
    pub image_scale_methods: Vec<String>,
    pub detectors: Vec<String>,
    pub fonts: Vec<String>,
    pub unets: Vec<String>,
    pub clips: Vec<String>,
    pub clip_types: Vec<String>,
    pub vaes: Vec<String>,
    pub weight_dtypes: Vec<String>,
    pub clip_devices: Vec<String>,
    pub upscale_models: Vec<String>,
    pub wd_models: Vec<String>,
    pub wd_devices: Vec<String>,
    pub cl_models: Vec<String>,
    pub tipo_models: Vec<String>,
    pub tipo_devices: Vec<String>,
    pub tipo_lengths: Vec<String>,
    pub tipo_available: bool,
    pub skip_layer_available: bool,
    pub show_text_available: bool,
    pub resolution_selector_available: bool,
    pub moss_editorial_available: bool,
    pub moss_image_control_available: bool,
    pub moss_missing_nodes: Vec<String>,
    pub anima_caps: xyz_core::workflow::AnimaCaps,
    pub anima_missing_nodes: Vec<String>,
    pub dataset_caps: DatasetCaps,
    pub lora_settings: xyz_core::lora_manager::LoraManagerSettings,
    pub translation: xyz_core::translation::TranslationSettings,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            checkpoints: vec!["anything-v5-PrtRE.safetensors".to_owned()],
            samplers: vec![
                "euler_ancestral".to_owned(),
                "euler".to_owned(),
                "dpmpp_2m".to_owned(),
            ],
            schedulers: vec![
                "simple".to_owned(),
                "karras".to_owned(),
                "normal".to_owned(),
            ],
            upscale_methods: vec![
                "nearest-exact".to_owned(),
                "bilinear".to_owned(),
                "bicubic".to_owned(),
            ],
            image_scale_methods: vec![
                "nearest-exact".to_owned(),
                "bilinear".to_owned(),
                "area".to_owned(),
                "bicubic".to_owned(),
                "lanczos".to_owned(),
            ],
            detectors: vec![
                "bbox/hand_yolov8s.pt".to_owned(),
                "bbox/face_yolov8m.pt".to_owned(),
            ],
            fonts: vec!["default".to_owned()],
            unets: Vec::new(),
            clips: Vec::new(),
            clip_types: vec!["stable_diffusion".to_owned()],
            vaes: Vec::new(),
            weight_dtypes: vec![
                "default".to_owned(),
                "fp8_e4m3fn".to_owned(),
                "fp8_e4m3fn_fast".to_owned(),
                "fp8_e5m2".to_owned(),
            ],
            clip_devices: vec!["default".to_owned(), "cpu".to_owned()],
            upscale_models: Vec::new(),
            wd_models: vec!["wd-v1-4-moat-tagger-v2".to_owned()],
            wd_devices: vec!["GPU".to_owned(), "CPU".to_owned()],
            cl_models: vec!["cl_tagger/cl_tagger_1_02.onnx".to_owned()],
            tipo_models: vec![xyz_core::tipo::DEFAULT_TIPO_MODEL.to_owned()],
            tipo_devices: vec!["cpu".to_owned(), "cuda".to_owned()],
            tipo_lengths: vec![
                "very_short".to_owned(),
                "short".to_owned(),
                "long".to_owned(),
                "very_long".to_owned(),
            ],
            tipo_available: true,
            skip_layer_available: true,
            show_text_available: false,
            resolution_selector_available: true,
            moss_editorial_available: true,
            moss_image_control_available: true,
            moss_missing_nodes: Vec::new(),
            anima_caps: xyz_core::workflow::AnimaCaps::default(),
            anima_missing_nodes: Vec::new(),
            dataset_caps: DatasetCaps::default(),
            lora_settings: xyz_core::lora_manager::LoraManagerSettings::default(),
            translation: xyz_core::translation::TranslationSettings::default(),
        }
    }
}

fn read_combo(data: &Value, node: &str, input: &str, fallback: Vec<String>) -> Vec<String> {
    let entry = data.get(node).and_then(|n| n.get("input")).and_then(|i| {
        i.get("required")
            .and_then(|r| r.get(input))
            .or_else(|| i.get("optional").and_then(|r| r.get(input)))
    });
    let Some(entry) = entry else {
        return fallback;
    };
    if let Some(list) = entry.get(0).and_then(Value::as_array) {
        if entry.get(0).is_some_and(Value::is_array) {
            return list
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| v.to_string())
                })
                .collect();
        }
    }
    if let Some(options) = entry
        .get(1)
        .and_then(|m| m.get("options"))
        .and_then(Value::as_array)
    {
        return options
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| v.to_string())
            })
            .collect();
    }
    fallback
}

fn has_node_input(data: &Value, class: &str) -> bool {
    data.get(class)
        .and_then(|node| node.get("input"))
        .is_some_and(|input| !input.is_null())
}

/// 拉取下拉选项（`/comfy/api/object_info/<Class>`，与 `useOptions` 同源；阻塞版供后台线程调用）。
pub fn fetch_options_blocking(base: &str) -> Options {
    let Ok(client) = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    else {
        return Options::default();
    };
    let get = |class: &str| -> Option<Value> {
        let resp = client
            .get(format!("{base}/comfy/api/object_info/{class}"))
            .send()
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        resp.json::<Value>().ok()
    };
    let checkpoint = get("CheckpointLoaderSimple");
    let ksampler = get("KSampler");
    let image_scale = get("ImageScale");
    let latent_upscale = get("LatentUpscaleBy");
    let detector = get("UltralyticsDetectorProvider");
    let draw_text = get("DrawTextAdvanced");
    let unet = get("UNETLoader");
    let clip = get("CLIPLoader");
    let vae = get("VAELoader");
    let easy_hires = get("easy hiresFix");
    let upscale_loader = get("UpscaleModelLoader");
    let resize = get("ImageResizeKJv2");
    let cfg_zero = get("CFGZeroStar");
    let diff_diff = get("DifferentialDiffusion");
    let face_detailer = get("FaceDetailer");
    let detailer_each = get("DetailerForEach");
    let mask_to_segs = get("MaskToSEGS");
    let solid_mask = get("SolidMask");
    let sam_loader = get("SAMLoader");
    let wd14 = get("WD14Tagger|pysssss");
    let cl_tagger = get("cl_tagger_mira");
    let save_text_node = get("> Save Text");
    let tipo = get("TIPO");
    let skip_layer = get("SkipLayerGuidanceDiTSimple");
    let show_text = get("ShowText|pysssss");
    let resolution_selector = get("ResolutionSelector");
    let moss_editorial = get("MOSSEditorialBuilder");
    let moss_image_control = get("MOSSImageControl");
    let lora_loader = get("Lora Loader (LoraManager)");
    let lora_settings = client
        .get(format!("{base}/comfy/api/lm/settings"))
        .send()
        .ok()
        .filter(|resp| resp.status().is_success())
        .and_then(|resp| resp.json::<Value>().ok())
        .map(|value| xyz_core::lora_manager::normalize_lora_manager_settings(&value))
        .unwrap_or_default();
    let fallback = Options::default();
    let mut options = Options {
        checkpoints: checkpoint
            .as_ref()
            .map(|v| {
                read_combo(
                    v,
                    "CheckpointLoaderSimple",
                    "ckpt_name",
                    fallback.checkpoints.clone(),
                )
            })
            .unwrap_or_else(|| fallback.checkpoints.clone()),
        samplers: ksampler
            .as_ref()
            .map(|v| read_combo(v, "KSampler", "sampler_name", fallback.samplers.clone()))
            .unwrap_or_else(|| fallback.samplers.clone()),
        schedulers: ksampler
            .as_ref()
            .map(|v| read_combo(v, "KSampler", "scheduler", fallback.schedulers.clone()))
            .unwrap_or_else(|| fallback.schedulers.clone()),
        upscale_methods: latent_upscale
            .as_ref()
            .map(|v| {
                read_combo(
                    v,
                    "LatentUpscaleBy",
                    "upscale_method",
                    fallback.upscale_methods.clone(),
                )
            })
            .unwrap_or_else(|| fallback.upscale_methods.clone()),
        image_scale_methods: image_scale
            .as_ref()
            .map(|v| {
                read_combo(
                    v,
                    "ImageScale",
                    "upscale_method",
                    fallback.image_scale_methods.clone(),
                )
            })
            .unwrap_or_else(|| fallback.image_scale_methods.clone()),
        detectors: detector
            .as_ref()
            .map(|v| {
                read_combo(
                    v,
                    "UltralyticsDetectorProvider",
                    "model_name",
                    fallback.detectors.clone(),
                )
            })
            .unwrap_or_else(|| fallback.detectors.clone()),
        fonts: draw_text
            .as_ref()
            .map(|v| read_combo(v, "DrawTextAdvanced", "font", fallback.fonts.clone()))
            .unwrap_or_else(|| fallback.fonts.clone()),
        unets: unet
            .as_ref()
            .map(|v| read_combo(v, "UNETLoader", "unet_name", fallback.unets.clone()))
            .unwrap_or_else(|| fallback.unets.clone()),
        clips: clip
            .as_ref()
            .map(|v| read_combo(v, "CLIPLoader", "clip_name", fallback.clips.clone()))
            .unwrap_or_else(|| fallback.clips.clone()),
        clip_types: clip
            .as_ref()
            .map(|v| read_combo(v, "CLIPLoader", "type", fallback.clip_types.clone()))
            .unwrap_or_else(|| fallback.clip_types.clone()),
        vaes: vae
            .as_ref()
            .map(|v| read_combo(v, "VAELoader", "vae_name", fallback.vaes.clone()))
            .unwrap_or_else(|| fallback.vaes.clone()),
        weight_dtypes: unet
            .as_ref()
            .map(|v| {
                read_combo(
                    v,
                    "UNETLoader",
                    "weight_dtype",
                    fallback.weight_dtypes.clone(),
                )
            })
            .unwrap_or_else(|| fallback.weight_dtypes.clone()),
        clip_devices: clip
            .as_ref()
            .map(|v| read_combo(v, "CLIPLoader", "device", fallback.clip_devices.clone()))
            .unwrap_or_else(|| fallback.clip_devices.clone()),
        upscale_models: {
            let mut models: Vec<String> = Vec::new();
            for (info, class) in [
                (easy_hires.as_ref(), "easy hiresFix"),
                (upscale_loader.as_ref(), "UpscaleModelLoader"),
            ] {
                if let Some(v) = info {
                    for model in read_combo(v, class, "model_name", Vec::new()) {
                        if !models.contains(&model) {
                            models.push(model);
                        }
                    }
                }
            }
            models
        },
        wd_models: wd14
            .as_ref()
            .map(|v| read_combo(v, "WD14Tagger|pysssss", "model", fallback.wd_models.clone()))
            .unwrap_or_else(|| fallback.wd_models.clone()),
        wd_devices: wd14
            .as_ref()
            .map(|v| {
                read_combo(
                    v,
                    "WD14Tagger|pysssss",
                    "device",
                    fallback.wd_devices.clone(),
                )
            })
            .unwrap_or_else(|| fallback.wd_devices.clone()),
        cl_models: cl_tagger
            .as_ref()
            .map(|v| {
                read_combo(
                    v,
                    "cl_tagger_mira",
                    "model_name",
                    fallback.cl_models.clone(),
                )
            })
            .unwrap_or_else(|| fallback.cl_models.clone()),
        tipo_models: tipo
            .as_ref()
            .map(|v| read_combo(v, "TIPO", "tipo_model", fallback.tipo_models.clone()))
            .unwrap_or_else(|| fallback.tipo_models.clone()),
        tipo_devices: tipo
            .as_ref()
            .map(|v| read_combo(v, "TIPO", "device", fallback.tipo_devices.clone()))
            .unwrap_or_else(|| fallback.tipo_devices.clone()),
        tipo_lengths: tipo
            .as_ref()
            .map(|v| read_combo(v, "TIPO", "tag_length", fallback.tipo_lengths.clone()))
            .unwrap_or_else(|| fallback.tipo_lengths.clone()),
        tipo_available: tipo
            .as_ref()
            .map(|v| has_node_input(v, "TIPO"))
            .unwrap_or(true),
        skip_layer_available: skip_layer
            .as_ref()
            .map(|v| has_node_input(v, "SkipLayerGuidanceDiTSimple"))
            .unwrap_or(true),
        show_text_available: show_text
            .as_ref()
            .is_some_and(|v| has_node_input(v, "ShowText|pysssss")),
        resolution_selector_available: resolution_selector
            .as_ref()
            .map(|v| has_node_input(v, "ResolutionSelector"))
            .unwrap_or(true),
        moss_editorial_available: moss_editorial
            .as_ref()
            .is_some_and(|v| has_node_input(v, "MOSSEditorialBuilder")),
        moss_image_control_available: moss_image_control
            .as_ref()
            .is_some_and(|v| has_node_input(v, "MOSSImageControl")),
        moss_missing_nodes: {
            let required: [(&str, Option<&Value>); 4] = [
                ("UNETLoader", unet.as_ref()),
                ("CLIPLoader", clip.as_ref()),
                ("VAELoader", vae.as_ref()),
                ("Lora Loader (LoraManager)", lora_loader.as_ref()),
            ];
            required
                .iter()
                .filter(|(name, info)| info.is_some_and(|v| !has_node_input(v, name)))
                .map(|(name, _)| (*name).to_owned())
                .collect()
        },
        anima_caps: xyz_core::workflow::AnimaCaps {
            use_easy_hires_fix: easy_hires
                .as_ref()
                .map(|v| has_node_input(v, "easy hiresFix"))
                .unwrap_or(true),
            use_image_resize_kjv2: resize
                .as_ref()
                .map(|v| has_node_input(v, "ImageResizeKJv2"))
                .unwrap_or(true),
        },
        anima_missing_nodes: {
            let required: [(&str, Option<&Value>); 13] = [
                ("UNETLoader", unet.as_ref()),
                ("CLIPLoader", clip.as_ref()),
                ("VAELoader", vae.as_ref()),
                ("CFGZeroStar", cfg_zero.as_ref()),
                ("DifferentialDiffusion", diff_diff.as_ref()),
                ("FaceDetailer", face_detailer.as_ref()),
                ("DetailerForEach", detailer_each.as_ref()),
                ("MaskToSEGS", mask_to_segs.as_ref()),
                ("SolidMask", solid_mask.as_ref()),
                ("UltralyticsDetectorProvider", detector.as_ref()),
                ("SAMLoader", sam_loader.as_ref()),
                ("easy hiresFix", easy_hires.as_ref()),
                ("ImageResizeKJv2", resize.as_ref()),
            ];
            required
                .iter()
                .filter(|(name, info)| info.is_some_and(|v| !has_node_input(v, name)))
                .map(|(name, _)| (*name).to_owned())
                .collect()
        },
        dataset_caps: DatasetCaps {
            save_text: save_text_node
                .as_ref()
                .is_some_and(|v| has_node_input(v, "> Save Text")),
        },
        lora_settings,
        translation: xyz_core::translation::TranslationSettings::default(),
    };
    if options.checkpoints.is_empty() {
        options.checkpoints = fallback.checkpoints;
    }
    if options.samplers.is_empty() {
        options.samplers = fallback.samplers;
    }
    if options.schedulers.is_empty() {
        options.schedulers = fallback.schedulers;
    }
    if options.fonts.is_empty() {
        options.fonts = fallback.fonts;
    }
    if options.clip_types.is_empty() {
        options.clip_types = fallback.clip_types;
    }
    if options.wd_models.is_empty() {
        options.wd_models = fallback.wd_models;
    }
    if options.wd_devices.is_empty() {
        options.wd_devices = fallback.wd_devices;
    }
    if options.cl_models.is_empty() {
        options.cl_models = fallback.cl_models;
    }
    if options.weight_dtypes.is_empty() {
        options.weight_dtypes = fallback.weight_dtypes;
    }
    if options.clip_devices.is_empty() {
        options.clip_devices = fallback.clip_devices;
    }
    if options.tipo_models.is_empty() {
        options.tipo_models = fallback.tipo_models;
    }
    if options.tipo_devices.is_empty() {
        options.tipo_devices = fallback.tipo_devices;
    }
    if options.tipo_lengths.is_empty() {
        options.tipo_lengths = fallback.tipo_lengths;
    }
    options
}

fn view_path(filename: &str, subfolder: &str, kind: &str) -> String {
    let mut path = format!(
        "/comfy/api/view?filename={}&type={}",
        xyz_core::exampleimages::query_escape(filename),
        xyz_core::exampleimages::query_escape(kind)
    );
    if !subfolder.is_empty() {
        path.push_str(&format!(
            "&subfolder={}",
            xyz_core::exampleimages::query_escape(subfolder)
        ));
    }
    path
}

fn push_text_value(texts: &mut Vec<String>, value: &Value) {
    match value {
        Value::Array(items) => {
            let valid: Vec<&Value> = items
                .iter()
                .filter(|v| v.is_string() || v.is_number())
                .collect();
            if valid.is_empty() {
                return;
            }
            let all_single_chars = valid.len() > 1
                && valid
                    .iter()
                    .all(|v| v.as_str().is_some_and(|s| s.chars().count() == 1));
            if all_single_chars {
                let joined: String = valid
                    .iter()
                    .filter_map(|v| v.as_str())
                    .collect::<Vec<_>>()
                    .join("");
                texts.push(joined);
            } else {
                for item in valid {
                    texts.push(match item {
                        Value::String(s) => s.clone(),
                        other => other.to_string(),
                    });
                }
            }
        }
        Value::String(s) => {
            if !s.trim().is_empty() {
                texts.push(s.clone());
            }
        }
        Value::Number(n) => {
            let s = n.to_string();
            if !s.trim().is_empty() {
                texts.push(s);
            }
        }
        _ => {}
    }
}

fn collect_texts(output: &Value) -> Vec<String> {
    let mut texts = Vec::new();
    if let Some(obj) = output.as_object() {
        for key in ["text", "texts", "STRING", "string", "tags", "csv"] {
            if let Some(value) = obj.get(key) {
                push_text_value(&mut texts, value);
            }
        }
        if texts.is_empty() {
            for value in obj.values() {
                push_text_value(&mut texts, value);
            }
        }
    }
    texts
}

/// 解析 history（对齐 `extractHistory` + `collectNodeImages` / `collectNodeTexts` / `mergeJobResult`）。
pub fn parse_history(prompt_id: &str, history: &Value, meta: Option<&JobMeta>) -> JobResult {
    let entry = history.get(prompt_id);
    let prompt_defs = entry
        .and_then(|e| e.get("prompt"))
        .and_then(|p| p.get(2))
        .and_then(Value::as_object);
    let mut images: Vec<JobImage> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    if let Some(outputs) = entry
        .and_then(|e| e.get("outputs"))
        .and_then(Value::as_object)
    {
        for (node_id, output) in outputs {
            let node_title = prompt_defs
                .and_then(|defs| defs.get(node_id))
                .and_then(|n| n.get("_meta"))
                .and_then(|m| m.get("title"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            if let Some(list) = output.get("images").and_then(Value::as_array) {
                for image in list {
                    let Some(filename) = image.get("filename").and_then(Value::as_str) else {
                        continue;
                    };
                    let subfolder = image
                        .get("subfolder")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let kind = image
                        .get("type")
                        .and_then(Value::as_str)
                        .unwrap_or("output")
                        .to_owned();
                    let path = view_path(filename, &subfolder, &kind);
                    if images.iter().any(|existing| existing.path == path) {
                        continue;
                    }
                    images.push(JobImage {
                        filename: filename.to_owned(),
                        subfolder,
                        kind,
                        path,
                        node_title: node_title.clone(),
                    });
                }
            }
            for text in collect_texts(output) {
                if !texts.contains(&text) {
                    texts.push(text);
                }
            }
        }
    }
    JobResult {
        prompt_id: prompt_id.to_owned(),
        images,
        texts,
        meta: meta.cloned(),
    }
}

fn node_title(prompt: &ComfyPrompt, node_id: &str) -> String {
    prompt
        .get(node_id)
        .and_then(|n| n.meta.as_ref())
        .map(|m| m.title.clone())
        .unwrap_or_else(|| node_id.to_owned())
}

/// 提交并等待一次生成（在 tokio runtime 上运行；事件通过 `AppEvent::Gen` 回传）。
pub fn spawn_generation(
    handle: &tokio::runtime::Handle,
    base: String,
    prompt: ComfyPrompt,
    meta: JobMeta,
    tx: Sender<AppEvent>,
    ctx: egui::Context,
) {
    handle.spawn(async move {
        let send = |event: GenEvent| {
            let _ = tx.send(AppEvent::Gen(event));
            ctx.request_repaint();
        };
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .expect("build gen client");
        let client_id = uuid::Uuid::new_v4().to_string();
        let ws_base = base
            .replacen("http://", "ws://", 1)
            .replacen("https://", "wss://", 1);
        let ws_url = format!("{ws_base}/comfy/ws?clientId={client_id}");
        let (mut socket, _) = match tokio_tungstenite::connect_async(ws_url.as_str()).await {
            Ok(pair) => pair,
            Err(err) => {
                send(GenEvent::Failed(format!("无法连接 ComfyUI WebSocket：{err}")));
                return;
            }
        };
        let payload = json!({ "prompt": prompt, "client_id": client_id });
        let submitted = match http
            .post(format!("{base}/comfy/api/prompt"))
            .json(&payload)
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => resp.json::<Value>().await.ok(),
            Ok(resp) => {
                let status = resp.status().as_u16();
                let body = resp.text().await.unwrap_or_default();
                send(GenEvent::Failed(format!(
                    "提交失败 HTTP {status}: {}",
                    body.trim()
                )));
                return;
            }
            Err(err) => {
                send(GenEvent::Failed(format!("提交失败：{err}")));
                return;
            }
        };
        let prompt_id = submitted
            .as_ref()
            .and_then(|v| v.get("prompt_id"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if prompt_id.is_empty() {
            send(GenEvent::Failed("ComfyUI 没有返回 prompt_id".to_owned()));
            return;
        }
        send(GenEvent::Submitted {
            prompt_id: prompt_id.clone(),
        });

        let mut poll = tokio::time::interval(Duration::from_secs(1));
        let mut finished = false;
        while !finished {
            tokio::select! {
                message = socket.next() => {
                    match message {
                        Some(Ok(Message::Text(text))) => {
                            let Ok(value) = serde_json::from_str::<Value>(&text) else { continue };
                            let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
                            let data = value.get("data").cloned().unwrap_or(Value::Null);
                            let data_prompt = data.get("prompt_id").and_then(Value::as_str).unwrap_or("");
                            match kind {
                                "progress" => {
                                    let node = data.get("node").and_then(Value::as_str).map(str::to_owned);
                                    let title = node.as_deref().map(|n| node_title(&prompt, n));
                                    send(GenEvent::Progress {
                                        prompt_id: prompt_id.clone(),
                                        node,
                                        value: data.get("value").and_then(Value::as_f64).unwrap_or(0.0),
                                        max: data.get("max").and_then(Value::as_f64).unwrap_or(1.0).max(1.0),
                                        label: title.map(|t| format!("绘图: {t}")).unwrap_or_else(|| "绘图中".to_owned()),
                                    });
                                }
                                "executing" if data_prompt == prompt_id => {
                                    let node = data.get("node").and_then(Value::as_str).map(str::to_owned);
                                    if let Some(node_id) = &node {
                                        let title = node_title(&prompt, node_id);
                                        send(GenEvent::Progress {
                                            prompt_id: prompt_id.clone(),
                                            node: node.clone(),
                                            value: 0.0,
                                            max: 1.0,
                                            label: format!("正在执行 {title}"),
                                        });
                                    } else {
                                        finished = true;
                                    }
                                }
                                "execution_interrupted" if data_prompt == prompt_id => {
                                    send(GenEvent::Interrupted);
                                    return;
                                }
                                "execution_error" if data_prompt == prompt_id => {
                                    let message = data
                                        .get("exception_message")
                                        .and_then(Value::as_str)
                                        .unwrap_or("ComfyUI 执行失败")
                                        .to_owned();
                                    send(GenEvent::Failed(message));
                                    return;
                                }
                                _ => {}
                            }
                        }
                        Some(Ok(Message::Binary(bytes))) => {
                            if bytes.len() > 8 {
                                let image_type = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
                                let _ = image_type;
                                if let Ok(image) = xyz_media::decode_image(&bytes[8..]) {
                                    send(GenEvent::Preview { image });
                                }
                            }
                        }
                        Some(Ok(Message::Close(_))) | None | Some(Err(_)) => {
                            finished = true;
                        }
                        _ => {}
                    }
                }
                _ = poll.tick() => {
                    if let Ok(resp) = http.get(format!("{base}/comfy/api/history/{prompt_id}")).send().await {
                        if let Ok(history) = resp.json::<Value>().await {
                            let has_outputs = history
                                .get(&prompt_id)
                                .and_then(|e| e.get("outputs"))
                                .and_then(Value::as_object)
                                .is_some_and(|o| !o.is_empty());
                            if has_outputs {
                                finished = true;
                            }
                        }
                    }
                }
            }
        }
        let mut result = JobResult {
            prompt_id: prompt_id.clone(),
            images: Vec::new(),
            texts: Vec::new(),
            meta: Some(meta.clone()),
        };
        for _ in 0..60 {
            if let Ok(resp) = http.get(format!("{base}/comfy/api/history/{prompt_id}")).send().await {
                if let Ok(history) = resp.json::<Value>().await {
                    let parsed = parse_history(&prompt_id, &history, Some(&meta));
                    if !parsed.images.is_empty() || !parsed.texts.is_empty() {
                        result = parsed;
                        break;
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        send(GenEvent::Completed { result });
    });
}

#[derive(Debug, Clone)]
pub enum GenEvent {
    Submitted {
        prompt_id: String,
    },
    Progress {
        prompt_id: String,
        node: Option<String>,
        value: f64,
        max: f64,
        label: String,
    },
    Preview {
        image: ColorImage,
    },
    Completed {
        result: JobResult,
    },
    Interrupted,
    Failed(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_history_images_and_texts() {
        let history = json!({
            "p1": {
                "prompt": [0, "p1", {"9": {"_meta": {"title": "Save Image"}}, "10": {"_meta": {"title": "Tagger"}}}],
                "outputs": {
                    "9": {"images": [
                        {"filename": "a.png", "subfolder": "sub", "type": "output"},
                        {"filename": "a.png", "subfolder": "sub", "type": "output"}
                    ]},
                    "10": {"tags": ["1girl", "solo"], "text": "1girl, solo"}
                }
            }
        });
        let result = parse_history("p1", &history, None);
        assert_eq!(result.images.len(), 1);
        assert_eq!(result.images[0].filename, "a.png");
        assert_eq!(result.images[0].node_title.as_deref(), Some("Save Image"));
        assert_eq!(
            result.images[0].path,
            "/comfy/api/view?filename=a.png&type=output&subfolder=sub"
        );
        assert_eq!(result.texts, vec!["1girl, solo", "1girl", "solo"]);
    }

    #[test]
    fn single_char_arrays_join() {
        let history = json!({"p": {"outputs": {"1": {"text": ["a", "b", "c"]}}}});
        let result = parse_history("p", &history, None);
        assert_eq!(result.texts, vec!["abc"]);
    }

    #[test]
    fn read_combo_handles_old_and_new_formats() {
        let old = json!({"N": {"input": {"required": {"x": [["a", "b"]]}}}});
        assert_eq!(read_combo(&old, "N", "x", vec![]), vec!["a", "b"]);
        let new = json!({"N": {"input": {"required": {"x": ["COMBO", {"options": ["c", "d"]}]}}}});
        assert_eq!(read_combo(&new, "N", "x", vec![]), vec!["c", "d"]);
        assert_eq!(
            read_combo(&new, "N", "missing", vec!["z".into()]),
            vec!["z"]
        );
    }

    #[test]
    fn job_title_formats_meta() {
        let result = JobResult {
            prompt_id: "abcdef123456".to_owned(),
            images: vec![],
            texts: vec![],
            meta: Some(JobMeta {
                label: "默认生图".to_owned(),
                width: 832,
                height: 1216,
                steps: 20,
                seed: 42,
            }),
        };
        assert_eq!(result.title(), "默认生图 · 832×1216 · 20 步 · seed 42");
    }
}

#[cfg(test)]
mod worker_tests {
    use super::*;
    use axum::extract::ws::WebSocketUpgrade;
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use std::sync::mpsc::channel;

    async fn mock_prompt() -> Json<Value> {
        Json(json!({"prompt_id": "p1"}))
    }

    async fn mock_history() -> Json<Value> {
        Json(json!({
            "p1": {
                "prompt": [0, "p1", {"9": {"_meta": {"title": "Save Image"}}}],
                "outputs": {"9": {"images": [{"filename": "a.png", "subfolder": "", "type": "output"}]}}
            }
        }))
    }

    async fn mock_view() -> Vec<u8> {
        let img = image::RgbaImage::from_pixel(2, 2, image::Rgba([255, 0, 0, 255]));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    async fn mock_ws(ws: WebSocketUpgrade) -> axum::response::Response {
        ws.on_upgrade(|mut socket| async move {
            use axum::extract::ws::Message as AxumMessage;
            let _ = socket
                .send(AxumMessage::Text(
                    json!({"type": "progress", "data": {"value": 1, "max": 2, "node": "6", "prompt_id": "p1"}})
                        .to_string()
                        .into(),
                ))
                .await;
            let _ = socket
                .send(AxumMessage::Text(
                    json!({"type": "executing", "data": {"node": null, "prompt_id": "p1"}})
                        .to_string()
                        .into(),
                ))
                .await;
            tokio::time::sleep(Duration::from_millis(200)).await;
        })
    }

    #[test]
    fn worker_submits_streams_progress_and_returns_result() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let listener = runtime.block_on(async {
            tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .unwrap()
        });
        let port = listener.local_addr().unwrap().port();
        let router = Router::new()
            .route("/comfy/api/prompt", post(mock_prompt))
            .route("/comfy/api/history/p1", get(mock_history))
            .route("/comfy/api/view", get(mock_view))
            .route("/comfy/ws", get(mock_ws));
        runtime.spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        let (tx, rx) = channel();
        let ctx = egui::Context::default();
        let mut prompt = ComfyPrompt::new();
        prompt.insert(
            "6".to_owned(),
            xyz_core::workflow::WfNode {
                class_type: "KSampler".to_owned(),
                inputs: serde_json::Map::new(),
                meta: Some(xyz_core::workflow::WfMeta {
                    title: "KSampler".to_owned(),
                }),
            },
        );
        let meta = JobMeta {
            label: "默认生图".to_owned(),
            width: 832,
            height: 1216,
            steps: 20,
            seed: 42,
        };
        spawn_generation(
            runtime.handle(),
            format!("http://127.0.0.1:{port}"),
            prompt,
            meta,
            tx,
            ctx,
        );
        let mut events = Vec::new();
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        let mut completed = None;
        while std::time::Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(AppEvent::Gen(event)) => {
                    if let GenEvent::Completed { result } = &event {
                        completed = Some(result.clone());
                        break;
                    }
                    events.push(event);
                }
                Ok(_) => {}
                Err(_) => {}
            }
        }
        let result = completed.expect("generation completed");
        assert_eq!(result.prompt_id, "p1");
        assert_eq!(result.images.len(), 1);
        assert_eq!(result.images[0].filename, "a.png");
        assert_eq!(result.meta.as_ref().unwrap().label, "默认生图");
        assert!(events
            .iter()
            .any(|e| matches!(e, GenEvent::Submitted { prompt_id } if prompt_id == "p1")));
        assert!(events.iter().any(|e| matches!(
            e,
            GenEvent::Progress { label, .. } if label.contains("KSampler")
        )));
    }
}
