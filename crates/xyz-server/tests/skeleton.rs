//! S1.0 walking skeleton 契约测试：静态内嵌 / `/api/ui-state` / `/comfy/*` 反代 / `/wildcards/*`。
//! 所有临时目录都在项目内 `target/test-tmp/`（不写 C 盘 / 用户目录）。

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tower::ServiceExt;
use xyz_server::{build_router, AppConfig};

fn tmp_root(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("test-tmp")
        .join(format!("server-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create tmp root");
    dir
}

fn router(root: &std::path::Path, comfy_url: &str, in_memory: bool) -> Router {
    build_router(AppConfig {
        root: root.to_path_buf(),
        comfy_url: comfy_url.to_owned(),
        in_memory,
        chrome: None,
        recycle_bin: None,
        image_service: false,
        aliyun_url: "http://127.0.0.1:1".to_owned(),
        lan_ip: None,
        noobai_service: false,
        open_url: None,
    })
}

async fn send(
    router: &Router,
    method: Method,
    uri: &str,
    body: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    if body.is_some() {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    let req = builder
        .body(
            body.map(|b| Body::from(b.to_owned()))
                .unwrap_or_else(Body::empty),
        )
        .unwrap();
    let resp = router.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, headers, bytes.to_vec())
}

fn json_body(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).expect("json body")
}

