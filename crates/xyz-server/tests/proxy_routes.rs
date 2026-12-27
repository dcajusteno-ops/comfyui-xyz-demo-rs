//! S1.5 反代路由装配测试：`/comfy` 与 `/proxy/aliyun` 的 301 尾斜杠重定向、
//! `/proxy/aliyun/*` 转发到配置的 `aliyun_url`（去前缀 + 改写 Host）、`/comfy/*` 转发。

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{Request as AxumRequest, State};
use axum::http::{header, Method, Request, StatusCode};
use axum::response::{IntoResponse, Response as AxumResponse};
use axum::routing::any;
use axum::{Json, Router as AxumRouter};
use serde_json::{json, Value};
use tower::ServiceExt;
use xyz_server::{build_router, AppConfig};

fn tmp_root(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("test-tmp")
        .join(format!("proxy-routes-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create tmp root");
    dir
}

#[derive(Clone, Debug)]
struct Seen {
    method: String,
    path: String,
    query: String,
    host: String,
}

#[derive(Clone, Default)]
struct Recorded {
    requests: Arc<Mutex<Vec<Seen>>>,
}

async fn echo_handler(State(state): State<Recorded>, req: AxumRequest) -> AxumResponse {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let method = req.method().to_string();
    let path = req.uri().path().to_owned();
    let query = req.uri().query().unwrap_or("").to_owned();
    state.requests.lock().unwrap().push(Seen {
        method,
        path: path.clone(),
        query: query.clone(),
        host,
    });
    Json(json!({"ok": true, "path": path, "query": query})).into_response()
}

async fn start_mock() -> (Recorded, String) {
    let state = Recorded::default();
    let app = AxumRouter::new()
        .route("/", any(echo_handler))
        .route("/{*rest}", any(echo_handler))
        .with_state(state.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (state, format!("http://{addr}"))
}

async fn send(
    app: &axum::Router,
    method: Method,
    uri: &str,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap()
        .to_vec();
    (status, headers, bytes)
}

#[tokio::test]
async fn proxy_routes_redirect_and_forward() {
    let root = tmp_root("forward");
    let (mock, mock_url) = start_mock().await;
    let app = build_router(AppConfig {
        root: root.clone(),
        comfy_url: mock_url.clone(),
        in_memory: true,
        chrome: None,
        recycle_bin: None,
        image_service: false,
        aliyun_url: mock_url.clone(),
        lan_ip: None,
        noobai_service: false,
        open_url: None,
    });

    // 尾斜杠重定向（对齐 Go ServeMux + http.Redirect：307 + HTML 正文）
    let (status, headers, body) = send(&app, Method::GET, "/comfy").await;
    assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(headers.get(header::LOCATION).unwrap(), "/comfy/");
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/html; charset=utf-8"
    );
    assert_eq!(
        String::from_utf8_lossy(&body),
        "<a href=\"/comfy/\">Temporary Redirect</a>.\n\n"
    );
    let (status, headers, _) = send(&app, Method::GET, "/comfy?a=1").await;
    assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(headers.get(header::LOCATION).unwrap(), "/comfy/?a=1");
    let (status, headers, body) = send(&app, Method::HEAD, "/comfy").await;
    assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/html; charset=utf-8"
    );
    assert!(body.is_empty());
    let (status, headers, body) = send(&app, Method::POST, "/comfy").await;
    assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
    assert!(headers.get(header::CONTENT_TYPE).is_none());
    assert!(body.is_empty());
    let (status, headers, _) = send(&app, Method::GET, "/proxy/aliyun").await;
    assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(headers.get(header::LOCATION).unwrap(), "/proxy/aliyun/");
    let (status, headers, _) = send(&app, Method::GET, "/proxy/aliyun?x=2").await;
    assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(headers.get(header::LOCATION).unwrap(), "/proxy/aliyun/?x=2");

    // /proxy/aliyun/* → 去前缀 + 改写 Host
    let (status, _, body) = send(&app, Method::GET, "/proxy/aliyun/foo/bar?q=1").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({"ok": true, "path": "/foo/bar", "query": "q=1"})
    );
    let authority = mock_url.trim_start_matches("http://").to_owned();
    {
        let requests = mock.requests.lock().unwrap();
        let last = requests.last().unwrap();
        assert_eq!(last.method, "GET");
        assert_eq!(last.path, "/foo/bar");
        assert_eq!(last.query, "q=1");
        assert_eq!(last.host, authority, "Host 应改写为 aliyun 目标");
    }

    // /comfy/* → 去前缀 + 保留客户端 Host
    let req = Request::builder()
        .method(Method::GET)
        .uri("/comfy/system_stats?x=1")
        .header(header::HOST, "127.0.0.1:9123")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    {
        let requests = mock.requests.lock().unwrap();
        let last = requests.last().unwrap();
        assert_eq!(last.path, "/system_stats");
        assert_eq!(last.query, "x=1");
        assert_eq!(
            last.host, "127.0.0.1:9123",
            "changeOrigin=false 应保留 Host"
        );
    }

    let _ = fs::remove_dir_all(&root);
}
