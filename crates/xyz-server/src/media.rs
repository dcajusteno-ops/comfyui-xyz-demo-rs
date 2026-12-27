//! 示例图下载队列与 LoRA 元数据（对齐 `internal/media/{exampleimages.go,lora.go,ssrf.go}`）：
//! `/xyz/example*` 全部端点（status/check/download/force-download/pause/resume/stop/open-folder/
//! example-image-files/file）与 `POST /xyz/lora/extract-metadata`。
//!
//! 响应里含 Go 结构体（`ExampleProgress` / `DownloadResult` / `LocalExampleFile`）时手拼外层 JSON：
//! 外层 map 按 key 排序，结构体字段保持 Go 声明顺序（`serde_json::Value` 会把嵌套对象也排序）。

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::Request;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::Response;
use serde_json::{json, Map, Value};

use xyz_core::exampleimages::{
    dedupe_download_items, ext_by_content_type, extension_from_url, extract_remote_media,
    is_private_ip, is_supported_ext, is_supported_video_ext, is_video_media, make_progress,
    media_stem_candidates, mime_by_ext, normalize_content_type, normalize_download_item,
    normalize_hash, normalize_hash_str, normalize_model_types, parse_http_url, path_escape,
    percent_decode_path, query_escape, safe_resolve, DownloadMedia, DownloadResult,
    ExampleProgress, LocalExampleFile, LoraItem,
};
use xyz_core::gopath;
use xyz_core::lora;

use crate::file_serve;
use crate::query::query_get;
use crate::storage::{
    read_json_body, send_error_for, send_json, send_json_raw, DEFAULT_BODY_LIMIT,
};

const MEDIA_ACCEPT: &str = "image/avif,image/webp,image/apng,image/*,video/*,*/*;q=0.8";
const MEDIA_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome Safari";
const MEDIA_REFERER: &str = "https://civitai.com/";

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
struct MediaError(String);

fn now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as f64 / 1000.0)
        .unwrap_or(0.0)
}

fn now_ms_int() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

struct JobState {
    running: bool,
    paused: bool,
    stop_requested: bool,
    progress: ExampleProgress,
    results: BTreeMap<String, DownloadResult>,
}

struct ManagerState {
    active: Option<Arc<Mutex<JobState>>>,
    last_prog: ExampleProgress,
    last_results: BTreeMap<String, DownloadResult>,
    cached_root: String,
}

pub struct MediaManager {
    comfy_base: String,
    client: reqwest::Client,
    media_client: reqwest::Client,
    state: Mutex<ManagerState>,
}

struct CheckResult {
    is_downloading: bool,
    total_models: usize,
    pending_count: usize,
    processed_count: usize,
    failed_count: usize,
    needs_download: bool,
}

