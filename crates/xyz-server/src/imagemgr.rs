//! 图片管理器（对齐 `internal/api/imagemgr.go` + `imagemgr_service.go`，SSOT 是 `server/imageManager.ts`）：
//! `/xyz/images/{config,browse,file,delete,service}` + 外置独立服务（127.0.0.1:9124–9133）。
//!
//! 读接口（browse/file）允许局域网访问；写接口（config/delete）只允许本机回环地址——
//! 本服务监听 0.0.0.0，缺这层校验等于把「局域网任意人删本机图片」暴露出去。

use std::collections::HashSet;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::Response;
use axum::routing::any;
use axum::Router;
use futures_util::StreamExt;
use serde::Serialize;
use serde_json::{json, Value};

use crate::file_serve;
use crate::gopath;
use crate::query::query_get;
use crate::static_files;
use crate::storage::{
    atomic_write_json, parse_json_object, read_json_body, read_json_file, send_error_for,
    send_json, send_json_raw, DEFAULT_BODY_LIMIT,
};
use crate::uistate::UiStateStore;

/// 同 TS 的 `IMAGE_ROUTE_PREFIX`。
pub const IMAGE_ROUTE_PREFIX: &str = "/xyz/images";
/// 同 TS 的 `IMAGE_MAX_FILE_BYTES`。
pub const IMAGE_MAX_FILE_BYTES: u64 = 30 << 20;
/// 单目录扫描上限（同 TS）。
pub const IMAGE_SCAN_LIMIT: usize = 5000;
/// 单次响应图片数上限（同 TS）。
pub const IMAGE_RETURN_LIMIT: usize = 2000;
/// 单次删除路径数上限（同 TS）。
pub const IMAGE_DELETE_LIMIT: usize = 500;

const IMAGE_DETECT_TIMEOUT: Duration = Duration::from_secs(3);
const IMAGE_DETECT_CACHE: Duration = Duration::from_secs(60);

const IMAGE_SERVICE_PORT_BASE: u16 = 9124;
const IMAGE_SERVICE_PORT_MAX: u16 = 9133;

/// 同 TS 的 `ImageEntry`。
#[derive(Debug, Clone, Serialize)]
pub struct ImageEntry {
    pub name: String,
    pub size: i64,
    pub mtime: i64,
}

/// 同 TS 的 `FailedFile`。
#[derive(Debug, Clone, Serialize)]
pub struct FailedFile {
    pub path: String,
    pub error: String,
}

/// 回收站能力（`xyz-app` 用 `xyz-platform::recycle` 适配；`None` 时按非 Windows 语义逐条报错）。
pub trait RecycleBin: Send + Sync {
    fn move_to_recycle_bin(&self, paths: &[String]) -> Vec<FailedFile>;
}

#[derive(Debug, Clone)]
pub struct Detected {
    pub dir: String,
    pub source: &'static str,
}

#[derive(Debug, Clone)]
struct ImageConfig {
    root_dir: String,
    root_source: &'static str,
    saved_root_dir: String,
    output_dir: String,
    output_dir_source: &'static str,
    output_dir_exists: bool,
    root_exists: bool,
    trash_enabled: bool,
}

#[derive(Debug, Clone)]
struct ImageSettings {
    root_dir: String,
    trash_enabled: bool,
}

struct DetectCache {
    key: String,
    at: Instant,
    value: Detected,
}

/// 承载图片管理器的路径、ComfyUI 地址与可注入的回收站实现。
pub struct ImageHandler {
    repo_root: PathBuf,
    comfy_base: String,
    client: reqwest::Client,
    recycle: Option<Arc<dyn RecycleBin>>,
    service_url: Mutex<String>,
    detect_cache: tokio::sync::Mutex<Option<DetectCache>>,
    write_mu: Mutex<()>,
}

