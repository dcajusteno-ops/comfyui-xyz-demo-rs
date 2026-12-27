//! 手机联动（对齐 `internal/mobile/{sync.go,gen.go,helpers.go}`）：
//! `/api/mobile/*`（SSE 事件流 / info / tasks CRUD / 图片字节）与
//! `/api/mobile/gen/*`（提交生图 / 排队 / 轮询 history / 代理成图）。
//!
//! 任务状态全部在内存（重启清空）；SSE 客户端用无界 channel 推送，心跳线程每 20 s 广播 `: heartbeat`。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::Request;
use axum::http::{header, HeaderValue, Method, StatusCode};
use axum::response::Response;
use serde::Serialize;
use serde_json::{json, Map, Value};

use xyz_core::exampleimages::{path_escape, percent_decode_path, query_escape};
use xyz_core::mobile::{
    build_text2img_workflow, build_wd14_workflow, extract_texts_from_history, now_iso,
    parse_multipart, pick_lan_ip, sanitize_gen_params, wd14_defaults, GenImage, GenTask,
    MultipartPart, GEN_MAX_QUEUE, GEN_MAX_TASKS, GEN_POLL_SECONDS, HEARTBEAT_MS, MAX_IMAGE_BYTES,
    MAX_QUEUE, MAX_TASKS, PAGE_HASH,
};

use crate::storage::{send_json, send_json_raw};

#[derive(Debug, Clone)]
pub enum MobileError {
    Status(u16, String),
    Other(String),
}

impl MobileError {
    fn status(status: u16, message: impl Into<String>) -> Self {
        Self::Status(status, message.into())
    }

    fn status_code(&self) -> u16 {
        match self {
            Self::Status(status, _) => *status,
            Self::Other(_) => 500,
        }
    }

    fn message(&self) -> &str {
        match self {
            Self::Status(_, message) | Self::Other(message) => message,
        }
    }
}

fn send_mobile_error(err: &MobileError) -> Response {
    send_json(
        err.status_code(),
        &json!({"success": false, "error": err.message()}),
    )
}

