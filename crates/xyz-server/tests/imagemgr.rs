//! S1.3 图片管理器契约测试（移植 Go `imagemgr_test.go` / `trash_windows_test.go` 的用例语义）。
//! 所有临时目录都在项目内 `target/test-tmp/`（不写 C 盘 / 用户目录）。

use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use serde_json::{json, Value};
use xyz_server::gopath;
use xyz_server::imagemgr::{
    detect_image_output_dir, is_inside_image_root, plan_image_delete, FailedFile, ImageHandler,
    ImageService, RecycleBin,
};
use xyz_server::storage::WriteQueue;
use xyz_server::uistate::UiStateStore;

fn tmp_root(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("test-tmp")
        .join(format!("imagemgr-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create tmp root");
    dir
}

fn new_handler(name: &str) -> ImageHandler {
    // 非回环地址：探测直接返回 none，测试不碰网络
    ImageHandler::new(tmp_root(name), "http://192.0.2.1:8188".to_owned())
}

fn pct(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        let keep = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

async fn collect(resp: Response) -> (StatusCode, HeaderMap, Vec<u8>) {
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
        .await
        .unwrap()
        .to_vec();
    (status, headers, bytes)
}

async fn call(
    handler: &ImageHandler,
    method: Method,
    uri: &str,
    body: &str,
    content_type: Option<&str>,
    peer: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(ct) = content_type {
        builder = builder.header(header::CONTENT_TYPE, ct);
    }
    let mut req = builder.body(Body::from(body.to_owned())).unwrap();
    if let Some(peer) = peer {
        let addr: SocketAddr = peer.parse().expect("peer addr");
        req.extensions_mut().insert(ConnectInfo(addr));
    }
    let path = uri.split('?').next().unwrap_or(uri);
    let resp = match path {
        "/xyz/images/config" => handler.handle_config(req).await,
        "/xyz/images/browse" => handler.handle_browse(req).await,
        "/xyz/images/file" => handler.handle_file(req).await,
        "/xyz/images/delete" => handler.handle_delete(req).await,
        "/xyz/images/service" => handler.handle_service(req).await,
        other => panic!("unknown uri: {other}"),
    };
    collect(resp).await
}

/// 发一个「本机」请求（回环地址）。
async fn do_local(
    handler: &ImageHandler,
    method: Method,
    uri: &str,
    body: &str,
    content_type: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    call(
        handler,
        method,
        uri,
        body,
        content_type,
        Some("127.0.0.1:54321"),
    )
    .await
}

/// 发一个非本机请求（对齐 Go httptest 默认的 192.0.2.1）。
async fn do_remote(
    handler: &ImageHandler,
    method: Method,
    uri: &str,
    body: &str,
    content_type: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    call(
        handler,
        method,
        uri,
        body,
        content_type,
        Some("192.0.2.1:1234"),
    )
    .await
}

fn json_body(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes)
        .unwrap_or_else(|e| panic!("响应不是 JSON: {e}: {}", String::from_utf8_lossy(bytes)))
}

fn keys_of(value: &Value) -> Vec<String> {
    let mut keys: Vec<String> = value.as_object().expect("object").keys().cloned().collect();
    keys.sort();
    keys
}

fn json_string(value: &str) -> String {
    serde_json::to_string(value).unwrap()
}

fn delete_body(paths: &[String]) -> String {
    serde_json::to_string(&json!({"paths": paths})).unwrap()
}

struct FakeRecycle {
    calls: Mutex<Vec<Vec<String>>>,
    fail_path: Option<String>,
}

impl FakeRecycle {
    fn new(fail_path: Option<&str>) -> Arc<Self> {
        Arc::new(Self {
            calls: Mutex::new(Vec::new()),
            fail_path: fail_path.map(|s| s.to_owned()),
        })
    }

    fn calls(&self) -> Vec<Vec<String>> {
        self.calls.lock().unwrap().clone()
    }
}

impl RecycleBin for FakeRecycle {
    fn move_to_recycle_bin(&self, paths: &[String]) -> Vec<FailedFile> {
        self.calls.lock().unwrap().push(paths.to_vec());
        match &self.fail_path {
            Some(fail) => paths
                .iter()
                .filter(|p| *p == fail)
                .map(|p| FailedFile {
                    path: p.clone(),
                    error: "被占用".to_owned(),
                })
                .collect(),
            None => Vec::new(),
        }
    }
}

// ---- 纯函数 ----

#[test]
fn detect_image_output_dir_cases() {
    let base = gopath::abs("comfy-home").expect("abs");
    let comfy_root = format!("{base}\\ComfyUI");
    let main_py = format!("{comfy_root}\\main.py");
    let env_dir = format!("{base}\\env-out");
    let out2 = format!("{base}\\out2");
    let out3 = format!("{base}\\out3");
    let base_dir = format!("{base}\\base");

    let cases: Vec<(&str, Vec<String>, &str, String, &str)> = vec![
        (
            "env 优先",
            vec![main_py.clone()],
            &env_dir,
            env_dir.clone(),
            "env",
        ),
        (
            "argv-output 分开写",
            vec![main_py.clone(), "--output-directory".into(), out2.clone()],
            "",
            out2.clone(),
            "argv-output",
        ),
        (
            "argv-output 等号写",
            vec![main_py.clone(), format!("--output-directory={out3}")],
            "",
            out3.clone(),
            "argv-output",
        ),
        (
            "argv-base 拼 output",
            vec![main_py.clone(), format!("--base-directory={base_dir}")],
            "",
            format!("{base_dir}\\output"),
            "argv-base",
        ),
        (
            "main.py 同级 output",
            vec![main_py.clone()],
            "",
            format!("{comfy_root}\\output"),
            "argv-main",
        ),
        (
            "main.py 相对路径不猜",
            vec!["main.py".into(), "--auto-launch".into()],
            "",
            String::new(),
            "none",
        ),
        ("没有 argv", vec![], "", String::new(), "none"),
    ];

    for (name, argv, env, dir, source) in cases {
        let got = detect_image_output_dir(&argv, env);
        assert_eq!(got.source, source, "{name}: {got:?}");
        if !dir.is_empty() {
            assert_eq!(
                gopath::clean(&got.dir),
                gopath::clean(&dir),
                "{name}: dir 不符"
            );
        }
    }
}

#[test]
fn is_inside_image_root_cases() {
    let root = r"\data\output";
    assert!(is_inside_image_root(root, root), "同路径应算在内");
    assert!(
        is_inside_image_root(root, &format!("{root}\\001\\a.png")),
        "子路径应算在内"
    );
    assert!(
        !is_inside_image_root(root, &format!("{root}2\\a.png")),
        "同前缀兄弟目录不算在内"
    );
    assert!(
        !is_inside_image_root("", &format!("{root}\\a.png")),
        "空根目录一律 false"
    );
}

// ---- /xyz/images/config ----

#[tokio::test]
async fn image_config_from_argv_and_keys() {
    let comfy_base = tmp_root("config-argv-comfy");
    let comfy_root = comfy_base.join("ComfyUI");
    let output_dir = comfy_root.join("output");
    fs::create_dir_all(&output_dir).unwrap();
    let main_py = comfy_root.join("main.py").display().to_string();

    let app = Router::new().route(
        "/api/system_stats",
        get(move || {
            let main_py = main_py.clone();
            async move { axum::Json(json!({"system": {"argv": [main_py]}})) }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let handler = ImageHandler::new(
        tmp_root("config-argv-repo"),
        format!("http://127.0.0.1:{port}"),
    );
    let (status, _, body) = call(&handler, Method::GET, "/xyz/images/config", "", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let body = json_body(&body);
    assert_eq!(body["success"], true);
    assert_eq!(body["outputDirSource"], "argv-main", "{body}");
    assert_eq!(
        gopath::clean(body["outputDir"].as_str().unwrap()),
        gopath::clean(&output_dir.display().to_string())
    );
    assert_eq!(body["rootSource"], "detected");
    assert_eq!(body["rootDir"], body["outputDir"]);
    assert!(body["drives"].is_array(), "drives 应是数组: {body}");
    let want = [
        "drives",
        "outputDir",
        "outputDirExists",
        "outputDirSource",
        "rootDir",
        "rootExists",
        "rootSource",
        "savedRootDir",
        "success",
        "trashEnabled",
    ];
    assert_eq!(keys_of(&body), want, "键集不符");
}

#[tokio::test]
async fn image_config_unreachable_keeps_keys() {
    let handler = new_handler("config-unreachable");
    let (status, _, body) = call(&handler, Method::GET, "/xyz/images/config", "", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let body = json_body(&body);
    assert_eq!(body["outputDirSource"], "none");
    assert_eq!(body["rootSource"], "none");
    let want = "drives,outputDir,outputDirExists,outputDirSource,rootDir,rootExists,rootSource,savedRootDir,success,trashEnabled";
    assert_eq!(keys_of(&body).join(","), want, "失败时也必须同键集");
}

#[tokio::test]
async fn image_config_save_root_only_from_loopback() {
    let handler = new_handler("config-save");
    let root = tmp_root("config-save-root");
    let payload = format!(
        "{{\"rootDir\":{}}}",
        json_string(&root.display().to_string())
    );

    let (status, _, body) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/config",
        &payload,
        Some("application/json"),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "本机应允许: {}",
        String::from_utf8_lossy(&body)
    );
    assert_eq!(json_body(&body)["rootSource"], "saved");

    let (status, _, _) = do_remote(
        &handler,
        Method::POST,
        "/xyz/images/config",
        &payload,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "非本机应 403");

    // 没有对端地址（fail-closed）也拒绝
    let (status, _, _) = call(
        &handler,
        Method::POST,
        "/xyz/images/config",
        &payload,
        Some("application/json"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn image_config_trash_toggle() {
    let handler = new_handler("config-trash");
    let root = tmp_root("config-trash-root");
    let payload = format!(
        "{{\"rootDir\":{},\"trashEnabled\":true}}",
        json_string(&root.display().to_string())
    );
    let (status, _, _) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/config",
        &payload,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, body) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/config",
        r#"{"trashEnabled":false}"#,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let body = json_body(&body);
    assert_eq!(body["trashEnabled"], false);
    assert_eq!(
        gopath::clean(body["rootDir"].as_str().unwrap()),
        gopath::clean(&root.display().to_string()),
        "局部更新不应清掉 rootDir"
    );

    // 只改根目录时，trashEnabled 也要保留
    let other = tmp_root("config-trash-other");
    let payload = format!(
        "{{\"rootDir\":{}}}",
        json_string(&other.display().to_string())
    );
    let (status, _, body) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/config",
        &payload,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let body = json_body(&body);
    assert_eq!(body["trashEnabled"], false, "改根目录不应重置删除方式");
    assert_eq!(
        gopath::clean(body["rootDir"].as_str().unwrap()),
        gopath::clean(&other.display().to_string())
    );

    // 非法 rootDir / 缺字段
    let (status, _, body) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/config",
        r#"{"rootDir":"relative\\dir"}"#,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(&body)["error"], "rootDir 必须是绝对路径");

    let missing = tmp_root("config-trash-missing").join("nope");
    let payload = format!(
        "{{\"rootDir\":{}}}",
        json_string(&missing.display().to_string())
    );
    let (status, _, body) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/config",
        &payload,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(&body)["error"], "目录不存在");

    let (status, _, body) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/config",
        "{}",
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        json_body(&body)["error"],
        "rootDir 或 trashEnabled 至少提供一个"
    );

    // 非 GET/POST → 405
    let (status, _, body) = call(
        &handler,
        Method::DELETE,
        "/xyz/images/config",
        "",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(json_body(&body)["error"], "Method Not Allowed");
}

// ---- /xyz/images/browse ----

#[tokio::test]
async fn image_browse_lists_folders_and_images() {
    let handler = new_handler("browse");
    let dir = tmp_root("browse-dir");
    fs::create_dir_all(dir.join("001")).unwrap();
    fs::write(dir.join("a.png"), b"x").unwrap();
    fs::write(dir.join("c.txt"), b"x").unwrap();

    let uri = format!("/xyz/images/browse?dir={}", pct(&dir.display().to_string()));
    let (status, _, body) = call(&handler, Method::GET, &uri, "", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let body = json_body(&body);
    assert_eq!(body["success"], true, "{body}");
    let folders = body["folders"].as_array().unwrap();
    assert_eq!(folders.len(), 1);
    assert_eq!(folders[0], "001");
    let images = body["images"].as_array().unwrap();
    assert_eq!(images.len(), 1, "非图片应被过滤: {images:?}");
    assert_eq!(images[0]["name"], "a.png");
    assert_eq!(body["total"], 1);
    assert_eq!(body["truncated"], false);
    assert_eq!(body["parent"], gopath::dir(&dir.display().to_string()));
    assert_eq!(body["error"], "");
    assert_eq!(body["nearest"], "");

    // 相对路径 → 200 + success:false
    let (status, _, body) = call(
        &handler,
        Method::GET,
        "/xyz/images/browse?dir=relative",
        "",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let body = json_body(&body);
    assert_eq!(body["success"], false);
    assert_eq!(body["error"], "dir 必须是绝对路径");
    assert!(body["parent"].is_null());
    assert_eq!(body["folders"].as_array().unwrap().len(), 0);
    assert_eq!(body["images"].as_array().unwrap().len(), 0);

    // 未设置根目录
    let (status, _, body) = call(&handler, Method::GET, "/xyz/images/browse", "", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let body = json_body(&body);
    assert_eq!(body["success"], false);
    assert_eq!(body["error"], "未设置根目录");

    // 非 GET → 405
    let (status, _, _) = call(
        &handler,
        Method::POST,
        "/xyz/images/browse",
        "{}",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn image_browse_missing_dir_returns_nearest() {
    let handler = new_handler("browse-missing");
    let dir = tmp_root("browse-missing-dir");
    let missing = dir.join("a").join("b").join("c");
    let uri = format!(
        "/xyz/images/browse?dir={}",
        pct(&missing.display().to_string())
    );
    let (status, _, body) = call(&handler, Method::GET, &uri, "", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let body = json_body(&body);
    assert_eq!(body["success"], false, "{body}");
    assert_eq!(
        gopath::clean(body["nearest"].as_str().unwrap()),
        gopath::clean(&dir.display().to_string()),
        "nearest 应为最近存在祖先"
    );
    assert_eq!(body["images"].as_array().unwrap().len(), 0);
    assert_eq!(body["folders"].as_array().unwrap().len(), 0);
    assert!(
        body["error"].as_str().unwrap().starts_with("open "),
        "{body}"
    );
}

// ---- /xyz/images/file ----

#[tokio::test]
async fn image_file_serves_only_inside_root() {
    let handler = new_handler("file");
    let root = tmp_root("file-root");
    let sub = root.join("001");
    fs::create_dir_all(&sub).unwrap();
    let image = sub.join("a.png");
    fs::write(&image, b"PNGDATA").unwrap();

    let payload = format!(
        "{{\"rootDir\":{},\"trashEnabled\":true}}",
        json_string(&root.display().to_string())
    );
    let (status, _, _) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/config",
        &payload,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let uri = format!(
        "/xyz/images/file?path={}",
        pct(&image.display().to_string())
    );
    let (status, headers, body) = call(&handler, Method::GET, &uri, "", None, None).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    assert_eq!(headers[header::CONTENT_TYPE], "image/png");
    let etag = headers["etag"].to_str().unwrap().to_owned();
    assert!(!etag.is_empty(), "缺 ETag");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert_eq!(headers["cache-control"], "private, max-age=60");
    assert_eq!(headers["accept-ranges"], "bytes");
    assert!(headers.get(header::LAST_MODIFIED).is_some());
    assert_eq!(body, b"PNGDATA");

    // HEAD 不返回 body，但 Content-Length 是文件大小
    let (status, headers, body) = call(&handler, Method::HEAD, &uri, "", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.is_empty());
    assert_eq!(headers[header::CONTENT_LENGTH], "7");

    // If-None-Match → 304（去掉 Content-Type / Last-Modified，保留 ETag）
    let mut req = Request::builder()
        .method(Method::GET)
        .uri(&uri)
        .header(header::IF_NONE_MATCH, &etag)
        .body(Body::empty())
        .unwrap();
    req.extensions_mut()
        .insert(ConnectInfo("127.0.0.1:1".parse::<SocketAddr>().unwrap()));
    let (status, headers, body) = collect(handler.handle_file(req).await).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());
    assert!(headers.get(header::CONTENT_TYPE).is_none());
    assert!(headers.get(header::LAST_MODIFIED).is_none());
    assert_eq!(headers["etag"], etag.as_str());

    // Range 单段 → 206
    let mut req = Request::builder()
        .method(Method::GET)
        .uri(&uri)
        .header(header::RANGE, "bytes=0-2")
        .body(Body::empty())
        .unwrap();
    req.extensions_mut()
        .insert(ConnectInfo("127.0.0.1:1".parse::<SocketAddr>().unwrap()));
    let (status, headers, body) = collect(handler.handle_file(req).await).await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(headers[header::CONTENT_RANGE], "bytes 0-2/7");
    assert_eq!(headers[header::CONTENT_LENGTH], "3");
    assert_eq!(body, b"PNG");

    // 越界 Range → 416 + Content-Range bytes */7
    let mut req = Request::builder()
        .method(Method::GET)
        .uri(&uri)
        .header(header::RANGE, "bytes=99-")
        .body(Body::empty())
        .unwrap();
    req.extensions_mut()
        .insert(ConnectInfo("127.0.0.1:1".parse::<SocketAddr>().unwrap()));
    let (status, headers, body) = collect(handler.handle_file(req).await).await;
    assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(headers[header::CONTENT_RANGE], "bytes */7");
    assert_eq!(
        String::from_utf8_lossy(&body),
        "invalid range: failed to overlap\n"
    );

    // 根目录外的图片 → 403
    let outside = tmp_root("file-outside").join("b.png");
    fs::write(&outside, b"x").unwrap();
    let uri = format!(
        "/xyz/images/file?path={}",
        pct(&outside.display().to_string())
    );
    let (status, _, _) = call(&handler, Method::GET, &uri, "", None, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // 非图片 → 400
    let text = root.join("note.txt");
    fs::write(&text, b"x").unwrap();
    let uri = format!("/xyz/images/file?path={}", pct(&text.display().to_string()));
    let (status, _, _) = call(&handler, Method::GET, &uri, "", None, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 相对路径 → 400；非 GET/HEAD → 405
    let (status, _, _) = call(
        &handler,
        Method::GET,
        "/xyz/images/file?path=relative.png",
        "",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _, _) = call(
        &handler,
        Method::POST,
        &format!(
            "/xyz/images/file?path={}",
            pct(&image.display().to_string())
        ),
        "",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn image_file_requires_root() {
    let handler = new_handler("file-no-root");
    let image = tmp_root("file-no-root-dir").join("a.png");
    fs::write(&image, b"x").unwrap();
    let uri = format!(
        "/xyz/images/file?path={}",
        pct(&image.display().to_string())
    );
    let (status, _, body) = call(&handler, Method::GET, &uri, "", None, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json_body(&body)["error"], "未设置根目录");
}

// ---- /xyz/images/delete ----

#[tokio::test]
async fn image_delete_permanent_when_trash_disabled() {
    let recycle = FakeRecycle::new(None);
    let handler = new_handler("delete-permanent").with_recycle_bin(recycle.clone());
    let root = tmp_root("delete-permanent-root");
    let file = root.join("a.png");
    fs::write(&file, b"x").unwrap();
    let payload = format!(
        "{{\"rootDir\":{},\"trashEnabled\":false}}",
        json_string(&root.display().to_string())
    );
    let (status, _, _) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/config",
        &payload,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let body = delete_body(&[file.display().to_string()]);
    let (status, _, resp) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/delete",
        &body,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&resp));
    let resp = json_body(&resp);
    assert_eq!(resp["mode"], "delete");
    assert_eq!(resp["deleted"].as_array().unwrap().len(), 1);
    assert_eq!(resp["failed"].as_array().unwrap().len(), 0);
    assert!(recycle.calls().is_empty(), "关闭回收站后不应调用回收站");
    assert!(!file.exists(), "文件应已被永久删除");
}

#[tokio::test]
async fn image_delete_reports_per_file() {
    let root = tmp_root("delete-report-root");
    let first = root.join("a.png");
    let second = root.join("b.png");
    fs::write(&first, b"x").unwrap();
    fs::write(&second, b"x").unwrap();
    let recycle = FakeRecycle::new(Some(&second.display().to_string()));
    let handler = new_handler("delete-report").with_recycle_bin(recycle.clone());
    let payload = format!(
        "{{\"rootDir\":{},\"trashEnabled\":true}}",
        json_string(&root.display().to_string())
    );
    let (status, _, _) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/config",
        &payload,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let outside = tmp_root("delete-report-outside").join("c.png");
    fs::write(&outside, b"x").unwrap();

    let body = delete_body(&[
        first.display().to_string(),
        second.display().to_string(),
        outside.display().to_string(),
    ]);
    let (status, _, resp) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/delete",
        &body,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&resp));
    let resp = json_body(&resp);
    assert_eq!(resp["mode"], "trash");
    let deleted = resp["deleted"].as_array().unwrap();
    assert_eq!(deleted.len(), 1, "deleted 只应含成功项: {deleted:?}");
    assert_eq!(deleted[0], first.display().to_string());
    let failed = resp["failed"].as_array().unwrap();
    assert_eq!(failed.len(), 2, "failed 应含占用 + 根外两条: {failed:?}");
    let calls = recycle.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].len(), 2, "只应把根内文件交给回收站: {calls:?}");
}

#[tokio::test]
async fn image_delete_validation_errors() {
    let handler = new_handler("delete-errors");
    let root = tmp_root("delete-errors-root");
    let payload = format!(
        "{{\"rootDir\":{},\"trashEnabled\":false}}",
        json_string(&root.display().to_string())
    );
    let (status, _, _) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/config",
        &payload,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // 非 JSON → 415
    let (status, _, body) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/delete",
        r#"{"paths":[]}"#,
        Some("text/plain"),
    )
    .await;
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(json_body(&body)["error"], "需要 application/json");

    // 非本机 → 403
    let (status, _, body) = do_remote(
        &handler,
        Method::POST,
        "/xyz/images/delete",
        r#"{"paths":[]}"#,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json_body(&body)["error"], "仅允许本机操作");

    // 跨源 → 403
    let mut req = Request::builder()
        .method(Method::POST)
        .uri("/xyz/images/delete")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::HOST, "127.0.0.1:9999")
        .header(header::ORIGIN, "http://evil.example")
        .body(Body::from(r#"{"paths":[]}"#))
        .unwrap();
    req.extensions_mut()
        .insert(ConnectInfo("127.0.0.1:1".parse::<SocketAddr>().unwrap()));
    let (status, _, body) = collect(handler.handle_delete(req).await).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(json_body(&body)["error"], "跨源请求被拒绝");

    // 同源（端口不同但主机相同）→ 放行
    let mut req = Request::builder()
        .method(Method::POST)
        .uri("/xyz/images/delete")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::HOST, "127.0.0.1:9999")
        .header(header::ORIGIN, "http://127.0.0.1:9124")
        .body(Body::from(r#"{"paths":[]}"#))
        .unwrap();
    req.extensions_mut()
        .insert(ConnectInfo("127.0.0.1:1".parse::<SocketAddr>().unwrap()));
    let (status, _, _) = collect(handler.handle_delete(req).await).await;
    assert_eq!(status, StatusCode::OK);

    // 缺 paths → 400
    let (status, _, body) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/delete",
        "{}",
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(&body)["error"], "paths 必须是数组");

    // paths 非数组 → 200 + failed 一条
    let (status, _, body) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/delete",
        r#"{"paths":"x"}"#,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let body = json_body(&body);
    assert_eq!(body["success"], true);
    assert_eq!(body["failed"][0]["error"], "paths 必须是数组");

    // 非 POST → 405
    let (status, _, _) = do_local(&handler, Method::GET, "/xyz/images/delete", "", None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn image_delete_plan_rules() {
    let root = tmp_root("delete-plan-root");
    let good = root.join("good.png");
    fs::write(&good, b"x").unwrap();
    let dir = root.join("sub.png");
    fs::create_dir_all(&dir).unwrap();
    let root_str = root.display().to_string();
    let good_str = good.display().to_string();
    let dir_str = dir.display().to_string();
    let missing = root.join("missing.png").display().to_string();
    let outside = tmp_root("delete-plan-outside")
        .join("o.png")
        .display()
        .to_string();
    let text = root.join("note.txt").display().to_string();

    // 未设置根目录 → 400
    let (status, _, body) = do_local(
        &new_handler("delete-plan"),
        Method::POST,
        "/xyz/images/delete",
        &delete_body(std::slice::from_ref(&good_str)),
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(json_body(&body)["error"], "未设置根目录");

    // 逐条校验规则（对齐 Go PlanImageDelete）
    let payload = json!({"paths": ["relative.png", text, outside, missing, dir_str, 123]});
    let (accepted, failed) = plan_image_delete(&payload["paths"], &root_str);
    assert!(accepted.is_empty());
    let errors: Vec<&str> = failed.iter().map(|f| f.error.as_str()).collect();
    assert_eq!(
        errors,
        vec![
            "必须是绝对路径",
            "不是支持的图片格式",
            "不在默认根目录内",
            "文件不存在",
            "只允许删除常规文件",
            "路径无效",
        ],
        "{failed:?}"
    );

    // 重复路径（Windows 大小写不敏感）
    let dup = json!({"paths": [good_str, good_str, good_str.to_uppercase()]});
    let (accepted, failed) = plan_image_delete(&dup["paths"], &root_str);
    assert_eq!(accepted, vec![good_str.clone()]);
    assert_eq!(failed.len(), 2);
    assert!(failed.iter().all(|f| f.error == "重复路径"), "{failed:?}");

    // 条数上限
    let many: Vec<Value> = (0..501)
        .map(|i| json!(format!(r"{root_str}\{i}.png")))
        .collect();
    let (accepted, failed) = plan_image_delete(&Value::Array(many), &root_str);
    assert!(accepted.is_empty());
    assert_eq!(failed.len(), 501);
    assert_eq!(failed.last().unwrap().error, "单次最多删除 500 张");

    // 通过 HTTP 删除一张（无重复项）
    let handler = new_handler("delete-plan2");
    let cfg = format!(
        "{{\"rootDir\":{},\"trashEnabled\":false}}",
        json_string(&root_str)
    );
    let (status, _, _) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/config",
        &cfg,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let body = delete_body(std::slice::from_ref(&good_str));
    let (status, _, body) = do_local(
        &handler,
        Method::POST,
        "/xyz/images/delete",
        &body,
        Some("application/json"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let body = json_body(&body);
    assert_eq!(body["deleted"], json!([good_str]));
    assert_eq!(body["failed"].as_array().unwrap().len(), 0);
    assert!(!good.exists());
}

// ---- /xyz/images/service ----

#[tokio::test]
async fn image_handle_service() {
    let handler = ImageHandler::new(
        tmp_root("service-handle"),
        "http://192.0.2.1:8188".to_owned(),
    );
    let (status, _, body) =
        call(&handler, Method::GET, "/xyz/images/service", "", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let body = json_body(&body);
    assert_eq!(
        body["success"], false,
        "未注入地址时应 success:false: {body}"
    );

    handler.set_service_url("http://127.0.0.1:9124/".to_owned());
    let (status, _, body) =
        call(&handler, Method::GET, "/xyz/images/service", "", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let body = json_body(&body);
    assert_eq!(body["success"], true);
    assert_eq!(body["url"], "http://127.0.0.1:9124/");

    let (status, _, _) = call(
        &handler,
        Method::POST,
        "/xyz/images/service",
        "",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn image_service_serves_standalone_page() {
    let handler = Arc::new(ImageHandler::new(
        tmp_root("service-page"),
        "http://192.0.2.1:8188".to_owned(),
    ));
    let ui_state = Arc::new(UiStateStore::new(
        tmp_root("service-page-ui"),
        Arc::new(WriteQueue::new()),
        true,
    ));
    let service = ImageService::new(handler.clone(), Some(ui_state));
    let base = service.start();
    assert!(!base.is_empty(), "应能绑定到 9124-9133 中的某个端口");
    assert_eq!(service.url(), base);

    {
        let client = reqwest::Client::new();
        let get = |path: &str| {
            let client = client.clone();
            let url = format!("{base}{path}");
            async move {
                let resp = client.get(&url).send().await.expect("GET");
                let status = resp.status().as_u16();
                let headers = resp.headers().clone();
                let body = resp.bytes().await.expect("body").to_vec();
                (status, headers, body)
            }
        };

        // 外置页面：/standalone.html 与根路径发同一页面
        let (status, headers, body) = get("standalone.html").await;
        assert_eq!(status, 200);
        assert_eq!(headers["content-type"], "text/html; charset=utf-8");
        assert_eq!(headers["cache-control"], "no-cache");
        let html = String::from_utf8_lossy(&body).into_owned();
        assert!(html.contains("<div id=\"root\">"), "外置页面不符");
        let (status, _, root_body) = get("").await;
        assert_eq!(status, 200);
        assert_eq!(root_body, body, "根路径应发同一页面");

        // 静态资源：与主应用同一套缓存策略（assets 带 hash → immutable）
        let asset = html
            .split("/assets/")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .map(|name| format!("assets/{name}"))
            .expect("standalone.html 应引用 /assets/*.js");
        let (status, headers, body) = get(&asset).await;
        assert_eq!(status, 200, "静态资源 {asset} 应可访问");
        let cache_control = headers["cache-control"].to_str().unwrap_or("");
        assert!(
            cache_control.contains("immutable"),
            "外置页 assets 缓存头不符: {cache_control:?}"
        );
        assert!(!body.is_empty());

        // API 同源可用
        let (status, _, body) = get("xyz/images/config").await;
        assert_eq!(status, 200);
        assert!(
            String::from_utf8_lossy(&body).contains("\"success\":true"),
            "API 应同源可用: {}",
            String::from_utf8_lossy(&body)
        );

        // /api/ui-state 共用主应用状态
        let (status, _, body) = get("api/ui-state").await;
        assert_eq!(status, 200);
        let body = json_body(&body);
        assert_eq!(body["success"], true);
        assert_eq!(body["revision"], 0);

        // 未知路径 → 404
        let (status, _, _) = get("nope").await;
        assert_eq!(status, 404);

        // 真实 TCP 连接来自 127.0.0.1 → 写接口放行
        let resp = client
            .post(format!("{base}xyz/images/config"))
            .header("content-type", "application/json")
            .body(r#"{"trashEnabled":false}"#)
            .send()
            .await
            .expect("POST config");
        assert_eq!(resp.status().as_u16(), 200);
        let body: Value =
            serde_json::from_slice(&resp.bytes().await.expect("bytes")).expect("json");
        assert_eq!(body["trashEnabled"], false);
    }

    service.stop();
    assert_eq!(service.url(), "");
}
