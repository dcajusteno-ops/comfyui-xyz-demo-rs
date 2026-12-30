//! NoobAI 标签抽取独立服务（对齐 `internal/noobai/{server,service,comfy,lora,progress,generation}.go`）：
//! 绑定 127.0.0.1:9135–9145，提供 `/api/*`、`/theme.js` 与内嵌前端静态资源。

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::any;
use axum::Router;
use futures_util::StreamExt;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Map, Value};

use xyz_comfy::client::{status_text, ComfyClient};
use xyz_core::exampleimages::query_escape;
use xyz_core::gojson::escape_html_json;
use xyz_core::noobai::assets;
use xyz_core::noobai::dataset::{Artist, Dataset, OutfitsResponse};
use xyz_core::noobai::engine::Engine;
use xyz_core::noobai::lora::{
    clean_trigger_words, lora_base_name, lora_preview_path, lora_rel_path, lora_stem,
    normalize_lora_name, LoraListItem, LoraMeta, LORA_MAX_PAGES, LORA_META_TTL_SECS,
};
use xyz_core::noobai::lora_words::read_safetensors_trigger_words;
use xyz_core::noobai::progress::ProgressTracker;
use xyz_core::noobai::state::{
    load_generation_settings, load_settings, load_state, normalize_generation_settings,
    parse_generation_patch, parse_settings_patch, save_generation_settings, save_settings,
    save_state, GenImage, GenJob, GenJobPayload, GenerationSettings, Settings,
    State as NoobaiState, GEN_HISTORY_MAX,
};
use xyz_core::noobai::util::{atoi_prefix, dedupe, split_tags};
use xyz_core::noobai::workflow::{
    apply_lora_triggers, build_noobai_workflow, extract_enum, extract_gen_images, gen_image_url,
    now_rfc3339, pick_negative, ComfyHistoryEntry,
};

use crate::query::query_get;
use crate::storage::send_json;

const THEME_JS: &str = include_str!("noobai_theme.js");
const NOOBAI_SERVICE_PORT_BASE: u16 = 9135;
const NOOBAI_SERVICE_PORT_MAX: u16 = 9145;
const GEN_OPTIONS_TTL: Duration = Duration::from_secs(60);
const GEN_WAIT_DEADLINE: Duration = Duration::from_secs(15 * 60);
const GEN_POLL_INTERVAL: Duration = Duration::from_millis(700);
const THUMB_CDN_COMMIT: &str = "1c4bf5bde9acba5b54396f0bdc9807f09b68bf9c";

pub type OpenUrl = Arc<dyn Fn(&str) -> Result<(), String> + Send + Sync>;

#[derive(Default, Clone)]
struct GenOptions {
    checkpoints: Vec<String>,
    samplers: Vec<String>,
    schedulers: Vec<String>,
    loras: Vec<String>,
}

struct GenOptionsCache {
    options: GenOptions,
    at: Option<Instant>,
}

struct LoraMetaCache {
    items: Vec<LoraMeta>,
    at: Option<Instant>,
}

pub struct NoobaiServer {
    ds: Arc<Dataset>,
    engine: Mutex<Engine>,
    settings: Mutex<Settings>,
    settings_path: PathBuf,
    gen_settings: Mutex<GenerationSettings>,
    gen_settings_path: PathBuf,
    gen_job: Mutex<GenJob>,
    gen_stop: AtomicBool,
    gen_options: Mutex<GenOptionsCache>,
    lora_meta: Mutex<LoraMetaCache>,
    lora_words: Mutex<HashMap<String, Vec<String>>>,
    progress: Arc<ProgressTracker>,
    comfy: Option<Arc<ComfyClient>>,
    image_manager_url: String,
    data_root: PathBuf,
    open_url: Option<OpenUrl>,
    http: reqwest::Client,
}

impl NoobaiServer {
    pub fn new(
        data_root: PathBuf,
        comfy_url: &str,
        image_manager_url: String,
        open_url: Option<OpenUrl>,
    ) -> Result<Arc<Self>, String> {
        let ds = Arc::new(Dataset::load()?);
        let state_path = data_root.join("noobai-state.json");
        let state = load_state(&state_path);
        let settings_path = data_root.join("noobai-settings.json");
        let settings = load_settings(&settings_path);
        let gen_settings_path = data_root.join("noobai-generation.json");
        let gen_settings = load_generation_settings(&gen_settings_path);
        let save_path = state_path.clone();
        let engine = Engine::new(
            ds.clone(),
            state,
            Some(Box::new(move |next: &NoobaiState| {
                save_state(&save_path, next)
            })),
        );
        let comfy = if !comfy_url.trim().is_empty() {
            Some(Arc::new(ComfyClient::new(comfy_url)))
        } else {
            None
        };
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .expect("build thumb client");
        Ok(Arc::new(Self {
            ds,
            engine: Mutex::new(engine),
            settings: Mutex::new(settings),
            settings_path,
            gen_settings: Mutex::new(gen_settings),
            gen_settings_path,
            gen_job: Mutex::new(GenJob::default()),
            gen_stop: AtomicBool::new(false),
            gen_options: Mutex::new(GenOptionsCache {
                options: GenOptions::default(),
                at: None,
            }),
            lora_meta: Mutex::new(LoraMetaCache {
                items: Vec::new(),
                at: None,
            }),
            lora_words: Mutex::new(HashMap::new()),
            progress: Arc::new(ProgressTracker::new()),
            comfy,
            image_manager_url,
            data_root,
            open_url,
            http,
        }))
    }

    pub fn dataset(&self) -> &Arc<Dataset> {
        &self.ds
    }