#[tokio::test]
async fn ui_state_roundtrip_merge_and_errors() {
    let root = tmp_root("uistate");
    let app = router(&root, "http://127.0.0.1:1", false);

    let (status, _, body) = send(&app, Method::GET, "/api/ui-state", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        json_body(&body),
        json!({"success": true, "data": {}, "revision": 0})
    );

    let (status, _, body) = send(
        &app,
        Method::PUT,
        "/api/ui-state",
        Some(r#"{"entries":{"a":1,"b":"x","html":"<b>&</b>"}}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json_body(&body), json!({"success": true, "revision": 1}));

    let file = root.join("data").join("ui-state.json");
    let raw = fs::read_to_string(&file).unwrap();
    assert!(!raw.ends_with('\n'), "文件不应有尾随换行");
    assert!(raw.contains("\n  \"data\": {"), "两空格缩进");
    assert!(raw.contains("<b>&</b>"), "不转义 HTML");

    let (_, _, body) = send(
        &app,
        Method::PUT,
        "/api/ui-state",
        Some(r#"{"entries":{"b":null,"c":true}}"#),
    )
    .await;
    assert_eq!(json_body(&body), json!({"success": true, "revision": 2}));
    let (_, _, body) = send(&app, Method::GET, "/api/ui-state", None).await;
    let state = json_body(&body);
    assert_eq!(state["revision"], 2);
    assert_eq!(state["data"]["a"], 1);
    assert!(state["data"].get("b").is_none(), "null 应删除 key");
    assert_eq!(state["data"]["c"], true);

    let long_key = "k".repeat(121);
    let (status, _, body) = send(
        &app,
        Method::PUT,
        "/api/ui-state",
        Some(&format!(r#"{{"entries":{{"{long_key}":1}}}}"#)),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(&body)["error"],
        format!("invalid ui-state key: {}", "k".repeat(40))
    );

    let (status, _, body) = send(
        &app,
        Method::PUT,
        "/api/ui-state",
        Some(r#"{"entries":[]}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(&body)["error"],
        "payload.entries must be an object"
    );

    let (status, _, body) = send(&app, Method::DELETE, "/api/ui-state", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json_body(&body), json!({"success": true, "revision": 3}));
    let (_, _, body) = send(&app, Method::GET, "/api/ui-state", None).await;
    assert_eq!(json_body(&body)["data"], json!({}));

    let (status, _, body) = send(&app, Method::POST, "/api/ui-state", None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(json_body(&body)["error"], "Method Not Allowed");

    // 留档：第二次写前应生成一份备份
    let backups = fs::read_dir(root.join("data").join("backups"))
        .unwrap()
        .count();
    assert!(backups >= 1, "应有备份文件");
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn ui_state_in_memory_mode_does_not_touch_disk() {
    let root = tmp_root("uistate-mem");
    let app = router(&root, "http://127.0.0.1:1", true);
    let (_, _, body) = send(
        &app,
        Method::PUT,
        "/api/ui-state",
        Some(r#"{"entries":{"k":1}}"#),
    )
    .await;
    assert_eq!(json_body(&body)["revision"], 1);
    let (_, _, body) = send(&app, Method::GET, "/api/ui-state", None).await;
    assert_eq!(json_body(&body)["data"]["k"], 1);
    assert!(!root.join("data").join("ui-state.json").exists());
    let _ = fs::remove_dir_all(&root);
}

/// 移植 Go `uistate_test.go` 的 `TestUiState_Validation`：entries 缺失/null/数组、空 key/超长 key、405。
#[tokio::test]
async fn ui_state_validation_cases() {
    let root = tmp_root("uistate-validation");
    let app = router(&root, "http://127.0.0.1:1", true);
    for body in ["{}", r#"{"entries":null}"#, r#"{"entries":[1]}"#] {
        let (status, _, _) = send(&app, Method::PUT, "/api/ui-state", Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    let long_key = "x".repeat(121);
    for key in ["", long_key.as_str()] {
        let body = format!(r#"{{"entries":{{"{key}":1}}}}"#);
        let (status, _, _) = send(&app, Method::PUT, "/api/ui-state", Some(&body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{key}");
    }
    let (status, _, _) = send(
        &app,
        Method::POST,
        "/api/ui-state",
        Some(r#"{"entries":{}}"#),
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    let _ = fs::remove_dir_all(&root);
}

/// 移植 Go `uistate_test.go` 的 `TestUiState_CorruptFile_FallsBackToEmpty`。
#[tokio::test]
async fn ui_state_corrupt_file_falls_back_to_empty() {
    let root = tmp_root("uistate-corrupt");
    fs::create_dir_all(root.join("data")).unwrap();
    fs::write(root.join("data").join("ui-state.json"), "{not json").unwrap();
    let app = router(&root, "http://127.0.0.1:1", false);
    let (status, _, body) = send(&app, Method::GET, "/api/ui-state", None).await;
    assert_eq!(status, StatusCode::OK);
    let state = json_body(&body);
    assert_eq!(state["revision"], 0);
    assert_eq!(state["data"], json!({}));
    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn static_assets_cache_headers_etag_and_range() {
    let root = tmp_root("static");
    let app = router(&root, "http://127.0.0.1:1", true);

    let (status, headers, body) = send(&app, Method::GET, "/", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "text/html; charset=utf-8");
    assert_eq!(headers["cache-control"], "no-cache");
    assert!(String::from_utf8_lossy(&body).contains("<div id=\"root\">"));

    // 找一个 assets 文件
    let assets_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
        .join("dist")
        .join("assets");
    let asset_name = fs::read_dir(&assets_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .find(|e| e.file_name().to_string_lossy().ends_with(".js"))
        .expect("dist/assets 应有 js 文件")
        .file_name()
        .to_string_lossy()
        .into_owned();
    let (status, headers, _) =
        send(&app, Method::GET, &format!("/assets/{asset_name}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers["cache-control"],
        "public, max-age=31536000, immutable"
    );
    assert_eq!(headers[header::CONTENT_TYPE], "application/javascript");

    // /data/* 带 ETag，命中 304
    let data_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
        .join("dist")
        .join("data");
    let mut data_rel = None;
    for entry in walk(&data_dir) {
        if entry.extension().map(|e| e == "json").unwrap_or(false) {
            data_rel = Some(
                entry
                    .strip_prefix(data_dir.parent().unwrap())
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
            break;
        }
    }
    let data_rel = data_rel.expect("dist/data 应有 json 文件");
    let (status, headers, _) = send(&app, Method::GET, &format!("/{data_rel}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["cache-control"], "no-cache");
    let etag = headers["etag"].to_str().unwrap().to_owned();
    assert!(etag.starts_with('"') && etag.ends_with('"') && etag.len() == 18);
    let req = Request::builder()
        .uri(format!("/{data_rel}"))
        .header(header::IF_NONE_MATCH, &etag)
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_MODIFIED);

    // Range
    let req = Request::builder()
        .uri("/")
        .header(header::RANGE, "bytes=0-9")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
    assert!(resp.headers()["content-range"]
        .to_str()
        .unwrap()
        .starts_with("bytes 0-9/"));
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(bytes.len(), 10);

    // HEAD
    let (status, _, body) = send(&app, Method::HEAD, "/", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty());

    // 404
    let (status, _, body) = send(&app, Method::GET, "/definitely-missing", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(String::from_utf8_lossy(&body), "404 page not found\n");

    let _ = fs::remove_dir_all(&root);
}

fn walk(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(walk(&path));
            } else {
                out.push(path);
            }
        }
    }
    out
}

#[tokio::test]
async fn wildcards_seed_serve_and_user_override() {
    let root = tmp_root("wildcards");
    let app = router(&root, "http://127.0.0.1:1", true);

    for name in ["styles", "lighting", "camera", "quality"] {
        assert!(root
            .join("data")
            .join("wildcards")
            .join(format!("{name}.txt"))
            .exists());
    }
    let (status, headers, body) = send(&app, Method::GET, "/wildcards/styles.txt", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "text/plain; charset=utf-8");
    assert_eq!(headers["cache-control"], "no-cache");
    assert!(!body.is_empty());

    fs::write(
        root.join("data").join("wildcards").join("styles.txt"),
        "user-version",
    )
    .unwrap();
    let (_, _, body) = send(&app, Method::GET, "/wildcards/styles.txt", None).await;
    assert_eq!(String::from_utf8_lossy(&body), "user-version");

    let (status, _, _) = send(&app, Method::GET, "/wildcards/unknown.txt", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, body) = send(&app, Method::POST, "/wildcards/styles.txt", None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(json_body(&body)["error"], "Method Not Allowed");
    let _ = fs::remove_dir_all(&root);
}

#[derive(Debug, Clone)]
struct Recorded {
    method: String,
    path: String,
    host: String,
    body: String,
}

async fn spawn_mock_upstream() -> (String, Arc<Mutex<Vec<Recorded>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let rec = recorded.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let rec = rec.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let header_end;
                loop {
                    let n = match socket.read(&mut tmp).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => n,
                    };
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
                        header_end = pos + 4;
                        break;
                    }
                }
                let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                let mut lines = head.lines();
                let request_line = lines.next().unwrap_or("");
                let mut parts = request_line.split_whitespace();
                let method = parts.next().unwrap_or("").to_owned();
                let path = parts.next().unwrap_or("").to_owned();
                let mut host = String::new();
                let mut content_length = 0usize;
                for line in lines {
                    if let Some((k, v)) = line.split_once(':') {
                        let k = k.trim().to_ascii_lowercase();
                        if k == "host" {
                            host = v.trim().to_owned();
                        } else if k == "content-length" {
                            content_length = v.trim().parse().unwrap_or(0);
                        }
                    }
                }
                while buf.len() < header_end + content_length {
                    let n = match socket.read(&mut tmp).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    buf.extend_from_slice(&tmp[..n]);
                }
                let body = String::from_utf8_lossy(
                    &buf[header_end..buf.len().min(header_end + content_length)],
                )
                .to_string();
                rec.lock().unwrap().push(Recorded {
                    method: method.clone(),
                    path: path.clone(),
                    host,
                    body,
                });
                let payload = format!(r#"{{"path":"{path}","method":"{method}"}}"#);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    payload.len(),
                    payload
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
    (format!("http://{addr}"), recorded)
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[tokio::test]
async fn comfy_proxy_forwards_preserves_host_and_rewrites_queue() {
    let (upstream, recorded) = spawn_mock_upstream().await;
    let root = tmp_root("proxy");
    let app = router(&root, &upstream, true);

    let req = Request::builder()
        .uri("/comfy/system_stats")
        .header(header::HOST, "127.0.0.1:9123")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(json_body(&bytes)["path"], "/system_stats");
    {
        let rec = recorded.lock().unwrap();
        assert_eq!(rec[0].path, "/system_stats");
        assert_eq!(
            rec[0].host, "127.0.0.1:9123",
            "changeOrigin=false：保留客户端 Host"
        );
    }

    // interrupt：先 POST /queue {"clear":true}，再 POST /interrupt {}
    recorded.lock().unwrap().clear();
    let (status, _, body) = send(&app, Method::POST, "/comfy/api/interrupt", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(String::from_utf8_lossy(&body), r#"{"ok":true}"#);
    {
        let rec = recorded.lock().unwrap();
        assert_eq!(rec.len(), 2);
        assert_eq!(
            (rec[0].method.as_str(), rec[0].path.as_str()),
            ("POST", "/queue")
        );
        assert_eq!(json_body(rec[0].body.as_bytes()), json!({"clear": true}));
        assert_eq!(
            (rec[1].method.as_str(), rec[1].path.as_str()),
            ("POST", "/interrupt")
        );
        assert_eq!(json_body(rec[1].body.as_bytes()), json!({}));
    }

    // POST /comfy/api/queue 旧前端清空写法 → {"clear":true}
    recorded.lock().unwrap().clear();
    let (status, _, _) = send(
        &app,
        Method::POST,
        "/comfy/api/queue",
        Some(r#"{"queue_running":[],"queue_pending":[]}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    {
        let rec = recorded.lock().unwrap();
        assert_eq!(rec[0].method, "POST");
        assert_eq!(rec[0].path, "/api/queue");
        assert_eq!(json_body(rec[0].body.as_bytes()), json!({"clear": true}));
    }

    // DELETE /comfy/api/queue → 改写成 POST /queue
    recorded.lock().unwrap().clear();
    let (status, _, _) = send(
        &app,
        Method::DELETE,
        "/comfy/api/queue",
        Some(r#"{"delete":["1"]}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    {
        let rec = recorded.lock().unwrap();
        assert_eq!(rec[0].method, "POST");
        assert_eq!(rec[0].path, "/api/queue");
        assert_eq!(json_body(rec[0].body.as_bytes()), json!({"delete": ["1"]}));
    }

    // 上游不可达 → 502（不崩溃）
    let down = router(&root, "http://127.0.0.1:1", true);
    let (status, _, _) = send(&down, Method::GET, "/comfy/system_stats", None).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn comfy_proxy_websocket_passthrough() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message as WsMsg;

    // mock 上游 WS：记录握手 URI，文本回显 echo:<text>，二进制原样回显
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let up_addr = listener.local_addr().unwrap();
    let seen_uri = Arc::new(Mutex::new(String::new()));
    let seen = seen_uri.clone();
    tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_hdr_async(
            stream,
            move |req: &axum::http::Request<()>, resp| {
                *seen.lock().unwrap() = req.uri().to_string();
                Ok(resp)
            },
        )
        .await
        .unwrap();
        while let Some(Ok(msg)) = ws.next().await {
            match msg {
                WsMsg::Text(t) => {
                    let reply = format!("echo:{}", t.as_str());
                    if ws.send(WsMsg::Text(reply.into())).await.is_err() {
                        break;
                    }
                }
                WsMsg::Binary(b) => {
                    if ws.send(WsMsg::Binary(b)).await.is_err() {
                        break;
                    }
                }
                WsMsg::Close(_) => break,
                _ => {}
            }
        }
    });

    let root = tmp_root("ws");
    let app = router(&root, &format!("http://{up_addr}"), true);
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = server.local_addr().unwrap();
    let serve = tokio::spawn(async move {
        let _ = axum::serve(server, app).await;
    });

    let (mut client, _) =
        tokio_tungstenite::connect_async(format!("ws://{addr}/comfy/ws?clientId=abc"))
            .await
            .expect("ws upgrade through proxy");
    client.send(WsMsg::Text("hello".into())).await.unwrap();
    let reply = client.next().await.unwrap().unwrap();
    assert_eq!(reply.into_text().unwrap().as_str(), "echo:hello");

    client
        .send(WsMsg::Binary(vec![1u8, 2, 3].into()))
        .await
        .unwrap();
    let reply = client.next().await.unwrap().unwrap();
    assert_eq!(reply.into_data().as_ref(), &[1u8, 2, 3]);

    assert_eq!(
        *seen_uri.lock().unwrap(),
        "/ws?clientId=abc",
        "去 /comfy 前缀并保留 query"
    );
    let _ = client.close(None).await;
    serve.abort();
    let _ = fs::remove_dir_all(&root);

    // 上游不可达 → 握手返回 502（不崩溃）
    let down_root = tmp_root("ws-down");
    let down = router(&down_root, "http://127.0.0.1:1", true);
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = server.local_addr().unwrap();
    let serve = tokio::spawn(async move {
        let _ = axum::serve(server, down).await;
    });
    let err = tokio_tungstenite::connect_async(format!("ws://{addr}/comfy/ws?clientId=abc"))
        .await
        .expect_err("upstream down should fail handshake");
    match err {
        tokio_tungstenite::tungstenite::Error::Http(resp) => {
            assert_eq!(resp.status(), StatusCode::BAD_GATEWAY);
        }
        other => panic!("expected HTTP 502, got {other:?}"),
    }
    serve.abort();
    let _ = fs::remove_dir_all(&down_root);
}