fn uuid_v4() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// 对齐 `readBodyLimited`：超过 `max_bytes` 返回 413 + `over_message`。
async fn read_body_limited(
    body: Body,
    max_bytes: usize,
    over_message: &str,
) -> Result<Vec<u8>, MobileError> {
    use futures_util::StreamExt;
    let mut stream = body.into_data_stream();
    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|err| MobileError::Other(err.to_string()))?;
        if buf.len() + chunk.len() > max_bytes {
            return Err(MobileError::status(413, over_message));
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

/// 对齐 Go `json.NewDecoder(...).Decode(&obj)`（只读第一个 JSON 值；`null` → 空对象）。
fn decode_json_object_loose(data: &[u8]) -> Result<Map<String, Value>, String> {
    let mut iter = serde_json::Deserializer::from_slice(data).into_iter::<Value>();
    match iter.next() {
        None => Err("EOF".to_owned()),
        Some(Err(err)) => Err(err.to_string()),
        Some(Ok(Value::Null)) => Ok(Map::new()),
        Some(Ok(Value::Object(map))) => Ok(map),
        Some(Ok(other)) => Err(format!(
            "json: cannot unmarshal {} into Go value of type map[string]interface {{}}",
            json_kind(&other)
        )),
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

fn extract_boundary(content_type: &str) -> Option<String> {
    let idx = content_type.find("boundary=")?;
    let rest = &content_type[idx + "boundary=".len()..];
    if let Some(quoted) = rest.strip_prefix('"') {
        if let Some(end) = quoted.find('"') {
            if end > 0 {
                return Some(quoted[..end].to_owned());
            }
        }
    }
    let end = rest.find(';').unwrap_or(rest.len());
    let value = &rest[..end];
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

/// 对齐 `MobileTask`（字段顺序与 Go 结构体一致）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileTask {
    pub id: String,
    pub image_name: String,
    pub mime: String,
    pub size: usize,
    pub status: String,
    pub params: Map<String, Value>,
    pub tags: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub prompt_id: String,
    pub created_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub started_at: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub finished_at: String,
}

struct SyncTaskRecord {
    task: MobileTask,
    image: Arc<Vec<u8>>,
}

struct SyncState {
    tasks: HashMap<String, SyncTaskRecord>,
    order: Vec<String>,
    queue: Vec<String>,
    draining: bool,
    clients: Vec<tokio::sync::mpsc::UnboundedSender<String>>,
}

pub struct SyncManager {
    comfy_base: String,
    client: reqwest::Client,
    lan_ip: Arc<dyn Fn() -> String + Send + Sync>,
    state: Mutex<SyncState>,
}

impl SyncManager {
    pub fn new(comfy_base: &str, lan_ip: Arc<dyn Fn() -> String + Send + Sync>) -> Arc<Self> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .expect("build mobile sync client");
        let manager = Arc::new(Self {
            comfy_base: comfy_base.trim_end_matches('/').to_owned(),
            client,
            lan_ip,
            state: Mutex::new(SyncState {
                tasks: HashMap::new(),
                order: Vec::new(),
                queue: Vec::new(),
                draining: false,
                clients: Vec::new(),
            }),
        });
        let weak = Arc::downgrade(&manager);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(HEARTBEAT_MS));
            let Some(manager) = weak.upgrade() else {
                break;
            };
            let mut state = manager.state.lock().unwrap();
            state
                .clients
                .retain(|tx| tx.send(": heartbeat\n\n".to_owned()).is_ok());
        });
        manager
    }

    fn broadcast(&self, task: &MobileTask) {
        let payload = format!(
            "event: task-updated\ndata: {}\n\n",
            serde_json::to_string(task).unwrap_or_else(|_| "{}".to_owned())
        );
        let mut state = self.state.lock().unwrap();
        state.clients.retain(|tx| tx.send(payload.clone()).is_ok());
    }

    fn lan_ip(&self) -> String {
        (self.lan_ip)()
    }

    fn build_mobile_url(&self, req: &Request) -> String {
        let lan = self.lan_ip();
        let mut host = req
            .headers()
            .get(header::HOST)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.to_owned())
            .or_else(|| req.uri().authority().map(|a| a.as_str().to_owned()))
            .unwrap_or_default();
        if host.is_empty() {
            host = "127.0.0.1:9999".to_owned();
        }
        let (mut hostname, port) = match host.rfind(':') {
            Some(sep) => (host[..sep].to_owned(), host[sep + 1..].to_owned()),
            None => (host.clone(), String::new()),
        };
        if (hostname == "127.0.0.1" || hostname == "localhost") && !lan.is_empty() {
            hostname = lan;
        }
        let port_part = if !port.is_empty() && port != "80" {
            format!(":{port}")
        } else {
            String::new()
        };
        format!("http://{hostname}{port_part}/{PAGE_HASH}")
    }

    pub async fn handle(self: &Arc<Self>, req: Request) -> Response {
        let path =
            percent_decode_path(req.uri().path()).unwrap_or_else(|| req.uri().path().to_owned());
        let method = req.method().clone();

        if path == "/api/mobile/events" {
            return self.handle_events();
        }

        if path == "/api/mobile/info" {
            return send_json(
                200,
                &json!({
                    "success": true,
                    "data": {
                        "mobileUrl": self.build_mobile_url(&req),
                        "lanIp": self.lan_ip(),
                    }
                }),
            );
        }

        if path == "/api/mobile/tasks" {
            if method == Method::GET {
                let list = {
                    let state = self.state.lock().unwrap();
                    let mut list: Vec<MobileTask> = Vec::with_capacity(state.order.len());
                    for id in state.order.iter().rev() {
                        if let Some(record) = state.tasks.get(id) {
                            list.push(record.task.clone());
                        }
                    }
                    list
                };
                let text = format!(
                    "{{\"success\":true,\"tasks\":{}}}",
                    serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_owned())
                );
                return send_json_raw(200, &text);
            }
            if method == Method::POST {
                return match self.create_task(req).await {
                    Ok(task) => send_json(202, &json!({"success": true, "id": task.id})),
                    Err(err) => send_mobile_error(&err),
                };
            }
            if method == Method::DELETE {
                let mut state = self.state.lock().unwrap();
                state.queue.clear();
                state.tasks.clear();
                state.order.clear();
                return send_json(200, &json!({"success": true}));
            }
            return send_json(
                404,
                &json!({"success": false, "error": "Unknown mobile endpoint"}),
            );
        }

        let segments: Vec<&str> = path.trim_matches('/').split('/').collect();
        if segments.len() >= 4
            && segments[0] == "api"
            && segments[1] == "mobile"
            && segments[2] == "tasks"
            && !segments[3].is_empty()
        {
            let id = segments[3];
            let record = {
                let state = self.state.lock().unwrap();
                state
                    .tasks
                    .get(id)
                    .map(|record| (record.task.clone(), record.image.clone()))
            };
            let Some((task, image)) = record else {
                return send_json(404, &json!({"success": false, "error": "任务不存在"}));
            };
            if segments.len() >= 5 && segments[4] == "image" && method == Method::GET {
                let mut builder = Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, task.mime.as_str())
                    .header(header::CONTENT_LENGTH, image.len().to_string())
                    .header(header::CACHE_CONTROL, "no-store");
                if task.mime.is_empty() {
                    builder = builder.header(header::CONTENT_TYPE, "application/octet-stream");
                }
                return builder
                    .body(Body::from(image.as_ref().clone()))
                    .expect("valid response");
            }
            if method == Method::GET {
                let text = format!(
                    "{{\"success\":true,\"task\":{}}}",
                    serde_json::to_string(&task).unwrap_or_else(|_| "{}".to_owned())
                );
                return send_json_raw(200, &text);
            }
            if method == Method::DELETE {
                let mut state = self.state.lock().unwrap();
                state.queue.retain(|queued| queued != id);
                state.tasks.remove(id);
                state.order.retain(|ordered| ordered != id);
                return send_json(200, &json!({"success": true}));
            }
        }

        send_json(
            404,
            &json!({"success": false, "error": "Unknown mobile endpoint"}),
        )
    }

    fn handle_events(&self) -> Response {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let _ = tx.send("retry: 3000\n\n".to_owned());
        self.state.lock().unwrap().clients.push(tx);
        let stream = futures_util::stream::unfold(rx, |mut rx| async move {
            rx.recv()
                .await
                .map(|msg| (Ok::<Bytes, std::io::Error>(Bytes::from(msg)), rx))
        });
        Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/event-stream")
            .header(header::CACHE_CONTROL, "no-cache, no-transform")
            .header(header::CONNECTION, "keep-alive")
            .header("x-accel-buffering", "no")
            .body(Body::from_stream(stream))
            .expect("valid response")
    }

    async fn create_task(self: &Arc<Self>, req: Request) -> Result<MobileTask, MobileError> {
        let content_type = req
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_owned();
        let Some(boundary) = extract_boundary(&content_type) else {
            return Err(MobileError::status(400, "请求必须为 multipart/form-data"));
        };
        let max_bytes = MAX_IMAGE_BYTES + 64 * 1024;
        let over_message = format!("图片过大，上限 {}MB", MAX_IMAGE_BYTES / 1024 / 1024);
        let raw = read_body_limited(req.into_body(), max_bytes, &over_message).await?;
        let parts: Vec<MultipartPart> = parse_multipart(&raw, &boundary);

        let Some(image_part) = parts
            .iter()
            .find(|p| !p.filename.is_empty() && p.content_type.starts_with("image/"))
        else {
            return Err(MobileError::status(400, "缺少图片字段（image）"));
        };
        if image_part.data.is_empty() || image_part.data.len() > MAX_IMAGE_BYTES {
            return Err(MobileError::status(
                413,
                format!("图片大小需在 1B ~ {}MB 之间", MAX_IMAGE_BYTES / 1024 / 1024),
            ));
        }

        let mut params = wd14_defaults();
        for part in &parts {
            if part.name == "params" {
                let decoded = decode_json_object_loose(&part.data)
                    .map_err(|_| MobileError::status(400, "params 字段必须是合法 JSON"))?;
                for (key, value) in decoded {
                    params.insert(key, value);
                }
            }
        }

        {
            let state = self.state.lock().unwrap();
            if state.queue.len() >= MAX_QUEUE {
                return Err(MobileError::status(
                    429,
                    format!("排队任务已达上限（{MAX_QUEUE}），请稍后再试"),
                ));
            }
        }

        let image_name = if image_part.filename.is_empty() {
            "upload.png".to_owned()
        } else {
            image_part.filename.clone()
        };
        let mime = if image_part.content_type.is_empty() {
            "image/png".to_owned()
        } else {
            image_part.content_type.clone()
        };
        let task = MobileTask {
            id: uuid_v4(),
            image_name,
            mime,
            size: image_part.data.len(),
            status: "queued".to_owned(),
            params,
            tags: String::new(),
            error: String::new(),
            prompt_id: String::new(),
            created_at: now_iso(),
            started_at: String::new(),
            finished_at: String::new(),
        };
        {
            let mut state = self.state.lock().unwrap();
            state.tasks.insert(
                task.id.clone(),
                SyncTaskRecord {
                    task: task.clone(),
                    image: Arc::new(image_part.data.clone()),
                },
            );
            state.order.push(task.id.clone());
            if state.order.len() > MAX_TASKS {
                let oldest = state.order.remove(0);
                state.tasks.remove(&oldest);
            }
            state.queue.push(task.id.clone());
        }
        self.broadcast(&task);
        let manager = self.clone();
        tokio::spawn(async move {
            manager.drain_queue().await;
        });
        Ok(task)
    }

    async fn drain_queue(self: &Arc<Self>) {
        {
            let mut state = self.state.lock().unwrap();
            if state.draining {
                return;
            }
            state.draining = true;
        }
        loop {
            let next = {
                let mut state = self.state.lock().unwrap();
                if state.queue.is_empty() {
                    state.draining = false;
                    return;
                }
                state.queue.remove(0)
            };
            self.run_task(&next).await;
        }
    }

    async fn run_task(&self, id: &str) {
        let task = {
            let mut state = self.state.lock().unwrap();
            let Some(record) = state.tasks.get_mut(id) else {
                return;
            };
            record.task.status = "running".to_owned();
            record.task.started_at = now_iso();
            record.task.clone()
        };
        self.broadcast(&task);

        let result = self.execute_task(id).await;

        let updated = {
            let mut state = self.state.lock().unwrap();
            let Some(record) = state.tasks.get_mut(id) else {
                return;
            };
            match &result {
                Err(err) => {
                    record.task.status = "error".to_owned();
                    record.task.error = err.message().to_owned();
                }
                Ok(()) => {
                    record.task.error.clear();
                }
            }
            record.task.finished_at = now_iso();
            record.task.clone()
        };
        self.broadcast(&updated);
    }

    async fn execute_task(&self, id: &str) -> Result<(), MobileError> {
        let (params, image_name, image) = {
            let state = self.state.lock().unwrap();
            let Some(record) = state.tasks.get(id) else {
                return Err(MobileError::status(500, "任务不存在"));
            };
            (
                record.task.params.clone(),
                record.task.image_name.clone(),
                record.image.clone(),
            )
        };

        // 1. 探测 ComfyUI 可达（5s）
        if self
            .get_json(&format!("{}/api/system_stats", self.comfy_base), 5000)
            .await
            .is_err()
        {
            return Err(MobileError::status(
                502,
                "ComfyUI 请求失败（/api/system_stats 不可达）",
            ));
        }

        // 2. 上传图片（multipart）
        let uploaded_name = self.upload_image(&image_name, &image).await?;

        // 3. 提交 WD14 工作流（15s）
        let workflow = build_wd14_workflow(&params, &uploaded_name);
        let queue_res = self
            .post_json(
                &format!("{}/api/prompt", self.comfy_base),
                &json!({"prompt": workflow, "client_id": uuid_v4()}),
                15000,
            )
            .await?;
        let prompt_id = queue_res
            .get("prompt_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        if prompt_id.is_empty() {
            return Err(MobileError::status(502, "ComfyUI 未返回 prompt_id"));
        }
        {
            let mut state = self.state.lock().unwrap();
            if let Some(record) = state.tasks.get_mut(id) {
                record.task.prompt_id = prompt_id.clone();
            }
        }

        // 4. 轮询 history（上限 180s）
        let mut history: Option<Map<String, Value>> = None;
        for _ in 0..180 {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let Ok(h) = self
                .get_json(
                    &format!(
                        "{}/api/history/{}",
                        self.comfy_base,
                        path_escape(&prompt_id)
                    ),
                    10000,
                )
                .await
            else {
                continue;
            };
            let entry = h.get(&prompt_id).and_then(|v| v.as_object());
            let status_str = entry
                .and_then(|e| e.get("status"))
                .and_then(|v| v.as_object())
                .and_then(|s| s.get("status_str"))
                .and_then(|v| v.as_str());
            if status_str == Some("error") {
                return Err(MobileError::status(502, "ComfyUI 执行失败"));
            }
            if entry
                .and_then(|e| e.get("outputs"))
                .and_then(|v| v.as_object())
                .is_some_and(|outputs| !outputs.is_empty())
            {
                history = Some(h);
                break;
            }
        }
        let Some(history) = history else {
            return Err(MobileError::status(502, "识别超时（180 秒内未完成）"));
        };

        let texts = extract_texts_from_history(&history, &prompt_id).unwrap_or_default();
        if texts.is_empty() {
            return Err(MobileError::status(502, "识别完成但未解析到 tags"));
        }
        {
            let mut state = self.state.lock().unwrap();
            if let Some(record) = state.tasks.get_mut(id) {
                record.task.tags = texts.join("\n");
                record.task.status = "done".to_owned();
            }
        }
        Ok(())
    }

    async fn upload_image(&self, image_name: &str, image: &[u8]) -> Result<String, MobileError> {
        let boundary = format!("----xyz{}", uuid_v4().replace('-', ""));
        let escaped_name = image_name.replace('\\', "\\\\").replace('"', "\\\"");
        let mut body: Vec<u8> = Vec::with_capacity(image.len() + 512);
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"image\"; filename=\"{escaped_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(image);
        body.extend_from_slice(
            format!(
                "\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"type\"\r\n\r\ninput\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"overwrite\"\r\n\r\ntrue\r\n--{boundary}--\r\n"
            )
            .as_bytes(),
        );
        let resp = self
            .client
            .post(format!("{}/api/upload/image", self.comfy_base))
            .timeout(Duration::from_secs(60))
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body)
            .send()
            .await
            .map_err(|err| MobileError::status(502, format!("上传图片到 ComfyUI 失败（{err}）")))?;
        let status = resp.status();
        if status != StatusCode::OK {
            return Err(MobileError::status(
                502,
                format!("上传图片到 ComfyUI 失败（{}）", status.as_u16()),
            ));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|err| MobileError::Other(err.to_string()))?;
        let uploaded: Value =
            serde_json::from_slice(&bytes).map_err(|err| MobileError::Other(err.to_string()))?;
        let name = uploaded
            .get("name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(image_name);
        Ok(name.to_owned())
    }

    async fn get_json(
        &self,
        url: &str,
        timeout_ms: u64,
    ) -> Result<Map<String, Value>, MobileError> {
        let builder = self
            .client
            .get(url)
            .timeout(Duration::from_millis(timeout_ms));
        self.do_json(builder, url).await
    }

    async fn post_json(
        &self,
        url: &str,
        body: &Value,
        timeout_ms: u64,
    ) -> Result<Map<String, Value>, MobileError> {
        let payload =
            serde_json::to_vec(body).map_err(|err| MobileError::Other(err.to_string()))?;
        let builder = self
            .client
            .post(url)
            .timeout(Duration::from_millis(timeout_ms))
            .header(header::CONTENT_TYPE, "application/json")
            .body(payload);
        self.do_json(builder, url).await
    }

    async fn do_json(
        &self,
        builder: reqwest::RequestBuilder,
        label: &str,
    ) -> Result<Map<String, Value>, MobileError> {
        let resp = builder
            .send()
            .await
            .map_err(|err| MobileError::Other(err.to_string()))?;
        let status = resp.status();
        if status != StatusCode::OK {
            return Err(MobileError::status(
                502,
                format!("ComfyUI 请求失败（{label} → {}）", status.as_u16()),
            ));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|err| MobileError::Other(err.to_string()))?;
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|err| MobileError::Other(err.to_string()))?;
        match value {
            Value::Null => Ok(Map::new()),
            Value::Object(map) => Ok(map),
            other => Err(MobileError::Other(format!(
                "json: cannot unmarshal {} into Go value of type map[string]interface {{}}",
                json_kind(&other)
            ))),
        }
    }
}