    fn current_settings(&self) -> Settings {
        self.settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn current_gen_settings(&self) -> GenerationSettings {
        self.gen_settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn update_gen_settings(&self, settings: GenerationSettings) -> Result<(), String> {
        let settings = normalize_generation_settings(settings);
        *self.gen_settings.lock().unwrap_or_else(|e| e.into_inner()) = settings.clone();
        save_generation_settings(&self.gen_settings_path, &settings)
    }

    fn snapshot_gen_job(&self) -> GenJob {
        let mut job = self
            .gen_job
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if job.status == "running" && !job.prompt_id.is_empty() {
            if let Some((value, total, node)) = self.progress.snapshot(&job.prompt_id) {
                job.progress_value = i64::from(value);
                job.progress_node = node;
                if job.progress_total <= 0 && total > 0 {
                    job.progress_total = i64::from(total);
                }
            }
        }
        job
    }

    fn update_gen_job(&self, f: impl FnOnce(&mut GenJob)) {
        let mut job = self.gen_job.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut job);
    }

    fn stop_requested(&self) -> bool {
        self.gen_stop.load(Ordering::SeqCst)
    }

    fn finish_gen_job(&self, status: &str, message: &str) {
        let mut job = self.gen_job.lock().unwrap_or_else(|e| e.into_inner());
        job.status = status.to_owned();
        job.message = message.to_owned();
        if status == "done" && job.progress_total > 0 {
            job.progress_value = job.progress_total;
        }
    }

    fn fail_gen_job(&self, message: &str) {
        let mut job = self.gen_job.lock().unwrap_or_else(|e| e.into_inner());
        job.status = "error".to_owned();
        job.error = message.to_owned();
        job.message = message.to_owned();
    }

    /// 把面板设置作为默认值，再用请求体覆盖（对齐 Go `rollParams`）。
    fn roll_params(&self, body: Option<&Map<String, Value>>) -> Map<String, Value> {
        let settings = self.current_settings();
        let mut params = Map::new();
        params.insert("nsfw_level".to_owned(), json!(settings.nsfw_level));
        params.insert("seed".to_owned(), json!(settings.seed));
        params.insert("tag_cap".to_owned(), json!(settings.tag_cap));
        params.insert("base_prob".to_owned(), json!(settings.base_prob));
        params.insert(
            "quality_profile".to_owned(),
            json!(settings.quality_profile),
        );
        params.insert("extra_body".to_owned(), json!(settings.extra_body));
        params.insert("outfit_style".to_owned(), json!(settings.outfit_style));
        params.insert("artist_style".to_owned(), json!(settings.artist_style));
        params.insert("artist_pick".to_owned(), json!(settings.artist_pick));
        params.insert(
            "selected_artists".to_owned(),
            json!(settings.selected_artists),
        );
        params.insert("force_artist".to_owned(), json!(settings.force_artist));
        params.insert("artist_scope".to_owned(), json!(settings.artist_scope));
        params.insert(
            "appearance_follow".to_owned(),
            json!(settings.appearance_follow),
        );
        params.insert("role_pick".to_owned(), json!(settings.role_pick));
        params.insert("scene_pick".to_owned(), json!(settings.scene_pick));
        params.insert("pick_pool_mode".to_owned(), json!(settings.pick_pool_mode));
        params.insert("pick_pool_ids".to_owned(), json!(settings.pick_pool_ids));
        params.insert(
            "appearance_mode".to_owned(),
            json!(settings.appearance_mode),
        );
        params.insert(
            "negative_profile".to_owned(),
            json!(settings.negative_profile),
        );
        params.insert("negative_extra".to_owned(), json!(settings.negative_extra));
        params.insert("rating_tag".to_owned(), json!(settings.rating_tag));
        params.insert("outfit_prob".to_owned(), json!(settings.outfit_prob));
        params.insert("avoid_repeat".to_owned(), json!(settings.avoid_repeat));
        params.insert("selected_roles".to_owned(), json!(settings.selected_roles));
        params.insert("weights_json".to_owned(), json!(settings.weights_json));
        params.insert("lock_fields".to_owned(), json!(settings.lock_fields));
        params.insert(
            "disabled_sections".to_owned(),
            json!(settings.disabled_sections),
        );
        if let Some(body) = body {
            for (key, value) in body {
                params.insert(key.clone(), value.clone());
            }
        }
        params
    }

    // ── ComfyUI 选项 / LoRA 元数据 ─────────────────────────────────────

    async fn load_gen_options(&self, force: bool) -> (GenOptions, Option<String>) {
        {
            let cache = self.gen_options.lock().unwrap_or_else(|e| e.into_inner());
            if !force
                && !cache.options.checkpoints.is_empty()
                && cache.at.is_some_and(|at| at.elapsed() < GEN_OPTIONS_TTL)
            {
                return (cache.options.clone(), None);
            }
        }
        let Some(comfy) = self.comfy.clone() else {
            return (
                GenOptions::default(),
                Some("未配置 ComfyUI 地址".to_owned()),
            );
        };
        let fut = async {
            let mut options = GenOptions::default();
            let mut problems: Vec<String> = Vec::new();
            match comfy.object_info("CheckpointLoaderSimple").await {
                Ok(required) => options.checkpoints = extract_enum(required.get("ckpt_name")),
                Err(err) => problems.push(err),
            }
            match comfy.object_info("KSampler").await {
                Ok(required) => {
                    options.samplers = extract_enum(required.get("sampler_name"));
                    options.schedulers = extract_enum(required.get("scheduler"));
                }
                Err(err) => problems.push(err),
            }
            match comfy.object_info("LoraLoader").await {
                Ok(required) => options.loras = extract_enum(required.get("lora_name")),
                Err(err) => problems.push(err),
            }
            (options, problems)
        };
        let (options, mut problems) = match tokio::time::timeout(Duration::from_secs(8), fut).await
        {
            Ok(value) => value,
            Err(_) => (
                GenOptions::default(),
                vec!["context deadline exceeded".to_owned()],
            ),
        };
        if options.checkpoints.is_empty() {
            if problems.is_empty() {
                problems.push("ComfyUI 未返回可用 checkpoint".to_owned());
            }
            return (options, Some(problems.join("；")));
        }
        let mut cache = self.gen_options.lock().unwrap_or_else(|e| e.into_inner());
        cache.options = options.clone();
        cache.at = Some(Instant::now());
        (options, None)
    }

    async fn collect_lora_index(
        &self,
        index: &mut HashMap<String, LoraListItem>,
    ) -> Result<(), String> {
        let Some(comfy) = self.comfy.clone() else {
            return Err("未配置 ComfyUI 地址".to_owned());
        };
        let fut = async {
            for page in 1..=LORA_MAX_PAGES {
                let payload = match comfy.lora_list_page(page).await {
                    Ok(payload) => payload,
                    Err(err) => {
                        if page == 1 {
                            return Err(format!("LoRA 管理器不可用：{err}"));
                        }
                        break;
                    }
                };
                for item in &payload.items {
                    let rel = lora_rel_path(&item.file_path);
                    if !rel.is_empty() {
                        index.insert(rel.to_lowercase(), item.clone());
                    }
                    if !item.file_name.is_empty() {
                        index.insert(format!("#{}", item.file_name.to_lowercase()), item.clone());
                    }
                }
                if payload.items.is_empty()
                    || (payload.total_pages > 0 && page >= payload.total_pages)
                {
                    break;
                }
            }
            Ok(())
        };
        match tokio::time::timeout(Duration::from_secs(12), fut).await {
            Ok(result) => result,
            Err(_) => Err("context deadline exceeded".to_owned()),
        }
    }

    async fn load_lora_meta(&self, force: bool) -> (Vec<LoraMeta>, Option<String>) {
        {
            let cache = self.lora_meta.lock().unwrap_or_else(|e| e.into_inner());
            if !force
                && !cache.items.is_empty()
                && cache
                    .at
                    .is_some_and(|at| at.elapsed() < Duration::from_secs(LORA_META_TTL_SECS))
            {
                return (cache.items.clone(), None);
            }
        }
        let (options, _) = self.load_gen_options(false).await;
        if options.loras.is_empty() {
            return (Vec::new(), Some("ComfyUI 未返回 LoRA 列表".to_owned()));
        }
        let mut index: HashMap<String, LoraListItem> = HashMap::new();
        let warn = if self.comfy.is_none() {
            Some("未配置 ComfyUI 地址".to_owned())
        } else {
            self.collect_lora_index(&mut index).await.err()
        };
        let mut items: Vec<LoraMeta> = Vec::with_capacity(options.loras.len());
        for name in &options.loras {
            let mut meta = LoraMeta {
                name: name.clone(),
                display_name: lora_base_name(name),
                base_model: String::new(),
                folder: String::new(),
                size: 0,
                preview: String::new(),
                nsfw_level: 0,
                trigger_words: None,
                source_path: String::new(),
            };
            let mut found = index.get(&normalize_lora_name(name).to_lowercase());
            if found.is_none() {
                found = index.get(&format!("#{}", lora_stem(name).to_lowercase()));
            }
            if let Some(item) = found {
                if !item.model_name.trim().is_empty() {
                    meta.display_name = item.model_name.clone();
                }
                meta.base_model = item.base_model.clone();
                meta.folder = item.folder.clone();
                meta.size = item.file_size;
                meta.preview = lora_preview_path(&item.preview_url);
                meta.nsfw_level = item.preview_nsfw_level;
                meta.trigger_words = Some(clean_trigger_words(&item.civitai.trained_words));
                meta.source_path = item.file_path.clone();
            }
            items.push(meta);
        }
        let mut cache = self.lora_meta.lock().unwrap_or_else(|e| e.into_inner());
        cache.items = items.clone();
        cache.at = Some(Instant::now());
        (items, warn)
    }

    async fn lora_words_for(&self, name: &str) -> Result<Vec<String>, String> {
        {
            let cache = self.lora_words.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(words) = cache.get(name) {
                return Ok(words.clone());
            }
        }
        let (items, _) = self.load_lora_meta(false).await;
        let path = items
            .iter()
            .find(|item| item.name == name)
            .map(|item| item.source_path.clone())
            .unwrap_or_default();
        if path.is_empty() {
            return Err("未在 LoRA 管理器中找到该文件".to_owned());
        }
        let words = read_safetensors_trigger_words(&path)?;
        let mut cache = self.lora_words.lock().unwrap_or_else(|e| e.into_inner());
        cache.insert(name.to_owned(), words.clone());
        Ok(words)
    }

    async fn resolve_gen_settings(&self) -> Result<GenerationSettings, String> {
        let mut settings = self.current_gen_settings();
        let (options, err) = self.load_gen_options(false).await;
        if let Some(err) = err {
            if options.checkpoints.is_empty() {
                return Err(format!("ComfyUI 不可用：{err}"));
            }
        }
        if !options.checkpoints.is_empty() && !options.checkpoints.contains(&settings.checkpoint) {
            settings.checkpoint = options.checkpoints[0].clone();
        }
        if settings.checkpoint.is_empty() {
            return Err("未找到可用的 checkpoint".to_owned());
        }
        if !options.samplers.is_empty() && !options.samplers.contains(&settings.sampler) {
            settings.sampler = options.samplers[0].clone();
        }
        if !options.schedulers.is_empty() && !options.schedulers.contains(&settings.scheduler) {
            settings.scheduler = options.schedulers[0].clone();
        }
        if !settings.hires_sampler.is_empty()
            && !options.samplers.is_empty()
            && !options.samplers.contains(&settings.hires_sampler)
        {
            settings.hires_sampler.clear();
        }
        if !options.loras.is_empty() {
            settings
                .loras
                .retain(|lora| options.loras.contains(&lora.name));
        }
        let settings = normalize_generation_settings(settings);
        let _ = self.update_gen_settings(settings.clone());
        Ok(settings)
    }

    // ── 生成循环 ───────────────────────────────────────────────────────

    async fn run_gen_job(self: Arc<Self>, settings: GenerationSettings, neg_override: String) {
        let Some(comfy) = self.comfy.clone() else {
            self.fail_gen_job("未配置 ComfyUI 地址");
            return;
        };
        let mut settings = settings;
        if settings.resolution.is_some() && comfy.object_info("ResolutionSelector").await.is_err() {
            settings.resolution = None;
        }
        let mut expected_steps = settings.steps;
        if settings.hires_enabled {
            expected_steps += settings.hires_steps;
        }
        for i in 0..settings.repeat {
            if self.stop_requested() {
                self.finish_gen_job(
                    "stopped",
                    &format!("已停止（完成 {i}/{}）", settings.repeat),
                );
                return;
            }
            self.update_gen_job(|job| {
                job.message = format!("第 {}/{} 张：抽取提示词", i + 1, settings.repeat);
            });
            let roll = {
                let mut engine = self.engine.lock().unwrap_or_else(|e| e.into_inner());
                let params = self.roll_params(None);
                engine.roll(&params)
            };
            let positive = roll["text"].as_str().unwrap_or("").to_owned();
            let negative = pick_negative(
                roll["negative"].as_str().unwrap_or(""),
                &neg_override,
                &settings.negative_extra,
            );
            let positive = apply_lora_triggers(&settings, &positive);
            let seed = if settings.seed < 0 {
                random_seed()
            } else {
                settings.seed
            };
            let nodes = build_noobai_workflow(&settings, &positive, &negative, seed);
            self.update_gen_job(|job| {
                job.index = i + 1;
                job.prompt = positive.clone();
                job.negative = negative.clone();
                job.seed = seed;
                job.prompt_id.clear();
                job.progress_value = 0;
                job.progress_node.clear();
                if expected_steps > 0 {
                    job.progress_total = expected_steps;
                }
                job.message = format!("第 {}/{} 张：排队中", i + 1, settings.repeat);
            });
            let prompt_id = match comfy.queue_prompt(&nodes).await {
                Ok(prompt_id) => prompt_id,
                Err(err) => {
                    if self.stop_requested() {
                        self.finish_gen_job(
                            "stopped",
                            &format!("已停止（完成 {i}/{}）", settings.repeat),
                        );
                        return;
                    }
                    self.fail_gen_job(&format!("排队失败：{err}"));
                    return;
                }
            };
            self.update_gen_job(|job| job.prompt_id = prompt_id.clone());
            self.update_gen_job(|job| {
                job.message = format!(
                    "第 {}/{} 张：ComfyUI 生成中（seed {seed}）",
                    i + 1,
                    settings.repeat
                );
            });
            let images = match self.wait_gen_images(&comfy, &prompt_id).await {
                Ok(images) => images,
                Err(err) => {
                    if err == "生成已停止" {
                        self.finish_gen_job(
                            "stopped",
                            &format!("已停止（完成 {i}/{}）", settings.repeat),
                        );
                        return;
                    }
                    self.fail_gen_job(&err);
                    return;
                }
            };
            {
                let mut job = self.gen_job.lock().unwrap_or_else(|e| e.into_inner());
                for mut image in images {
                    image.seed = seed;
                    image.prompt = positive.clone();
                    image.negative = negative.clone();
                    image.prompt_id = prompt_id.clone();
                    image.url = gen_image_url(&image);
                    job.images.push(image);
                }
                job.done = i + 1;
                if job.images.len() > GEN_HISTORY_MAX {
                    let excess = job.images.len() - GEN_HISTORY_MAX;
                    job.images.drain(..excess);
                }
            }
        }
        self.finish_gen_job("done", &format!("生成完成，共 {} 张", settings.repeat));
    }

    async fn wait_gen_images(
        &self,
        comfy: &ComfyClient,
        prompt_id: &str,
    ) -> Result<Vec<GenImage>, String> {
        let deadline = Instant::now() + GEN_WAIT_DEADLINE;
        let mut failures = 0;
        while Instant::now() < deadline {
            if self.stop_requested() {
                return Err("生成已停止".to_owned());
            }
            let history: BTreeMap<String, ComfyHistoryEntry> = match comfy.history(prompt_id).await
            {
                Ok(history) => history,
                Err(err) => {
                    failures += 1;
                    if failures >= 8 {
                        return Err(format!("查询 ComfyUI 结果失败：{err}"));
                    }
                    tokio::time::sleep(GEN_POLL_INTERVAL).await;
                    continue;
                }
            };
            failures = 0;
            if let Some(entry) = history.get(prompt_id) {
                let images = extract_gen_images(entry);
                if !images.is_empty() {
                    return Ok(images);
                }
                if entry.status.status_str == "error" {
                    let message = entry.error_message();
                    if !message.is_empty() {
                        return Err(format!("ComfyUI 生成失败：{message}"));
                    }
                    return Err("ComfyUI 生成失败".to_owned());
                }
                if entry.status.completed || entry.status.status_str == "success" {
                    return Err("ComfyUI 未返回图片".to_owned());
                }
            }
            tokio::time::sleep(GEN_POLL_INTERVAL).await;
        }
        Err("等待 ComfyUI 生成超时".to_owned())
    }

    // ── 进度 websocket ─────────────────────────────────────────────────

    async fn watch_loop(self: Arc<Self>) {
        if self.comfy.is_none() {
            return;
        }
        loop {
            self.watch_comfy_events().await;
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    }

    async fn watch_comfy_events(&self) {
        let Some(comfy) = &self.comfy else {
            return;
        };
        let base = comfy.base();
        let ws_base = if let Some(rest) = base.strip_prefix("https://") {
            format!("wss://{rest}")
        } else if let Some(rest) = base.strip_prefix("http://") {
            format!("ws://{rest}")
        } else {
            return;
        };
        let ws_url = format!(
            "{}/ws?clientId={}",
            ws_base.trim_end_matches('/'),
            xyz_core::noobai::workflow::GEN_CLIENT_ID
        );
        let Ok((mut ws, _)) = tokio_tungstenite::connect_async(ws_url.as_str()).await else {
            return;
        };
        loop {
            match tokio::time::timeout(Duration::from_secs(120), ws.next()).await {
                Ok(Some(Ok(tokio_tungstenite::tungstenite::Message::Text(text)))) => {
                    self.apply_ws_message(text.as_str());
                }
                Ok(Some(Ok(tokio_tungstenite::tungstenite::Message::Binary(bytes)))) => {
                    if let Ok(text) = std::str::from_utf8(&bytes) {
                        self.apply_ws_message(text);
                    }
                }
                Ok(Some(Ok(tokio_tungstenite::tungstenite::Message::Close(_)))) | Ok(None) => {
                    return;
                }
                Ok(Some(Ok(_))) => {}
                Ok(Some(Err(_))) | Err(_) => return,
            }
        }
    }

    fn apply_ws_message(&self, payload: &str) {
        let Ok(msg) = serde_json::from_str::<Value>(payload) else {
            return;
        };
        let Some(kind) = msg.get("type").and_then(Value::as_str) else {
            return;
        };
        let data = msg.get("data").cloned().unwrap_or(Value::Null);
        let bytes = serde_json::to_vec(&data).unwrap_or_default();
        self.progress.apply(kind, &bytes);
    }
}

fn random_seed() -> i64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0);
    (nanos % 2147483000).abs()
}