impl MediaManager {
    pub fn new(comfy_base: String) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .expect("build media client");
        let media_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .expect("build media fetch client");
        Self {
            comfy_base,
            client,
            media_client,
            state: Mutex::new(ManagerState {
                active: None,
                last_prog: make_progress(0, "idle", now_ms()),
                last_results: BTreeMap::new(),
                cached_root: String::new(),
            }),
        }
    }

    // ---- 对外入口：/xyz/example* 全部端点 ----

    pub async fn handle(self: &Arc<Self>, req: Request) -> Response {
        let method = req.method().clone();
        let path =
            percent_decode_path(req.uri().path()).unwrap_or_else(|| req.uri().path().to_owned());
        let path_name = path.as_str();

        if method == Method::GET && path_name == "/xyz/example-images/status" {
            return self.current_status_payload();
        }
        if method == Method::POST && path_name == "/xyz/example-images/check" {
            let payload = match read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
                Ok(payload) => payload,
                Err(err) => return send_error_for(&err, 500),
            };
            let model_types =
                normalize_model_types(&[payload.get("model_types"), payload.get("modelTypes")]);
            let result = match self.check_example_images_needed(&model_types).await {
                Ok(result) => result,
                Err(err) => return send_error_for(&err, 500),
            };
            let text = format!(
                "{{\"failed_count\":{},\"is_downloading\":{},\"needs_download\":{},\"pending_count\":{},\"processed_count\":{},\"success\":true,\"total_models\":{}}}",
                result.failed_count,
                result.is_downloading,
                result.needs_download,
                result.pending_count,
                result.processed_count,
                result.total_models
            );
            return send_json_raw(200, &text);
        }
        if method == Method::POST
            && (path_name == "/xyz/example-images/download"
                || path_name == "/xyz/example-images/force-download")
        {
            let force_download = path_name == "/xyz/example-images/force-download";
            let payload = match read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
                Ok(payload) => payload,
                Err(err) => return send_error_for(&err, 500),
            };
            let started = match self.try_start(&payload).await {
                Ok(started) => started,
                Err(err) => return send_error_for(&err, 500),
            };
            if !started {
                let status = self.status_snapshot();
                let text = format!(
                    "{{\"error\":\"Example image download is already running\",\"status\":{},\"success\":false}}",
                    serde_json::to_string(&status).unwrap_or_else(|_| "{}".to_owned())
                );
                return send_json_raw(409, &text);
            }
            if !force_download {
                let status = self.status_snapshot();
                let text = format!(
                    "{{\"message\":\"Example image download started\",\"status\":{},\"success\":true}}",
                    serde_json::to_string(&status).unwrap_or_else(|_| "{}".to_owned())
                );
                return send_json_raw(200, &text);
            }
            let (status, results) = self.wait_active().await;
            let success = status.status != "error" && status.status != "stopped";
            let msg = if success {
                "Example images downloaded".to_owned()
            } else if let Some(last) = &status.last_error {
                last.clone()
            } else {
                "Example image download failed".to_owned()
            };
            let status_json = serde_json::to_string(&status).unwrap_or_else(|_| "{}".to_owned());
            let results_json = serde_json::to_string(&results).unwrap_or_else(|_| "{}".to_owned());
            let mut text = String::from("{");
            if !success {
                text.push_str(&format!(
                    "\"error\":{},",
                    serde_json::to_string(&status.last_error).unwrap_or_else(|_| "null".to_owned())
                ));
            }
            text.push_str(&format!(
                "\"message\":{},\"result\":{},\"status\":{},\"success\":{}",
                serde_json::to_string(&msg).unwrap_or_else(|_| "\"\"".to_owned()),
                results_json,
                status_json,
                success
            ));
            text.push('}');
            let code = if success { 200 } else { 500 };
            return send_json_raw(code, &text);
        }
        if method == Method::POST && path_name == "/xyz/example-images/pause" {
            self.control_job(|job| {
                job.paused = true;
                job.progress.status = "paused".to_owned();
            });
            return self.control_response();
        }
        if method == Method::POST && path_name == "/xyz/example-images/resume" {
            self.control_job(|job| {
                job.paused = false;
                job.progress.status = "running".to_owned();
            });
            return self.control_response();
        }
        if method == Method::POST && path_name == "/xyz/example-images/stop" {
            self.control_job(|job| {
                job.stop_requested = true;
                job.paused = false;
                job.progress.status = "stopping".to_owned();
            });
            return self.control_response();
        }
        if method == Method::POST && path_name == "/xyz/example-images/open-folder" {
            let payload = match read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
                Ok(payload) => payload,
                Err(err) => return send_error_for(&err, 500),
            };
            let hash = normalize_hash(&[payload.get("model_hash"), payload.get("modelHash")]);
            if hash.is_empty() {
                return send_json(
                    400,
                    &json!({"success": false, "error": "Missing model_hash parameter"}),
                );
            }
            let root = match self.example_images_root().await {
                Ok(root) => root,
                Err(err) => return send_error_for(&err, 500),
            };
            let folder = match safe_resolve(&root, &[&hash]) {
                Ok(folder) => folder,
                Err(err) => return send_error_for(&MediaError(err), 500),
            };
            let _ = fs::create_dir_all(&folder);
            open_folder(&folder);
            return send_json(
                200,
                &json!({"success": true, "path": folder, "mode": "system"}),
            );
        }
        if method == Method::GET && path_name == "/xyz/example-image-files" {
            let hash = normalize_hash_str(&query_get(req.uri(), "model_hash").unwrap_or_default());
            if hash.is_empty() {
                return send_json(
                    400,
                    &json!({"success": false, "error": "Missing model_hash parameter", "files": []}),
                );
            }
            let root = match self.example_images_root().await {
                Ok(root) => root,
                Err(err) => return send_error_for(&err, 500),
            };
            let files = match list_local_example_files(&root, &hash) {
                Ok(files) => files,
                Err(err) => return send_error_for(&MediaError(err), 500),
            };
            let files_json = match &files {
                Some(list) => serde_json::to_string(list).unwrap_or_else(|_| "[]".to_owned()),
                None => "null".to_owned(),
            };
            let text = format!("{{\"files\":{files_json},\"success\":true}}");
            return send_json_raw(200, &text);
        }
        if (method == Method::GET || method == Method::HEAD)
            && path_name.starts_with("/xyz/example-images/file/")
        {
            return self
                .serve_example_file(req.method(), req.headers(), &path)
                .await;
        }
        send_json(
            404,
            &json!({"success": false, "error": "Unknown xyz example images endpoint"}),
        )
    }

    // ---- 状态与任务控制 ----

    fn current_status_payload(&self) -> Response {
        let (is_downloading, progress) = {
            let state = self.state.lock().unwrap();
            let mut is_downloading = false;
            let mut progress = state.last_prog.clone();
            if let Some(job) = &state.active {
                let job = job.lock().unwrap();
                is_downloading = job.running;
                progress = job.progress.clone();
            }
            (is_downloading, progress)
        };
        let text = format!(
            "{{\"is_downloading\":{},\"is_migrating\":false,\"status\":{},\"success\":true}}",
            is_downloading,
            serde_json::to_string(&progress).unwrap_or_else(|_| "{}".to_owned())
        );
        send_json_raw(200, &text)
    }

    fn status_snapshot(&self) -> ExampleProgress {
        let state = self.state.lock().unwrap();
        if let Some(job) = &state.active {
            let job = job.lock().unwrap();
            return job.progress.clone();
        }
        state.last_prog.clone()
    }

    fn control_job(&self, f: impl FnOnce(&mut JobState)) {
        let state = self.state.lock().unwrap();
        if let Some(job) = &state.active {
            let mut job = job.lock().unwrap();
            f(&mut job);
        }
    }

    fn control_response(&self) -> Response {
        let status = self.status_snapshot();
        let text = format!(
            "{{\"status\":{},\"success\":true}}",
            serde_json::to_string(&status).unwrap_or_else(|_| "{}".to_owned())
        );
        send_json_raw(200, &text)
    }

    /// 对齐 `tryStart`：running 时返回 `Ok(false)`（调用方回 409）；
    /// 解析 items 失败返回错误（调用方回 500）；成功则开启后台任务并返回 `Ok(true)`。
    async fn try_start(self: &Arc<Self>, payload: &Map<String, Value>) -> Result<bool, MediaError> {
        {
            let state = self.state.lock().unwrap();
            if let Some(job) = &state.active {
                if job.lock().unwrap().running {
                    return Ok(false);
                }
            }
        }
        let items = self.resolve_download_items(payload).await?;
        let force = payload
            .get("force")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        let job = Arc::new(Mutex::new(JobState {
            running: true,
            paused: false,
            stop_requested: false,
            progress: make_progress(items.len(), "running", now_ms()),
            results: BTreeMap::new(),
        }));
        {
            let mut state = self.state.lock().unwrap();
            if let Some(active) = &state.active {
                if active.lock().unwrap().running {
                    return Ok(false);
                }
            }
            state.active = Some(job.clone());
        }
        let manager = self.clone();
        tokio::spawn(async move {
            if let Err(err) = manager.run_download_job(job.clone(), items, force).await {
                manager.fail_job(&job, &err.0);
            }
        });
        Ok(true)
    }

    /// 等待当前 active 任务结束并返回结果（force-download 用）。
    async fn wait_active(&self) -> (ExampleProgress, BTreeMap<String, DownloadResult>) {
        loop {
            let job = {
                let state = self.state.lock().unwrap();
                state.active.clone()
            };
            let Some(job) = job else {
                let state = self.state.lock().unwrap();
                return (state.last_prog.clone(), state.last_results.clone());
            };
            let (running, progress, results) = {
                let job = job.lock().unwrap();
                (job.running, job.progress.clone(), job.results.clone())
            };
            if !running {
                return (progress, results);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    fn fail_job(&self, job: &Arc<Mutex<JobState>>, message: &str) {
        let (progress, results) = {
            let mut job = job.lock().unwrap();
            job.running = false;
            job.progress.status = "error".to_owned();
            job.progress.last_error = Some(message.to_owned());
            job.progress.errors.push(message.to_owned());
            job.progress.end_time = Some(now_ms());
            (job.progress.clone(), job.results.clone())
        };
        let mut state = self.state.lock().unwrap();
        if state
            .active
            .as_ref()
            .is_some_and(|active| Arc::ptr_eq(active, job))
        {
            state.last_prog = progress;
            state.last_results = results;
            state.active = None;
        }
    }

    async fn run_download_job(
        self: &Arc<Self>,
        job: Arc<Mutex<JobState>>,
        items: Vec<LoraItem>,
        force: bool,
    ) -> Result<(), MediaError> {
        let root = self.example_images_root().await?;
        for item in &items {
            self.wait_for_job(&job).await;
            let stop = job.lock().unwrap().stop_requested;
            if stop {
                break;
            }
            let hash = normalize_hash_str(&item.sha256);
            {
                let mut job = job.lock().unwrap();
                job.progress.current_model = if !item.model_name.is_empty() {
                    item.model_name.clone()
                } else if !item.file_name.is_empty() {
                    item.file_name.clone()
                } else {
                    hash.clone()
                };
                job.progress.status = "running".to_owned();
            }

            let result = self.download_examples_for_item(&root, item, force).await;
            {
                let mut job = job.lock().unwrap();
                job.results.insert(result.hash.clone(), result.clone());
                job.progress.completed += 1;
                if result.ok {
                    job.progress.processed_models.push(result.hash.clone());
                    if force && result.downloaded > 0 {
                        job.progress.reprocessed_models.push(result.hash.clone());
                    }
                } else {
                    job.progress.failed_models.push(result.hash.clone());
                    let mut last = "Example image download failed".to_owned();
                    if let Some(errors) = &result.errors {
                        job.progress.errors.extend(errors.iter().cloned());
                        if let Some(text) = errors.last() {
                            last = text.clone();
                        }
                    }
                    job.progress.last_error = Some(last);
                }
            }
        }

        let (progress, results) = {
            let mut job = job.lock().unwrap();
            if job.stop_requested {
                job.progress.status = "stopped".to_owned();
                job.progress.last_error = Some("Example image download stopped".to_owned());
            } else if !job.progress.failed_models.is_empty() {
                job.progress.status = "error".to_owned();
                if job.progress.last_error.is_none() {
                    job.progress.last_error = Some(format!(
                        "{} model(s) failed",
                        job.progress.failed_models.len()
                    ));
                }
            } else {
                job.progress.status = "completed".to_owned();
            }
            job.progress.end_time = Some(now_ms());
            job.running = false;
            (job.progress.clone(), job.results.clone())
        };
        let mut state = self.state.lock().unwrap();
        if state
            .active
            .as_ref()
            .is_some_and(|active| Arc::ptr_eq(active, &job))
        {
            state.last_prog = progress;
            state.last_results = results;
            state.active = None;
        }
        Ok(())
    }

    async fn wait_for_job(&self, job: &Arc<Mutex<JobState>>) {
        loop {
            let wait = {
                let job = job.lock().unwrap();
                job.running && job.paused && !job.stop_requested
            };
            if !wait {
                return;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    // ---- ComfyUI LoRA Manager API ----

    async fn comfy_get_json(&self, endpoint: &str) -> Result<Map<String, Value>, MediaError> {
        let url = resolve_comfy_url(&self.comfy_base, endpoint);
        let resp = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|err| MediaError(err.to_string()))?;
        let status = resp.status();
        let body = resp
            .bytes()
            .await
            .map_err(|err| MediaError(err.to_string()))?;
        if status != StatusCode::OK {
            let cut = &body[..body.len().min(200)];
            let text = String::from_utf8_lossy(cut);
            return Err(MediaError(format!(
                "{endpoint} {}: {text}",
                status.as_u16()
            )));
        }
        let value: Value =
            serde_json::from_slice(&body).map_err(|err| MediaError(err.to_string()))?;
        match value {
            Value::Object(map) => Ok(map),
            other => Err(MediaError(format!(
                "json: cannot unmarshal {} into Go value of type map[string]interface {{}}",
                json_kind(&other)
            ))),
        }
    }

    async fn list_all_models(&self, model_types: &[String]) -> Result<Vec<LoraItem>, MediaError> {
        let mut all: Vec<LoraItem> = Vec::new();
        for model_type in model_types {
            let mut page: u64 = 1;
            loop {
                let q = format!("/api/lm/{model_type}/list?page={page}&page_size=100&sort_by=name");
                let data = self.comfy_get_json(&q).await?;
                let raw_items: Vec<Value> = data
                    .get("items")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                for raw in &raw_items {
                    if let Some(obj) = raw.as_object() {
                        all.push(normalize_download_item(obj, model_type));
                    }
                }
                let mut total_pages = 1.0f64;
                if let Some(tp) = data.get("total_pages").and_then(|v| v.as_f64()) {
                    if tp >= 1.0 {
                        total_pages = tp;
                    }
                }
                page += 1;
                if raw_items.is_empty() || (page as f64) > total_pages {
                    break;
                }
            }
        }
        Ok(dedupe_download_items(all))
    }

    async fn resolve_download_items(
        &self,
        payload: &Map<String, Value>,
    ) -> Result<Vec<LoraItem>, MediaError> {
        let model_types =
            normalize_model_types(&[payload.get("model_types"), payload.get("modelTypes")]);
        let mut items_from_payload: Vec<LoraItem> = Vec::new();
        if let Some(arr) = payload.get("items").and_then(|v| v.as_array()) {
            for raw in arr {
                if let Some(obj) = raw.as_object() {
                    let item = normalize_download_item(obj, &model_types[0]);
                    if !normalize_hash_str(&item.sha256).is_empty() {
                        items_from_payload.push(item);
                    }
                }
            }
        }
        let mut hashes: HashSet<String> = HashSet::new();
        if let Some(arr) = payload.get("model_hashes").and_then(|v| v.as_array()) {
            for h in arr {
                if let Some(s) = h.as_str() {
                    let hash = normalize_hash_str(s);
                    if !hash.is_empty() {
                        hashes.insert(hash);
                    }
                }
            }
        }

        if !items_from_payload.is_empty() {
            if hashes.is_empty() {
                return Ok(dedupe_download_items(items_from_payload));
            }
            let filtered: Vec<LoraItem> = items_from_payload
                .into_iter()
                .filter(|item| hashes.contains(&normalize_hash_str(&item.sha256)))
                .collect();
            return Ok(dedupe_download_items(filtered));
        }

        let listed = self.list_all_models(&model_types).await?;
        if !hashes.is_empty() {
            let filtered: Vec<LoraItem> = listed
                .into_iter()
                .filter(|item| hashes.contains(&normalize_hash_str(&item.sha256)))
                .collect();
            return Ok(dedupe_download_items(filtered));
        }
        Ok(dedupe_download_items(listed))
    }

    async fn check_example_images_needed(
        &self,
        model_types: &[String],
    ) -> Result<CheckResult, MediaError> {
        let items = self.list_all_models(model_types).await?;
        let root = self.example_images_root().await?;
        let mut pending = 0usize;
        let mut processed = 0usize;
        let mut failed = 0usize;
        for item in &items {
            let hash = normalize_hash_str(&item.sha256);
            if hash.is_empty() {
                failed += 1;
                continue;
            }
            let local_files = list_local_example_files(&root, &hash).map_err(MediaError)?;
            if local_files.as_ref().is_some_and(|files| !files.is_empty()) {
                processed += 1;
                continue;
            }
            let media = match self.get_model_metadata(item).await {
                Ok(metadata) => extract_remote_media(metadata.as_ref(), item),
                Err(_) => Vec::new(),
            };
            if !media.is_empty() {
                pending += 1;
            } else {
                processed += 1;
            }
        }
        let is_downloading = {
            let state = self.state.lock().unwrap();
            state
                .active
                .as_ref()
                .map(|job| job.lock().unwrap().running)
                .unwrap_or(false)
        };
        Ok(CheckResult {
            is_downloading,
            total_models: items.len(),
            pending_count: pending,
            processed_count: processed,
            failed_count: failed,
            needs_download: pending > 0,
        })
    }

    async fn get_model_metadata(
        &self,
        item: &LoraItem,
    ) -> Result<Option<Map<String, Value>>, MediaError> {
        if item.file_path.is_empty() {
            return Err(MediaError("no file_path".to_owned()));
        }
        let model_type = if item.model_type.is_empty() {
            "loras"
        } else {
            item.model_type.as_str()
        };
        let q = format!(
            "/api/lm/{model_type}/metadata?file_path={}",
            query_escape(&item.file_path)
        );
        let data = self.comfy_get_json(&q).await?;
        Ok(data.get("metadata").and_then(|v| v.as_object()).cloned())
    }

    // ---- 下载单个模型的示例图 ----

    async fn download_examples_for_item(
        &self,
        root: &str,
        item: &LoraItem,
        force: bool,
    ) -> DownloadResult {
        let hash = normalize_hash_str(&item.sha256);
        if hash.is_empty() {
            return DownloadResult {
                hash: "unknown".to_owned(),
                ok: false,
                files: Some(Vec::new()),
                downloaded: 0,
                skipped: 0,
                errors: Some(vec!["Missing SHA256 for model".to_owned()]),
                no_media: false,
            };
        }
        let folder = match safe_resolve(root, &[&hash]) {
            Ok(folder) => folder,
            Err(err) => {
                return DownloadResult {
                    hash,
                    ok: false,
                    files: Some(Vec::new()),
                    downloaded: 0,
                    skipped: 0,
                    errors: Some(vec![err]),
                    no_media: false,
                };
            }
        };
        let _ = fs::create_dir_all(&folder);

        let existing_files = list_local_example_files(root, &hash).ok().flatten();
        let media_items = match self.get_model_metadata(item).await {
            Ok(metadata) => extract_remote_media(metadata.as_ref(), item),
            Err(_) => Vec::new(),
        };
        let mut errors: Vec<String> = Vec::new();
        let mut downloaded = 0usize;
        let mut skipped = 0usize;

        if media_items.is_empty() {
            let skipped = existing_files
                .as_ref()
                .map(|files| files.len())
                .unwrap_or(0);
            return DownloadResult {
                hash,
                ok: true,
                files: existing_files,
                downloaded: 0,
                skipped,
                errors: None,
                no_media: true,
            };
        }

        for media in &media_items {
            let stems = media_stem_candidates(media);
            let current_files = list_local_example_files(root, &hash)
                .ok()
                .flatten()
                .unwrap_or_default();
            if !force && any_stem(&current_files, &stems) {
                skipped += 1;
                continue;
            }
            match self.download_media_file(media, &folder, &stems[0]).await {
                Ok(()) => downloaded += 1,
                Err(err) => errors.push(format!("{}: {err}", display_name(item, &hash))),
            }
        }

        let files = list_local_example_files(root, &hash).ok().flatten();
        let files_vec = files.clone().unwrap_or_default();
        let mut missing = 0usize;
        for media in &media_items {
            if !any_stem(&files_vec, &media_stem_candidates(media)) {
                missing += 1;
            }
        }
        if missing > 0 {
            errors.push(format!(
                "{}: {missing} media file(s) were not written locally",
                display_name(item, &hash)
            ));
        }

        let ok = errors.is_empty();
        DownloadResult {
            hash,
            ok,
            files,
            downloaded,
            skipped,
            errors: if errors.is_empty() {
                None
            } else {
                Some(errors)
            },
            no_media: false,
        }
    }

    async fn download_media_file(
        &self,
        media: &DownloadMedia,
        folder: &str,
        stem: &str,
    ) -> Result<(), String> {
        assert_public_media_host(&media.url).await?;
        let resp = self
            .media_client
            .get(&media.url)
            .header(header::ACCEPT, MEDIA_ACCEPT)
            .header(header::USER_AGENT, MEDIA_USER_AGENT)
            .header(header::REFERER, MEDIA_REFERER)
            .send()
            .await
            .map_err(|err| err.to_string())?;
        let status = resp.status();
        if status != StatusCode::OK {
            return Err(format!(
                "{} {} {}",
                media.url,
                status.as_u16(),
                status.canonical_reason().unwrap_or("")
            ));
        }
        let content_type = normalize_content_type(
            resp.headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or(""),
        );
        let url_ext = extension_from_url(&media.url);
        let content_ext = ext_by_content_type(&content_type).unwrap_or("");
        let mut ext = if content_ext.is_empty() {
            url_ext.clone()
        } else {
            content_ext.to_owned()
        };
        if ext.is_empty() {
            ext = if is_video_media(media) {
                ".mp4".to_owned()
            } else {
                ".jpeg".to_owned()
            };
        }
        let valid_binary_type = content_type.starts_with("image/")
            || content_type.starts_with("video/")
            || content_type == "application/octet-stream"
            || content_type == "binary/octet-stream"
            || content_type.is_empty();
        if !is_supported_ext(&ext) || (!valid_binary_type && !is_supported_ext(&url_ext)) {
            let unknown = if content_type.is_empty() {
                "unknown"
            } else {
                content_type.as_str()
            };
            return Err(format!(
                "Unsupported media response type {unknown} for {}",
                media.url
            ));
        }

        let target_file = safe_resolve(folder, &[&format!("{stem}{ext}")])
            .map_err(|_| "Resolved media path is outside the example image folder".to_owned())?;
        let temp_file = format!("{target_file}.download-{}.tmp", now_ms_int());

        let mut resp = resp;
        let write_result: Result<(), String> = async {
            let mut out = tokio::fs::File::create(&temp_file)
                .await
                .map_err(|err| gopath::path_error("open", &temp_file, &err))?;
            use tokio::io::AsyncWriteExt;
            while let Some(chunk) = resp.chunk().await.map_err(|err| err.to_string())? {
                out.write_all(&chunk)
                    .await
                    .map_err(|err| gopath::path_error("write", &temp_file, &err))?;
            }
            out.flush()
                .await
                .map_err(|err| gopath::path_error("write", &temp_file, &err))?;
            Ok(())
        }
        .await;
        if let Err(err) = write_result {
            let _ = fs::remove_file(&temp_file);
            return Err(err);
        }

        let _ = fs::remove_file(&target_file);
        if fs::rename(&temp_file, &target_file).is_err() {
            tokio::time::sleep(Duration::from_millis(500)).await;
            let _ = fs::remove_file(&target_file);
            if let Err(err) = fs::rename(&temp_file, &target_file) {
                let _ = fs::remove_file(&temp_file);
                return Err(format!(
                    "rename {} {}: {}",
                    temp_file,
                    target_file,
                    gopath::error_message(&err)
                ));
            }
        }
        Ok(())
    }

    // ---- 本地文件列表与文件服务 ----

    async fn serve_example_file(
        &self,
        method: &Method,
        req_headers: &HeaderMap,
        path: &str,
    ) -> Response {
        let Some(rest) = path.strip_prefix("/xyz/example-images/file/") else {
            return send_json(
                404,
                &json!({"success": false, "error": "Example image file not found"}),
            );
        };
        let Some((hash_part, name_part)) = rest.split_once('/') else {
            return send_json(
                404,
                &json!({"success": false, "error": "Example image file not found"}),
            );
        };
        if hash_part.is_empty() || name_part.is_empty() {
            return send_json(
                404,
                &json!({"success": false, "error": "Example image file not found"}),
            );
        }
        let hash = normalize_hash_str(&must_unescape(hash_part));
        let decoded_name = must_unescape(name_part);
        let file_name = gopath::base(&decoded_name);
        if hash.is_empty() || file_name.is_empty() || file_name != last_path_segment(&decoded_name)
        {
            return send_json(
                400,
                &json!({"success": false, "error": "Invalid example image path"}),
            );
        }
        let ext = gopath::ext(&file_name).to_lowercase();
        if !is_supported_ext(&ext) {
            return send_json(
                415,
                &json!({"success": false, "error": "Unsupported example media type"}),
            );
        }
        let root = match self.example_images_root().await {
            Ok(root) => root,
            Err(err) => return send_error_for(&err, 500),
        };
        let folder = match safe_resolve(&root, &[&hash]) {
            Ok(folder) => folder,
            Err(_) => {
                return send_json(
                    400,
                    &json!({"success": false, "error": "Invalid example image path"}),
                );
            }
        };
        let file_path = match safe_resolve(&folder, &[&file_name]) {
            Ok(file_path) => file_path,
            Err(_) => {
                return send_json(
                    400,
                    &json!({"success": false, "error": "Invalid example image path"}),
                );
            }
        };
        let info = match fs::metadata(&file_path) {
            Ok(info) => info,
            Err(err) => {
                return send_error_for(
                    &MediaError(gopath::path_error("GetFileAttributesEx", &file_path, &err)),
                    500,
                );
            }
        };
        let content_type = mime_by_ext(&ext).unwrap_or("application/octet-stream");
        let mut headers = HeaderMap::new();
        headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
        headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, max-age=60"),
        );
        let file = match tokio::fs::File::open(&file_path).await {
            Ok(file) => file,
            Err(err) => {
                return send_error_for(
                    &MediaError(gopath::path_error("open", &file_path, &err)),
                    500,
                );
            }
        };
        file_serve::serve_content(
            method,
            file,
            info.len(),
            info.modified().ok(),
            headers,
            req_headers,
        )
        .await
    }

    // ---- 根目录与工具 ----

    async fn example_images_root(&self) -> Result<String, MediaError> {
        let mut err: Option<MediaError> = None;
        match self.comfy_get_json("/api/lm/settings").await {
            Ok(data) => {
                let settings = data
                    .get("settings")
                    .and_then(|v| v.as_object())
                    .unwrap_or(&data);
                let root = settings
                    .get("example_images_path")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim().to_owned())
                    .unwrap_or_default();
                if !root.is_empty() {
                    if let Some(resolved) = gopath::abs(&root) {
                        let _ = fs::create_dir_all(&resolved);
                        self.state.lock().unwrap().cached_root = resolved.clone();
                        return Ok(resolved);
                    }
                } else {
                    err = Some(MediaError(
                        "No example_images_path configured in LoRA Manager settings".to_owned(),
                    ));
                }
            }
            Err(e) => err = Some(e),
        }
        let cached = self.state.lock().unwrap().cached_root.clone();
        if !cached.is_empty() {
            return Ok(cached);
        }
        if let Some(err) = err {
            return Err(err);
        }
        Err(MediaError(
            "No example_images_path configured in LoRA Manager settings".to_owned(),
        ))
    }
}

/// 处理 `POST /xyz/lora/extract-metadata`（对齐 `HandleLoraExtractMetadata`）。
pub async fn handle_lora_extract_metadata(req: Request) -> Response {
    let payload = match read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
        Ok(payload) => payload,
        Err(err) => return send_error_for(&err, 500),
    };
    let file_path = payload
        .get("file_path")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if file_path.is_empty() {
        return send_json(
            400,
            &json!({"success": false, "error": "Missing file_path"}),
        );
    }
    if !lora::is_allowed_safetensors_path(file_path) {
        return send_json(
            403,
            &json!({"success": false, "error": "file_path is not an allowed .safetensors path"}),
        );
    }
    let owned = file_path.to_owned();
    let result = tokio::task::spawn_blocking(move || lora::extract_safetensors_metadata(&owned))
        .await
        .unwrap_or_else(|err| Err(err.to_string()));
    match result {
        Ok(metadata) => {
            let metadata_json =
                serde_json::to_string(&metadata).unwrap_or_else(|_| "{}".to_owned());
            let text = format!("{{\"metadata\":{metadata_json},\"success\":true}}");
            send_json_raw(200, &text)
        }
        Err(err) => send_json(
            500,
            &json!({"success": false, "error": format!("Failed to extract metadata: {err}")}),
        ),
    }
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

/// 对齐 Go `base.ResolveReference(ref)`：`endpoint` 以 `/` 开头时替换 base 的路径。
fn resolve_comfy_url(base: &str, endpoint: &str) -> String {
    let origin = match base.find("://") {
        Some(i) => {
            let rest = &base[i + 3..];
            match rest.find('/') {
                Some(j) => &base[..i + 3 + j],
                None => base,
            }
        }
        None => base,
    };
    format!("{origin}{endpoint}")
}

/// 对齐 `listLocalExampleFiles`：目录不存在 → `Some([])`；目录存在但无受支持文件 → `None`（Go nil 切片）。
fn list_local_example_files(
    root: &str,
    hash: &str,
) -> Result<Option<Vec<LocalExampleFile>>, String> {
    let folder = safe_resolve(root, &[hash])?;
    let entries = match fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Some(Vec::new())),
        Err(err) => return Err(gopath::read_dir_error(std::path::Path::new(&folder), &err)),
    };
    let mut files: Vec<LocalExampleFile> = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let ext = gopath::ext(&name).to_lowercase();
        if !is_supported_ext(&ext) {
            continue;
        }
        let Ok(info) = entry.metadata() else {
            continue;
        };
        if info.len() == 0 {
            continue;
        }
        let is_video = is_supported_video_ext(&ext);
        let mtime_ms = gopath::system_time_millis(info.modified().ok());
        files.push(LocalExampleFile {
            name: name.clone(),
            path: format!(
                "/xyz/example-images/file/{hash}/{}?v={mtime_ms}",
                path_escape(&name)
            ),
            extension: ext,
            is_video,
            kind: if is_video { "video" } else { "image" }.to_owned(),
            source: "local".to_owned(),
        });
    }
    files.sort_by(|a, b| {
        let av = xyz_core::exampleimages::media_sort_value(&a.name);
        let bv = xyz_core::exampleimages::media_sort_value(&b.name);
        av.cmp(&bv).then_with(|| a.name.cmp(&b.name))
    });
    if files.is_empty() {
        Ok(None)
    } else {
        Ok(Some(files))
    }
}

