//! S1.4 示例图下载队列与 LoRA 元数据路由契约测试（移植 Go `media_test.go` /
//! `exampleimages_serve_test.go` 的用例语义，并覆盖 `/xyz/example*` 与
//! `/xyz/lora/extract-metadata` 的状态码、原始 JSON 字段顺序与错误文案）。
//! 所有临时目录都在项目内 `target/test-tmp/`（不写 C 盘 / 用户目录）。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::response::{IntoResponse, Response as AxumResponse};
use axum::routing::get;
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
        .join(format!("media-it-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create tmp root");
    dir
}

fn router(root: &Path, comfy_url: &str) -> axum::Router {
    build_router(AppConfig {
        root: root.to_path_buf(),
        comfy_url: comfy_url.to_owned(),
        in_memory: true,
        chrome: None,
        recycle_bin: None,
        image_service: false,
        aliyun_url: "http://127.0.0.1:1".to_owned(),
        lan_ip: None,
        noobai_service: false,
        open_url: None,
    })
}

async fn send_raw(
    app: &axum::Router,
    method: Method,
    uri: &str,
    headers: &[(&str, &str)],
    body: Vec<u8>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let req = builder.body(Body::from(body)).unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap()
        .to_vec();
    (status, headers, bytes)
}

async fn send_json(
    app: &axum::Router,
    method: Method,
    uri: &str,
    body: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let headers: Vec<(&str, &str)> = if body.is_some() {
        vec![("content-type", "application/json")]
    } else {
        Vec::new()
    };
    send_raw(
        app,
        method,
        uri,
        &headers,
        body.map(|b| b.as_bytes().to_vec()).unwrap_or_default(),
    )
    .await
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn hash_of(ch: char) -> String {
    std::iter::repeat_n(ch, 64).collect()
}

// ---- mock ComfyUI LoRA Manager 上游 ----

#[derive(Clone)]
struct MockState {
    settings: Arc<Mutex<Value>>,
    list_items: Arc<Mutex<Vec<Value>>>,
    list_status: Arc<Mutex<u16>>,
    metadata: Arc<Mutex<HashMap<String, Value>>>,
    metadata_delay_ms: Arc<Mutex<u64>>,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Default for MockState {
    fn default() -> Self {
        Self {
            settings: Arc::new(Mutex::new(json!({"settings": {}}))),
            list_items: Arc::new(Mutex::new(Vec::new())),
            list_status: Arc::new(Mutex::new(200)),
            metadata: Arc::new(Mutex::new(HashMap::new())),
            metadata_delay_ms: Arc::new(Mutex::new(0)),
            requests: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

async fn mock_settings(State(state): State<MockState>) -> AxumResponse {
    let value = state.settings.lock().unwrap().clone();
    Json(value).into_response()
}

async fn mock_list(State(state): State<MockState>, uri: axum::http::Uri) -> AxumResponse {
    state.requests.lock().unwrap().push(uri.to_string());
    let status = *state.list_status.lock().unwrap();
    if status != 200 {
        return (
            StatusCode::from_u16(status).unwrap(),
            "upstream boom".to_owned(),
        )
            .into_response();
    }
    let items = state.list_items.lock().unwrap().clone();
    Json(json!({"items": items, "total_pages": 1})).into_response()
}

async fn mock_metadata(
    State(state): State<MockState>,
    Query(query): Query<HashMap<String, String>>,
) -> AxumResponse {
    let delay = *state.metadata_delay_ms.lock().unwrap();
    if delay > 0 {
        tokio::time::sleep(Duration::from_millis(delay)).await;
    }
    let file_path = query.get("file_path").cloned().unwrap_or_default();
    let metadata = state
        .metadata
        .lock()
        .unwrap()
        .get(&file_path)
        .cloned()
        .unwrap_or_else(|| json!({}));
    Json(json!({"metadata": metadata})).into_response()
}

async fn start_mock(state: MockState) -> String {
    let app = AxumRouter::new()
        .route("/api/lm/settings", get(mock_settings))
        .route("/api/lm/{model_type}/list", get(mock_list))
        .route("/api/lm/{model_type}/metadata", get(mock_metadata))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("http://{addr}")
}

// ---- check / example-image-files / file 服务 ----

#[tokio::test]
async fn example_check_files_and_serve_flow() {
    let root = tmp_root("flow");
    let examples = root.join("examples");
    fs::create_dir_all(&examples).unwrap();
    let hash_a = hash_of('a');
    let hash_b = hash_of('b');
    let hash_c = hash_of('c');

    let mock = MockState::default();
    *mock.settings.lock().unwrap() =
        json!({"settings": {"example_images_path": examples.display().to_string()}});
    *mock.list_items.lock().unwrap() = vec![
        json!({"sha256": hash_a, "file_path": "loras/a.safetensors", "model_name": "Model A"}),
        json!({"sha256": hash_b, "file_path": "loras/b.safetensors", "model_name": "Model B"}),
        json!({"sha256": "not-a-hash", "file_path": "loras/c.safetensors"}),
    ];
    {
        let mut metadata = mock.metadata.lock().unwrap();
        metadata.insert(
            "loras/a.safetensors".to_owned(),
            json!({"images": [
                {"url": "https://example.com/a.png"},
                {"url": "http://127.0.0.1/blocked.png"}
            ]}),
        );
    }
    let comfy_url = start_mock(mock.clone()).await;
    let app = router(&root, &comfy_url);

    // 本地已存在 b 的示例图；c 目录存在但为空
    fs::create_dir_all(examples.join(&hash_b)).unwrap();
    fs::write(examples.join(&hash_b).join("image_0.png"), b"pngdata").unwrap();
    fs::create_dir_all(examples.join(&hash_c)).unwrap();

    let (status, _, body) = send_json(
        &app,
        Method::POST,
        "/xyz/example-images/check",
        Some(r#"{"model_types":["lora"]}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", text(&body));
    assert_eq!(
        text(&body),
        "{\"failed_count\":0,\"is_downloading\":false,\"needs_download\":true,\"pending_count\":1,\"processed_count\":1,\"success\":true,\"total_models\":2}\n"
    );
    let requests = mock.requests.lock().unwrap().clone();
    assert_eq!(
        requests,
        vec!["/api/lm/loras/list?page=1&page_size=100&sort_by=name"]
    );

    // 本地文件列表：b 有文件
    let (status, _, body) = send_json(
        &app,
        Method::GET,
        &format!("/xyz/example-image-files?model_hash={hash_b}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let body_text = text(&body);
    assert!(
        body_text.starts_with(&format!(
            "{{\"files\":[{{\"name\":\"image_0.png\",\"path\":\"/xyz/example-images/file/{hash_b}/image_0.png?v="
        )),
        "{body_text}"
    );
    assert!(
        body_text.ends_with(
            "\",\"extension\":\".png\",\"is_video\":false,\"type\":\"image\",\"source\":\"local\"}],\"success\":true}\n"
        ),
        "{body_text}"
    );

    // a 目录不存在 → []；c 目录存在但为空 → null
    let (_, _, body) = send_json(
        &app,
        Method::GET,
        &format!("/xyz/example-image-files?model_hash={hash_a}"),
        None,
    )
    .await;
    assert_eq!(text(&body), "{\"files\":[],\"success\":true}\n");
    let (_, _, body) = send_json(
        &app,
        Method::GET,
        &format!("/xyz/example-image-files?model_hash={hash_c}"),
        None,
    )
    .await;
    assert_eq!(text(&body), "{\"files\":null,\"success\":true}\n");

    // 缺 model_hash → 400
    let (status, _, body) = send_json(&app, Method::GET, "/xyz/example-image-files", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        text(&body),
        "{\"error\":\"Missing model_hash parameter\",\"files\":[],\"success\":false}\n"
    );

    // 文件服务：200 / Range 206 / HEAD / 400 / 415 / 500
    let file_uri = format!("/xyz/example-images/file/{hash_b}/image_0.png");
    let (status, headers, body) = send_raw(&app, Method::GET, &file_uri, &[], Vec::new()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get("content-type").unwrap(), "image/png");
    assert_eq!(headers.get("accept-ranges").unwrap(), "bytes");
    assert_eq!(headers.get("cache-control").unwrap(), "private, max-age=60");
    assert!(headers.get("etag").is_none());
    assert!(headers.get("x-content-type-options").is_none());
    assert_eq!(body, b"pngdata");

    let (status, headers, body) = send_raw(
        &app,
        Method::GET,
        &file_uri,
        &[("range", "bytes=1-3")],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(headers.get("content-range").unwrap(), "bytes 1-3/7");
    assert_eq!(body, b"ngd");

    let (status, headers, body) = send_raw(&app, Method::HEAD, &file_uri, &[], Vec::new()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get("content-length").unwrap(), "7");
    assert!(body.is_empty());

    let (status, _, _) = send_raw(
        &app,
        Method::GET,
        &format!("/xyz/example-images/file/{}/image_0.png", "z".repeat(64)),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _, _) = send_raw(
        &app,
        Method::GET,
        &format!("/xyz/example-images/file/{hash_b}/image_0.txt"),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);

    let (status, _, body) = send_raw(
        &app,
        Method::GET,
        &format!("/xyz/example-images/file/{hash_b}/image_9.png"),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let body_text = text(&body);
    assert!(body_text.contains("GetFileAttributesEx "), "{body_text}");
    assert!(
        body_text.contains("The system cannot find the file specified."),
        "{body_text}"
    );

    // 路径尾斜杠 → 400 Invalid example image path
    let (status, _, body) = send_raw(
        &app,
        Method::GET,
        &format!("/xyz/example-images/file/{hash_b}/sub/"),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        text(&body),
        "{\"error\":\"Invalid example image path\",\"success\":false}\n"
    );

    // 缺段 → 404
    let (status, _, body) = send_raw(
        &app,
        Method::GET,
        "/xyz/example-images/file/onlyhash",
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        text(&body),
        "{\"error\":\"Example image file not found\",\"success\":false}\n"
    );

    let _ = fs::remove_dir_all(&root);
}

// ---- force-download：同步等待、result 字段顺序与 null 语义 ----

#[tokio::test]
async fn example_force_download_no_media_and_skip() {
    let root = tmp_root("force");
    let examples = root.join("examples");
    fs::create_dir_all(&examples).unwrap();
    let hash_d = hash_of('d');
    let hash_e = hash_of('e');

    let mock = MockState::default();
    *mock.settings.lock().unwrap() =
        json!({"settings": {"example_images_path": examples.display().to_string()}});
    {
        let mut metadata = mock.metadata.lock().unwrap();
        metadata.insert("loras/d.safetensors".to_owned(), json!({}));
        metadata.insert(
            "loras/e.safetensors".to_owned(),
            json!({"images": [{"url": "https://example.com/e.png"}]}),
        );
    }
    let comfy_url = start_mock(mock.clone()).await;
    let app = router(&root, &comfy_url);

    // 无媒体 → no_media:true，files/errors 为 null
    let payload = json!({
        "items": [{"sha256": hash_d, "file_path": "loras/d.safetensors", "model_name": "Model D"}]
    });
    let (status, _, body) = send_json(
        &app,
        Method::POST,
        "/xyz/example-images/force-download",
        Some(&payload.to_string()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", text(&body));
    let body_text = text(&body);
    assert!(
        body_text.starts_with(&format!(
            "{{\"message\":\"Example images downloaded\",\"result\":{{\"{hash_d}\":{{\"hash\":\"{hash_d}\",\"ok\":true,\"files\":null,\"downloaded\":0,\"skipped\":0,\"errors\":null,\"no_media\":true}}}},\"status\":{{\"total\":1,\"completed\":1,\"current_model\":\"Model D\",\"status\":\"completed\",\"errors\":[],\"last_error\":null,\"start_time\":"
        )),
        "{body_text}"
    );
    assert!(
        body_text.ends_with(
            ",\"end_time\":null,\"processed_models\":[\"HASH\"],\"refreshed_models\":[],\"failed_models\":[],\"reprocessed_models\":[]},\"success\":true}\n"
                .replace("HASH", &hash_d)
                .as_str()
        ) || body_text.contains(&format!(
            "\"processed_models\":[\"{hash_d}\"],\"refreshed_models\":[],\"failed_models\":[],\"reprocessed_models\":[]}},\"success\":true}}\n"
        )),
        "{body_text}"
    );

    // 状态：已完成，is_downloading:false
    let (status, _, body) = send_json(&app, Method::GET, "/xyz/example-images/status", None).await;
    assert_eq!(status, StatusCode::OK);
    let body_text = text(&body);
    assert!(
        body_text.starts_with(
            "{\"is_downloading\":false,\"is_migrating\":false,\"status\":{\"total\":1,\"completed\":1,\"current_model\":\"Model D\",\"status\":\"completed\","
        ),
        "{body_text}"
    );

    // force:false 且本地已有 image_0.png → skipped:1，不发起网络下载
    fs::create_dir_all(examples.join(&hash_e)).unwrap();
    fs::write(examples.join(&hash_e).join("image_0.png"), b"existing").unwrap();
    let payload = json!({
        "force": false,
        "items": [{"sha256": hash_e, "file_path": "loras/e.safetensors", "model_name": "Model E"}]
    });
    let (status, _, body) = send_json(
        &app,
        Method::POST,
        "/xyz/example-images/force-download",
        Some(&payload.to_string()),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", text(&body));
    let body_text = text(&body);
    assert!(
        body_text.contains(&format!(
            "\"result\":{{\"{hash_e}\":{{\"hash\":\"{hash_e}\",\"ok\":true,\"files\":[{{\"name\":\"image_0.png\",\"path\":\"/xyz/example-images/file/{hash_e}/image_0.png?v="
        )),
        "{body_text}"
    );
    assert!(
        body_text.contains("\"downloaded\":0,\"skipped\":1,\"errors\":null,\"no_media\":false"),
        "{body_text}"
    );

    // 空列表 → result 为 {}
    *mock.list_items.lock().unwrap() = Vec::new();
    let (status, _, body) = send_json(
        &app,
        Method::POST,
        "/xyz/example-images/force-download",
        Some("{}"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", text(&body));
    let body_text = text(&body);
    assert!(
        body_text.starts_with(
            "{\"message\":\"Example images downloaded\",\"result\":{},\"status\":{\"total\":0,\"completed\":0,"
        ),
        "{body_text}"
    );

    let _ = fs::remove_dir_all(&root);
}

// ---- 下载队列：409 冲突、pause/resume/stop ----

#[tokio::test]
async fn example_download_conflict_pause_resume_stop() {
    let root = tmp_root("queue");
    let examples = root.join("examples");
    fs::create_dir_all(&examples).unwrap();
    let hashes: Vec<String> = ['1', '2', '3'].iter().map(|c| hash_of(*c)).collect();

    let mock = MockState::default();
    *mock.settings.lock().unwrap() =
        json!({"settings": {"example_images_path": examples.display().to_string()}});
    *mock.metadata_delay_ms.lock().unwrap() = 400;
    let comfy_url = start_mock(mock.clone()).await;
    let app = router(&root, &comfy_url);

    let items: Vec<Value> = hashes
        .iter()
        .enumerate()
        .map(|(i, h)| json!({"sha256": h, "file_path": format!("loras/m{i}.safetensors"), "model_name": format!("M{i}")}))
        .collect();
    let payload = json!({"items": items}).to_string();

    let (status, _, body) = send_json(
        &app,
        Method::POST,
        "/xyz/example-images/download",
        Some(&payload),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", text(&body));
    let body_text = text(&body);
    assert!(
        body_text.starts_with(
            "{\"message\":\"Example image download started\",\"status\":{\"total\":3,\"completed\":0,\"current_model\":\"\",\"status\":\"running\","
        ),
        "{body_text}"
    );
    assert!(body_text.ends_with(",\"success\":true}\n"), "{body_text}");

    // 运行中再次 download → 409
    let (status, _, body) = send_json(
        &app,
        Method::POST,
        "/xyz/example-images/download",
        Some(&payload),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let body_text = text(&body);
    assert!(
        body_text.starts_with(
            "{\"error\":\"Example image download is already running\",\"status\":{\"total\":3,"
        ),
        "{body_text}"
    );
    assert!(body_text.ends_with(",\"success\":false}\n"), "{body_text}");

    // pause → status paused
    let (status, _, body) =
        send_json(&app, Method::POST, "/xyz/example-images/pause", Some("{}")).await;
    assert_eq!(status, StatusCode::OK);
    let body_text = text(&body);
    assert!(
        body_text.starts_with("{\"status\":{\"total\":3,")
            && body_text.contains("\"status\":\"paused\""),
        "{body_text}"
    );
    assert!(body_text.ends_with(",\"success\":true}\n"), "{body_text}");

    // 暂停后任务停在 paused（可能在第一项开始前就暂停，completed 为 0 或 1）
    tokio::time::sleep(Duration::from_millis(700)).await;
    let (_, _, body) = send_json(&app, Method::GET, "/xyz/example-images/status", None).await;
    let body_text = text(&body);
    assert!(
        body_text.starts_with("{\"is_downloading\":true,"),
        "{body_text}"
    );
    assert!(
        body_text.contains("\"completed\":0,") || body_text.contains("\"completed\":1,"),
        "{body_text}"
    );
    assert!(body_text.contains("\"status\":\"paused\""), "{body_text}");

    // resume → running
    let (status, _, body) =
        send_json(&app, Method::POST, "/xyz/example-images/resume", Some("{}")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(text(&body).contains("\"status\":\"running\""));

    // stop → stopping，随后任务结束为 stopped
    let (status, _, body) =
        send_json(&app, Method::POST, "/xyz/example-images/stop", Some("{}")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(text(&body).contains("\"status\":\"stopping\""));

    let mut stopped = false;
    for _ in 0..40 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (_, _, body) = send_json(&app, Method::GET, "/xyz/example-images/status", None).await;
        let body_text = text(&body);
        if body_text.starts_with("{\"is_downloading\":false,")
            && body_text.contains("\"status\":\"stopped\"")
        {
            assert!(
                body_text.contains("\"last_error\":\"Example image download stopped\""),
                "{body_text}"
            );
            stopped = true;
            break;
        }
    }
    assert!(stopped, "任务应在 stop 后结束为 stopped");

    let _ = fs::remove_dir_all(&root);
}

// ---- 错误路径：上游 500 / 无配置 / 非法 JSON / 413 / DNS 复查 ----

#[tokio::test]
async fn example_error_paths() {
    let root = tmp_root("errors");
    let examples = root.join("examples");
    fs::create_dir_all(&examples).unwrap();

    let mock = MockState::default();
    *mock.settings.lock().unwrap() =
        json!({"settings": {"example_images_path": examples.display().to_string()}});
    *mock.list_status.lock().unwrap() = 500;
    let comfy_url = start_mock(mock.clone()).await;
    let app = router(&root, &comfy_url);

    // 上游 500 → 500 + endpoint 文案
    let (status, _, body) =
        send_json(&app, Method::POST, "/xyz/example-images/check", Some("{}")).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        text(&body),
        "{\"error\":\"/api/lm/loras/list?page=1&page_size=100&sort_by=name 500: upstream boom\",\"success\":false}\n"
    );

    // 非法 JSON → 500（Go SendError 兜底）
    let (status, _, body) = send_json(
        &app,
        Method::POST,
        "/xyz/example-images/check",
        Some("{bad"),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(text(&body).contains("\"success\":false"));

    // 超过 2MB → 413
    let big = format!("{{\"x\":\"{}\"}}", "a".repeat(2 * 1024 * 1024 + 16));
    let (status, _, body) =
        send_json(&app, Method::POST, "/xyz/example-images/check", Some(&big)).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        text(&body),
        "{\"error\":\"Request body exceeds limit of 2048KB\",\"success\":false}\n"
    );

    // 无 example_images_path 且无缓存 → 500
    *mock.list_status.lock().unwrap() = 200;
    *mock.list_items.lock().unwrap() =
        vec![json!({"sha256": hash_of('f'), "file_path": "loras/f.safetensors"})];
    *mock.settings.lock().unwrap() = json!({"settings": {}});
    let (status, _, body) =
        send_json(&app, Method::POST, "/xyz/example-images/check", Some("{}")).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        text(&body),
        "{\"error\":\"No example_images_path configured in LoRA Manager settings\",\"success\":false}\n"
    );

    // open-folder 参数校验
    let (status, _, body) = send_json(
        &app,
        Method::POST,
        "/xyz/example-images/open-folder",
        Some("{}"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        text(&body),
        "{\"error\":\"Missing model_hash parameter\",\"success\":false}\n"
    );
    let (status, _, _) = send_json(
        &app,
        Method::POST,
        "/xyz/example-images/open-folder",
        Some(r#"{"model_hash":"../.."}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 未知端点 / 方法不匹配 → 404
    let (status, _, body) = send_json(&app, Method::GET, "/xyz/example", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        text(&body),
        "{\"error\":\"Unknown xyz example images endpoint\",\"success\":false}\n"
    );
    let (status, _, _) =
        send_json(&app, Method::POST, "/xyz/example-images/status", Some("{}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Go 只注册精确路径 /xyz/example-image-files（无尾斜杠）→ 落到静态兜底 404
    let (status, _, body) = send_json(&app, Method::GET, "/xyz/example-image-files/", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(text(&body), "404 page not found\n");

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn example_download_dns_recheck_failure() {
    let root = tmp_root("dns");
    let examples = root.join("examples");
    fs::create_dir_all(&examples).unwrap();
    let hash = hash_of('9');

    let mock = MockState::default();
    *mock.settings.lock().unwrap() =
        json!({"settings": {"example_images_path": examples.display().to_string()}});
    {
        let mut metadata = mock.metadata.lock().unwrap();
        metadata.insert(
            "loras/x.safetensors".to_owned(),
            json!({"images": [{"url": "https://nonexistent.invalid/x.png"}]}),
        );
    }
    let comfy_url = start_mock(mock.clone()).await;
    let app = router(&root, &comfy_url);

    let payload = json!({
        "items": [{"sha256": hash, "file_path": "loras/x.safetensors", "model_name": "Model X"}]
    });
    let (status, _, body) = send_json(
        &app,
        Method::POST,
        "/xyz/example-images/force-download",
        Some(&payload.to_string()),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{}", text(&body));
    let body_text = text(&body);
    // 下载失败 + 缺失文件两条错误；last_error 取最后一条（对齐 Go）
    assert!(
        body_text.starts_with(
            "{\"error\":\"Model X: 1 media file(s) were not written locally\",\"message\":\"Model X: 1 media file(s) were not written locally\","
        ),
        "{body_text}"
    );
    assert!(
        body_text.contains(&format!(
            "\"result\":{{\"{hash}\":{{\"hash\":\"{hash}\",\"ok\":false,\"files\":null,\"downloaded\":0,\"skipped\":0,\"errors\":[\"Model X: "
        )),
        "{body_text}"
    );
    assert!(
        body_text.contains("\"Model X: 1 media file(s) were not written locally\"],\"no_media\":false}},\"status\":{\"total\":1,\"completed\":1,\"current_model\":\"Model X\",\"status\":\"error\""),
        "{body_text}"
    );
    assert!(body_text.ends_with(",\"success\":false}\n"), "{body_text}");

    let _ = fs::remove_dir_all(&root);
}

// ---- LoRA 元数据提取 ----

#[tokio::test]
async fn lora_extract_metadata_route() {
    let root = tmp_root("lora");
    let app = router(&root, "http://127.0.0.1:1");

    let header = br#"{"__metadata__":{"ss_network_name":"test-lora"},"weight":{}}"#;
    let mut buf = Vec::new();
    buf.extend_from_slice(&(header.len() as u64).to_le_bytes());
    buf.extend_from_slice(header);
    let model = root.join("model.safetensors");
    fs::write(&model, &buf).unwrap();
    let model_str = model.display().to_string();

    let payload = json!({"file_path": model_str}).to_string();
    let (status, _, body) = send_json(
        &app,
        Method::POST,
        "/xyz/lora/extract-metadata",
        Some(&payload),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", text(&body));
    assert_eq!(
        text(&body),
        "{\"metadata\":{\"ss_network_name\":\"test-lora\"},\"success\":true}\n"
    );

    // 缺 file_path → 400
    let (status, _, body) =
        send_json(&app, Method::POST, "/xyz/lora/extract-metadata", Some("{}")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        text(&body),
        "{\"error\":\"Missing file_path\",\"success\":false}\n"
    );

    // 非 .safetensors → 403
    let (status, _, body) = send_json(
        &app,
        Method::POST,
        "/xyz/lora/extract-metadata",
        Some(r#"{"file_path":"C:\\anything\\secrets.txt"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        text(&body),
        "{\"error\":\"file_path is not an allowed .safetensors path\",\"success\":false}\n"
    );

    // 不存在的 .safetensors → 500 + Go 风格 open 文案
    let missing = root.join("missing.safetensors").display().to_string();
    let payload = json!({"file_path": missing}).to_string();
    let (status, _, body) = send_json(
        &app,
        Method::POST,
        "/xyz/lora/extract-metadata",
        Some(&payload),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let body_text = text(&body);
    assert!(
        body_text.starts_with("{\"error\":\"Failed to extract metadata: open "),
        "{body_text}"
    );
    assert!(
        body_text.contains("The system cannot find the file specified."),
        "{body_text}"
    );

    // 非法 JSON → 500
    let (status, _, _) = send_json(
        &app,
        Method::POST,
        "/xyz/lora/extract-metadata",
        Some("{bad"),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);

    // 空文件 → read header size: EOF
    let empty = root.join("empty.safetensors");
    fs::write(&empty, b"").unwrap();
    let payload = json!({"file_path": empty.display().to_string()}).to_string();
    let (status, _, body) = send_json(
        &app,
        Method::POST,
        "/xyz/lora/extract-metadata",
        Some(&payload),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        text(&body),
        "{\"error\":\"Failed to extract metadata: read header size: EOF\",\"success\":false}\n"
    );

    // 截断文件 → read header size: unexpected EOF
    let short = root.join("short.safetensors");
    fs::write(&short, [1u8, 2, 3]).unwrap();
    let payload = json!({"file_path": short.display().to_string()}).to_string();
    let (status, _, body) = send_json(
        &app,
        Method::POST,
        "/xyz/lora/extract-metadata",
        Some(&payload),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(
        text(&body),
        "{\"error\":\"Failed to extract metadata: read header size: unexpected EOF\",\"success\":false}\n"
    );

    let _ = fs::remove_dir_all(&root);
}