fn now_unix_nanos() -> i128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as i128)
        .unwrap_or(0)
}

// ── 独立服务（9135–9145） ──────────────────────────────────────────────

struct ServiceInner {
    url: String,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
}

pub struct NoobaiService {
    server: Arc<NoobaiServer>,
    inner: Mutex<ServiceInner>,
}

impl NoobaiService {
    pub fn new(
        data_root: PathBuf,
        comfy_url: &str,
        image_manager_url: String,
        open_url: Option<OpenUrl>,
    ) -> Result<Self, String> {
        let server = NoobaiServer::new(data_root, comfy_url, image_manager_url, open_url)?;
        Ok(Self {
            server,
            inner: Mutex::new(ServiceInner {
                url: String::new(),
                stop: None,
            }),
        })
    }

    pub fn server(&self) -> &Arc<NoobaiServer> {
        &self.server
    }

    /// 绑定 127.0.0.1:9135~9145 中第一个可用端口并启动服务；全部被占用时返回空串。
    pub fn start(&self) -> String {
        for port in NOOBAI_SERVICE_PORT_BASE..=NOOBAI_SERVICE_PORT_MAX {
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            let Ok(std_listener) = std::net::TcpListener::bind(addr) else {
                continue;
            };
            if std_listener.set_nonblocking(true).is_err() {
                continue;
            }
            let url = format!("http://127.0.0.1:{port}/");
            let router = router(self.server.clone());
            let server = self.server.clone();
            let (tx, rx) = tokio::sync::oneshot::channel::<()>();
            let spawned = std::thread::Builder::new()
                .name("xyz-noobai-service".to_owned())
                .spawn(move || {
                    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    else {
                        return;
                    };
                    runtime.block_on(async move {
                        let Ok(listener) = tokio::net::TcpListener::from_std(std_listener) else {
                            return;
                        };
                        tokio::spawn(server.watch_loop());
                        let _ = axum::serve(listener, router)
                            .with_graceful_shutdown(async move {
                                let _ = rx.await;
                            })
                            .await;
                    });
                });
            if spawned.is_err() {
                continue;
            }
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            inner.url = url.clone();
            inner.stop = Some(tx);
            eprintln!("noobai service: {url}");
            return url;
        }
        eprintln!(
            "noobai service: 端口 {NOOBAI_SERVICE_PORT_BASE}-{NOOBAI_SERVICE_PORT_MAX} 全部被占用"
        );
        String::new()
    }

