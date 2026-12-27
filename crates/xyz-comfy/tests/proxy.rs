//! S1.5 反代契约测试：移植 Go `internal/proxy/proxy_test.go` 三条用例，
//! 并覆盖 `/proxy/aliyun/*`（去前缀、改写 Host、不跟随 3xx）、非法 JSON、上游不可达 502。

use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{Request as AxumRequest, State};
use axum::http::{header, Method, Request, StatusCode};
use axum::response::{IntoResponse, Response as AxumResponse};
use axum::routing::any;
use axum::{Json, Router as AxumRouter};
use serde_json::{json, Value};
use tower::ServiceExt;
use xyz_comfy::proxy::{AliyunProxy, ComfyProxy};

#[derive(Clone, Debug)]
struct Recorded {
    method: String,
    path: String,
    query: String,
    host: String,
    raw: Vec<u8>,
    body: Value,
}

#[derive(Clone, Default)]
struct FakeUpstream {
    requests: Arc<Mutex<Vec<Recorded>>>,
}

impl FakeUpstream {
    fn all(&self) -> Vec<Recorded> {
        self.requests.lock().unwrap().clone()
    }
}

async fn fake_handler(State(fake): State<FakeUpstream>, req: AxumRequest) -> AxumResponse {
    let (parts, body) = req.into_parts();
    let raw = axum::body::to_bytes(body, 1 << 20)
        .await
        .unwrap_or_default()
        .to_vec();
    let body_json: Value = serde_json::from_slice(&raw).unwrap_or(Value::Null);
    let host = parts
        .headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let path = parts.uri.path().to_owned();
    fake.requests.lock().unwrap().push(Recorded {
        method: parts.method.to_string(),
        path: path.clone(),
        query: parts.uri.query().unwrap_or("").to_owned(),
        host,
        raw,
        body: body_json,
    });
    if path == "/redirect" {
        return axum::response::Response::builder()
            .status(StatusCode::FOUND)
            .header(header::LOCATION, "/next")
            .body(Body::empty())
            .unwrap();
    }
    Json(json!({"ok": true, "path": path})).into_response()
}

async fn start_upstream() -> (FakeUpstream, String) {
    let fake = FakeUpstream::default();
    let app = AxumRouter::new()
        .route("/", any(fake_handler))
        .route("/{*rest}", any(fake_handler))
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (fake, format!("http://{addr}"))
}

async fn send(
    proxy: &ComfyProxy,
    req: Request<Body>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let resp = proxy.handle(req).await;
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap()
        .to_vec();
    (status, headers, bytes)
}

#[tokio::test]
async fn interrupt_clears_pending_then_stops_all() {
    let (fake, url) = start_upstream().await;
    let proxy = ComfyProxy::new(&url);
    let req = Request::builder()
        .method(Method::POST)
        .uri("/comfy/api/interrupt")
        .body(Body::from(r#"{"prompt_id":"abc"}"#))
        .unwrap();
    let (status, headers, body) = send(&proxy, req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "application/json; charset=utf-8"
    );
    assert_eq!(body, br#"{"ok":true}"#);
    let got = fake.all();
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got[0].path, "/queue");
    assert_eq!(got[0].body["clear"], true);
    assert_eq!(got[1].path, "/interrupt");
    assert_eq!(got[1].body, json!({}));
}

#[tokio::test]
async fn legacy_queue_clear_payload_is_converted() {
    let (fake, url) = start_upstream().await;
    let proxy = ComfyProxy::new(&url);
    let req = Request::builder()
        .method(Method::POST)
        .uri("/comfy/api/queue")
        .body(Body::from(r#"{"queue_running":[],"queue_pending":[]}"#))
        .unwrap();
    let (status, _, _) = send(&proxy, req).await;
    assert_eq!(status, StatusCode::OK);
    let got = fake.all();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].path, "/api/queue");
    assert_eq!(got[0].body, json!({"clear": true}));
}

#[tokio::test]
async fn queue_delete_is_forwarded_as_post() {
    let (fake, url) = start_upstream().await;
    let proxy = ComfyProxy::new(&url);
    let req = Request::builder()
        .method(Method::DELETE)
        .uri("/comfy/api/queue")
        .body(Body::from(r#"{"delete":["a"]}"#))
        .unwrap();
    let (status, _, _) = send(&proxy, req).await;
    assert_eq!(status, StatusCode::OK);
    let got = fake.all();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].method, "POST");
    assert_eq!(got[0].path, "/api/queue");
    assert_eq!(got[0].body["delete"], json!(["a"]));
}

#[tokio::test]
async fn queue_invalid_json_cases() {
    let (fake, url) = start_upstream().await;
    let proxy = ComfyProxy::new(&url);

    // POST 非法 JSON → 原样转发（对齐 Go postQueue）
    let req = Request::builder()
        .method(Method::POST)
        .uri("/comfy/api/queue")
        .body(Body::from("not-json"))
        .unwrap();
    let (status, _, _) = send(&proxy, req).await;
    assert_eq!(status, StatusCode::OK);
    let got = fake.all();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].raw, b"not-json");

    // DELETE 非法 JSON → 400 纯文本
    let req = Request::builder()
        .method(Method::DELETE)
        .uri("/comfy/api/queue")
        .body(Body::from("{bad"))
        .unwrap();
    let (status, headers, body) = send(&proxy, req).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/plain; charset=utf-8"
    );
    assert_eq!(headers.get("x-content-type-options").unwrap(), "nosniff");
    assert_eq!(String::from_utf8_lossy(&body), "队列请求不是合法 JSON\n");
    assert_eq!(fake.all().len(), 1, "非法 DELETE 不应转发");
}