fn any_stem(files: &[LocalExampleFile], stems: &[String]) -> bool {
    for file in files {
        let stem = xyz_core::exampleimages::file_stem(&file.name);
        if stems.contains(&stem) {
            return true;
        }
    }
    false
}

fn display_name(item: &LoraItem, hash: &str) -> String {
    if !item.model_name.is_empty() {
        return item.model_name.clone();
    }
    if !item.file_name.is_empty() {
        return item.file_name.clone();
    }
    hash.to_owned()
}

fn last_path_segment(s: &str) -> String {
    let replaced = s.replace('\\', "/");
    replaced.split('/').next_back().unwrap_or("").to_owned()
}

fn must_unescape(s: &str) -> String {
    percent_decode_path(s).unwrap_or_else(|| s.to_owned())
}

/// 对齐 `AssertPublicMediaHost`：域名形态的媒体 URL 在 fetch 前做 DNS 解析复查，
/// 任一解析结果落在私网/回环即拒绝。
async fn assert_public_media_host(raw: &str) -> Result<(), String> {
    let Some(parsed) = parse_http_url(raw) else {
        return Err(format!("parse {raw:?}: invalid URL"));
    };
    let host = parsed.host.to_lowercase();
    if host.parse::<IpAddr>().is_ok() {
        return Ok(());
    }
    let lookup = tokio::time::timeout(
        Duration::from_secs(10),
        tokio::net::lookup_host((host.as_str(), 80u16)),
    )
    .await;
    let addresses = match lookup {
        Ok(Ok(addrs)) => addrs.collect::<Vec<_>>(),
        Ok(Err(err)) => return Err(format!("DNS lookup failed for {host}: {err}")),
        Err(_) => return Err(format!("DNS lookup failed for {host}: i/o timeout")),
    };
    for addr in addresses {
        let ip_text = match addr.ip() {
            IpAddr::V4(v4) => v4.to_string(),
            IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
                Some(v4) => v4.to_string(),
                None => v6.to_string(),
            },
        };
        if is_private_ip(&ip_text) {
            return Err(format!(
                "Blocked media host resolving to a private address: {host} → {ip_text}"
            ));
        }
    }
    Ok(())
}