impl ImageHandler {
    pub fn new(repo_root: PathBuf, comfy_base: String) -> Self {
        let client = reqwest::Client::builder()
            .timeout(IMAGE_DETECT_TIMEOUT)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            repo_root,
            comfy_base,
            client,
            recycle: None,
            service_url: Mutex::new(String::new()),
            detect_cache: tokio::sync::Mutex::new(None),
            write_mu: Mutex::new(()),
        }
    }

    pub fn with_recycle_bin(mut self, recycle: Arc<dyn RecycleBin>) -> Self {
        self.recycle = Some(recycle);
        self
    }

    /// 外置图片管理页地址（`build_router` 启动服务后注入；空串 = 未启动）。
    pub fn set_service_url(&self, url: String) {
        *self.service_url.lock().unwrap_or_else(|e| e.into_inner()) = url;
    }

    pub fn service_url(&self) -> String {
        self.service_url
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn settings_path(&self) -> PathBuf {
        self.repo_root.join("data").join("image-settings.json")
    }

    fn read_settings(&self) -> ImageSettings {
        // 缺省 trashEnabled = true：老存档没有这个字段时仍然走回收站（更安全）
        let mut settings = ImageSettings {
            root_dir: String::new(),
            trash_enabled: true,
        };
        let Some(data) = read_json_file(&self.settings_path()) else {
            return settings;
        };
        if let Some(root) = data.get("rootDir").and_then(|v| v.as_str()) {
            settings.root_dir = root.to_owned();
        }
        if let Some(enabled) = data.get("trashEnabled").and_then(|v| v.as_bool()) {
            settings.trash_enabled = enabled;
        }
        settings
    }

    fn write_settings(&self, next: &ImageSettings) -> Result<(), String> {
        let _guard = self.write_mu.lock().unwrap_or_else(|e| e.into_inner());
        let file = self.settings_path();
        if let Some(parent) = file.parent() {
            if let Err(err) = fs::create_dir_all(parent) {
                return Err(gopath::path_error(
                    "mkdir",
                    &parent.display().to_string(),
                    &err,
                ));
            }
        }
        let payload = json!({
            "rootDir": next.root_dir,
            "trashEnabled": next.trash_enabled,
        });
        atomic_write_json(&file, &payload).map_err(|err| err.to_string())
    }

    async fn fetch_comfy_argv(&self) -> Option<Vec<String>> {
        if !is_local_comfy_target(&self.comfy_base) {
            return None;
        }
        let base = self.comfy_base.trim_end_matches('/');
        let url = format!("{base}/api/system_stats");
        let resp = self.client.get(&url).send().await.ok()?;
        if resp.status() != reqwest::StatusCode::OK {
            return None;
        }
        // 最多读 1 MiB（对齐 io.LimitReader(resp.Body, 1<<20)）
        let mut stream = resp.bytes_stream();
        let mut raw: Vec<u8> = Vec::new();
        while let Some(chunk) = stream.next().await {
            let Ok(chunk) = chunk else {
                return None;
            };
            let need = (1 << 20) - raw.len();
            if chunk.len() >= need {
                raw.extend_from_slice(&chunk[..need]);
                break;
            }
            raw.extend_from_slice(&chunk);
        }
        let body = parse_json_object(&raw).ok()?;
        let system = body.get("system").and_then(|v| v.as_object());
        let argv_raw = system
            .and_then(|s| s.get("argv"))
            .and_then(|v| v.as_array());
        let mut argv = Vec::new();
        if let Some(items) = argv_raw {
            for item in items {
                if let Some(text) = item.as_str() {
                    argv.push(text.to_owned());
                }
            }
        }
        Some(argv)
    }

    async fn detect_output_dir(&self) -> Detected {
        let mut cache = self.detect_cache.lock().await;
        if let Some(entry) = cache.as_ref() {
            if entry.key == self.comfy_base && entry.at.elapsed() < IMAGE_DETECT_CACHE {
                return entry.value.clone();
            }
        }
        let argv = self.fetch_comfy_argv().await;
        let value = match argv {
            Some(argv) => detect_image_output_dir(
                &argv,
                &std::env::var("COMFYUI_OUTPUT_DIR").unwrap_or_default(),
            ),
            None => Detected {
                dir: String::new(),
                source: "none",
            },
        };
        *cache = Some(DetectCache {
            key: self.comfy_base.clone(),
            at: Instant::now(),
            value: value.clone(),
        });
        value
    }

    async fn resolve_config(&self) -> ImageConfig {
        let settings = self.read_settings();
        let saved = settings.root_dir.clone();
        let detected = self.detect_output_dir().await;
        let output_exists = is_dir(&detected.dir);

        if is_dir(&saved) {
            return ImageConfig {
                root_dir: saved.clone(),
                root_source: "saved",
                saved_root_dir: saved,
                output_dir: detected.dir,
                output_dir_source: detected.source,
                output_dir_exists: output_exists,
                root_exists: true,
                trash_enabled: settings.trash_enabled,
            };
        }
        if output_exists {
            return ImageConfig {
                root_dir: detected.dir.clone(),
                root_source: "detected",
                saved_root_dir: saved,
                output_dir: detected.dir,
                output_dir_source: detected.source,
                output_dir_exists: true,
                root_exists: true,
                trash_enabled: settings.trash_enabled,
            };
        }
        ImageConfig {
            root_dir: String::new(),
            root_source: "none",
            saved_root_dir: saved,
            output_dir: detected.dir,
            output_dir_source: detected.source,
            output_dir_exists: false,
            root_exists: false,
            trash_enabled: settings.trash_enabled,
        }
    }

    /// 返回外置图片管理页地址（主应用专用；页面本身在独立端口）。
    pub async fn handle_service(&self, req: Request) -> Response {
        if *req.method() != Method::GET {
            return method_not_allowed();
        }
        let url = self.service_url();
        if url.is_empty() {
            return send_json(
                200,
                &json!({"success": false, "error": "图片管理服务未启动"}),
            );
        }
        send_json(200, &json!({"success": true, "url": url}))
    }

    /// 处理 `/xyz/images/config`。
    pub async fn handle_config(&self, req: Request) -> Response {
        match *req.method() {
            Method::GET => {
                let config = self.resolve_config().await;
                let drives = list_image_drives();
                send_json(200, &image_config_payload(&config, &drives))
            }
            Method::POST => self.save_config(req).await,
            _ => method_not_allowed(),
        }
    }

    async fn save_config(&self, req: Request) -> Response {
        if !is_loopback_request(&req) {
            return send_json(403, &json!({"success": false, "error": "仅允许本机操作"}));
        }
        let payload = match read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
            Ok(payload) => payload,
            Err(err) => return send_error_for(&err, 400),
        };
        let mut settings = self.read_settings();
        let mut changed = false;

        if let Some(raw) = payload.get("rootDir").and_then(|v| v.as_str()) {
            let next = raw.trim().to_owned();
            if !next.is_empty() {
                if !gopath::is_abs(&next) {
                    return send_json(
                        400,
                        &json!({"success": false, "error": "rootDir 必须是绝对路径"}),
                    );
                }
                if !is_dir(&next) {
                    return send_json(400, &json!({"success": false, "error": "目录不存在"}));
                }
            }
            settings.root_dir = next;
            changed = true;
        }
        if let Some(enabled) = payload.get("trashEnabled").and_then(|v| v.as_bool()) {
            settings.trash_enabled = enabled;
            changed = true;
        }
        if !changed {
            return send_json(
                400,
                &json!({"success": false, "error": "rootDir 或 trashEnabled 至少提供一个"}),
            );
        }

        if let Err(err) = self.write_settings(&settings) {
            return send_json(500, &json!({"success": false, "error": err}));
        }
        let config = self.resolve_config().await;
        let drives = list_image_drives();
        send_json(200, &image_config_payload(&config, &drives))
    }

    /// 处理 `/xyz/images/browse`。
    pub async fn handle_browse(&self, req: Request) -> Response {
        if *req.method() != Method::GET {
            return method_not_allowed();
        }
        let raw = query_get(req.uri(), "dir")
            .unwrap_or_default()
            .trim()
            .to_owned();
        let config = self.resolve_config().await;

        let target = if !raw.is_empty() {
            if !gopath::is_abs(&raw) {
                return browse_error(&raw, "dir 必须是绝对路径", &config.root_dir);
            }
            match gopath::abs(&raw) {
                Some(abs) => abs,
                None => {
                    let err = std::env::current_dir()
                        .err()
                        .map(|e| format!("getwd: {e}"))
                        .unwrap_or_default();
                    return browse_error(&raw, &err, &config.root_dir);
                }
            }
        } else {
            config.root_dir.clone()
        };

        if target.is_empty() {
            return browse_error("", "未设置根目录", "");
        }

        match list_image_dir(&target) {
            Ok(listing) => {
                let parent = gopath::dir(&target);
                let parent_opt = if parent == target {
                    None
                } else {
                    Some(parent.as_str())
                };
                send_browse(BrowsePayload {
                    success: true,
                    dir: &target,
                    parent: parent_opt,
                    folders: &listing.folders,
                    images: &listing.images,
                    total: listing.total,
                    truncated: listing.truncated,
                    error: "",
                    nearest: "",
                })
            }
            Err(err) => {
                let nearest = nearest_existing_image_dir(&target, 8);
                browse_error(&target, &err, &nearest)
            }
        }
    }

    /// 处理 `/xyz/images/file`（GET/HEAD）。
    pub async fn handle_file(&self, req: Request) -> Response {
        let method = req.method().clone();
        if method != Method::GET && method != Method::HEAD {
            return method_not_allowed();
        }
        let raw = query_get(req.uri(), "path")
            .unwrap_or_default()
            .trim()
            .to_owned();
        if raw.is_empty() || !gopath::is_abs(&raw) {
            return send_json(
                400,
                &json!({"success": false, "error": "path 必须是绝对路径"}),
            );
        }
        if !is_image_name(&raw) {
            return send_json(
                400,
                &json!({"success": false, "error": "不是支持的图片格式"}),
            );
        }
        let config = self.resolve_config().await;
        if config.root_dir.is_empty() {
            return send_json(403, &json!({"success": false, "error": "未设置根目录"}));
        }
        if !is_inside_image_root(&config.root_dir, &raw) {
            return send_json(
                403,
                &json!({"success": false, "error": "path 不在默认根目录内"}),
            );
        }
        let info = match fs::symlink_metadata(&raw) {
            Ok(info) if info.is_file() => info,
            _ => return send_json(404, &json!({"success": false, "error": "文件不存在"})),
        };
        if info.len() > IMAGE_MAX_FILE_BYTES {
            return send_json(413, &json!({"success": false, "error": "图片超过 30MB"}));
        }
        let file = match tokio::fs::File::open(&raw).await {
            Ok(file) => file,
            Err(err) => {
                return send_json(
                    500,
                    &json!({"success": false, "error": gopath::path_error("open", &raw, &err)}),
                );
            }
        };
        let size = info.len();
        let mtime = info.modified().ok();
        let mtime_ms = gopath::system_time_millis(mtime);
        let etag = image_etag(size as i64, mtime_ms);
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(image_mime_of(&raw)),
        );
        if let Ok(value) = HeaderValue::from_str(&etag) {
            headers.insert("etag", value);
        }
        headers.insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, max-age=60"),
        );
        headers.insert(
            "x-content-type-options",
            HeaderValue::from_static("nosniff"),
        );
        file_serve::serve_content(&method, file, size, mtime, headers, req.headers()).await
    }

    /// 处理 `/xyz/images/delete`。
    pub async fn handle_delete(&self, req: Request) -> Response {
        if *req.method() != Method::POST {
            return method_not_allowed();
        }
        if !is_loopback_request(&req) {
            return send_json(403, &json!({"success": false, "error": "仅允许本机操作"}));
        }
        if !same_origin_request(&req) {
            return send_json(403, &json!({"success": false, "error": "跨源请求被拒绝"}));
        }
        let content_type = req
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !content_type.contains("application/json") {
            return send_json(
                415,
                &json!({"success": false, "error": "需要 application/json"}),
            );
        }
        let payload = match read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
            Ok(payload) => payload,
            Err(err) => return send_error_for(&err, 400),
        };
        let Some(paths) = payload.get("paths") else {
            return send_json(400, &json!({"success": false, "error": "paths 必须是数组"}));
        };
        let config = self.resolve_config().await;
        if config.root_dir.is_empty() {
            return send_json(400, &json!({"success": false, "error": "未设置根目录"}));
        }

        let (accepted, mut failed) = plan_image_delete(paths, &config.root_dir);
        let mode;
        if config.trash_enabled {
            mode = "trash";
            if !accepted.is_empty() {
                let results = match self.recycle.clone() {
                    Some(recycle) => {
                        let batch = accepted.clone();
                        tokio::task::spawn_blocking(move || recycle.move_to_recycle_bin(&batch))
                            .await
                            .unwrap_or_else(|_| {
                                vec![FailedFile {
                                    path: String::new(),
                                    error: "回收站操作失败".to_owned(),
                                }]
                            })
                    }
                    None => accepted
                        .iter()
                        .map(|path| FailedFile {
                            path: path.clone(),
                            error: "仅 Windows 支持回收站".to_owned(),
                        })
                        .collect(),
                };
                failed.extend(results);
            }
        } else {
            mode = "delete";
            for path in &accepted {
                if let Err(err) = fs::remove_file(path) {
                    failed.push(FailedFile {
                        path: path.clone(),
                        error: gopath::path_error("remove", path, &err),
                    });
                }
            }
        }
        let failed_set: HashSet<String> = failed
            .iter()
            .filter(|item| !item.path.is_empty())
            .map(|item| item.path.to_lowercase())
            .collect();
        let deleted: Vec<String> = accepted
            .into_iter()
            .filter(|path| !failed_set.contains(&path.to_lowercase()))
            .collect();

        // 外层键按字母序；failed 里的 FailedFile 保留结构体字段顺序 path/error
        let body = format!(
            r#"{{"deleted":{},"failed":{},"mode":{},"success":true}}"#,
            json_text(&deleted),
            json_text(&failed),
            json_text(mode),
        );
        send_json_raw(200, &body)
    }
}

