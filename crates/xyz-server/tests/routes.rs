//! S1.2 本地数据路由契约测试（移植 Go `api_test` / `uistate_test` / `theme_test` / `window_test` /
//! `anima_image_test` / `launcher_test` 的用例语义）。
//! 所有临时目录都在项目内 `target/test-tmp/`（不写 C 盘 / 用户目录）。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tower::ServiceExt;
use xyz_core::window_appearance::{Appearance, Caps};
use xyz_server::{build_router, AppConfig, WindowChrome};

fn tmp_root(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("test-tmp")
        .join(format!("routes-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create tmp root");
    dir
}

fn router(root: &Path, in_memory: bool) -> Router {
    build_router(AppConfig {
        root: root.to_path_buf(),
        comfy_url: "http://127.0.0.1:1".to_owned(),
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

fn router_with_chrome(root: &Path, in_memory: bool, chrome: Arc<dyn WindowChrome>) -> Router {
    build_router(AppConfig {
        root: root.to_path_buf(),
        comfy_url: "http://127.0.0.1:1".to_owned(),
        in_memory,
        chrome: Some(chrome),
        recycle_bin: None,
        image_service: false,
        aliyun_url: "http://127.0.0.1:1".to_owned(),
        lan_ip: None,
        noobai_service: false,
        open_url: None,
    })
}

async fn send_raw(
    app: &Router,
    method: Method,
    uri: &str,
    content_type: Option<&str>,
    body: Vec<u8>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(ct) = content_type {
        builder = builder.header(header::CONTENT_TYPE, ct);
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

async fn send(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    send_raw(
        app,
        method,
        uri,
        body.map(|_| "application/json"),
        body.map(|b| b.as_bytes().to_vec()).unwrap_or_default(),
    )
    .await
}

fn json_body(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes)
        .unwrap_or_else(|e| panic!("响应不是 JSON: {e}: {}", String::from_utf8_lossy(bytes)))
}

// ---- notes ----

#[tokio::test]
async fn notes_get_default_post_get_back_conflict_and_backup() {
    let root = tmp_root("notes");
    let app = router(&root, false);

    let (status, _, body) = send(&app, Method::GET, "/api/notes", None).await;
    assert_eq!(status, StatusCode::OK);
    let m = json_body(&body);
    assert_eq!(m["data"]["revision"], 0);
    assert!(m["data"]["notes"].is_array());

    // POST 保存（带 baseRevision）
    let (status, _, body) = send(
        &app,
        Method::POST,
        "/api/notes",
        Some(r#"{"notes":[{"id":1}],"baseRevision":0}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    assert_eq!(json_body(&body)["revision"], 1);

    // 回读
    let (_, _, body) = send(&app, Method::GET, "/api/notes", None).await;
    let data = &json_body(&body)["data"];
    assert_eq!(data["revision"], 1);
    assert_eq!(data["notes"].as_array().unwrap().len(), 1);

    // 过期 baseRevision → 409 + 最新数据
    let (status, _, body) = send(
        &app,
        Method::POST,
        "/api/notes",
        Some(r#"{"notes":[],"baseRevision":0}"#),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let m = json_body(&body);
    assert_eq!(m["error"], "Notes were modified in another window");
    assert_eq!(m["revision"], 1);
    assert!(m["data"].is_object());

    // 不带 baseRevision → last-writer-wins
    let (status, _, _) = send(
        &app,
        Method::POST,
        "/api/notes",
        Some(r#"{"notes":[{"id":2}]}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // 非数组 notes → 400
    let (status, _, body) = send(&app, Method::POST, "/api/notes", Some(r#"{"notes":"x"}"#)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(&body)["error"], "payload.notes must be an array");

    // 未知方法 → 404
    let (status, _, body) = send(&app, Method::DELETE, "/api/notes", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json_body(&body)["error"], "Unknown notes endpoint");

    // 备份：首次 POST 时文件不存在不留档；第二次写时上一版存在 → 恰好 1 份
    let backups: Vec<String> = fs::read_dir(root.join("data").join("backups"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(backups.len(), 1, "应恰好 1 份 notes.json 留档: {backups:?}");
    assert!(backups[0].starts_with("notes.json.") && backups[0].ends_with(".bak"));

    let _ = fs::remove_dir_all(&root);
}

// ---- prompts ----

#[tokio::test]
async fn prompts_default_merge_and_revision() {
    let root = tmp_root("prompts");
    let app = router(&root, false);

    let (_, _, body) = send(&app, Method::GET, "/api/prompts", None).await;
    let data = json_body(&body)["data"].clone();
    assert_eq!(data["revision"], 0);
    assert_eq!(data["favorites"].as_array().unwrap().len(), 0);

    let (status, _, body) = send(
        &app,
        Method::POST,
        "/api/prompts",
        Some(r#"{"favorites":[1,2],"baseRevision":0}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json_body(&body)["revision"], 1);

    // 合并语义：只传 favorites，其余字段回落默认
    let (_, _, body) = send(&app, Method::GET, "/api/prompts", None).await;
    let data = json_body(&body)["data"].clone();
    assert_eq!(data["favorites"].as_array().unwrap().len(), 2);
    for field in ["recents", "customEntries", "templates"] {
        assert!(data[field].is_array(), "{field} 应回落默认数组: {data}");
    }

    // 非数组字段被忽略（不报错），revision 仍递增
    let (status, _, body) = send(
        &app,
        Method::POST,
        "/api/prompts",
        Some(r#"{"favorites":"x"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json_body(&body)["revision"], 2);
    let (_, _, body) = send(&app, Method::GET, "/api/prompts", None).await;
    assert_eq!(
        json_body(&body)["data"]["favorites"]
            .as_array()
            .unwrap()
            .len(),
        0
    );

    // 409
    let (status, _, body) = send(
        &app,
        Method::POST,
        "/api/prompts",
        Some(r#"{"baseRevision":0}"#),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        json_body(&body)["error"],
        "Prompts state was modified in another window"
    );

    let (status, _, body) = send(&app, Method::DELETE, "/api/prompts", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json_body(&body)["error"], "Unknown prompts endpoint");

    let _ = fs::remove_dir_all(&root);
}

// ---- wildcards ----

#[tokio::test]
async fn wildcards_list_and_write_dev_layout() {
    let root = tmp_root("wildcards-dev");
    fs::create_dir_all(root.join("public").join("wildcards")).unwrap();
    let app = router(&root, false);

    // 全部缺失 → missing:true, content:""
    let (_, _, body) = send(&app, Method::GET, "/xyz/wildcards", None).await;
    let m = json_body(&body);
    let files = m["files"].as_array().unwrap();
    assert_eq!(files.len(), 4);
    assert_eq!(files[0]["name"], "styles");
    assert_eq!(files[0]["missing"], true);
    assert_eq!(files[0]["content"], "");
    assert_eq!(files[0]["revision"], 0);

    // 写入
    let (status, _, body) = send(
        &app,
        Method::POST,
        "/xyz/wildcards",
        Some(r#"{"name":"styles","content":"a\nb","baseRevision":0}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    assert_eq!(json_body(&body)["revision"], 1);
    assert_eq!(
        fs::read_to_string(root.join("public").join("wildcards").join("styles.txt")).unwrap(),
        "a\nb"
    );

    // 回读
    let (_, _, body) = send(&app, Method::GET, "/xyz/wildcards", None).await;
    let m = json_body(&body);
    let first = &m["files"][0];
    assert_eq!(first["missing"], false);
    assert_eq!(first["content"], "a\nb");
    assert_eq!(first["revision"], 1);
    let second = &m["files"][1];
    assert_eq!(second["name"], "lighting");
    assert_eq!(second["revision"], 0);

    // 白名单外 → 400 + 中文文案
    let (status, _, body) = send(
        &app,
        Method::POST,
        "/xyz/wildcards",
        Some(r#"{"name":"../evil","content":"x"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(String::from_utf8_lossy(&body).contains("未知词库"));

    // 缺 content → 400
    let (status, _, body) = send(
        &app,
        Method::POST,
        "/xyz/wildcards",
        Some(r#"{"name":"styles"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(String::from_utf8_lossy(&body).contains("缺少 content 字段"));

    // 过期 baseRevision → 409（无 data 字段）
    let (status, _, body) = send(
        &app,
        Method::POST,
        "/xyz/wildcards",
        Some(r#"{"name":"styles","content":"z","baseRevision":0}"#),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let m = json_body(&body);
    assert_eq!(m["error"], "词库已在其它窗口被修改，请刷新后重试");
    assert!(m.get("data").is_none());

    // 未知方法 → 404
    let (status, _, body) = send(&app, Method::DELETE, "/xyz/wildcards", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json_body(&body)["error"], "Unknown wildcards endpoint");

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn wildcards_exe_layout_seeds_and_serves() {
    let root = tmp_root("wildcards-exe");
    assert!(!root.join("public").join("wildcards").exists());
    let app = router(&root, false);

    // 播种：内嵌 dist 的四个词库落到 data/wildcards
    for name in ["styles", "lighting", "camera", "quality"] {
        assert!(root
            .join("data")
            .join("wildcards")
            .join(format!("{name}.txt"))
            .exists());
    }
    let (_, _, body) = send(&app, Method::GET, "/xyz/wildcards", None).await;
    let m = json_body(&body);
    for entry in m["files"].as_array().unwrap() {
        assert_eq!(entry["missing"], false, "{entry}");
        assert!(!entry["content"].as_str().unwrap().is_empty());
    }

    // POST 落盘到 data/wildcards
    let (status, _, _) = send(
        &app,
        Method::POST,
        "/xyz/wildcards",
        Some(r##"{"name":"styles","content":"# edited\nwatercolor\n","baseRevision":0}"##),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        fs::read_to_string(root.join("data").join("wildcards").join("styles.txt")).unwrap(),
        "# edited\nwatercolor\n"
    );

    // /wildcards/styles.txt 回放编辑后的内容
    let (status, headers, body) = send(&app, Method::GET, "/wildcards/styles.txt", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "text/plain; charset=utf-8");
    assert_eq!(headers["cache-control"], "no-cache");
    assert_eq!(String::from_utf8_lossy(&body), "# edited\nwatercolor\n");

    // 白名单外 → 404（不泄漏 dist 里的任意文件）
    let (status, _, _) = send(&app, Method::GET, "/wildcards/../favicon.svg", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = send(&app, Method::GET, "/wildcards/unknown.txt", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn wildcards_dev_layout_keeps_source_dir() {
    let root = tmp_root("wildcards-dev-noseed");
    let src = root.join("public").join("wildcards");
    fs::create_dir_all(&src).unwrap();
    let _app = router(&root, false);
    assert!(!src.join("styles.txt").exists(), "dev 布局不应播种");
    assert!(!root.join("data").join("wildcards").exists());
    let _ = fs::remove_dir_all(&root);
}

// ---- fsBrowse ----

#[tokio::test]
async fn fs_browse_lists_folders() {
    let root = tmp_root("fsbrowse");
    fs::create_dir_all(root.join("data").join("backups")).unwrap();
    fs::create_dir_all(root.join("public").join("wildcards")).unwrap();
    fs::write(root.join("file.txt"), "x").unwrap();
    let app = router(&root, true);

    let (status, _, body) = send(&app, Method::GET, "/xyz/fs/folders", None).await;
    assert_eq!(status, StatusCode::OK);
    let m = json_body(&body);
    assert_eq!(m["success"], true);
    let folders: Vec<&str> = m["folders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(folders, vec!["data", "public"], "只列子目录（不含文件）");
    assert!(m["parent"].is_string(), "非根目录应有 parent");
    assert_eq!(m["path"], root.display().to_string());

    // 不存在的目录 → 200 + success:false + error
    let missing = root.join("no-such-dir");
    let uri = format!(
        "/xyz/fs/folders?path={}",
        missing
            .display()
            .to_string()
            .replace('\\', "%5C")
            .replace(':', "%3A")
    );
    let (status, _, body) = send(&app, Method::GET, &uri, None).await;
    assert_eq!(status, StatusCode::OK);
    let m = json_body(&body);
    assert_eq!(m["success"], false);
    assert!(m["error"].as_str().unwrap().starts_with("open "), "{m}");
    assert_eq!(m["folders"].as_array().unwrap().len(), 0);

    // 非 GET → 405
    let (status, _, body) = send(&app, Method::POST, "/xyz/fs/folders", Some("{}")).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(json_body(&body)["error"], "Method Not Allowed");

    let _ = fs::remove_dir_all(&root);
}

// ---- theme / wallpaper ----

const TEST_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3, 4, 5, 6, 7, 8,
];

fn expected_ref(data: &[u8], ext: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}.{ext}")
}

fn multipart_upload(
    name: &str,
    filename: &str,
    content_type: &str,
    data: &[u8],
) -> (String, Vec<u8>) {
    let boundary = "----xyztestboundary";
    let mut body = Vec::new();
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(data);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

#[tokio::test]
async fn theme_disk_round_trip_and_rejects() {
    let root = tmp_root("theme");
    let app = router(&root, false);

    // 空列表必须是 []，不能是 null
    let (status, _, body) = send(&app, Method::GET, "/xyz/theme/wallpaper", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        String::from_utf8_lossy(&body),
        "{\"files\":[],\"success\":true}\n"
    );

    // 上传
    let (ct, mp) = multipart_upload("image", "wall.png", "image/png", TEST_PNG);
    let (status, _, body) =
        send_raw(&app, Method::POST, "/xyz/theme/wallpaper", Some(&ct), mp).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let m = json_body(&body);
    assert_eq!(m["success"], true);
    let reference = m["ref"].as_str().unwrap().to_owned();
    assert_eq!(reference, expected_ref(TEST_PNG, "png"));
    assert!(root
        .join("data")
        .join("theme")
        .join("wallpapers")
        .join(&reference)
        .exists());

    // 同一份内容重复上传 → 同一个 ref，列表里只有一条
    let (ct, mp) = multipart_upload("image", "again.png", "image/png", TEST_PNG);
    let (_, _, body) = send_raw(&app, Method::POST, "/xyz/theme/wallpaper", Some(&ct), mp).await;
    assert_eq!(json_body(&body)["ref"], reference.as_str());
    let (_, _, body) = send(&app, Method::GET, "/xyz/theme/wallpaper", None).await;
    let files = json_body(&body)["files"].as_array().unwrap().clone();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0], reference.as_str());

    // 服务图片本体
    let (status, headers, body) = send(
        &app,
        Method::GET,
        &format!("/xyz/theme/wallpaper/{reference}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, TEST_PNG);
    assert_eq!(headers[header::CONTENT_TYPE], "image/png");
    assert_eq!(
        headers["cache-control"],
        "private, max-age=31536000, immutable"
    );
    assert!(headers.get(header::LAST_MODIFIED).is_some());

    // HEAD：无 body，有 Content-Length
    let (status, headers, body) = send(
        &app,
        Method::HEAD,
        &format!("/xyz/theme/wallpaper/{reference}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_LENGTH], TEST_PNG.len().to_string());
    assert!(body.is_empty());

    // Range
    let req = Request::builder()
        .method(Method::GET)
        .uri(format!("/xyz/theme/wallpaper/{reference}"))
        .header(header::RANGE, "bytes=0-3")
        .body(Body::empty())
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        resp.headers()[header::CONTENT_RANGE],
        format!("bytes 0-3/{}", TEST_PNG.len()).as_str()
    );
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(&bytes[..], &TEST_PNG[..4]);

    // 删除
    let (status, _, _) = send(
        &app,
        Method::DELETE,
        &format!("/xyz/theme/wallpaper/{reference}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, body) = send(&app, Method::GET, "/xyz/theme/wallpaper", None).await;
    assert_eq!(json_body(&body)["files"].as_array().unwrap().len(), 0);

    // 拒绝场景
    let (ct, mp) = multipart_upload("image", "evil.svg", "image/svg+xml", TEST_PNG);
    let (status, _, _) = send_raw(&app, Method::POST, "/xyz/theme/wallpaper", Some(&ct), mp).await;
    assert_eq!(
        status,
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "扩展名只认 MIME 白名单"
    );

    let (status, _, _) = send_raw(
        &app,
        Method::POST,
        "/xyz/theme/wallpaper",
        Some("application/json"),
        b"{}".to_vec(),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "非 multipart");

    let (ct, mp) = multipart_upload("other", "x.txt", "text/plain", b"hi");
    let (status, _, _) = send_raw(&app, Method::POST, "/xyz/theme/wallpaper", Some(&ct), mp).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "缺图片字段");

    let (status, _, body) = send(
        &app,
        Method::GET,
        "/xyz/theme/wallpaper/..%2F..%2Fetc%2Fpasswd",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(&body)["error"], "invalid wallpaper ref");

    let (status, _, body) = send(
        &app,
        Method::GET,
        &format!("/xyz/theme/wallpaper/{}", expected_ref(b"nope", "png")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json_body(&body)["error"], "wallpaper not found");

    let (status, _, body) = send(&app, Method::PATCH, "/xyz/theme/wallpaper", None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(json_body(&body)["error"], "Method Not Allowed");

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn theme_memory_mode_does_not_touch_disk() {
    let root = tmp_root("theme-mem");
    let app = router(&root, true);

    let (ct, mp) = multipart_upload("image", "wall.png", "image/png", TEST_PNG);
    let (status, _, body) =
        send_raw(&app, Method::POST, "/xyz/theme/wallpaper", Some(&ct), mp).await;
    assert_eq!(status, StatusCode::OK);
    let reference = json_body(&body)["ref"].as_str().unwrap().to_owned();
    assert!(
        !root.join("data").join("theme").exists(),
        "内存态不应写壁纸到磁盘（data/wildcards 播种除外）"
    );

    let (status, _, body) = send(
        &app,
        Method::GET,
        &format!("/xyz/theme/wallpaper/{reference}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, TEST_PNG);

    let (status, _, _) = send(
        &app,
        Method::DELETE,
        &format!("/xyz/theme/wallpaper/{reference}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, body) = send(&app, Method::GET, "/xyz/theme/wallpaper", None).await;
    assert_eq!(json_body(&body)["files"].as_array().unwrap().len(), 0);

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn theme_upload_accepts_images_larger_than_default_body_limit() {
    let root = tmp_root("theme-large");
    let app = router(&root, false);

    // 3MB PNG（> axum 默认 2MB body 限制、≤ 20MB 业务上限）：回归用户反馈「本地壁纸上传失败」
    let mut data = vec![0u8; 3 * 1024 * 1024];
    data[..TEST_PNG.len()].copy_from_slice(TEST_PNG);
    let (ct, mp) = multipart_upload("image", "big.png", "image/png", &data);
    let (status, _, body) =
        send_raw(&app, Method::POST, "/xyz/theme/wallpaper", Some(&ct), mp).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let reference = json_body(&body)["ref"].as_str().unwrap().to_owned();
    assert_eq!(reference, expected_ref(&data, "png"));

    let (status, _, served) = send(
        &app,
        Method::GET,
        &format!("/xyz/theme/wallpaper/{reference}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(served.len(), data.len());

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn theme_upload_over_real_http_accepts_large_wallpaper() {
    let root = tmp_root("theme-http-large");
    let app = router(&root, false);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    // 真实 HTTP 客户端（reqwest multipart）上传 3MB 壁纸：回归「request or response body error」
    let mut data = vec![0u8; 3 * 1024 * 1024];
    data[..TEST_PNG.len()].copy_from_slice(TEST_PNG);
    let part = reqwest::multipart::Part::bytes(data.clone())
        .file_name("big.png")
        .mime_str("image/png")
        .unwrap();
    let form = reqwest::multipart::Form::new().part("image", part);
    let resp = reqwest::Client::new()
        .post(format!("http://{addr}/xyz/theme/wallpaper"))
        .multipart(form)
        .send()
        .await
        .expect("wallpaper upload should not fail at transport layer");
    assert_eq!(resp.status(), reqwest::StatusCode::OK);
    let value: Value = resp.json().await.unwrap();
    assert_eq!(value["success"], true);
    assert_eq!(value["ref"], expected_ref(&data, "png"));

    server.abort();
    let _ = fs::remove_dir_all(&root);
}

// ---- window appearance ----

struct FakeChrome {
    state: Mutex<FakeState>,
}

struct FakeState {
    desktop: bool,
    last: Option<Appearance>,
    caps: Caps,
}

impl FakeChrome {
    fn new(desktop: bool) -> Self {
        Self {
            state: Mutex::new(FakeState {
                desktop,
                last: None,
                caps: Caps::default(),
            }),
        }
    }
}

impl WindowChrome for FakeChrome {
    fn desktop(&self) -> bool {
        self.state.lock().unwrap().desktop
    }

    fn caps(&self) -> Caps {
        self.state.lock().unwrap().caps
    }

    fn last_applied(&self) -> Option<Appearance> {
        self.state.lock().unwrap().last.clone()
    }

    fn apply(&self, app: &Appearance) -> Caps {
        let mut state = self.state.lock().unwrap();
        state.last = Some(app.clone());
        state.caps = Caps {
            immersive_dark: true,
            caption_color: true,
            text_color: true,
            border_color: true,
        };
        state.caps
    }
}

#[tokio::test]
async fn window_appearance_web_mode_is_stub() {
    let root = tmp_root("window-web");
    let app = router(&root, false);

    let (status, _, body) = send(&app, Method::GET, "/xyz/window/appearance", None).await;
    assert_eq!(status, StatusCode::OK);
    let m = json_body(&body);
    assert_eq!(m["success"], true);
    assert_eq!(m["desktop"], false);
    assert_eq!(
        m["appearance"],
        json!({"dark": false, "captionColor": "", "textColor": "", "borderColor": ""})
    );
    assert_eq!(
        m["caps"],
        json!({"immersiveDark": false, "captionColor": false, "textColor": false, "borderColor": false})
    );

    let (status, _, body) = send(
        &app,
        Method::POST,
        "/xyz/window/appearance",
        Some(r##"{"dark":true,"captionColor":"#16121f","textColor":"#ece9f5","borderColor":"#3b2f52"}"##),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let m = json_body(&body);
    assert_eq!(m["success"], true);
    assert_eq!(m["desktop"], false);
    assert!(
        !root.join("data").join("ui-state.json").exists(),
        "web 模式不落盘"
    );

    let (status, _, body) = send(&app, Method::PATCH, "/xyz/window/appearance", None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(json_body(&body)["error"], "Method Not Allowed");

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn window_appearance_desktop_applies_and_persists() {
    let root = tmp_root("window-desktop");
    let data_dir = root.join("data");
    fs::create_dir_all(&data_dir).unwrap();
    fs::write(
        data_dir.join("ui-state.json"),
        r##"{"revision":9,"data":{"comfyui_active_tab":"loras","comfyui_xyz_theme":"dark"}}"##,
    )
    .unwrap();

    let chrome = Arc::new(FakeChrome::new(true));
    let app = router_with_chrome(&root, false, chrome.clone());

    // 尚未施加过 → 读落盘外观（旧键 dark → dark:true）
    let (_, _, body) = send(&app, Method::GET, "/xyz/window/appearance", None).await;
    let m = json_body(&body);
    assert_eq!(m["desktop"], true);
    assert_eq!(m["appearance"]["dark"], true);
    assert_eq!(m["appearance"]["captionColor"], "");

    // POST：施加 + 落盘（只动外观键，保留其它键，revision + 1）
    let (status, _, body) = send(
        &app,
        Method::POST,
        "/xyz/window/appearance",
        Some(r##"{"dark":true,"captionColor":"#16121f","textColor":"#ece9f5","borderColor":"#3b2f52"}"##),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let m = json_body(&body);
    assert_eq!(m["desktop"], true);
    assert_eq!(m["caps"]["immersiveDark"], true);

    let saved: Value =
        serde_json::from_str(&fs::read_to_string(data_dir.join("ui-state.json")).unwrap()).unwrap();
    assert_eq!(saved["revision"], 10);
    assert_eq!(saved["data"]["comfyui_active_tab"], "loras");
    assert_eq!(saved["data"]["comfyui_xyz_theme"], "dark");
    assert_eq!(
        saved["data"]["comfyui_xyz_window_appearance"],
        json!({"dark": true, "captionColor": "#16121f", "textColor": "#ece9f5", "borderColor": "#3b2f52"})
    );

    // GET 返回最近施加的外观
    let (_, _, body) = send(&app, Method::GET, "/xyz/window/appearance", None).await;
    let m = json_body(&body);
    assert_eq!(m["appearance"]["captionColor"], "#16121f");
    assert_eq!(m["caps"]["captionColor"], true);

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn window_appearance_in_memory_skips_persist() {
    let root = tmp_root("window-mem");
    let chrome = Arc::new(FakeChrome::new(true));
    let app = router_with_chrome(&root, true, chrome);
    let (status, _, _) = send(
        &app,
        Method::POST,
        "/xyz/window/appearance",
        Some(r##"{"dark":true,"captionColor":"#16121f"}"##),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!root.join("data").join("ui-state.json").exists());
    let _ = fs::remove_dir_all(&root);
}

// ---- anima image ----

#[tokio::test]
async fn anima_image_rejects_bad_input() {
    let root = tmp_root("anima");
    let app = router(&root, true);

    let (status, _, body) = send(
        &app,
        Method::POST,
        "/xyz/anima/image?url=https%3A%2F%2Fcdn.donmai.us%2Fa.jpg",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(json_body(&body)["error"], "Method Not Allowed");

    let (status, _, body) = send(
        &app,
        Method::GET,
        "/xyz/anima/image?url=http%3A%2F%2Fcdn.donmai.us%2Fa.jpg",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(&body)["error"],
        "url must be an https image URL on donmai.us"
    );

    let (status, _, _) = send(
        &app,
        Method::GET,
        "/xyz/anima/image?url=https%3A%2F%2Fevil.example%2Fa.jpg",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _, _) = send(&app, Method::GET, "/xyz/anima/image", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let _ = fs::remove_dir_all(&root);
}

// ---- launcher ----

#[tokio::test]
async fn launcher_crud_roundtrip_and_validation() {
    let root = tmp_root("launcher");
    let app = router(&root, false);

    // 空列表默认
    let (status, _, body) = send(&app, Method::GET, "/xyz/launcher", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json_body(&body)["tools"].as_array().unwrap().len(), 0);

    // POST 添加
    let (status, _, body) = send(
        &app,
        Method::POST,
        "/xyz/launcher",
        Some(r#"{"name":"模型合并器","path":"D:\\tools\\m.exe","args":"--x","icon":""}"#),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let m = json_body(&body);
    let tool = m["tool"].clone();
    let id = tool["id"].as_str().unwrap().to_owned();
    assert!(!id.is_empty());
    assert_eq!(tool["name"], "模型合并器");
    assert_eq!(tool["args"], "--x");
    assert!(tool.get("icon").is_none(), "空 icon 应省略（omitempty）");

    // 落盘格式：JSON 数组、两空格缩进、无尾随换行
    let raw = fs::read_to_string(root.join("data").join("launcher-tools.json")).unwrap();
    assert!(raw.starts_with("[\n  {"), "{raw}");
    assert!(!raw.ends_with('\n'));

    // GET 回读
    let (_, _, body) = send(&app, Method::GET, "/xyz/launcher", None).await;
    assert_eq!(json_body(&body)["tools"].as_array().unwrap().len(), 1);

    // PUT 更新
    let (status, _, body) = send(
        &app,
        Method::PUT,
        "/xyz/launcher",
        Some(&format!(
            r#"{{"id":"{id}","name":"改名","path":"D:\\tools\\m2.exe","args":"","icon":""}}"#
        )),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let (_, _, body) = send(&app, Method::GET, "/xyz/launcher", None).await;
    let tools = json_body(&body)["tools"].as_array().unwrap().clone();
    assert_eq!(tools[0]["name"], "改名");
    assert!(tools[0].get("args").is_none());

    // PUT 未知 id → 404 "tool not found"
    let (status, _, body) = send(
        &app,
        Method::PUT,
        "/xyz/launcher",
        Some(r#"{"id":"nope","name":"x","path":"D:\\x.exe"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json_body(&body)["error"], "tool not found");

    // DELETE
    let (status, _, _) = send(
        &app,
        Method::DELETE,
        &format!("/xyz/launcher?id={id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, _, body) = send(&app, Method::GET, "/xyz/launcher", None).await;
    assert_eq!(json_body(&body)["tools"].as_array().unwrap().len(), 0);

    // 校验：缺字段 400
    let (status, _, body) = send(
        &app,
        Method::POST,
        "/xyz/launcher",
        Some(r#"{"name":"只有名字"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(String::from_utf8_lossy(&body).contains("缺少 name 或 path"));

    // 未知方法 → 404
    let (status, _, body) = send(&app, Method::PATCH, "/xyz/launcher", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json_body(&body)["error"], "Unknown launcher endpoint");

    let _ = fs::remove_dir_all(&root);
}

#[tokio::test]
async fn launcher_run_and_icon_validation() {
    let root = tmp_root("launcher-run");
    let app = router(&root, false);

    // 未知 id → 404
    let (status, _, body) = send(
        &app,
        Method::POST,
        "/xyz/launcher/run",
        Some(r#"{"id":"nope"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json_body(&body)["error"], "tool not found");

    // 预置工具：空 path / 缺失文件
    let missing_path = root.join("ghost.exe").display().to_string();
    fs::create_dir_all(root.join("data")).unwrap();
    fs::write(
        root.join("data").join("launcher-tools.json"),
        serde_json::to_string_pretty(&json!([
            {"id": "t1", "name": "空", "path": "   "},
            {"id": "t2", "name": "缺失", "path": missing_path},
        ]))
        .unwrap(),
    )
    .unwrap();

    let (status, _, body) = send(
        &app,
        Method::POST,
        "/xyz/launcher/run",
        Some(r#"{"id":"t1"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(&body)["error"], "tool path is empty");

    let (status, _, body) = send(
        &app,
        Method::POST,
        "/xyz/launcher/run",
        Some(r#"{"id":"t2"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json_body(&body)["error"], "tool file not found");

    // 方法限制
    let (status, _, _) = send(&app, Method::GET, "/xyz/launcher/run", None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    let (status, _, _) = send(&app, Method::GET, "/xyz/launcher/icon", None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);

    // 图标：仅支持 .exe
    let (status, _, body) = send(
        &app,
        Method::POST,
        "/xyz/launcher/icon",
        Some(r#"{"path":"D:\\a\\b.txt"}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(&body)["error"], "仅支持从 .exe 提取图标");

    let (status, _, body) = send(
        &app,
        Method::POST,
        "/xyz/launcher/icon",
        Some(r#"{"path":""}"#),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(&body)["error"], "仅支持从 .exe 提取图标");

    let _ = fs::remove_dir_all(&root);
}