    pub fn url(&self) -> String {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .url
            .clone()
    }

    /// 关闭监听（测试用；生产进程退出即释放）。
    pub fn stop(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(tx) = inner.stop.take() {
            let _ = tx.send(());
        }
        inner.url.clear();
    }
}

pub fn router(server: Arc<NoobaiServer>) -> Router {
    Router::new()
        .route("/api/health", any(health_handler))
        .route("/api/pools", any(pools_handler))
        .route("/api/characters", any(characters_handler))
        .route("/api/character_search", any(character_search_handler))
        .route("/api/artists", any(artists_handler))
        .route("/api/artist_search", any(artist_search_handler))
        .route("/api/artist_random", any(artist_random_handler))
        .route("/api/artist_thumb", any(artist_thumb_handler))
        .route("/api/outfits", any(outfits_handler))
        .route("/api/scenes", any(scenes_handler))
        .route("/api/state", any(state_handler))
        .route("/api/settings", any(settings_handler))
        .route("/api/roll", any(roll_handler))
        .route("/api/assemble", any(assemble_handler))
        .route("/api/gen/options", any(gen_options_handler))
        .route("/api/gen/loras", any(gen_loras_handler))
        .route("/api/gen/lora-preview", any(gen_lora_preview_handler))
        .route("/api/gen/lora-words", any(gen_lora_words_handler))
        .route("/api/gen/settings", any(gen_settings_handler))
        .route("/api/gen/start", any(gen_start_handler))
        .route("/api/gen/job", any(gen_job_handler))
        .route("/api/gen/interrupt", any(gen_interrupt_handler))
        .route("/api/gen/image", any(gen_image_handler))
        .route("/api/gen/open-images", any(gen_open_images_handler))
        .route("/theme.js", any(theme_js_handler))
        .route("/__comfy/wallpaper", any(wallpaper_handler))
        .fallback(static_handler)
        .layer(middleware::from_fn(clean_path_middleware))
        .with_state(server)
}