fn method_not_allowed() -> Response {
    send_json(
        405,
        &json!({"success": false, "error": "Method Not Allowed"}),
    )
}

fn image_ext_of(name: &str) -> String {
    gopath::ext(name).to_lowercase()
}

pub fn is_image_name(name: &str) -> bool {
    matches!(
        image_ext_of(name).as_str(),
        ".png" | ".jpg" | ".jpeg" | ".webp" | ".gif" | ".avif" | ".bmp"
    )
}

pub fn image_mime_of(name: &str) -> &'static str {
    match image_ext_of(name).as_str() {
        ".png" => "image/png",
        ".jpg" | ".jpeg" => "image/jpeg",
        ".webp" => "image/webp",
        ".gif" => "image/gif",
        ".avif" => "image/avif",
        ".bmp" => "image/bmp",
        _ => "application/octet-stream",
    }
}

/// 同 TS 的 `argValue`：`--flag value` 与 `--flag=value` 都认。
pub fn arg_value(args: &[String], flag: &str) -> String {
    let prefix = format!("{flag}=");
    for (i, item) in args.iter().enumerate() {
        if item == flag {
            let Some(next) = args.get(i + 1) else {
                return String::new();
            };
            if next.starts_with('-') {
                return String::new();
            }
            return next.clone();
        }
        if let Some(rest) = item.strip_prefix(&prefix) {
            return rest.to_owned();
        }
    }
    String::new()
}

