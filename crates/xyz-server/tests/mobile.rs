//! S1.6 手机联动契约测试（移植 Go `internal/mobile/mobile_test.go` 的用例语义，
//! 并覆盖 `/api/mobile/*` 与 `/api/mobile/gen/*` 的 SSE、任务队列、ComfyUI 上游交互与错误路径）。
//! 所有临时目录都在项目内 `target/test-tmp/`（不写 C 盘 / 用户目录）。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Multipart, Path as AxumPath, Query, Request as AxumRequest, State};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::response::{IntoResponse, Response as AxumResponse};
use axum::routing::{any, get, post};
use axum::{Json, Router as AxumRouter};
use futures_util::StreamExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use xyz_server::{build_router, AppConfig};

fn tmp_root(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("test-tmp")
        .join(format!("mobile-it-{name}-{}", std::process::id()));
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
        lan_ip: Some(Arc::new(|| "192.168.1.50".to_owned())),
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

fn json_body(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).unwrap_or_else(|e| panic!("响应不是 JSON: {e}: {}", text(bytes)))
}

// ---- mock ComfyUI 上游 ----

#[derive(Clone, Debug)]
struct UploadRecord {
    fields: Vec<(String, Option<String>, Option<String>, usize)>,
    image_name: String,
}

#[derive(Clone)]
struct MockState {
    uploads: Arc<Mutex<Vec<UploadRecord>>>,
    prompts: Arc<Mutex<Vec<Value>>>,
    views: Arc<Mutex<Vec<String>>>,
    history_mode: Arc<Mutex<String>>,
    prompt_counter: Arc<Mutex<u32>>,
    system_stats_status: Arc<Mutex<u16>>,
    upload_status: Arc<Mutex<u16>>,
    prompt_status: Arc<Mutex<u16>>,
    prompt_no_id: Arc<Mutex<bool>>,
    object_info_status: Arc<Mutex<u16>>,
    object_info_choices: Arc<Mutex<Vec<String>>>,
    view_status: Arc<Mutex<u16>>,
}

impl Default for MockState {
    fn default() -> Self {
        Self {
            uploads: Arc::new(Mutex::new(Vec::new())),
            prompts: Arc::new(Mutex::new(Vec::new())),
            views: Arc::new(Mutex::new(Vec::new())),
            history_mode: Arc::new(Mutex::new("sync".to_owned())),
            prompt_counter: Arc::new(Mutex::new(0)),
            system_stats_status: Arc::new(Mutex::new(200)),
            upload_status: Arc::new(Mutex::new(200)),
            prompt_status: Arc::new(Mutex::new(200)),
            prompt_no_id: Arc::new(Mutex::new(false)),
            object_info_status: Arc::new(Mutex::new(200)),
            object_info_choices: Arc::new(Mutex::new(vec![
                "modelA.safetensors".to_owned(),
                "modelB.safetensors".to_owned(),
            ])),
            view_status: Arc::new(Mutex::new(200)),
        }
    }
}

async fn mock_system_stats(State(state): State<MockState>) -> AxumResponse {
    let status = *state.system_stats_status.lock().unwrap();
    if status != 200 {
        return (StatusCode::from_u16(status).unwrap(), "boom").into_response();
    }
    Json(json!({"system": {"os": "nt"}})).into_response()
}

async fn mock_upload(State(state): State<MockState>, mut multipart: Multipart) -> AxumResponse {
    let mut fields = Vec::new();
    let mut image_name = String::new();
    while let Ok(Some(field)) = multipart.next_field().await {
        let name = field.name().unwrap_or("").to_owned();
        let filename = field.file_name().map(|s| s.to_owned());
        let content_type = field.content_type().map(|s| s.to_owned());
        let data = field.bytes().await.unwrap_or_default();
        if name == "image" {
            image_name = filename.clone().unwrap_or_default();
        }
        fields.push((name, filename, content_type, data.len()));
    }
    state
        .uploads
        .lock()
        .unwrap()
        .push(UploadRecord { fields, image_name });
    let status = *state.upload_status.lock().unwrap();
    if status != 200 {
        return (StatusCode::from_u16(status).unwrap(), "upload fail").into_response();
    }
    Json(json!({"name": "uploaded.png"})).into_response()
}