// ── 响应辅助 ───────────────────────────────────────────────────────────

fn write_json<T: Serialize>(payload: &T) -> Response {
    let mut body =
        escape_html_json(&serde_json::to_string(payload).unwrap_or_else(|_| "null".to_owned()));
    body.push('\n');
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(body))
        .expect("valid response")
}

fn http_error(status: u16, message: &str) -> Response {
    Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header("x-content-type-options", "nosniff")
        .body(Body::from(format!("{message}\n")))
        .expect("valid response")
}

fn not_found() -> Response {
    http_error(404, "404 page not found")
}

fn method_not_allowed() -> Response {
    http_error(405, "method not allowed")
}

fn json_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

async fn read_body_limited(req: Request, limit: usize) -> Result<Vec<u8>, String> {
    let mut stream = req.into_body().into_data_stream();
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|err| err.to_string())?;
        if buf.len() + chunk.len() > limit {
            return Err("http: request body too large".to_owned());
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

fn decode_first<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, String> {
    let mut de = serde_json::Deserializer::from_slice(bytes);
    T::deserialize(&mut de).map_err(|err| err.to_string())
}

fn decode_map(bytes: &[u8]) -> Result<Map<String, Value>, String> {
    if bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return Err("EOF".to_owned());
    }
    let value: Value = decode_first(bytes)?;
    match value {
        Value::Null => Ok(Map::new()),
        Value::Object(map) => Ok(map),
        other => Err(format!(
            "json: cannot unmarshal {} into Go value of type map[string]interface {{}}",
            json_kind(&other)
        )),
    }
}

fn decode_assemble(bytes: &[u8]) -> Result<(String, String, String, String), String> {
    if bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return Err("EOF".to_owned());
    }
    let value: Value = decode_first(bytes)?;
    let map = match value {
        Value::Null => return Ok((String::new(), String::new(), String::new(), String::new())),
        Value::Object(map) => map,
        other => {
            return Err(format!(
                "json: cannot unmarshal {} into Go value of type struct {{ Main string; Supplement string; Mode string; MaxLevel string }}",
                json_kind(&other)
            ))
        }
    };
    let mut out = [String::new(), String::new(), String::new(), String::new()];
    for (index, key) in ["main", "supplement", "mode", "max_level"]
        .iter()
        .enumerate()
    {
        match map.get(*key) {
            None | Some(Value::Null) => {}
            Some(Value::String(text)) => out[index] = text.clone(),
            Some(other) => {
                return Err(format!(
                    "json: cannot unmarshal {} into Go struct field .{key} of type string",
                    json_kind(other)
                ))
            }
        }
    }
    let [main, supplement, mode, max_level] = out;
    Ok((main, supplement, mode, max_level))
}

fn decode_gen_start(bytes: &[u8]) -> Result<(i64, Option<i64>, String), String> {
    if bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok((0, None, String::new()));
    }
    let value: Value = decode_first(bytes)?;
    let map = match value {
        Value::Null => return Ok((0, None, String::new())),
        Value::Object(map) => map,
        other => {
            return Err(format!(
                "json: cannot unmarshal {} into Go value of type struct {{ Repeat int; Seed *int; Negative string }}",
                json_kind(&other)
            ))
        }
    };
    let mut repeat = 0i64;
    match map.get("repeat") {
        None | Some(Value::Null) => {}
        Some(Value::Number(number)) => match number.as_i64() {
            Some(value) => repeat = value,
            None => {
                return Err(
                    "json: cannot unmarshal number into Go struct field .repeat of type int"
                        .to_owned(),
                )
            }
        },
        Some(other) => {
            return Err(format!(
                "json: cannot unmarshal {} into Go struct field .repeat of type int",
                json_kind(other)
            ))
        }
    }
    let mut seed: Option<i64> = None;
    match map.get("seed") {
        None | Some(Value::Null) => {}
        Some(Value::Number(number)) => match number.as_i64() {
            Some(value) => seed = Some(value),
            None => {
                return Err(
                    "json: cannot unmarshal number into Go struct field .seed of type int"
                        .to_owned(),
                )
            }
        },
        Some(other) => {
            return Err(format!(
                "json: cannot unmarshal {} into Go struct field .seed of type int",
                json_kind(other)
            ))
        }
    }
    let mut negative = String::new();
    match map.get("negative") {
        None | Some(Value::Null) => {}
        Some(Value::String(text)) => negative = text.clone(),
        Some(other) => {
            return Err(format!(
                "json: cannot unmarshal {} into Go struct field .negative of type string",
                json_kind(other)
            ))
        }
    }
    Ok((repeat, seed, negative))
}

// ── 响应结构体（字段顺序对齐 Go 的 map 字母序 / 结构体声明序）──────────

#[derive(Serialize)]
struct ArtistRandomOk<'a> {
    artist: &'a Artist,
    ok: bool,
}

#[derive(Serialize)]
struct ArtistRandomErr {
    error: &'static str,
    ok: bool,
}

#[derive(Serialize)]
struct StateResponse<'a> {
    ok: bool,
    state: &'a NoobaiState,
}

#[derive(Serialize)]
struct StatePostResponse<'a> {
    ok: bool,
    outfits: OutfitsResponse<'a>,
    state: &'a NoobaiState,
}

#[derive(Serialize)]
struct SettingsResponse<'a> {
    ok: bool,
    settings: &'a Settings,
}

#[derive(Serialize)]
struct GenOptionsResponse<'a> {
    can_open_images: bool,
    checkpoints: Vec<String>,
    comfy: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    loras: Vec<String>,
    ok: bool,
    samplers: Vec<String>,
    schedulers: Vec<String>,
    settings: &'a GenerationSettings,
}

#[derive(Serialize)]
struct GenLorasResponse {
    comfy: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    items: Vec<LoraMeta>,
    ok: bool,
    total: usize,
}

#[derive(Serialize)]
struct GenLoraWordsResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    name: String,
    ok: bool,
    trigger_words: Option<Vec<String>>,
}

#[derive(Serialize)]
struct GenSettingsResponse<'a> {
    ok: bool,
    settings: &'a GenerationSettings,
}

#[derive(Serialize)]
struct GenJobResponse<'a> {
    job: GenJobPayload<'a>,
    ok: bool,
}

#[derive(Serialize)]
struct GenStartRunningResponse<'a> {
    error: &'static str,
    job: GenJobPayload<'a>,
    ok: bool,
}

// ── 处理器 ─────────────────────────────────────────────────────────────

async fn health_handler(State(server): State<Arc<NoobaiServer>>, _req: Request) -> Response {
    let settings = server.current_settings();
    write_json(&server.ds.health_response(&settings))
}

async fn pools_handler(State(server): State<Arc<NoobaiServer>>, _req: Request) -> Response {
    write_json(&server.ds.pools_payload())
}

async fn characters_handler(State(server): State<Arc<NoobaiServer>>, _req: Request) -> Response {
    write_json(&server.ds.characters_payload())
}