fn resolve_image_dir(base_dir: &str, value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    if gopath::is_abs(value) {
        return gopath::abs(value).unwrap_or_default();
    }
    if base_dir.is_empty() {
        return String::new();
    }
    gopath::abs(&gopath::join(&[base_dir, value])).unwrap_or_default()
}

/// 同 TS 的 `detectOutputDir`：只认绝对且可信的来源，宁可 none 也不猜。
pub fn detect_image_output_dir(argv: &[String], env_value: &str) -> Detected {
    let env = env_value.trim();
    if !env.is_empty() {
        if let Some(abs) = gopath::abs(env) {
            return Detected {
                dir: abs,
                source: "env",
            };
        }
    }

    let mut main_arg = String::new();
    for item in argv {
        if gopath::base(item).eq_ignore_ascii_case("main.py") {
            main_arg = item.clone();
            break;
        }
    }
    let base_dir = if !main_arg.is_empty() && gopath::is_abs(&main_arg) {
        gopath::dir(&main_arg)
    } else {
        String::new()
    };

    let out = resolve_image_dir(&base_dir, &arg_value(argv, "--output-directory"));
    if !out.is_empty() {
        return Detected {
            dir: out,
            source: "argv-output",
        };
    }
    let base = resolve_image_dir(&base_dir, &arg_value(argv, "--base-directory"));
    if !base.is_empty() {
        if let Some(abs) = gopath::abs(&gopath::join(&[&base, "output"])) {
            return Detected {
                dir: abs,
                source: "argv-base",
            };
        }
    }
    if !base_dir.is_empty() {
        if let Some(abs) = gopath::abs(&gopath::join(&[&base_dir, "output"])) {
            return Detected {
                dir: abs,
                source: "argv-main",
            };
        }
    }
    Detected {
        dir: String::new(),
        source: "none",
    }
}