// ---- 手机远程生图 ----

struct GenState {
    tasks: HashMap<String, GenTask>,
    order: Vec<String>,
    queue: Vec<String>,
    draining: bool,
}

pub struct GenManager {
    comfy_base: String,
    client: reqwest::Client,
    state: Mutex<GenState>,
}

impl GenManager {
    pub fn new(comfy_base: &str) -> Arc<Self> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .expect("build mobile gen client");
        Arc::new(Self {
            comfy_base: comfy_base.trim_end_matches('/').to_owned(),
            client,
            state: Mutex::new(GenState {
                tasks: HashMap::new(),
                order: Vec::new(),
                queue: Vec::new(),
                draining: false,
            }),
        })
    }

    pub async fn handle(self: &Arc<Self>, req: Request) -> Response {
        let method = req.method().clone();
        let path =
            percent_decode_path(req.uri().path()).unwrap_or_else(|| req.uri().path().to_owned());
        let segments: Vec<&str> = path.trim_matches('/').split('/').collect();

        if method == Method::POST && segments.len() == 3 {
            let payload = match read_gen_body(req).await {
                Ok(payload) => payload,
                Err(err) => return send_mobile_error(&err),
            };
            let params = match sanitize_gen_params(&payload) {
                Ok(params) => params,
                Err(message) => return send_mobile_error(&MobileError::status(400, message)),
            };
            let id = uuid_v4();
            {
                let mut state = self.state.lock().unwrap();
                if state.queue.len() >= GEN_MAX_QUEUE {
                    return send_mobile_error(&MobileError::status(
                        429,
                        format!("排队任务已达上限（{GEN_MAX_QUEUE}），请稍后再试"),
                    ));
                }
                let task = GenTask {
                    id: id.clone(),
                    status: "queued".to_owned(),
                    params,
                    prompt_id: None,
                    images: Vec::new(),
                    error: None,
                    created_at: now_iso(),
                    started_at: None,
                    finished_at: None,
                };
                state.tasks.insert(id.clone(), task);
                state.order.push(id.clone());
                if state.order.len() > GEN_MAX_TASKS {
                    let oldest = state.order.remove(0);
                    state.tasks.remove(&oldest);
                }
                state.queue.push(id.clone());
            }
            let manager = self.clone();
            tokio::spawn(async move {
                manager.drain_queue().await;
            });
            return send_json(202, &json!({"success": true, "id": id}));
        }

        if method == Method::GET && segments.len() == 3 {
            let list = {
                let state = self.state.lock().unwrap();
                let mut list: Vec<GenTask> = Vec::with_capacity(state.order.len());
                for id in state.order.iter().rev() {
                    if let Some(task) = state.tasks.get(id) {
                        list.push(task.clone());
                    }
                }
                list
            };
            let text = format!(
                "{{\"success\":true,\"tasks\":{}}}",
                serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_owned())
            );
            return send_json_raw(200, &text);
        }

        if segments.len() >= 4 && !segments[3].is_empty() {
            let id = segments[3];
            let record = {
                let state = self.state.lock().unwrap();
                state.tasks.get(id).cloned()
            };
            let Some(record) = record else {
                return send_json(404, &json!({"success": false, "error": "任务不存在"}));
            };
            if method == Method::GET && segments.len() == 4 {
                let text = format!(
                    "{{\"success\":true,\"task\":{}}}",
                    serde_json::to_string(&record).unwrap_or_else(|_| "{}".to_owned())
                );
                return send_json_raw(200, &text);
            }
            if method == Method::DELETE && segments.len() == 4 {
                let mut state = self.state.lock().unwrap();
                state.queue.retain(|queued| queued != id);
                state.tasks.remove(id);
                state.order.retain(|ordered| ordered != id);
                return send_json(200, &json!({"success": true}));
            }
            if method == Method::GET && segments.len() >= 5 && segments[4] == "image" {
                let index = segments
                    .get(5)
                    .and_then(|s| s.parse::<i32>().ok())
                    .filter(|v| *v > 0)
                    .unwrap_or(0) as usize;
                let Some(image) = record.images.get(index) else {
                    return send_json(
                        404,
                        &json!({"success": false, "error": "成图不存在（任务可能尚未完成）"}),
                    );
                };
                let url = format!(
                    "{}/api/view?filename={}&subfolder={}&type={}",
                    self.comfy_base,
                    query_escape(&image.filename),
                    query_escape(&image.subfolder),
                    query_escape(&image.kind)
                );
                let upstream = self
                    .client
                    .get(&url)
                    .timeout(Duration::from_secs(60))
                    .send()
                    .await;
                let upstream = match upstream {
                    Ok(resp) => resp,
                    Err(_) => {
                        return send_mobile_error(&MobileError::status(
                            502,
                            "读取成图失败（请求失败）",
                        ));
                    }
                };
                let status = upstream.status();
                if status != StatusCode::OK {
                    return send_mobile_error(&MobileError::status(
                        502,
                        format!("读取成图失败（{}）", status.as_u16()),
                    ));
                }
                let content_type = upstream
                    .headers()
                    .get(header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("image/png")
                    .to_owned();
                let data = match upstream.bytes().await {
                    Ok(bytes) => bytes,
                    Err(_) => {
                        return send_mobile_error(&MobileError::status(
                            502,
                            "读取成图失败（读取响应体失败）",
                        ));
                    }
                };
                let mut builder = Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CACHE_CONTROL, "no-store")
                    .header(header::CONTENT_LENGTH, data.len().to_string());
                if let Ok(value) = HeaderValue::from_str(&content_type) {
                    builder = builder.header(header::CONTENT_TYPE, value);
                }
                return builder.body(Body::from(data)).expect("valid response");
            }
        }

        send_json(
            404,
            &json!({"success": false, "error": "Unknown mobile gen endpoint"}),
        )
    }

    async fn drain_queue(self: &Arc<Self>) {
        {
            let mut state = self.state.lock().unwrap();
            if state.draining {
                return;
            }
            state.draining = true;
        }
        loop {
            let next = {
                let mut state = self.state.lock().unwrap();
                if state.queue.is_empty() {
                    state.draining = false;
                    return;
                }
                state.queue.remove(0)
            };
            self.run_task(&next).await;
        }
    }

    async fn run_task(&self, id: &str) {
        let task = {
            let mut state = self.state.lock().unwrap();
            let Some(task) = state.tasks.get_mut(id) else {
                return;
            };
            task.status = "running".to_owned();
            task.started_at = Some(now_iso());
            task.clone()
        };

        let run_err = self.execute_task(id, &task).await;

        let mut state = self.state.lock().unwrap();
        if let Some(task) = state.tasks.get_mut(id) {
            match run_err {
                Some(err) => {
                    task.status = "error".to_owned();
                    task.error = Some(err.message().to_owned());
                }
                None => {
                    task.error = None;
                }
            }
            task.finished_at = Some(now_iso());
        }
    }

    async fn execute_task(&self, id: &str, task: &GenTask) -> Option<MobileError> {
        let checkpoint = match self
            .resolve_checkpoint(task.params.checkpoint.as_deref())
            .await
        {
            Ok(checkpoint) => checkpoint,
            Err(err) => return Some(err),
        };
        let queue_res = match self
            .post_json(
                &format!("{}/api/prompt", self.comfy_base),
                &json!({
                    "prompt": build_text2img_workflow(&task.params, &checkpoint),
                    "client_id": uuid_v4(),
                }),
                15000,
            )
            .await
        {
            Ok(res) => res,
            Err(err) => return Some(err),
        };
        let prompt_id = queue_res
            .get("prompt_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_owned();
        if prompt_id.is_empty() {
            return Some(MobileError::status(502, "ComfyUI 未返回 prompt_id"));
        }
        {
            let mut state = self.state.lock().unwrap();
            if let Some(task) = state.tasks.get_mut(id) {
                task.prompt_id = Some(prompt_id.clone());
            }
        }

        for _ in 0..GEN_POLL_SECONDS {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let Ok(history) = self
                .get_json(
                    &format!(
                        "{}/api/history/{}",
                        self.comfy_base,
                        path_escape(&prompt_id)
                    ),
                    10000,
                )
                .await
            else {
                continue;
            };
            let entry = history.get(&prompt_id).and_then(|v| v.as_object());
            let status_str = entry
                .and_then(|e| e.get("status"))
                .and_then(|v| v.as_object())
                .and_then(|s| s.get("status_str"))
                .and_then(|v| v.as_str());
            if status_str == Some("error") {
                return Some(MobileError::status(502, "ComfyUI 执行失败"));
            }
            let Some(outputs) = entry
                .and_then(|e| e.get("outputs"))
                .and_then(|v| v.as_object())
                .filter(|outputs| !outputs.is_empty())
            else {
                continue;
            };
            let mut images: Vec<GenImage> = Vec::new();
            for node_output in outputs.values() {
                let Some(obj) = node_output.as_object() else {
                    continue;
                };
                let Some(list) = obj.get("images").and_then(|v| v.as_array()) else {
                    continue;
                };
                for raw in list {
                    let Some(img) = raw.as_object() else {
                        continue;
                    };
                    let filename = img.get("filename").and_then(|v| v.as_str()).unwrap_or("");
                    let kind = img.get("type").and_then(|v| v.as_str()).unwrap_or("");
                    if !filename.is_empty() && kind == "output" {
                        let subfolder = img
                            .get("subfolder")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_owned();
                        images.push(GenImage {
                            filename: filename.to_owned(),
                            subfolder,
                            kind: "output".to_owned(),
                        });
                    }
                }
            }
            if images.is_empty() {
                return Some(MobileError::status(502, "生成完成但未解析到图片"));
            }
            let mut state = self.state.lock().unwrap();
            if let Some(task) = state.tasks.get_mut(id) {
                task.images = images;
                task.status = "done".to_owned();
            }
            return None;
        }
        Some(MobileError::status(
            502,
            format!("生成超时（{GEN_POLL_SECONDS} 秒内未完成）"),
        ))
    }

    async fn resolve_checkpoint(&self, requested: Option<&str>) -> Result<String, MobileError> {
        let info = self
            .get_json(
                &format!("{}/api/object_info/CheckpointLoaderSimple", self.comfy_base),
                10000,
            )
            .await
            .map_err(|_| MobileError::status(502, "无法连接 ComfyUI（/object_info 不可达）"))?;
        let choices: Vec<String> = info
            .get("CheckpointLoaderSimple")
            .and_then(|v| v.as_object())
            .and_then(|cls| cls.get("input"))
            .and_then(|v| v.as_object())
            .and_then(|input| input.get("required"))
            .and_then(|v| v.as_object())
            .and_then(|required| required.get("ckpt_name"))
            .and_then(|v| v.as_array())
            .and_then(|field| field.first())
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|c| c.as_str().map(|s| s.to_owned()))
                    .collect()
            })
            .unwrap_or_default();
        if choices.is_empty() {
            return Err(MobileError::status(502, "ComfyUI 未返回可用模型"));
        }
        if let Some(requested) = requested {
            let lower = requested.to_lowercase();
            if let Some(exact) = choices.iter().find(|c| c.to_lowercase() == lower) {
                return Ok(exact.clone());
            }
            if let Some(partial) = choices.iter().find(|c| c.to_lowercase().contains(&lower)) {
                return Ok(partial.clone());
            }
        }
        Ok(choices[0].clone())
    }

    async fn get_json(
        &self,
        url: &str,
        timeout_ms: u64,
    ) -> Result<Map<String, Value>, MobileError> {
        let builder = self
            .client
            .get(url)
            .timeout(Duration::from_millis(timeout_ms));
        self.do_json(builder, url).await
    }

    async fn post_json(
        &self,
        url: &str,
        body: &Value,
        timeout_ms: u64,
    ) -> Result<Map<String, Value>, MobileError> {
        let payload =
            serde_json::to_vec(body).map_err(|err| MobileError::Other(err.to_string()))?;
        let builder = self
            .client
            .post(url)
            .timeout(Duration::from_millis(timeout_ms))
            .header(header::CONTENT_TYPE, "application/json")
            .body(payload);
        self.do_json(builder, url).await
    }

    async fn do_json(
        &self,
        builder: reqwest::RequestBuilder,
        label: &str,
    ) -> Result<Map<String, Value>, MobileError> {
        let resp = builder
            .send()
            .await
            .map_err(|err| MobileError::Other(err.to_string()))?;
        let status = resp.status();
        if status != StatusCode::OK {
            return Err(MobileError::status(
                502,
                format!("ComfyUI 请求失败（{label} → {}）", status.as_u16()),
            ));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|err| MobileError::Other(err.to_string()))?;
        let value: Value =
            serde_json::from_slice(&bytes).map_err(|err| MobileError::Other(err.to_string()))?;
        match value {
            Value::Null => Ok(Map::new()),
            Value::Object(map) => Ok(map),
            other => Err(MobileError::Other(format!(
                "json: cannot unmarshal {} into Go value of type map[string]interface {{}}",
                json_kind(&other)
            ))),
        }
    }
}

