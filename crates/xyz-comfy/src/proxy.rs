//! `/comfy/*` 与 `/proxy/aliyun/*` 反代（对齐 `internal/proxy/proxy.go` / `vite.config.ts`）：
//! - `/comfy/*` → ComfyUI：去 `/comfy` 前缀、保留客户端 Host（changeOrigin=false）、流式转发请求/响应；
//!   `/comfy/api/interrupt` 先清队列再中断；`/comfy/api/queue` 兼容 DELETE 与旧前端清空写法；
//! - `/proxy/aliyun/*` → `https://mt.cn-hangzhou.aliyuncs.com`：去 `/proxy/aliyun` 前缀、改写 Host
//!   （changeOrigin=true）、流式转发、不跟随上游 3xx。
//!
//! 上游不可达返回 502（不崩溃）。

use axum::body::{Body, Bytes};
use axum::extract::ws::{Message as WsMessage, WebSocket, WebSocketUpgrade};
use axum::extract::Request;
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message as UpMessage;
use tokio_tungstenite::WebSocketStream;

const HOP_BY_HOP: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

pub struct ComfyProxy {
    target: String,
    client: reqwest::Client,
    call_client: reqwest::Client,
}

impl ComfyProxy {
    pub fn new(target: &str) -> Self {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("build reqwest client");
        let call_client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(8))
            .build()
            .expect("build reqwest call client");
        Self {
            target: target.trim_end_matches('/').to_owned(),
            client,
            call_client,
        }
    }

    pub fn target(&self) -> &str {
        &self.target
    }

    pub async fn handle(&self, req: Request) -> Response {
        let path = req.uri().path().to_owned();
        let trimmed = path
            .strip_prefix("/comfy")
            .unwrap_or(&path)
            .trim_end_matches('/')
            .to_owned();
        let method = req.method().clone();
        match (trimmed.as_str(), &method) {
            ("/api/interrupt", &Method::POST) => self.stop_all().await,
            ("/api/queue", &Method::DELETE) => self.delete_queue(req).await,
            ("/api/queue", &Method::POST) => self.post_queue(req).await,
            _ => self.forward(req, None).await,
        }
    }

    /// `/comfy/ws` WebSocket 透传（对齐 proxy.go 的 ws 代理）：连接上游后双向桥接。
    pub async fn handle_ws(&self, ws: WebSocketUpgrade, req: Request) -> Response {
        let path = req
            .uri()
            .path()
            .strip_prefix("/comfy")
            .unwrap_or(req.uri().path())
            .to_owned();
        let query = req
            .uri()
            .query()
            .map(|q| format!("?{q}"))
            .unwrap_or_default();
        let base = if let Some(rest) = self.target.strip_prefix("http://") {
            format!("ws://{rest}")
        } else if let Some(rest) = self.target.strip_prefix("https://") {
            format!("wss://{rest}")
        } else {
            self.target.clone()
        };
        let url = format!("{base}{path}{query}");
        match tokio_tungstenite::connect_async(url.as_str()).await {
            Ok((upstream, _)) => ws.on_upgrade(move |client| bridge_ws(client, upstream)),
            Err(err) => {
                eprintln!("[proxy] ws {url}: {err}");
                plain_error(StatusCode::BAD_GATEWAY, "无法连接 ComfyUI WebSocket")
            }
        }
    }

    /// 把前端的一次「中断」升级为「清空等待队列 + 全局中断」。
    async fn stop_all(&self) -> Response {
        let _ = self
            .call(Method::POST, "/queue", Some(json!({"clear": true})))
            .await;
        let _ = self.call(Method::POST, "/interrupt", Some(json!({}))).await;
        Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
            .body(Body::from(r#"{"ok":true}"#))
            .expect("valid response")
    }

    async fn delete_queue(&self, req: Request) -> Response {
        let (parts, body) = req.into_parts();
        let body = match axum::body::to_bytes(body, 1 << 20).await {
            Ok(bytes) => bytes,
            Err(_) => return plain_error(StatusCode::BAD_REQUEST, "读取队列请求失败"),
        };
        let normalized = match serde_json::from_slice::<Value>(&body) {
            Ok(Value::Object(map)) => {
                serde_json::to_vec(&Value::Object(map)).unwrap_or_else(|_| body.to_vec())
            }
            Ok(Value::Null) => b"null".to_vec(),
            _ => return plain_error(StatusCode::BAD_REQUEST, "队列请求不是合法 JSON"),
        };
        let req = Request::from_parts(parts, Body::empty());
        self.forward_with(req, Method::POST, Some(Bytes::from(normalized)))
            .await
    }

    async fn post_queue(&self, req: Request) -> Response {
        let (parts, body) = req.into_parts();
        let body = match axum::body::to_bytes(body, 1 << 20).await {
            Ok(bytes) => bytes,
            Err(_) => return plain_error(StatusCode::BAD_REQUEST, "读取队列请求失败"),
        };
        let req = Request::from_parts(parts, Body::empty());
        let Ok(Value::Object(mut payload)) = serde_json::from_slice::<Value>(&body) else {
            return self.forward_with(req, Method::POST, Some(body)).await;
        };
        if !payload.contains_key("clear")
            && payload.contains_key("queue_running")
            && payload.contains_key("queue_pending")
        {
            payload = serde_json::Map::new();
            payload.insert("clear".into(), Value::Bool(true));
        }
        let bytes = serde_json::to_vec(&Value::Object(payload)).unwrap_or_else(|_| body.to_vec());
        self.forward_with(req, Method::POST, Some(Bytes::from(bytes)))
            .await
    }

    async fn forward_with(&self, req: Request, method: Method, body: Option<Bytes>) -> Response {
        let (mut parts, _) = req.into_parts();
        parts.method = method;
        let req = Request::from_parts(parts, Body::empty());
        self.forward(req, body).await
    }

    async fn forward(&self, req: Request, body_override: Option<Bytes>) -> Response {
        forward_request(
            &self.client,
            &self.target,
            req,
            "/comfy",
            true,
            body_override,
        )
        .await
    }

    async fn call(&self, method: Method, path: &str, payload: Option<Value>) -> Result<(), String> {
        let url = format!("{}{}", self.target, path);
        let mut builder = self.call_client.request(method.clone(), &url);
        if let Some(payload) = payload {
            builder = builder
                .header(header::CONTENT_TYPE, "application/json")
                .body(serde_json::to_vec(&payload).map_err(|e| e.to_string())?);
        }
        let resp = builder.send().await.map_err(|e| e.to_string())?;
        if resp.status().as_u16() >= 400 {
            return Err(format!("comfy {} {}: {}", method, path, resp.status()));
        }
        Ok(())
    }
}

/// `/proxy/aliyun/*` 反代目标（对齐 Go `main.go` 的固定目标）。
pub const ALIYUN_TARGET: &str = "https://mt.cn-hangzhou.aliyuncs.com";

/// `/proxy/aliyun/*` 反代：去前缀、改写 Host（changeOrigin=true）、流式转发、不跟随 3xx。
pub struct AliyunProxy {
    target: String,
    client: reqwest::Client,
}

impl Default for AliyunProxy {
    fn default() -> Self {
        Self::new()
    }
}

impl AliyunProxy {
    pub fn new() -> Self {
        Self::with_target(ALIYUN_TARGET)
    }

    pub fn with_target(target: &str) -> Self {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("build reqwest client");
        Self {
            target: target.trim_end_matches('/').to_owned(),
            client,
        }
    }

    pub fn target(&self) -> &str {
        &self.target
    }

    pub async fn handle(&self, req: Request) -> Response {
        forward_request(
            &self.client,
            &self.target,
            req,
            "/proxy/aliyun",
            false,
            None,
        )
        .await
    }
}

async fn forward_request(
    client: &reqwest::Client,
    target: &str,
    req: Request,
    strip_prefix: &str,
    keep_host: bool,
    body_override: Option<Bytes>,
) -> Response {
    let (parts, body) = req.into_parts();
    let path = parts
        .uri
        .path()
        .strip_prefix(strip_prefix)
        .unwrap_or(parts.uri.path())
        .to_owned();
    let query = parts
        .uri
        .query()
        .map(|q| format!("?{q}"))
        .unwrap_or_default();
    let url = format!("{target}{path}{query}");

    let mut builder = client.request(parts.method.clone(), &url);
    for (name, value) in parts.headers.iter() {
        let lower = name.as_str().to_ascii_lowercase();
        if HOP_BY_HOP.contains(&lower.as_str()) || lower == "host" || lower == "content-length" {
            continue;
        }
        builder = builder.header(name.as_str(), value.as_bytes());
    }
    if keep_host {
        // changeOrigin=false：保留客户端原始 Host
        if let Some(host) = parts.headers.get(header::HOST) {
            builder = builder.header(header::HOST, host.as_bytes());
        }
    }
    let has_body = body_override.is_some()
        || !matches!(parts.method, Method::GET | Method::HEAD | Method::OPTIONS);
    if let Some(bytes) = body_override {
        builder = builder.body(bytes);
    } else if has_body {
        builder = builder.body(reqwest::Body::wrap_stream(body.into_data_stream()));
    }

    let upstream = match builder.send().await {
        Ok(resp) => resp,
        Err(err) => {
            eprintln!("[proxy] {url}: {err}");
            return Response::builder()
                .status(StatusCode::BAD_GATEWAY)
                .body(Body::empty())
                .expect("valid response");
        }
    };

    let status = upstream.status();
    let headers = upstream.headers().clone();
    let mut response = Response::builder().status(status);
    for (name, value) in headers.iter() {
        let lower = name.as_str().to_ascii_lowercase();
        if HOP_BY_HOP.contains(&lower.as_str()) {
            continue;
        }
        response = response.header(name.as_str(), value.as_bytes());
    }
    response
        .body(Body::from_stream(upstream.bytes_stream()))
        .expect("valid response")
}

async fn bridge_ws(
    client: WebSocket,
    upstream: WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
) {
    let (mut client_tx, mut client_rx) = client.split();
    let (mut up_tx, mut up_rx) = upstream.split();
    let c2u = async {
        while let Some(Ok(msg)) = client_rx.next().await {
            let out = match msg {
                WsMessage::Text(t) => UpMessage::Text(t.as_str().into()),
                WsMessage::Binary(b) => UpMessage::Binary(b),
                WsMessage::Ping(p) => UpMessage::Ping(p),
                WsMessage::Pong(p) => UpMessage::Pong(p),
                WsMessage::Close(_) => {
                    let _ = up_tx.close().await;
                    break;
                }
            };
            if up_tx.send(out).await.is_err() {
                break;
            }
        }
    };
    let u2c = async {
        while let Some(Ok(msg)) = up_rx.next().await {
            let out = match msg {
                UpMessage::Text(t) => WsMessage::Text(t.as_str().into()),
                UpMessage::Binary(b) => WsMessage::Binary(b),
                UpMessage::Ping(p) => WsMessage::Ping(p),
                UpMessage::Pong(p) => WsMessage::Pong(p),
                UpMessage::Close(_) => {
                    let _ = client_tx.close().await;
                    break;
                }
                UpMessage::Frame(_) => continue,
            };
            if client_tx.send(out).await.is_err() {
                break;
            }
        }
    };
    tokio::select! {
        _ = c2u => {}
        _ = u2c => {}
    }
}

fn plain_error(status: StatusCode, message: &str) -> Response {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header("x-content-type-options", "nosniff")
        .body(Body::from(format!("{message}\n")))
        .expect("valid response")
}

#[allow(dead_code)]
fn _assert_headers(_: &HeaderMap) {}