/// 同 TS 的 `isLocalComfyTarget`。
pub fn is_local_comfy_target(target: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(target) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_ascii_lowercase();
    host == "localhost" || host == "127.0.0.1" || host == "::1"
}

fn is_dir(target: &str) -> bool {
    if target.is_empty() {
        return false;
    }
    fs::metadata(target).map(|m| m.is_dir()).unwrap_or(false)
}

fn image_comparable_path(value: &str) -> String {
    let abs = gopath::abs(value).unwrap_or_else(|| gopath::clean(value));
    let trimmed = abs.trim_end_matches(['\\', '/']);
    trimmed.to_lowercase()
}

/// 必须按分隔符边界判断，否则 output2 会被误判为在 output 内。
pub fn is_inside_image_root(root: &str, target: &str) -> bool {
    if root.is_empty() || target.is_empty() {
        return false;
    }
    let base = image_comparable_path(root);
    let child = image_comparable_path(target);
    if child == base {
        return true;
    }
    child.starts_with(&format!("{base}\\"))
}

fn nearest_existing_image_dir(dir: &str, max_up: usize) -> String {
    let mut current = gopath::abs(dir).unwrap_or_else(|| gopath::clean(dir));
    for _ in 0..=max_up {
        if is_dir(&current) {
            return current;
        }
        let parent = gopath::dir(&current);
        if parent == current {
            break;
        }
        current = parent;
    }
    String::new()
}