async fn character_search_handler(
    State(server): State<Arc<NoobaiServer>>,
    req: Request,
) -> Response {
    let query = query_get(req.uri(), "q").unwrap_or_default();
    let work = query_get(req.uri(), "work").unwrap_or_default();
    let limit = query_get(req.uri(), "limit")
        .map(|value| atoi_prefix(&value, 80))
        .unwrap_or(80);
    let offset = query_get(req.uri(), "offset")
        .map(|value| atoi_prefix(&value, 0))
        .unwrap_or(0);
    write_json(&server.ds.search_characters(&query, &work, limit, offset))
}

async fn artists_handler(State(server): State<Arc<NoobaiServer>>, _req: Request) -> Response {
    write_json(&server.ds.artists_payload())
}

async fn artist_search_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    let q = query_get(req.uri(), "q").unwrap_or_default();
    let style = query_get(req.uri(), "style").unwrap_or_default();
    let sort = query_get(req.uri(), "sort").unwrap_or_default();
    let scope = query_get(req.uri(), "scope").unwrap_or_default();
    let limit = query_get(req.uri(), "limit")
        .map(|value| atoi_prefix(&value, 80))
        .unwrap_or(80);
    let offset = query_get(req.uri(), "offset")
        .map(|value| atoi_prefix(&value, 0))
        .unwrap_or(0);
    write_json(
        &server
            .ds
            .search_artists(&q, &style, &sort, &scope, limit, offset),
    )
}

async fn artist_random_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    let scope = query_get(req.uri(), "scope").unwrap_or_default();
    let style = query_get(req.uri(), "style").unwrap_or_default();
    match server.ds.random_artist(&scope, &style) {
        Some(artist) => write_json(&ArtistRandomOk { artist, ok: true }),
        None => write_json(&ArtistRandomErr {
            error: "未找到符合条件的画师",
            ok: false,
        }),
    }
}

fn valid_artist_thumb_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

async fn artist_thumb_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    let aid = query_get(req.uri(), "id")
        .unwrap_or_default()
        .trim()
        .to_owned();
    let variant = query_get(req.uri(), "v")
        .unwrap_or_default()
        .trim()
        .to_owned();
    if aid.is_empty() || !valid_artist_thumb_id(&aid) {
        return http_error(400, "Invalid ID");
    }
    let variant = if variant == "p2" { "p2" } else { "p1" };
    let filename = format!("{aid}-{variant}.webp");
    let asset_path = format!("presets/artist_thumbs/{filename}");
    let builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/webp")
        .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable");
    if let Some(raw) = assets::get(&asset_path) {
        if !raw.is_empty() {
            return builder.body(Body::from(raw)).expect("valid response");
        }
    }
    let disk_dir = server.data_root.join("artist_thumbs");
    let disk_path = disk_dir.join(&filename);
    if let Ok(meta) = std::fs::metadata(&disk_path) {
        if meta.len() > 500 {
            if let Ok(data) = std::fs::read(&disk_path) {
                return builder.body(Body::from(data)).expect("valid response");
            }
        }
    }
    let _ = std::fs::create_dir_all(&disk_dir);
    let urls = [
        format!("https://cdn.jsdelivr.net/gh/nregret/AnimaTags-DB@{THUMB_CDN_COMMIT}/images/artist/{filename}"),
        format!("https://raw.githubusercontent.com/nregret/AnimaTags-DB/{THUMB_CDN_COMMIT}/images/artist/{filename}"),
    ];
    for url in urls {
        let Ok(resp) = server.http.get(&url).send().await else {
            continue;
        };
        if resp.status() != reqwest::StatusCode::OK {
            continue;
        }
        let Ok(data) = resp.bytes().await else {
            continue;
        };
        if data.len() > 500 {
            let _ = std::fs::write(&disk_path, &data);
            return builder.body(Body::from(data)).expect("valid response");
        }
    }
    let mut resp = http_error(404, "Not Found");
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=31536000, immutable"),
    );
    resp
}

async fn outfits_handler(State(server): State<Arc<NoobaiServer>>, _req: Request) -> Response {
    let state = server
        .engine
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .state();
    write_json(&server.ds.outfits_payload(&state))
}

async fn scenes_handler(State(server): State<Arc<NoobaiServer>>, _req: Request) -> Response {
    write_json(&server.ds.scenes_payload())
}

async fn state_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    match *req.method() {
        Method::GET => {
            let state = server
                .engine
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .state();
            write_json(&StateResponse {
                ok: true,
                state: &state,
            })
        }
        Method::POST => {
            let bytes = match read_body_limited(req, 1 << 20).await {
                Ok(bytes) => bytes,
                Err(err) => {
                    return write_json(
                        &json!({"ok": false, "error": format!("请求格式无效: {err}")}),
                    )
                }
            };
            let patch = match decode_map(&bytes) {
                Ok(patch) => patch,
                Err(err) => {
                    return write_json(
                        &json!({"ok": false, "error": format!("请求格式无效: {err}")}),
                    )
                }
            };
            let result = server
                .engine
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .update_state(&patch);
            match result {
                Ok(state) => write_json(&StatePostResponse {
                    ok: true,
                    outfits: server.ds.outfits_payload(&state),
                    state: &state,
                }),
                Err(err) => write_json(&json!({"ok": false, "error": err})),
            }
        }
        _ => method_not_allowed(),
    }
}

async fn settings_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    match *req.method() {
        Method::GET => {
            let settings = server.current_settings();
            write_json(&SettingsResponse {
                ok: true,
                settings: &settings,
            })
        }
        Method::POST => {
            let bytes = match read_body_limited(req, 1 << 20).await {
                Ok(bytes) => bytes,
                Err(err) => {
                    return write_json(
                        &json!({"ok": false, "error": format!("请求格式无效: {err}")}),
                    )
                }
            };
            let incoming = match parse_settings_patch(&bytes) {
                Ok(settings) => settings,
                Err(err) => {
                    return write_json(
                        &json!({"ok": false, "error": format!("请求格式无效: {err}")}),
                    )
                }
            };
            *server.settings.lock().unwrap_or_else(|e| e.into_inner()) = incoming.clone();
            if let Err(err) = save_settings(&server.settings_path, &incoming) {
                return write_json(&json!({"ok": false, "error": err}));
            }
            write_json(&SettingsResponse {
                ok: true,
                settings: &incoming,
            })
        }
        _ => method_not_allowed(),
    }
}

async fn roll_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    if *req.method() != Method::POST {
        return method_not_allowed();
    }
    let bytes = match read_body_limited(req, 8 << 20).await {
        Ok(bytes) => bytes,
        Err(err) => {
            return write_json(&json!({"ok": false, "error": format!("请求格式无效: {err}")}))
        }
    };
    let body = match decode_map(&bytes) {
        Ok(body) => body,
        Err(err) => {
            return write_json(&json!({"ok": false, "error": format!("请求格式无效: {err}")}))
        }
    };
    let params = server.roll_params(Some(&body));
    let result = server
        .engine
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .roll(&params);
    let mut payload = result.as_object().cloned().unwrap_or_default();
    payload.insert("ok".to_owned(), Value::Bool(true));
    write_json(&Value::Object(payload))
}