async fn mock_prompt(State(state): State<MockState>, req: AxumRequest) -> AxumResponse {
    let body = axum::body::to_bytes(req.into_body(), 1 << 20)
        .await
        .unwrap_or_default();
    let parsed: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    state.prompts.lock().unwrap().push(parsed);
    let status = *state.prompt_status.lock().unwrap();
    if status != 200 {
        return (StatusCode::from_u16(status).unwrap(), "prompt fail").into_response();
    }
    if *state.prompt_no_id.lock().unwrap() {
        return Json(json!({})).into_response();
    }
    let mut counter = state.prompt_counter.lock().unwrap();
    *counter += 1;
    Json(json!({"prompt_id": format!("p-{}", *counter)})).into_response()
}

async fn mock_history(
    State(state): State<MockState>,
    AxumPath(prompt_id): AxumPath<String>,
) -> AxumResponse {
    let mode = state.history_mode.lock().unwrap().clone();
    match mode.as_str() {
        "error" => Json(json!({
            prompt_id: {"status": {"status_str": "error"}, "outputs": {}}
        }))
        .into_response(),
        "no_text" => Json(json!({
            prompt_id: {"status": {"status_str": "success"}, "outputs": {"10": {"images": []}}}
        }))
        .into_response(),
        "no_images" => Json(json!({
            prompt_id: {"status": {"status_str": "success"}, "outputs": {"7": {"images": [
                {"filename": "preview.png", "subfolder": "", "type": "temp"}
            ]}}}
        }))
        .into_response(),
        "gen" => Json(json!({
            prompt_id: {"status": {"status_str": "success"}, "outputs": {"7": {"images": [
                {"filename": "gen_00001_.png", "subfolder": "MobileGen", "type": "output"},
                {"filename": "preview.png", "subfolder": "", "type": "temp"}
            ]}}}
        }))
        .into_response(),
        _ => Json(json!({
            prompt_id: {"status": {"status_str": "success"}, "outputs": {
                "10": {"tags": "1girl, solo"},
                "11": {"text": ["1girl, solo", "masterpiece"]}
            }}
        }))
        .into_response(),
    }
}

async fn mock_object_info(State(state): State<MockState>) -> AxumResponse {
    let status = *state.object_info_status.lock().unwrap();
    if status != 200 {
        return (StatusCode::from_u16(status).unwrap(), "object_info fail").into_response();
    }
    let choices = state.object_info_choices.lock().unwrap().clone();
    Json(json!({
        "CheckpointLoaderSimple": {
            "input": {"required": {"ckpt_name": [choices]}}
        }
    }))
    .into_response()
}

async fn mock_view(
    State(state): State<MockState>,
    Query(query): Query<HashMap<String, String>>,
) -> AxumResponse {
    let filename = query.get("filename").cloned().unwrap_or_default();
    let subfolder = query.get("subfolder").cloned().unwrap_or_default();
    let kind = query.get("type").cloned().unwrap_or_default();
    state.views.lock().unwrap().push(format!(
        "filename={filename}&subfolder={subfolder}&type={kind}"
    ));
    let status = *state.view_status.lock().unwrap();
    if status != 200 {
        return (StatusCode::from_u16(status).unwrap(), "view fail").into_response();
    }
    (
        StatusCode::OK,
        [("content-type", "image/png")],
        b"\x89PNG\r\n\x1a\n".to_vec(),
    )
        .into_response()
}

async fn start_mock(state: MockState) -> String {
    let app = AxumRouter::new()
        .route("/api/system_stats", get(mock_system_stats))
        .route("/api/upload/image", post(mock_upload))
        .route("/api/prompt", post(mock_prompt))
        .route("/api/history/{prompt_id}", get(mock_history))
        .route(
            "/api/object_info/CheckpointLoaderSimple",
            get(mock_object_info),
        )
        .route("/api/view", get(mock_view))
        .route("/{*rest}", any(|| async { StatusCode::NOT_FOUND }))
        .with_state(state);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("http://{addr}")
}

type MultipartSpec<'a> = (&'a str, Option<(&'a str, &'a str)>, &'a [u8]);