struct DirListing {
    folders: Vec<String>,
    images: Vec<ImageEntry>,
    total: usize,
    truncated: bool,
}

fn list_image_dir(dir: &str) -> Result<DirListing, String> {
    let read = fs::read_dir(dir).map_err(|err| gopath::read_dir_error(Path::new(dir), &err))?;
    let mut entries: Vec<(String, bool)> = Vec::new();
    for entry in read {
        let Ok(entry) = entry else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        entries.push((name, is_dir));
    }
    // 对齐 Go os.ReadDir：按文件名排序后再扫描（截断顺序一致）
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut folders: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut truncated = false;
    for (name, is_dir) in entries {
        if is_dir {
            folders.push(name);
            continue;
        }
        if !is_image_name(&name) {
            continue;
        }
        if names.len() >= IMAGE_SCAN_LIMIT {
            truncated = true;
            break;
        }
        names.push(name);
    }
    folders.sort();
    names.sort();
    let total = names.len();
    if total > IMAGE_RETURN_LIMIT {
        truncated = true;
        names.truncate(IMAGE_RETURN_LIMIT);
    }
    let mut images = Vec::with_capacity(names.len());
    for name in &names {
        let Ok(info) = fs::metadata(Path::new(dir).join(name)) else {
            continue;
        };
        images.push(ImageEntry {
            name: name.clone(),
            size: info.len() as i64,
            mtime: gopath::system_time_millis(info.modified().ok()),
        });
    }
    Ok(DirListing {
        folders,
        images,
        total,
        truncated,
    })
}

fn image_etag(size: i64, mtime_ms: i64) -> String {
    format!("\"{size}-{mtime_ms}\"")
}

/// 同 TS 的 `planDelete`：绝对路径、根内、图片扩展名、常规文件、去重、条数上限。
pub fn plan_image_delete(raw_paths: &Value, root: &str) -> (Vec<String>, Vec<FailedFile>) {
    let mut accepted: Vec<String> = Vec::new();
    let mut failed: Vec<FailedFile> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    let Some(items) = raw_paths.as_array() else {
        failed.push(FailedFile {
            path: String::new(),
            error: "paths 必须是数组".to_owned(),
        });
        return (accepted, failed);
    };
    if root.is_empty() {
        failed.push(FailedFile {
            path: String::new(),
            error: "未设置根目录".to_owned(),
        });
        return (accepted, failed);
    }

    for (index, item) in items.iter().enumerate() {
        if index >= IMAGE_DELETE_LIMIT {
            failed.push(FailedFile {
                path: String::new(),
                error: "单次最多删除 500 张".to_owned(),
            });
            break;
        }
        let target = item.as_str().map(|s| s.trim()).unwrap_or("");
        if item.as_str().is_none() || target.is_empty() {
            failed.push(FailedFile {
                path: target.to_owned(),
                error: "路径无效".to_owned(),
            });
            continue;
        }
        let target = target.to_owned();
        if !gopath::is_abs(&target) {
            failed.push(FailedFile {
                path: target,
                error: "必须是绝对路径".to_owned(),
            });
            continue;
        }
        if !is_image_name(&target) {
            failed.push(FailedFile {
                path: target,
                error: "不是支持的图片格式".to_owned(),
            });
            continue;
        }
        if !is_inside_image_root(root, &target) {
            failed.push(FailedFile {
                path: target,
                error: "不在默认根目录内".to_owned(),
            });
            continue;
        }
        let key = target.to_lowercase();
        if !seen.insert(key) {
            failed.push(FailedFile {
                path: target,
                error: "重复路径".to_owned(),
            });
            continue;
        }
        match fs::symlink_metadata(&target) {
            Err(_) => {
                failed.push(FailedFile {
                    path: target,
                    error: "文件不存在".to_owned(),
                });
                continue;
            }
            Ok(info) => {
                if !info.is_file() {
                    failed.push(FailedFile {
                        path: target,
                        error: "只允许删除常规文件".to_owned(),
                    });
                    continue;
                }
            }
        }
        accepted.push(target);
    }
    (accepted, failed)
}

fn list_image_drives() -> Vec<String> {
    let mut drives: Vec<String> = Vec::with_capacity(26);
    if !cfg!(windows) {
        drives.push("/".to_owned());
        return drives;
    }
    for letter in b'A'..=b'Z' {
        let root = format!("{}:\\", letter as char);
        if is_dir(&root) {
            drives.push(root);
        }
    }
    drives
}