#[tokio::test]
async fn comfy_forwards_preserves_host_and_strips_prefix() {
    let (fake, url) = start_upstream().await;
    let proxy = ComfyProxy::new(&url);
    let req = Request::builder()
        .method(Method::GET)
        .uri("/comfy/system_stats?x=1")
        .header(header::HOST, "127.0.0.1:9123")
        .body(Body::empty())
        .unwrap();
    let (status, _, body) = send(&proxy, req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({"ok": true, "path": "/system_stats"})
    );
    let got = fake.all();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].path, "/system_stats");
    assert_eq!(got[0].query, "x=1");
    assert_eq!(got[0].host, "127.0.0.1:9123");
}

#[tokio::test]
async fn comfy_unreachable_returns_502() {
    let proxy = ComfyProxy::new("http://127.0.0.1:1");
    let req = Request::builder()
        .method(Method::GET)
        .uri("/comfy/system_stats")
        .body(Body::empty())
        .unwrap();
    let (status, _, body) = send(&proxy, req).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(body.is_empty());
}

async fn send_aliyun(
    proxy: &AliyunProxy,
    req: Request<Body>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let resp = proxy.handle(req).await;
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap()
        .to_vec();
    (status, headers, bytes)
}

#[tokio::test]
async fn aliyun_strips_prefix_rewrites_host_and_forwards_body() {
    let (fake, url) = start_upstream().await;
    let proxy = AliyunProxy::with_target(&url);
    let authority = url.trim_start_matches("http://").to_owned();

    let req = Request::builder()
        .method(Method::GET)
        .uri("/proxy/aliyun/foo/bar?q=1")
        .header(header::HOST, "127.0.0.1:9123")
        .body(Body::empty())
        .unwrap();
    let (status, _, body) = send_aliyun(&proxy, req).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({"ok": true, "path": "/foo/bar"})
    );
    let got = fake.all();
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].path, "/foo/bar");
    assert_eq!(got[0].query, "q=1");
    assert_eq!(got[0].host, authority, "changeOrigin=true 应改写 Host");

    let req = Request::builder()
        .method(Method::POST)
        .uri("/proxy/aliyun/")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"text":"你好"}"#))
        .unwrap();
    let (status, _, _) = send_aliyun(&proxy, req).await;
    assert_eq!(status, StatusCode::OK);
    let got = fake.all();
    assert_eq!(got.len(), 2);
    assert_eq!(got[1].method, "POST");
    assert_eq!(got[1].path, "/");
    assert_eq!(got[1].body, json!({"text": "你好"}));
}

#[tokio::test]
async fn aliyun_does_not_follow_redirects() {
    let (fake, url) = start_upstream().await;
    let proxy = AliyunProxy::with_target(&url);
    let req = Request::builder()
        .method(Method::GET)
        .uri("/proxy/aliyun/redirect")
        .body(Body::empty())
        .unwrap();
    let (status, headers, _) = send_aliyun(&proxy, req).await;
    assert_eq!(status, StatusCode::FOUND);
    assert_eq!(headers.get(header::LOCATION).unwrap(), "/next");
    assert_eq!(fake.all().len(), 1, "反代不应跟随上游 3xx");
}

#[tokio::test]
async fn aliyun_unreachable_returns_502() {
    let proxy = AliyunProxy::with_target("http://127.0.0.1:1");
    let req = Request::builder()
        .method(Method::GET)
        .uri("/proxy/aliyun/foo")
        .body(Body::empty())
        .unwrap();
    let (status, _, body) = send_aliyun(&proxy, req).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(body.is_empty());
}

#[tokio::test]
async fn default_aliyun_target_matches_go() {
    assert_eq!(
        AliyunProxy::new().target(),
        "https://mt.cn-hangzhou.aliyuncs.com"
    );
}

#[tokio::test]
async fn oneshot_router_smoke() {
    // 确认 axum Router 可直接挂载（与 xyz-server 路由装配一致）
    let (_, url) = start_upstream().await;
    let proxy = Arc::new(ComfyProxy::new(&url));
    let app = AxumRouter::new()
        .route(
            "/comfy/{*rest}",
            any({
                let proxy = proxy.clone();
                move |req: Request<Body>| {
                    let proxy = proxy.clone();
                    async move { proxy.handle(req).await }
                }
            }),
        )
        .with_state(());
    let req = Request::builder()
        .method(Method::GET)
        .uri("/comfy/system_stats")
        .body(Body::empty())
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
}