async fn assemble_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    if *req.method() != Method::POST {
        return method_not_allowed();
    }
    let bytes = match read_body_limited(req, 4 << 20).await {
        Ok(bytes) => bytes,
        Err(err) => {
            return write_json(&json!({"ok": false, "error": format!("请求格式无效: {err}")}))
        }
    };
    let (main, supplement, mode, max_level) = match decode_assemble(&bytes) {
        Ok(values) => values,
        Err(err) => {
            return write_json(&json!({"ok": false, "error": format!("请求格式无效: {err}")}))
        }
    };
    let text = server
        .engine
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .assemble(&main, &supplement, &mode, &max_level);
    write_json(&json!({"ok": true, "text": text}))
}

async fn gen_options_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    if *req.method() != Method::GET {
        return method_not_allowed();
    }
    let force = query_get(req.uri(), "refresh").as_deref() == Some("1");
    let (options, err) = server.load_gen_options(force).await;
    let comfy = !options.checkpoints.is_empty();
    let settings = server.current_gen_settings();
    write_json(&GenOptionsResponse {
        can_open_images: !server.image_manager_url.is_empty(),
        checkpoints: options.checkpoints,
        comfy,
        error: err,
        loras: options.loras,
        ok: true,
        samplers: options.samplers,
        schedulers: options.schedulers,
        settings: &settings,
    })
}

async fn gen_loras_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    if *req.method() != Method::GET {
        return method_not_allowed();
    }
    let force = query_get(req.uri(), "refresh").as_deref() == Some("1");
    let (items, err) = server.load_lora_meta(force).await;
    let total = items.len();
    write_json(&GenLorasResponse {
        comfy: server.comfy.is_some(),
        error: err,
        items,
        ok: true,
        total,
    })
}

async fn gen_lora_preview_handler(
    State(server): State<Arc<NoobaiServer>>,
    req: Request,
) -> Response {
    let Some(comfy) = server.comfy.clone() else {
        return http_error(502, "ComfyUI 未配置");
    };
    let target = query_get(req.uri(), "path").unwrap_or_default();
    if !target.starts_with("/api/lm/") {
        return http_error(400, "path 无效");
    }
    let resp = match comfy.get(&target).await {
        Ok(resp) => resp,
        Err(err) => return http_error(502, &err),
    };
    if resp.status() != reqwest::StatusCode::OK {
        let status = resp.status();
        return http_error(status.as_u16(), &status_text(status));
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.is_empty())
        .unwrap_or("image/jpeg")
        .to_owned();
    let stream = resp
        .bytes_stream()
        .map(|chunk| chunk.map_err(std::io::Error::other));
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .body(Body::from_stream(stream))
        .expect("valid response")
}

async fn gen_lora_words_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    if *req.method() != Method::GET {
        return method_not_allowed();
    }
    let name = query_get(req.uri(), "name")
        .unwrap_or_default()
        .trim()
        .to_owned();
    if name.is_empty() {
        return http_error(400, "缺少 name");
    }
    let result = server.lora_words_for(&name).await;
    let (ok, trigger_words, error) = match result {
        Ok(words) => (true, Some(words), None),
        Err(err) => (false, None, Some(err)),
    };
    write_json(&GenLoraWordsResponse {
        error,
        name,
        ok,
        trigger_words,
    })
}

async fn gen_settings_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    match *req.method() {
        Method::GET => {
            let settings = server.current_gen_settings();
            write_json(&GenSettingsResponse {
                ok: true,
                settings: &settings,
            })
        }
        Method::POST => {
            let bytes = match read_body_limited(req, 1 << 20).await {
                Ok(bytes) => bytes,
                Err(err) => {
                    return write_json(
                        &json!({"ok": false, "error": format!("请求格式无效: {err}")}),
                    )
                }
            };
            let incoming = match parse_generation_patch(&bytes) {
                Ok(settings) => settings,
                Err(err) => {
                    return write_json(
                        &json!({"ok": false, "error": format!("请求格式无效: {err}")}),
                    )
                }
            };
            if let Err(err) = server.update_gen_settings(incoming.clone()) {
                return write_json(&json!({"ok": false, "error": err}));
            }
            write_json(&GenSettingsResponse {
                ok: true,
                settings: &incoming,
            })
        }
        _ => method_not_allowed(),
    }
}

async fn gen_start_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    if *req.method() != Method::POST {
        return method_not_allowed();
    }
    let bytes = match read_body_limited(req, 1 << 20).await {
        Ok(bytes) => bytes,
        Err(err) => {
            return write_json(&json!({"ok": false, "error": format!("请求格式无效: {err}")}))
        }
    };
    let (repeat, seed, negative) = match decode_gen_start(&bytes) {
        Ok(values) => values,
        Err(err) => {
            return write_json(&json!({"ok": false, "error": format!("请求格式无效: {err}")}))
        }
    };
    let mut settings = match server.resolve_gen_settings().await {
        Ok(settings) => settings,
        Err(err) => return write_json(&json!({"ok": false, "error": err})),
    };
    if repeat > 0 {
        settings.repeat = repeat.clamp(1, 12);
    }
    if let Some(seed) = seed {
        settings.seed = seed;
    }
    let settings = normalize_generation_settings(settings);
    let neg_override = negative.trim().to_owned();

    let job = {
        let mut current = server.gen_job.lock().unwrap_or_else(|e| e.into_inner());
        if current.status == "running" {
            let job = current.clone();
            drop(current);
            return write_json(&GenStartRunningResponse {
                error: "正在生成中，请先停止",
                job: job.payload(),
                ok: false,
            });
        }
        let mut images = current.images.clone();
        if images.len() > GEN_HISTORY_MAX {
            let excess = images.len() - GEN_HISTORY_MAX;
            images.drain(..excess);
        }
        *current = GenJob {
            id: format!("noobai-{}", now_unix_nanos()),
            status: "running".to_owned(),
            message: "准备生成".to_owned(),
            total: settings.repeat,
            images,
            started_at: now_rfc3339(),
            ..GenJob::default()
        };
        server.gen_stop.store(false, Ordering::SeqCst);
        current.clone()
    };
    let server_clone = server.clone();
    let settings_clone = settings.clone();
    tokio::spawn(async move {
        server_clone.run_gen_job(settings_clone, neg_override).await;
    });
    write_json(&GenJobResponse {
        job: job.payload(),
        ok: true,
    })
}

async fn gen_job_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    if *req.method() != Method::GET {
        return method_not_allowed();
    }
    let job = server.snapshot_gen_job();
    write_json(&GenJobResponse {
        job: job.payload(),
        ok: true,
    })
}

async fn gen_interrupt_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    if *req.method() != Method::POST {
        return method_not_allowed();
    }
    let (running, job) = {
        let mut current = server.gen_job.lock().unwrap_or_else(|e| e.into_inner());
        let running = current.status == "running";
        if running {
            server.gen_stop.store(true, Ordering::SeqCst);
            current.message = "正在停止…".to_owned();
        }
        (running, current.clone())
    };
    if running {
        if let Some(comfy) = &server.comfy {
            let _ = comfy.interrupt().await;
        }
    }
    write_json(&GenJobResponse {
        job: job.payload(),
        ok: true,
    })
}