fn image_config_payload(config: &ImageConfig, drives: &[String]) -> Value {
    json!({
        "success": true,
        "rootDir": config.root_dir,
        "rootSource": config.root_source,
        "savedRootDir": config.saved_root_dir,
        "outputDir": config.output_dir,
        "outputDirSource": config.output_dir_source,
        "outputDirExists": config.output_dir_exists,
        "rootExists": config.root_exists,
        "trashEnabled": config.trash_enabled,
        "drives": drives,
    })
}

struct BrowsePayload<'a> {
    success: bool,
    dir: &'a str,
    parent: Option<&'a str>,
    folders: &'a [String],
    images: &'a [ImageEntry],
    total: usize,
    truncated: bool,
    error: &'a str,
    nearest: &'a str,
}

fn json_text<T: Serialize + ?Sized>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned())
}

fn send_browse(payload: BrowsePayload<'_>) -> Response {
    // 外层键按字母序（对齐 Go map 序列化）；images 里的 ImageEntry 保留结构体字段顺序 name/size/mtime
    let body = format!(
        r#"{{"dir":{},"error":{},"folders":{},"images":{},"nearest":{},"parent":{},"success":{},"total":{},"truncated":{}}}"#,
        json_text(payload.dir),
        json_text(payload.error),
        json_text(payload.folders),
        json_text(payload.images),
        json_text(payload.nearest),
        json_text(&payload.parent),
        payload.success,
        payload.total,
        payload.truncated,
    );
    send_json_raw(200, &body)
}

fn browse_error<'a>(dir: &'a str, error: &'a str, nearest: &'a str) -> Response {
    send_browse(BrowsePayload {
        success: false,
        dir,
        parent: None,
        folders: &[],
        images: &[],
        total: 0,
        truncated: false,
        error,
        nearest,
    })
}

fn is_loopback_request(req: &Request) -> bool {
    req.extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| addr.ip().is_loopback())
        .unwrap_or(false)
}

fn host_without_port(host: &str) -> String {
    if let Some(rest) = host.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            return rest[..end].to_owned();
        }
        return host.to_owned();
    }
    if host.matches(':').count() == 1 {
        if let Some((name, port)) = host.rsplit_once(':') {
            if !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) {
                return name.to_owned();
            }
        }
    }
    host.to_owned()
}

fn same_origin_request(req: &Request) -> bool {
    let origin = req
        .headers()
        .get(header::ORIGIN)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if origin.is_empty() {
        return true;
    }
    let Ok(parsed) = reqwest::Url::parse(origin) else {
        return false;
    };
    let Some(origin_host) = parsed.host_str() else {
        return false;
    };
    let origin_host = origin_host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_owned();
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_owned())
        .or_else(|| req.uri().authority().map(|a| a.as_str().to_owned()))
        .unwrap_or_default();
    let host = host_without_port(&host);
    origin_host.eq_ignore_ascii_case(&host)
}

// ---- 外置图片管理页独立服务 ----

#[derive(Clone)]
struct ServiceState {
    handler: Arc<ImageHandler>,
    ui_state: Option<Arc<UiStateStore>>,
}

struct ServiceInner {
    url: String,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
}

/// 外置图片管理页的独立 HTTP 服务（127.0.0.1:9124–9133）：
/// 发 `standalone.html`、挂同一套 `/xyz/images/*` API、挂 `/api/ui-state`（与主应用共用主题与当前目录状态）。
pub struct ImageService {
    handler: Arc<ImageHandler>,
    ui_state: Option<Arc<UiStateStore>>,
    inner: Mutex<ServiceInner>,
}

impl ImageService {
    pub fn new(handler: Arc<ImageHandler>, ui_state: Option<Arc<UiStateStore>>) -> Self {
        Self {
            handler,
            ui_state,
            inner: Mutex::new(ServiceInner {
                url: String::new(),
                stop: None,
            }),
        }
    }