/// 对齐 `readGenBody`：1 MB 上限（413 `请求体过大`）；空体 → 空对象；非法 JSON → 400 `请求体必须是合法 JSON`。
async fn read_gen_body(req: Request) -> Result<Map<String, Value>, MobileError> {
    let data = read_body_limited(req.into_body(), 1024 * 1024, "请求体过大").await?;
    if data.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(Map::new());
    }
    decode_json_object_loose(&data).map_err(|_| MobileError::status(400, "请求体必须是合法 JSON"))
}

/// 无平台注入时的 LAN IP 兜底：UDP connect 取默认路由网卡地址（`xyz-app` 注入 `xyz-platform::net::lan_ip`）。
pub fn fallback_lan_ip() -> String {
    let mut addresses: Vec<String> = Vec::new();
    for target in ["8.8.8.8:80", "10.255.255.255:1", "192.168.0.1:80"] {
        if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
            if socket.connect(target).is_ok() {
                if let Ok(addr) = socket.local_addr() {
                    if let std::net::IpAddr::V4(v4) = addr.ip() {
                        addresses.push(v4.to_string());
                    }
                }
            }
        }
    }
    pick_lan_ip(&addresses)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundary_extraction_matches_go() {
        assert_eq!(
            extract_boundary("multipart/form-data; boundary=abc").as_deref(),
            Some("abc")
        );
        assert_eq!(
            extract_boundary("multipart/form-data; boundary=\"a b\"; charset=x").as_deref(),
            Some("a b")
        );
        assert_eq!(
            extract_boundary("multipart/form-data; boundary=abc; charset=x").as_deref(),
            Some("abc")
        );
        assert_eq!(extract_boundary("application/json"), None);
        assert_eq!(extract_boundary("multipart/form-data; boundary="), None);
    }

    #[test]
    fn decode_json_loose_matches_go() {
        assert!(decode_json_object_loose(b"").is_err());
        assert!(decode_json_object_loose(b"{bad").is_err());
        assert!(decode_json_object_loose(b"[]").is_err());
        assert!(decode_json_object_loose(b"null").unwrap().is_empty());
        let map = decode_json_object_loose(br#"{"a":1} trailing"#).unwrap();
        assert_eq!(map["a"], 1);
    }
}