fn open_folder(folder: &str) {
    let folder = folder.to_owned();
    std::thread::spawn(move || {
        #[cfg(windows)]
        let _ = std::process::Command::new("explorer.exe")
            .arg(&folder)
            .status();
        #[cfg(target_os = "macos")]
        let _ = std::process::Command::new("open").arg(&folder).status();
        #[cfg(all(unix, not(target_os = "macos")))]
        let _ = std::process::Command::new("xdg-open").arg(&folder).status();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;

    fn tmp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("target")
            .join("test-tmp")
            .join(format!("media-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create tmp dir");
        dir
    }

    fn manager_with_root(root: &str) -> Arc<MediaManager> {
        let manager = Arc::new(MediaManager::new("http://127.0.0.1:1".to_owned()));
        manager.state.lock().unwrap().cached_root = root.to_owned();
        manager
    }

    async fn body_bytes(resp: Response) -> Vec<u8> {
        axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .expect("read body")
            .to_vec()
    }

    #[tokio::test]
    async fn serve_example_file_range() {
        let root = tmp_dir("range");
        let hash = "a".repeat(64);
        let dir = root.join(&hash);
        fs::create_dir_all(&dir).unwrap();
        let payload: Vec<u8> = b"0123456789".iter().copied().cycle().take(10_000).collect();
        fs::write(dir.join("image_0.mp4"), &payload).unwrap();
        let manager = manager_with_root(&root.display().to_string());

        let cases: [(&str, usize, usize); 3] = [
            ("bytes=0-", 0, payload.len() - 1),
            ("bytes=100-199", 100, 199),
            ("bytes=-500", payload.len() - 500, payload.len() - 1),
        ];
        for (range_header, want_start, want_end) in cases {
            let path = format!("/xyz/example-images/file/{hash}/image_0.mp4");
            let mut headers = HeaderMap::new();
            headers.insert("range", HeaderValue::from_str(range_header).unwrap());
            let resp = manager
                .serve_example_file(&Method::GET, &headers, &path)
                .await;
            assert_eq!(resp.status(), 206, "{range_header}");
            let want_range = format!("bytes {want_start}-{want_end}/{}", payload.len());
            assert_eq!(
                resp.headers()
                    .get("content-range")
                    .unwrap()
                    .to_str()
                    .unwrap(),
                want_range,
                "{range_header}"
            );
            let body = body_bytes(resp).await;
            assert_eq!(body, &payload[want_start..=want_end], "{range_header}");
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn serve_example_file_errors_and_headers() {
        let root = tmp_dir("serve");
        let hash = "b".repeat(64);
        let dir = root.join(&hash);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("image_0.png"), b"pngdata").unwrap();
        let manager = manager_with_root(&root.display().to_string());

        let path = format!("/xyz/example-images/file/{hash}/image_0.png");
        let headers = HeaderMap::new();
        let resp = manager
            .serve_example_file(&Method::GET, &headers, &path)
            .await;
        assert_eq!(resp.status(), 200);
        assert_eq!(resp.headers().get("content-type").unwrap(), "image/png");
        assert_eq!(resp.headers().get("accept-ranges").unwrap(), "bytes");
        assert_eq!(
            resp.headers().get("cache-control").unwrap(),
            "private, max-age=60"
        );
        assert!(resp.headers().get("etag").is_none());
        assert!(resp.headers().get("x-content-type-options").is_none());
        assert_eq!(body_bytes(resp).await, b"pngdata");

        let bad_hash = format!("/xyz/example-images/file/{}/image_0.png", "z".repeat(64));
        let resp = manager
            .serve_example_file(&Method::GET, &headers, &bad_hash)
            .await;
        assert_eq!(resp.status(), 400);

        let bad_ext = format!("/xyz/example-images/file/{hash}/image_0.txt");
        let resp = manager
            .serve_example_file(&Method::GET, &headers, &bad_ext)
            .await;
        assert_eq!(resp.status(), 415);

        let missing = format!("/xyz/example-images/file/{hash}/image_9.png");
        let resp = manager
            .serve_example_file(&Method::GET, &headers, &missing)
            .await;
        assert_eq!(resp.status(), 500);
        let body = String::from_utf8(body_bytes(resp).await).unwrap();
        assert!(!body.contains("Failed to extract"));
        assert!(body.contains("GetFileAttributesEx "), "{body}");
        assert!(
            body.contains("The system cannot find the file specified."),
            "{body}"
        );

        let no_match = "/xyz/example-images/file/onlyhash";
        let resp = manager
            .serve_example_file(&Method::GET, &headers, no_match)
            .await;
        assert_eq!(resp.status(), 404);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn list_local_example_files_matches_go() {
        let root = tmp_dir("list");
        let root_str = root.display().to_string();
        let hash = "c".repeat(64);
        assert_eq!(
            list_local_example_files(&root_str, &hash).unwrap(),
            Some(Vec::new()),
            "目录不存在 → 空数组"
        );
        let dir = root.join(&hash);
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(
            list_local_example_files(&root_str, &hash).unwrap(),
            None,
            "目录存在但为空 → nil（JSON null）"
        );
        fs::write(dir.join("image_10.png"), b"x").unwrap();
        fs::write(dir.join("image_2.png"), b"x").unwrap();
        fs::write(dir.join("custom_7.jpg"), b"x").unwrap();
        fs::write(dir.join("other.webp"), b"x").unwrap();
        fs::write(dir.join("empty.png"), b"").unwrap();
        fs::write(dir.join("note.txt"), b"x").unwrap();
        fs::create_dir_all(dir.join("sub.png")).unwrap();
        let files = list_local_example_files(&root_str, &hash).unwrap().unwrap();
        let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["image_2.png", "image_10.png", "custom_7.jpg", "other.webp"]
        );
        assert_eq!(files[0].extension, ".png");
        assert_eq!(files[0].kind, "image");
        assert!(!files[0].is_video);
        assert_eq!(files[0].source, "local");
        assert!(files[0]
            .path
            .starts_with(&format!("/xyz/example-images/file/{hash}/image_2.png?v=")));
        assert!(list_local_example_files(&root_str, "../evil").is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn status_and_unknown_endpoints() {
        let manager = Arc::new(MediaManager::new("http://127.0.0.1:1".to_owned()));
        let req = Request::builder()
            .method("GET")
            .uri("/xyz/example-images/status")
            .body(Body::empty())
            .unwrap();
        let resp = manager.handle(req).await;
        assert_eq!(resp.status(), 200);
        let body = String::from_utf8(body_bytes(resp).await).unwrap();
        assert!(
            body.starts_with(
                "{\"is_downloading\":false,\"is_migrating\":false,\"status\":{\"total\":0,\"completed\":0,\"current_model\":\"\",\"status\":\"idle\",\"errors\":[],\"last_error\":null,\"start_time\":null,\"end_time\":null,\"processed_models\":[],\"refreshed_models\":[],\"failed_models\":[],\"reprocessed_models\":[]},\"success\":true}"
            ),
            "{body}"
        );

        let req = Request::builder()
            .method("GET")
            .uri("/xyz/example-images/unknown")
            .body(Body::empty())
            .unwrap();
        let resp = manager.handle(req).await;
        assert_eq!(resp.status(), 404);
        let body = String::from_utf8(body_bytes(resp).await).unwrap();
        assert_eq!(
            body,
            "{\"error\":\"Unknown xyz example images endpoint\",\"success\":false}\n"
        );

        let req = Request::builder()
            .method("GET")
            .uri("/xyz/example-image-files")
            .body(Body::empty())
            .unwrap();
        let resp = manager.handle(req).await;
        assert_eq!(resp.status(), 400);
        let body = String::from_utf8(body_bytes(resp).await).unwrap();
        assert_eq!(
            body,
            "{\"error\":\"Missing model_hash parameter\",\"files\":[],\"success\":false}\n"
        );

        let req = Request::builder()
            .method("POST")
            .uri("/xyz/example-images/open-folder")
            .header("content-type", "application/json")
            .body(Body::from("{}"))
            .unwrap();
        let resp = manager.handle(req).await;
        assert_eq!(resp.status(), 400);
        let body = String::from_utf8(body_bytes(resp).await).unwrap();
        assert_eq!(
            body,
            "{\"error\":\"Missing model_hash parameter\",\"success\":false}\n"
        );
    }

    #[test]
    fn handle_future_is_send() {
        fn assert_send<T: Send>(_: T) {}
        let manager = Arc::new(MediaManager::new("http://127.0.0.1:1".to_owned()));
        let req = Request::builder()
            .uri("/xyz/example-images/status")
            .body(Body::empty())
            .unwrap();
        assert_send(manager.handle(req));
    }

    #[tokio::test]
    async fn assert_public_media_host_blocks_localhost_and_allows_ip_literal() {
        let err = assert_public_media_host("https://localhost/a.png")
            .await
            .unwrap_err();
        assert!(
            err.starts_with("Blocked media host resolving to a private address: localhost → "),
            "{err}"
        );
        assert!(assert_public_media_host("https://8.8.8.8/a.png")
            .await
            .is_ok());
        assert!(assert_public_media_host("not a url").await.is_err());
    }

    #[test]
    fn resolve_comfy_url_matches_go_resolve_reference() {
        assert_eq!(
            resolve_comfy_url("http://127.0.0.1:8188", "/api/lm/settings"),
            "http://127.0.0.1:8188/api/lm/settings"
        );
        assert_eq!(
            resolve_comfy_url("http://127.0.0.1:8188/", "/api/lm/settings"),
            "http://127.0.0.1:8188/api/lm/settings"
        );
        assert_eq!(
            resolve_comfy_url("http://host:8188/comfy/", "/api/lm/settings"),
            "http://host:8188/api/lm/settings"
        );
    }
}