fn multipart_body(boundary: &str, parts: &[MultipartSpec<'_>]) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, file, data) in parts {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        match file {
            Some((filename, content_type)) => {
                body.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
                    )
                    .as_bytes(),
                );
            }
            None => {
                body.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
                );
            }
        }
        body.extend_from_slice(data);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

async fn wait_task_done(app: &axum::Router, uri: &str) -> Value {
    for _ in 0..80 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (status, _, body) = send_json(app, Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::OK, "{}", text(&body));
        let value = json_body(&body);
        let task_status = value["task"]["status"].as_str().unwrap_or("");
        if task_status == "done" || task_status == "error" {
            return value;
        }
    }
    panic!("任务未在超时内结束: {uri}");
}

// ---- 测试 ----

#[tokio::test]
async fn mobile_info_and_unknown_endpoints() {
    let root = tmp_root("info");
    let app = router(&root, "http://127.0.0.1:1");

    let (status, _, body) = send_raw(
        &app,
        Method::GET,
        "/api/mobile/info",
        &[("host", "127.0.0.1:5199")],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        text(&body),
        "{\"data\":{\"lanIp\":\"192.168.1.50\",\"mobileUrl\":\"http://192.168.1.50:5199/#/mobile-tag\"},\"success\":true}\n"
    );

    let (_, _, body) = send_raw(
        &app,
        Method::GET,
        "/api/mobile/info",
        &[("host", "192.168.1.77:9123")],
        Vec::new(),
    )
    .await;
    assert_eq!(
        json_body(&body)["data"]["mobileUrl"],
        "http://192.168.1.77:9123/#/mobile-tag"
    );

    let (_, _, body) = send_raw(
        &app,
        Method::GET,
        "/api/mobile/info",
        &[("host", "example.com:80")],
        Vec::new(),
    )
    .await;
    assert_eq!(
        json_body(&body)["data"]["mobileUrl"],
        "http://example.com/#/mobile-tag"
    );

    let (status, _, body) = send_json(&app, Method::GET, "/api/mobile/unknown", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        text(&body),
        "{\"error\":\"Unknown mobile endpoint\",\"success\":false}\n"
    );

    let (status, _, body) = send_json(&app, Method::GET, "/api/mobile/tasks", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(text(&body), "{\"success\":true,\"tasks\":[]}\n");

    let (status, _, body) = send_json(&app, Method::DELETE, "/api/mobile/tasks", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(text(&body), "{\"success\":true}\n");

    let (status, _, body) = send_json(&app, Method::POST, "/api/mobile/tasks", Some("{}")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        text(&body),
        "{\"error\":\"请求必须为 multipart/form-data\",\"success\":false}\n"
    );

    let (status, _, body) = send_json(&app, Method::GET, "/api/mobile/gen", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(text(&body), "{\"success\":true,\"tasks\":[]}\n");

    let (status, _, body) = send_json(&app, Method::PUT, "/api/mobile/gen", Some("{}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        text(&body),
        "{\"error\":\"Unknown mobile gen endpoint\",\"success\":false}\n"
    );

    let (status, _, body) = send_json(&app, Method::POST, "/api/mobile/gen", Some("{}")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        text(&body),
        "{\"error\":\"提示词不能为空\",\"success\":false}\n"
    );

    let (status, _, body) = send_json(&app, Method::POST, "/api/mobile/gen", Some("{bad")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        text(&body),
        "{\"error\":\"请求体必须是合法 JSON\",\"success\":false}\n"
    );

    let big = format!("{{\"prompt\":\"{}\"}}", "a".repeat(1024 * 1024 + 16));
    let (status, _, body) = send_json(&app, Method::POST, "/api/mobile/gen", Some(&big)).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        text(&body),
        "{\"error\":\"请求体过大\",\"success\":false}\n"
    );

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn mobile_sync_task_flow() {
    let root = tmp_root("sync");
    let mock = MockState::default();
    let comfy_url = start_mock(mock.clone()).await;
    let app = router(&root, &comfy_url);

    let boundary = "----webkitformboundaryABC123";
    let body = multipart_body(
        boundary,
        &[
            ("params", None, br#"{"model":"m2","threshold":0.5}"#),
            (
                "image",
                Some(("photo%20one.png", "image/png")),
                &[0x89, 0x50, 0x4E, 0x47, 0x00, 0x01],
            ),
        ],
    );
    let content_type = format!("multipart/form-data; boundary={boundary}");
    let (status, _, resp) = send_raw(
        &app,
        Method::POST,
        "/api/mobile/tasks",
        &[("content-type", &content_type)],
        body,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{}", text(&resp));
    let created = json_body(&resp);
    assert_eq!(created["success"], true);
    let id = created["id"].as_str().unwrap().to_owned();
    assert_eq!(id.len(), 36, "uuid v4: {id}");

    let detail = wait_task_done(&app, &format!("/api/mobile/tasks/{id}")).await;
    let task = &detail["task"];
    assert_eq!(task["id"], id);
    assert_eq!(task["imageName"], "photo one.png");
    assert_eq!(task["mime"], "image/png");
    assert_eq!(task["size"], 6);
    assert_eq!(task["status"], "done");
    assert_eq!(task["tags"], "1girl, solo\nmasterpiece");
    assert_eq!(task["promptId"], "p-1");
    assert_eq!(task["params"]["model"], "m2");
    assert_eq!(task["params"]["threshold"], 0.5);
    assert_eq!(task["params"]["characterThreshold"], 0.85);
    assert_eq!(task["params"]["replaceUnderscore"], true);
    assert_eq!(task["params"]["trailingComma"], true);
    assert_eq!(task["params"]["excludeTags"], "");
    assert_eq!(task["params"]["device"], "GPU");
    assert!(task["createdAt"].as_str().unwrap().ends_with('Z'));
    assert!(task["startedAt"].as_str().unwrap().ends_with('Z'));
    assert!(task["finishedAt"].as_str().unwrap().ends_with('Z'));
    assert!(task.get("error").is_none(), "成功任务不应有 error 字段");

    // 原始 JSON 字段顺序（Go 结构体顺序）
    let (_, _, raw) = send_json(&app, Method::GET, &format!("/api/mobile/tasks/{id}"), None).await;
    let raw_text = text(&raw);
    assert!(
        raw_text.starts_with(&format!(
            "{{\"success\":true,\"task\":{{\"id\":\"{id}\",\"imageName\":\"photo one.png\",\"mime\":\"image/png\",\"size\":6,\"status\":\"done\",\"params\":{{\"characterThreshold\":0.85,\"device\":\"GPU\",\"excludeTags\":\"\",\"model\":\"m2\",\"replaceUnderscore\":true,\"threshold\":0.5,\"trailingComma\":true}},\"tags\":\"1girl, solo\\nmasterpiece\",\"promptId\":\"p-1\",\"createdAt\":\""
        )),
        "{raw_text}"
    );

    // 图片字节
    let (status, headers, image) = send_raw(
        &app,
        Method::GET,
        &format!("/api/mobile/tasks/{id}/image"),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get("content-type").unwrap(), "image/png");
    assert_eq!(headers.get("content-length").unwrap(), "6");
    assert_eq!(headers.get("cache-control").unwrap(), "no-store");
    assert_eq!(image, vec![0x89, 0x50, 0x4E, 0x47, 0x00, 0x01]);

    // 上游收到的上传与工作流
    {
        let uploads = mock.uploads.lock().unwrap();
        assert_eq!(uploads.len(), 1);
        assert_eq!(uploads[0].image_name, "photo one.png");
        let names: Vec<&str> = uploads[0].fields.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(names, vec!["image", "type", "overwrite"]);
        assert_eq!(uploads[0].fields[0].3, 6);
        assert_eq!(uploads[0].fields[1].3, 5);
        assert_eq!(uploads[0].fields[2].3, 4);
    }
    {
        let prompts = mock.prompts.lock().unwrap();
        assert_eq!(prompts.len(), 1);
        let workflow = &prompts[0]["prompt"];
        assert_eq!(workflow["1"]["class_type"], "LoadImage");
        assert_eq!(workflow["1"]["inputs"]["image"], "uploaded.png");
        assert_eq!(workflow["2"]["class_type"], "WD14Tagger|pysssss");
        assert_eq!(workflow["2"]["inputs"]["model"], "m2");
        assert_eq!(workflow["2"]["inputs"]["threshold"], 0.5);
        assert_eq!(workflow["2"]["inputs"]["image"], json!(["1", 0]));
        assert_eq!(workflow["2"]["inputs"]["device"], "GPU");
        assert_eq!(workflow["3"]["class_type"], "PreviewImage");
        assert_eq!(workflow["4"]["class_type"], "> Save Text");
        assert!(prompts[0]["client_id"].as_str().is_some());
    }

    // 列表倒序（最新在前）
    let (_, _, list) = send_json(&app, Method::GET, "/api/mobile/tasks", None).await;
    let list_value = json_body(&list);
    assert_eq!(list_value["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(list_value["tasks"][0]["id"], id);

    // 删除
    let (status, _, body) = send_json(
        &app,
        Method::DELETE,
        &format!("/api/mobile/tasks/{id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(text(&body), "{\"success\":true}\n");
    let (status, _, body) =
        send_json(&app, Method::GET, &format!("/api/mobile/tasks/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        text(&body),
        "{\"error\":\"任务不存在\",\"success\":false}\n"
    );

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn mobile_sync_validation_and_errors() {
    let root = tmp_root("sync-err");
    let mock = MockState::default();
    let comfy_url = start_mock(mock.clone()).await;
    let app = router(&root, &comfy_url);
    let boundary = "bnd";
    let content_type = format!("multipart/form-data; boundary={boundary}");

    // 缺图片字段
    let body = multipart_body(boundary, &[("params", None, b"{}")]);
    let (status, _, resp) = send_raw(
        &app,
        Method::POST,
        "/api/mobile/tasks",
        &[("content-type", &content_type)],
        body,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        text(&resp),
        "{\"error\":\"缺少图片字段（image）\",\"success\":false}\n"
    );

    // 空图片
    let body = multipart_body(boundary, &[("image", Some(("a.png", "image/png")), b"")]);
    let (status, _, resp) = send_raw(
        &app,
        Method::POST,
        "/api/mobile/tasks",
        &[("content-type", &content_type)],
        body,
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        text(&resp),
        "{\"error\":\"图片大小需在 1B ~ 20MB 之间\",\"success\":false}\n"
    );

    // params 非法 JSON
    let body = multipart_body(
        boundary,
        &[
            ("params", None, b"{bad"),
            ("image", Some(("a.png", "image/png")), b"x"),
        ],
    );
    let (status, _, resp) = send_raw(
        &app,
        Method::POST,
        "/api/mobile/tasks",
        &[("content-type", &content_type)],
        body,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        text(&resp),
        "{\"error\":\"params 字段必须是合法 JSON\",\"success\":false}\n"
    );

    // 上游 system_stats 500 → 任务 error
    *mock.system_stats_status.lock().unwrap() = 500;
    let body = multipart_body(boundary, &[("image", Some(("a.png", "image/png")), b"x")]);
    let (status, _, resp) = send_raw(
        &app,
        Method::POST,
        "/api/mobile/tasks",
        &[("content-type", &content_type)],
        body,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let id = json_body(&resp)["id"].as_str().unwrap().to_owned();
    let detail = wait_task_done(&app, &format!("/api/mobile/tasks/{id}")).await;
    assert_eq!(detail["task"]["status"], "error");
    assert_eq!(
        detail["task"]["error"],
        "ComfyUI 请求失败（/api/system_stats 不可达）"
    );
    *mock.system_stats_status.lock().unwrap() = 200;

    // 上传 500
    *mock.upload_status.lock().unwrap() = 500;
    let body = multipart_body(boundary, &[("image", Some(("a.png", "image/png")), b"x")]);
    let (_, _, resp) = send_raw(
        &app,
        Method::POST,
        "/api/mobile/tasks",
        &[("content-type", &content_type)],
        body,
    )
    .await;
    let id = json_body(&resp)["id"].as_str().unwrap().to_owned();
    let detail = wait_task_done(&app, &format!("/api/mobile/tasks/{id}")).await;
    assert_eq!(detail["task"]["error"], "上传图片到 ComfyUI 失败（500）");
    *mock.upload_status.lock().unwrap() = 200;

    // prompt 未返回 prompt_id
    *mock.prompt_no_id.lock().unwrap() = true;
    let body = multipart_body(boundary, &[("image", Some(("a.png", "image/png")), b"x")]);
    let (_, _, resp) = send_raw(
        &app,
        Method::POST,
        "/api/mobile/tasks",
        &[("content-type", &content_type)],
        body,
    )
    .await;
    let id = json_body(&resp)["id"].as_str().unwrap().to_owned();
    let detail = wait_task_done(&app, &format!("/api/mobile/tasks/{id}")).await;
    assert_eq!(detail["task"]["error"], "ComfyUI 未返回 prompt_id");
    *mock.prompt_no_id.lock().unwrap() = false;

    // history status_str error
    *mock.history_mode.lock().unwrap() = "error".to_owned();
    let body = multipart_body(boundary, &[("image", Some(("a.png", "image/png")), b"x")]);
    let (_, _, resp) = send_raw(
        &app,
        Method::POST,
        "/api/mobile/tasks",
        &[("content-type", &content_type)],
        body,
    )
    .await;
    let id = json_body(&resp)["id"].as_str().unwrap().to_owned();
    let detail = wait_task_done(&app, &format!("/api/mobile/tasks/{id}")).await;
    assert_eq!(detail["task"]["error"], "ComfyUI 执行失败");

    // history 无文本
    *mock.history_mode.lock().unwrap() = "no_text".to_owned();
    let body = multipart_body(boundary, &[("image", Some(("a.png", "image/png")), b"x")]);
    let (_, _, resp) = send_raw(
        &app,
        Method::POST,
        "/api/mobile/tasks",
        &[("content-type", &content_type)],
        body,
    )
    .await;
    let id = json_body(&resp)["id"].as_str().unwrap().to_owned();
    let detail = wait_task_done(&app, &format!("/api/mobile/tasks/{id}")).await;
    assert_eq!(detail["task"]["error"], "识别完成但未解析到 tags");

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn mobile_gen_task_flow() {
    let root = tmp_root("gen");
    let mock = MockState::default();
    *mock.history_mode.lock().unwrap() = "gen".to_owned();
    let comfy_url = start_mock(mock.clone()).await;
    let app = router(&root, &comfy_url);

    let payload = json!({
        "prompt": " 1girl ",
        "negativePrompt": "bad",
        "checkpoint": "modelb",
        "width": 9999,
        "height": 100,
        "steps": 5000,
        "cfg": -5,
        "seed": 123456789
    });
    let (status, _, resp) = send_json(
        &app,
        Method::POST,
        "/api/mobile/gen",
        Some(&payload.to_string()),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{}", text(&resp));
    let created = json_body(&resp);
    let id = created["id"].as_str().unwrap().to_owned();
    assert_eq!(created["success"], true);

    let detail = wait_task_done(&app, &format!("/api/mobile/gen/{id}")).await;
    let task = &detail["task"];
    assert_eq!(task["id"], id);
    assert_eq!(task["status"], "done");
    assert_eq!(task["params"]["prompt"], "1girl");
    assert_eq!(task["params"]["negativePrompt"], "bad");
    assert_eq!(task["params"]["checkpoint"], "modelb");
    assert_eq!(task["params"]["width"], 2048);
    assert_eq!(task["params"]["height"], 256);
    assert_eq!(task["params"]["steps"], 100);
    assert_eq!(task["params"]["cfg"], 0);
    assert_eq!(task["params"]["seed"], 123456789);
    assert_eq!(task["promptId"], "p-1");
    assert_eq!(
        task["images"],
        json!([{"filename": "gen_00001_.png", "subfolder": "MobileGen", "type": "output"}])
    );
    assert!(task.get("error").is_none());

    // 原始 JSON 字段顺序与 Go 风格数字（整数不带 .0）
    let (_, _, raw) = send_json(&app, Method::GET, &format!("/api/mobile/gen/{id}"), None).await;
    let raw_text = text(&raw);
    assert!(
        raw_text.starts_with(&format!(
            "{{\"success\":true,\"task\":{{\"id\":\"{id}\",\"status\":\"done\",\"params\":{{\"prompt\":\"1girl\",\"negativePrompt\":\"bad\",\"checkpoint\":\"modelb\",\"width\":2048,\"height\":256,\"steps\":100,\"cfg\":0,\"seed\":123456789}},\"promptId\":\"p-1\",\"images\":[{{\"filename\":\"gen_00001_.png\",\"subfolder\":\"MobileGen\",\"type\":\"output\"}}],\"createdAt\":\""
        )),
        "{raw_text}"
    );

    // 上游 prompt 使用模糊命中的 checkpoint
    {
        let prompts = mock.prompts.lock().unwrap();
        assert_eq!(prompts.len(), 1);
        let workflow = &prompts[0]["prompt"];
        assert_eq!(workflow["1"]["class_type"], "CheckpointLoaderSimple");
        assert_eq!(workflow["1"]["inputs"]["ckpt_name"], "modelB.safetensors");
        assert_eq!(workflow["2"]["inputs"]["text"], "1girl");
        assert_eq!(workflow["3"]["inputs"]["text"], "bad");
        assert_eq!(workflow["4"]["inputs"]["width"], 2048);
        assert_eq!(workflow["4"]["inputs"]["height"], 256);
        assert_eq!(workflow["5"]["inputs"]["seed"], 123456789);
        assert_eq!(workflow["5"]["inputs"]["steps"], 100);
        assert_eq!(workflow["5"]["inputs"]["cfg"], 0);
        assert_eq!(workflow["5"]["inputs"]["sampler_name"], "euler_ancestral");
        assert_eq!(workflow["7"]["inputs"]["filename_prefix"], "MobileGen/gen");
    }

    // 成图代理
    let (status, headers, image) = send_raw(
        &app,
        Method::GET,
        &format!("/api/mobile/gen/{id}/image/0"),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get("content-type").unwrap(), "image/png");
    assert_eq!(headers.get("cache-control").unwrap(), "no-store");
    assert_eq!(image, b"\x89PNG\r\n\x1a\n");
    {
        let views = mock.views.lock().unwrap();
        assert_eq!(
            views.as_slice(),
            ["filename=gen_00001_.png&subfolder=MobileGen&type=output"]
        );
    }
    // 缺省 index → 0
    let (status, _, _) = send_raw(
        &app,
        Method::GET,
        &format!("/api/mobile/gen/{id}/image"),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // 越界 → 404
    let (status, _, body) = send_raw(
        &app,
        Method::GET,
        &format!("/api/mobile/gen/{id}/image/1"),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        text(&body),
        "{\"error\":\"成图不存在（任务可能尚未完成）\",\"success\":false}\n"
    );

    // Go 语义：segments[3] 为 id → /api/mobile/gen/tasks/<id> 返回 404 任务不存在
    let (status, _, body) = send_json(
        &app,
        Method::GET,
        &format!("/api/mobile/gen/tasks/{id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        text(&body),
        "{\"error\":\"任务不存在\",\"success\":false}\n"
    );

    // 列表
    let (_, _, list) = send_json(&app, Method::GET, "/api/mobile/gen", None).await;
    let list_value = json_body(&list);
    assert_eq!(list_value["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(list_value["tasks"][0]["id"], id);

    // 删除
    let (status, _, body) =
        send_json(&app, Method::DELETE, &format!("/api/mobile/gen/{id}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(text(&body), "{\"success\":true}\n");
    let (status, _, _) = send_json(&app, Method::GET, &format!("/api/mobile/gen/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn mobile_gen_errors() {
    let root = tmp_root("gen-err");
    let mock = MockState::default();
    *mock.history_mode.lock().unwrap() = "gen".to_owned();
    let comfy_url = start_mock(mock.clone()).await;
    let app = router(&root, &comfy_url);

    let submit = |prompt: &str| {
        let app = app.clone();
        let body = json!({"prompt": prompt}).to_string();
        async move {
            let (status, _, resp) =
                send_json(&app, Method::POST, "/api/mobile/gen", Some(&body)).await;
            assert_eq!(status, StatusCode::ACCEPTED, "{}", text(&resp));
            json_body(&resp)["id"].as_str().unwrap().to_owned()
        }
    };

    // object_info 500
    *mock.object_info_status.lock().unwrap() = 500;
    let id = submit("x").await;
    let detail = wait_task_done(&app, &format!("/api/mobile/gen/{id}")).await;
    assert_eq!(detail["task"]["status"], "error");
    assert_eq!(
        detail["task"]["error"],
        "无法连接 ComfyUI（/object_info 不可达）"
    );
    *mock.object_info_status.lock().unwrap() = 200;

    // 无可用模型
    *mock.object_info_choices.lock().unwrap() = Vec::new();
    let id = submit("x").await;
    let detail = wait_task_done(&app, &format!("/api/mobile/gen/{id}")).await;
    assert_eq!(detail["task"]["error"], "ComfyUI 未返回可用模型");
    *mock.object_info_choices.lock().unwrap() = vec![
        "modelA.safetensors".to_owned(),
        "modelB.safetensors".to_owned(),
    ];

    // prompt 未返回 prompt_id
    *mock.prompt_no_id.lock().unwrap() = true;
    let id = submit("x").await;
    let detail = wait_task_done(&app, &format!("/api/mobile/gen/{id}")).await;
    assert_eq!(detail["task"]["error"], "ComfyUI 未返回 prompt_id");
    *mock.prompt_no_id.lock().unwrap() = false;

    // history error
    *mock.history_mode.lock().unwrap() = "error".to_owned();
    let id = submit("x").await;
    let detail = wait_task_done(&app, &format!("/api/mobile/gen/{id}")).await;
    assert_eq!(detail["task"]["error"], "ComfyUI 执行失败");

    // 无 output 图片
    *mock.history_mode.lock().unwrap() = "no_images".to_owned();
    let id = submit("x").await;
    let detail = wait_task_done(&app, &format!("/api/mobile/gen/{id}")).await;
    assert_eq!(detail["task"]["error"], "生成完成但未解析到图片");

    // 成图代理上游 500
    *mock.history_mode.lock().unwrap() = "gen".to_owned();
    let id = submit("x").await;
    let detail = wait_task_done(&app, &format!("/api/mobile/gen/{id}")).await;
    assert_eq!(detail["task"]["status"], "done");
    *mock.view_status.lock().unwrap() = 500;
    let (status, _, body) = send_raw(
        &app,
        Method::GET,
        &format!("/api/mobile/gen/{id}/image/0"),
        &[],
        Vec::new(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(
        text(&body),
        "{\"error\":\"读取成图失败（500）\",\"success\":false}\n"
    );

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn mobile_sse_events_stream() {
    let root = tmp_root("sse");
    let mock = MockState::default();
    let comfy_url = start_mock(mock.clone()).await;
    let app = router(&root, &comfy_url);

    let req = Request::builder()
        .method(Method::GET)
        .uri("/api/mobile/events")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get("content-type").unwrap(),
        "text/event-stream"
    );
    assert_eq!(
        resp.headers().get("cache-control").unwrap(),
        "no-cache, no-transform"
    );
    assert_eq!(resp.headers().get("x-accel-buffering").unwrap(), "no");
    let mut stream = resp.into_body().into_data_stream();

    let first = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .expect("首帧超时")
        .expect("流结束")
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&first), "retry: 3000\n\n");

    // 创建任务 → 广播 task-updated
    let boundary = "bnd";
    let body = multipart_body(boundary, &[("image", Some(("a.png", "image/png")), b"x")]);
    let content_type = format!("multipart/form-data; boundary={boundary}");
    let (status, _, _) = send_raw(
        &app,
        Method::POST,
        "/api/mobile/tasks",
        &[("content-type", &content_type)],
        body,
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED);

    let mut collected = String::new();
    for _ in 0..10 {
        let chunk = tokio::time::timeout(Duration::from_secs(3), stream.next())
            .await
            .expect("广播超时")
            .expect("流结束")
            .unwrap();
        collected.push_str(&String::from_utf8_lossy(&chunk));
        if collected.contains("event: task-updated") {
            break;
        }
    }
    assert!(
        collected.contains("event: task-updated\ndata: {\"id\":\""),
        "{collected}"
    );
    assert!(collected.contains("\"status\":\"queued\""), "{collected}");

    let _ = fs::remove_dir_all(&root);
}