fn mime_by_ext(ext: &str) -> &'static str {
    match ext {
        ".js" => "application/javascript",
        ".css" => "text/css; charset=utf-8",
        ".html" | ".htm" => "text/html; charset=utf-8",
        ".webp" => "image/webp",
        ".json" => "application/json",
        ".svg" => "image/svg+xml",
        ".png" => "image/png",
        ".ico" => "image/x-icon",
        ".txt" => "text/plain; charset=utf-8",
        _ => "",
    }
}

fn path_ext(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or(path);
    match base.rfind('.') {
        Some(index) => base[index..].to_owned(),
        None => String::new(),
    }
}

async fn gen_image_handler(State(server): State<Arc<NoobaiServer>>, req: Request) -> Response {
    let Some(comfy) = server.comfy.clone() else {
        return http_error(502, "ComfyUI 未配置");
    };
    let filename = query_get(req.uri(), "filename").unwrap_or_default();
    if filename.is_empty() {
        return http_error(400, "缺少 filename");
    }
    let kind = query_get(req.uri(), "type").unwrap_or_default();
    let kind = match kind.as_str() {
        "" | "output" => "output",
        "input" | "temp" => kind.as_str(),
        _ => return http_error(400, "type 无效"),
    };
    let subfolder = query_get(req.uri(), "subfolder").unwrap_or_default();
    let resp = match comfy.view_image(&filename, &subfolder, kind).await {
        Ok(resp) => resp,
        Err(err) => return http_error(502, &err),
    };
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            let by_ext = mime_by_ext(&path_ext(&filename).to_lowercase());
            if by_ext.is_empty() {
                "application/octet-stream".to_owned()
            } else {
                by_ext.to_owned()
            }
        });
    let stream = resp
        .bytes_stream()
        .map(|chunk| chunk.map_err(std::io::Error::other));
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .body(Body::from_stream(stream))
        .expect("valid response")
}

async fn gen_open_images_handler(
    State(server): State<Arc<NoobaiServer>>,
    req: Request,
) -> Response {
    if *req.method() != Method::POST {
        return method_not_allowed();
    }
    if server.image_manager_url.trim().is_empty() {
        return write_json(&json!({"ok": false, "error": "图片管理服务未启动"}));
    }
    let target = format!(
        "{}?dir={}",
        server.image_manager_url.trim_end_matches('/'),
        query_escape("NoobAI")
    );
    match &server.open_url {
        Some(open) => match open(&target) {
            Ok(()) => write_json(&json!({"ok": true, "url": target})),
            Err(err) => {
                write_json(&json!({"ok": false, "error": format!("打开图片管理失败: {err}")}))
            }
        },
        None => write_json(&json!({"ok": false, "error": "打开图片管理失败: 未配置打开方式"})),
    }
}

async fn theme_js_handler(_req: Request) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(THEME_JS))
        .expect("valid response")
}

async fn wallpaper_handler(_req: Request) -> Response {
    not_found()
}

/// 对齐 Go `ServeMux`：路径含 `//` / `..` / `.` 时 307 到清理后的路径（保留尾斜杠与查询串）。
async fn clean_path_middleware(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_owned();
    let cleaned = clean_path_keep_slash(&path);
    if cleaned != path {
        let location = match req.uri().query() {
            Some(query) => format!("{cleaned}?{query}"),
            None => cleaned,
        };
        let method = req.method().clone();
        let mut builder = Response::builder()
            .status(StatusCode::TEMPORARY_REDIRECT)
            .header(header::LOCATION, &location);
        if method == Method::GET || method == Method::HEAD {
            builder = builder.header(header::CONTENT_TYPE, "text/html; charset=utf-8");
        }
        let body = if method == Method::GET {
            Body::from(format!(
                "<a href=\"{}\">Temporary Redirect</a>.\n\n",
                html_escape(&location)
            ))
        } else {
            Body::empty()
        };
        return builder.body(body).expect("valid response");
    }
    next.run(req).await
}

fn html_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&#34;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

fn clean_path_keep_slash(path: &str) -> String {
    if path.is_empty() {
        return "/".to_owned();
    }
    let mut cleaned = go_path_clean(path);
    if path.ends_with('/') && cleaned != "/" {
        cleaned.push('/');
    }
    cleaned
}

fn go_path_clean(path: &str) -> String {
    if path.is_empty() {
        return ".".to_owned();
    }
    let rooted = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if let Some(last) = parts.last() {
                    if *last != ".." {
                        parts.pop();
                    } else if !rooted {
                        parts.push("..");
                    }
                } else if !rooted {
                    parts.push("..");
                }
            }
            other => parts.push(other),
        }
    }
    let joined = parts.join("/");
    if rooted {
        format!("/{joined}")
    } else if joined.is_empty() {
        ".".to_owned()
    } else {
        joined
    }
}

async fn static_handler(req: Request) -> Response {
    let raw_path = req.uri().path();
    let decoded = xyz_core::exampleimages::percent_decode_path(raw_path)
        .unwrap_or_else(|| raw_path.to_owned());
    let req_path = go_path_clean(&format!("/{}", decoded.trim_start_matches('/')));
    let mut rel = req_path.trim_start_matches('/').to_owned();
    if rel.is_empty() {
        rel = "index.html".to_owned();
    }
    if rel == "presets" || rel.starts_with("presets/") {
        return not_found();
    }
    let Some(content) = assets::get(&rel) else {
        return not_found();
    };
    let ext = path_ext(&rel).to_lowercase();
    let mut content_type = mime_by_ext(&ext).to_owned();
    if content_type.is_empty() {
        content_type = match ext.as_str() {
            ".js" => "application/javascript; charset=utf-8".to_owned(),
            ".css" => "text/css; charset=utf-8".to_owned(),
            ".html" => "text/html; charset=utf-8".to_owned(),
            _ => "application/octet-stream".to_owned(),
        };
    }
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from(content))
        .expect("valid response")
}

/// 主应用 `/xyz/noobai/service` 的响应（对齐 Go `storage.SendJSON`）。
pub fn service_payload(url: &str) -> Response {
    send_json(200, &json!({"success": true, "url": url}))
}

/// 供测试/工具使用：`split_tags` 与 `dedupe` 的再导出。
pub fn normalize_tags(tags: &[String]) -> Vec<String> {
    dedupe(&split_tags(&tags.join(",")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_clean_matches_go() {
        assert_eq!(go_path_clean("/js/../index.html"), "/index.html");
        assert_eq!(go_path_clean("//js//main.js"), "/js/main.js");
        assert_eq!(go_path_clean("/"), "/");
        assert_eq!(go_path_clean("/presets/"), "/presets");
        assert_eq!(go_path_clean("/a/b/../../.."), "/");
    }

    #[test]
    fn mime_matches_probe() {
        assert_eq!(mime_by_ext(".js"), "application/javascript");
        assert_eq!(mime_by_ext(".css"), "text/css; charset=utf-8");
        assert_eq!(mime_by_ext(".html"), "text/html; charset=utf-8");
        assert_eq!(mime_by_ext(".webp"), "image/webp");
    }

    #[test]
    fn thumb_id_validation() {
        assert!(valid_artist_thumb_id("abc_DEF-123"));
        assert!(!valid_artist_thumb_id(""));
        assert!(!valid_artist_thumb_id("../x"));
        assert!(!valid_artist_thumb_id("a b"));
    }
}