    /// 绑定 127.0.0.1:9124~9133 中第一个可用端口，返回页面地址；全部被占用时返回空串。
    pub fn start(&self) -> String {
        for port in IMAGE_SERVICE_PORT_BASE..=IMAGE_SERVICE_PORT_MAX {
            let addr = SocketAddr::from(([127, 0, 0, 1], port));
            let std_listener = match std::net::TcpListener::bind(addr) {
                Ok(listener) => listener,
                Err(_) => continue,
            };
            if std_listener.set_nonblocking(true).is_err() {
                continue;
            }
            let url = format!("http://127.0.0.1:{port}/");
            let router = self.router();
            let (tx, rx) = tokio::sync::oneshot::channel::<()>();
            let spawned = std::thread::Builder::new()
                .name("xyz-image-service".to_owned())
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
                        let _ = axum::serve(
                            listener,
                            router.into_make_service_with_connect_info::<SocketAddr>(),
                        )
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
            eprintln!("image manager: {url}");
            return url;
        }
        eprintln!(
            "image manager: 端口 {IMAGE_SERVICE_PORT_BASE}-{IMAGE_SERVICE_PORT_MAX} 全部被占用，外置页面不可用"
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

    fn router(&self) -> Router {
        let state = ServiceState {
            handler: self.handler.clone(),
            ui_state: self.ui_state.clone(),
        };
        let mut router = Router::new()
            .route("/xyz/images/config", any(service_config))
            .route("/xyz/images/browse", any(service_browse))
            .route("/xyz/images/file", any(service_file))
            .route("/xyz/images/delete", any(service_delete))
            .route("/", any(serve_app))
            .route("/standalone", any(serve_app))
            .route("/standalone.html", any(serve_app));
        if state.ui_state.is_some() {
            router = router
                .route("/api/ui-state", any(service_ui_state))
                .route("/api/ui-state/", any(service_ui_state))
                .route("/api/ui-state/{*rest}", any(service_ui_state));
        }
        router.fallback(static_files::serve).with_state(state)
    }
}

async fn service_config(State(state): State<ServiceState>, req: Request) -> Response {
    state.handler.handle_config(req).await
}

async fn service_browse(State(state): State<ServiceState>, req: Request) -> Response {
    state.handler.handle_browse(req).await
}

async fn service_file(State(state): State<ServiceState>, req: Request) -> Response {
    state.handler.handle_file(req).await
}

async fn service_delete(State(state): State<ServiceState>, req: Request) -> Response {
    state.handler.handle_delete(req).await
}

async fn service_ui_state(State(state): State<ServiceState>, req: Request) -> Response {
    match state.ui_state.as_ref() {
        Some(ui_state) => ui_state.handle(req).await,
        None => send_json(404, &json!({"success": false, "error": "Not Found"})),
    }
}

/// 根路径发外置页面，其余按内嵌 dist 静态资源处理。
async fn serve_app(req: Request) -> Response {
    match req.uri().path() {
        "/" | "/standalone" | "/standalone.html" => {
            let Some(bytes) = static_files::embedded_file("standalone.html") else {
                return plain_text_error(503, "standalone.html 未打包：请先运行 vite build");
            };
            let body = if *req.method() == Method::HEAD {
                Body::empty()
            } else {
                Body::from(bytes.to_vec())
            };
            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
                .header(header::CACHE_CONTROL, "no-cache")
                .header(header::CONTENT_LENGTH, bytes.len().to_string())
                .body(body)
                .expect("valid response")
        }
        _ => static_files::serve(req).await,
    }
}

fn plain_text_error(status: u16, message: &str) -> Response {
    Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::SERVICE_UNAVAILABLE))
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header("x-content-type-options", "nosniff")
        .body(Body::from(format!("{message}\n")))
        .expect("valid response")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ext_and_mime_like_go() {
        assert_eq!(image_ext_of("a.PNG"), ".png");
        assert_eq!(image_ext_of(r"C:\dir.v2\a.JPEG"), ".jpeg");
        assert_eq!(image_ext_of(".png"), ".png");
        assert_eq!(image_ext_of("noext"), "");
        assert_eq!(image_ext_of("a."), ".");
        assert!(is_image_name("a.png"));
        assert!(!is_image_name("a.txt"));
        assert_eq!(image_mime_of("a.webp"), "image/webp");
        assert_eq!(image_mime_of("a.bin"), "application/octet-stream");
    }

    #[test]
    fn arg_value_and_local_target() {
        let args: Vec<String> = ["main.py", "--output-directory", r"C:\out"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(arg_value(&args, "--output-directory"), r"C:\out");
        let args: Vec<String> = ["main.py", "--output-directory=C:\\out2"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(arg_value(&args, "--output-directory"), r"C:\out2");
        let args: Vec<String> = ["main.py", "--output-directory", "--auto-launch"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(arg_value(&args, "--output-directory"), "");
        assert!(is_local_comfy_target("http://127.0.0.1:8188"));
        assert!(is_local_comfy_target("http://localhost:8188"));
        assert!(is_local_comfy_target("http://[::1]:8188"));
        assert!(!is_local_comfy_target("http://192.0.2.1:8188"));
        assert!(!is_local_comfy_target("not a url"));
    }
}
