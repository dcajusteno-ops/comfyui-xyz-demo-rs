//! S1.7 NoobAI 服务集成测试：mock ComfyUI + 注入 open_url，覆盖
//! health/pools/roll/state/settings/gen 全流程、错误路径、慢生成与中断、静态资源与路径清理。
//! 所有临时目录都在项目内 `target/test-tmp/`（不写 C 盘 / 用户目录）。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use tower::ServiceExt;
use xyz_server::noobai::{router as noobai_router, NoobaiServer, OpenUrl};

const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x01, 0x02, 0x03,
];
const JPEG: &[u8] = &[0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46];

fn tmp_root(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("test-tmp")
        .join(format!("noobai-it-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create tmp root");
    dir
}

fn server(
    root: &Path,
    comfy_url: &str,
    image_manager_url: &str,
    open_url: Option<OpenUrl>,
) -> Arc<NoobaiServer> {
    NoobaiServer::new(
        root.to_path_buf(),
        comfy_url,
        image_manager_url.to_owned(),
        open_url,
    )
    .expect("create noobai server")
}

async fn send(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    if body.is_some() {
        builder = builder.header("content-type", "application/json");
    }
    let req = builder
        .body(Body::from(body.unwrap_or("").to_owned()))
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

async fn get_json(app: &Router, uri: &str) -> Value {
    let (status, _, bytes) = send(app, Method::GET, uri, None).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "GET {uri} -> {}",
        String::from_utf8_lossy(&bytes)
    );
    serde_json::from_slice(&bytes).expect("json body")
}

async fn post_json(app: &Router, uri: &str, body: &str) -> Value {
    let (status, _, bytes) = send(app, Method::POST, uri, Some(body)).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "POST {uri} -> {}",
        String::from_utf8_lossy(&bytes)
    );
    serde_json::from_slice(&bytes).expect("json body")
}

fn assert_key_order(raw: &str, start: &str, keys: &[&str]) {
    let base = raw.find(start).unwrap_or_else(|| panic!("missing {start}"));
    let mut pos = base + start.len();
    for key in keys {
        let needle = format!("\"{key}\":");
        let found = raw[pos..]
            .find(&needle)
            .unwrap_or_else(|| panic!("missing {needle} after {start}"));
        pos += found + needle.len();
    }
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
}

// ── mock ComfyUI ───────────────────────────────────────────────────────

#[derive(Clone, Default)]
struct MockComfy {
    prompt_counter: Arc<AtomicUsize>,
    interrupts: Arc<AtomicUsize>,
    slow: Arc<AtomicBool>,
    missing_resolution_selector: Arc<AtomicBool>,
    last_prompt: Arc<Mutex<Option<Value>>>,
    fixtures_root: Arc<PathBuf>,
}

async fn start_mock_comfy(mock: MockComfy) -> String {
    let app = Router::new()
        .route(
            "/object_info/CheckpointLoaderSimple",
            get(|| async {
                Json(json!({
                    "CheckpointLoaderSimple": {"input": {"required": {
                        "ckpt_name": [["demoA.safetensors", "demoB.safetensors"], {}]
                    }}}
                }))
            }),
        )
        .route(
            "/object_info/KSampler",
            get(|| async {
                Json(json!({
                    "KSampler": {"input": {"required": {
                        "sampler_name": [["euler_ancestral", "euler"], {}],
                        "scheduler": [["normal", "karras"], {}]
                    }}}
                }))
            }),
        )
        .route(
            "/object_info/LoraLoader",
            get(|| async {
                Json(json!({
                    "LoraLoader": {"input": {"required": {
                        "lora_name": [["SDXL/styleA.safetensors", "AnimaLora/cs/fengyao.safetensors"], {}]
                    }}}
                }))
            }),
        )
        .route(
            "/object_info/ResolutionSelector",
            get(mock_resolution_selector),
        )
        .route("/api/lm/loras/list", get(mock_lora_list))
        .route("/api/lm/previews", get(mock_preview))
        .route("/prompt", post(mock_prompt))
        .route("/history/{id}", get(mock_history))
        .route("/interrupt", post(mock_interrupt))
        .route("/view", get(mock_view))
        .with_state(mock);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock comfy");
    let addr = listener.local_addr().expect("mock addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("http://127.0.0.1:{}", addr.port())
}

async fn mock_lora_list(
    State(mock): State<MockComfy>,
    Query(query): Query<HashMap<String, String>>,
) -> Json<Value> {
    let page: i64 = query
        .get("page")
        .and_then(|value| value.parse().ok())
        .unwrap_or(1);
    if page > 1 {
        return Json(json!({"items": [], "total": 2, "page": page, "total_pages": 1}));
    }
    let loras_root = mock.fixtures_root.join("models").join("loras");
    let style_a = loras_root
        .join("SDXL")
        .join("styleA.safetensors")
        .to_string_lossy()
        .replace('\\', "/");
    let fengyao = loras_root
        .join("AnimaLora")
        .join("cs")
        .join("fengyao.safetensors")
        .to_string_lossy()
        .replace('\\', "/");
    Json(json!({
        "items": [
            {
                "model_name": "Style A",
                "file_name": "styleA.safetensors",
                "file_path": style_a,
                "folder": "SDXL",
                "base_model": "Illustrious",
                "preview_url": "/api/lm/previews?path=F%3A%2FstyleA.jpeg&v=1",
                "preview_nsfw_level": 0,
                "file_size": 123456,
                "tags": ["style"],
                "civitai": {"trainedWords": ["<lora:styleA:1>, styleA trigger, styleA"]}
            },
            {
                "model_name": "",
                "file_name": "fengyao.safetensors",
                "file_path": fengyao,
                "folder": "AnimaLora/cs",
                "base_model": "Anima",
                "preview_url": "https://civitai.com/x.jpg",
                "preview_nsfw_level": 16,
                "file_size": 999,
                "tags": [],
                "civitai": {"trainedWords": []}
            }
        ],
        "total": 2,
        "page": 1,
        "total_pages": 1
    }))
}

async fn mock_preview(Query(query): Query<HashMap<String, String>>) -> impl IntoResponse {
    if query.get("path").map(String::as_str) == Some("/api/lm/missing") {
        return (
            StatusCode::NOT_FOUND,
            [("content-type", "text/plain")],
            b"nope".to_vec(),
        );
    }
    (
        StatusCode::OK,
        [("content-type", "image/jpeg")],
        JPEG.to_vec(),
    )
}

async fn mock_resolution_selector(State(mock): State<MockComfy>) -> impl IntoResponse {
    if mock.missing_resolution_selector.load(Ordering::SeqCst) {
        return (StatusCode::NOT_FOUND, Json(json!({"error": "not found"})));
    }
    (
        StatusCode::OK,
        Json(json!({"ResolutionSelector": {"input": {"required": {}}}})),
    )
}

async fn mock_prompt(State(mock): State<MockComfy>, Json(body): Json<Value>) -> Json<Value> {
    *mock.last_prompt.lock().unwrap() = Some(body);
    let n = mock.prompt_counter.fetch_add(1, Ordering::SeqCst) + 1;
    Json(json!({"prompt_id": format!("p-{n}")}))
}

async fn mock_history(
    State(mock): State<MockComfy>,
    AxumPath(id): AxumPath<String>,
) -> Json<Value> {
    if mock.slow.load(Ordering::SeqCst) {
        return Json(json!({}));
    }
    Json(json!({
        id: {
            "status": {"status_str": "success", "completed": true, "messages": []},
            "outputs": {"9": {"images": [{
                "filename": "noobai_00001_.png",
                "subfolder": "NoobAI/2026-12-27",
                "type": "output"
            }]}}
        }
    }))
}

async fn mock_interrupt(State(mock): State<MockComfy>) -> Json<Value> {
    mock.interrupts.fetch_add(1, Ordering::SeqCst);
    Json(json!({}))
}

async fn mock_view(Query(query): Query<HashMap<String, String>>) -> impl IntoResponse {
    if query.get("filename").map(String::as_str) == Some("missing.png") {
        return (
            StatusCode::NOT_FOUND,
            [("content-type", "text/plain")],
            b"not found".to_vec(),
        );
    }
    (
        StatusCode::OK,
        [("content-type", "image/png")],
        PNG.to_vec(),
    )
}

async fn wait_job_done(app: &Router) -> Value {
    for _ in 0..100 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let job = get_json(app, "/api/gen/job").await;
        if job["job"]["status"] != "running" {
            return job;
        }
    }
    panic!("gen job did not finish in time");
}

// ── 测试 ───────────────────────────────────────────────────────────────

#[tokio::test]
async fn health_pools_search_static_and_redirects() {
    let root = tmp_root("static");
    let srv = server(&root, "", "", None);
    let app = noobai_router(srv.clone());

    // /api/health：结构体字段顺序与 Go 一致（_meta.settings 保序）
    let (status, headers, bytes) = send(&app, Method::GET, "/api/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        header(&headers, "content-type"),
        "application/json; charset=utf-8"
    );
    assert_eq!(header(&headers, "cache-control"), "no-store");
    let raw = String::from_utf8(bytes).unwrap();
    assert!(
        raw.starts_with(r#"{"_meta":{"settings":{"nsfw_level":"sfw","seed":-1,"tag_cap":"自动","base_prob":0.6,"#),
        "{raw}"
    );
    let health: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(health["ok"], true);
    assert_eq!(health["name"], "NoobAI_lib");
    assert_eq!(health["version"], "1.4.0");
    assert_eq!(health["counts"]["sections"], 15);
    assert_eq!(health["counts"]["options"], 3018);
    assert_eq!(health["counts"]["characters"], 754);
    assert_eq!(health["counts"]["artists"], 600);
    assert_eq!(health["counts"]["outfits"], 381);
    assert_eq!(health["counts"]["scenes"], 457);
    assert!(health["counts"]["character_index"].as_u64().unwrap() >= 14000);
    assert!(health["counts"]["artist_index"].as_u64().unwrap() >= 42000);
    assert_eq!(health["_meta"]["settings"]["appearance_follow"], true);
    assert_eq!(health["_meta"]["settings"]["artist_scope"], "curated");

    // /api/pools：_meta 在前，sections 内结构体字段保序
    let (_, _, bytes) = send(&app, Method::GET, "/api/pools", None).await;
    let raw = String::from_utf8(bytes).unwrap();
    assert!(
        raw.starts_with(r#"{"_meta":{"counters":{"fields":52,"options":3018,"sections":15},"schema":"noobai-lib/pools@1","version":"1.4.0"},"artist_styles":["随机","#),
        "{raw}"
    );
    let pools: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(pools["sections"].as_array().unwrap().len(), 15);
    assert_eq!(pools["sections"][0]["id"], "quality");
    assert_eq!(pools["levels"].as_array().unwrap().len(), 6);
    assert_eq!(
        pools["levels"][0],
        json!({"key": "sfw", "label": "全年龄", "num": 0})
    );
    assert_eq!(pools["quality_profiles"].as_array().unwrap().len(), 13);
    assert_eq!(pools["quality_profiles"][0]["name"], "NoobAI 标准");
    assert_eq!(pools["outfit_styles"].as_array().unwrap().len(), 15);
    assert_eq!(pools["artist_styles"].as_array().unwrap().len(), 8);
    assert_eq!(pools["tag_cap_choices"].as_array().unwrap().len(), 8);
    assert_key_order(
        &raw,
        r#""fields":[{"#,
        &[
            "key", "lab", "type", "req", "prob", "slot", "min", "max", "opts",
        ],
    );
    assert!(pools["sections"][0]["fields"][0]["opts"][0].is_array());

    // /api/characters / /api/artists / /api/outfits / /api/scenes
    let (_, _, bytes) = send(&app, Method::GET, "/api/characters", None).await;
    let raw = String::from_utf8(bytes).unwrap();
    assert!(raw.starts_with(r#"{"_meta":{"count":754,"schema":"noobai-lib/characters@1","version":"1.4.0","works":154},"characters":[{"tag":"#), "{raw}");
    assert_key_order(
        &raw,
        r#""characters":[{"#,
        &[
            "tag",
            "zh",
            "work",
            "work_zh",
            "level",
            "appearance",
            "outfit",
            "core",
        ],
    );
    let characters: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(characters["count"], 754);
    assert_eq!(characters["works"].as_array().unwrap().len(), 154);

    let (_, _, bytes) = send(&app, Method::GET, "/api/artists", None).await;
    let raw = String::from_utf8(bytes).unwrap();
    assert!(raw.starts_with(r#"{"_meta":{"count":600,"schema":"noobai-lib/artists@1","styles":6,"total_index_count":"#), "{raw}");
    assert_key_order(
        &raw,
        r#""artists":[{"#,
        &[
            "tag",
            "zh",
            "style",
            "desc",
            "post_count",
            "id",
            "pinyin_abbr",
            "aliases",
        ],
    );
    let artists: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(artists["count"], 600);
    assert_eq!(artists["styles"].as_array().unwrap().len(), 6);
    assert_eq!(artists["total_index"], artists["total_index_count"]);
    assert!(artists["total_index"].as_u64().unwrap() >= 42000);

    let outfits = get_json(&app, "/api/outfits").await;
    assert_eq!(outfits["count"], 381);
    assert!(!outfits["categories"].as_array().unwrap().is_empty());
    assert_eq!(outfits["_meta"]["active"], "");
    assert_eq!(
        outfits["_meta"]["overrides"],
        json!({"bottom": "", "top": ""})
    );

    let scenes = get_json(&app, "/api/scenes").await;
    assert_eq!(scenes["count"], 457);
    assert!(!scenes["groups"].as_array().unwrap().is_empty());

    // 搜索
    let res = get_json(&app, "/api/character_search?q=zl").await;
    assert_eq!(res["ok"], true);
    assert!(res["total"].as_u64().unwrap() >= 1);
    assert!(res["characters"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["tag"].as_str().unwrap_or("").contains("zhongli")));
    let res = get_json(&app, "/api/character_search?q=zzzzzz").await;
    assert_eq!(res["total"], 0);
    assert_eq!(res["characters"], json!([]));

    let res = get_json(&app, "/api/artist_search?q=wlop").await;
    assert!(res["total"].as_u64().unwrap() >= 1);
    assert_eq!(res["curated_count"], 600);
    let res = get_json(&app, "/api/artist_search?q=zzzzzz").await;
    assert_eq!(res["total"], 0);
    assert_eq!(res["artists"], Value::Null);

    let res = get_json(&app, "/api/artist_random?scope=curated").await;
    assert_eq!(res["ok"], true);
    assert!(!res["artist"]["tag"].as_str().unwrap().is_empty());
    let res = get_json(
        &app,
        "/api/artist_random?scope=curated&style=%E4%B8%8D%E5%AD%98%E5%9C%A8",
    )
    .await;
    assert_eq!(res["ok"], false);
    assert_eq!(res["error"], "未找到符合条件的画师");

    // artist_thumb：非法 ID / 磁盘缓存 / 内嵌资源
    let (status, headers, bytes) =
        send(&app, Method::GET, "/api/artist_thumb?id=..%2Fx", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        header(&headers, "content-type"),
        "text/plain; charset=utf-8"
    );
    assert_eq!(header(&headers, "x-content-type-options"), "nosniff");
    assert_eq!(String::from_utf8(bytes).unwrap(), "Invalid ID\n");

    let disk_dir = root.join("artist_thumbs");
    fs::create_dir_all(&disk_dir).unwrap();
    let disk_bytes: Vec<u8> = (0..600u32).map(|i| (i % 251) as u8).collect();
    fs::write(disk_dir.join("test-artist-p1.webp"), &disk_bytes).unwrap();
    let (status, headers, bytes) =
        send(&app, Method::GET, "/api/artist_thumb?id=test-artist", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "content-type"), "image/webp");
    assert_eq!(
        header(&headers, "cache-control"),
        "public, max-age=31536000, immutable"
    );
    assert_eq!(bytes, disk_bytes);

    let (status, headers, bytes) = send(
        &app,
        Method::GET,
        "/api/artist_thumb?id=qp_flapper-c5b38566cb",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "content-type"), "image/webp");
    assert!(bytes.starts_with(b"RIFF"), "embedded thumb should be webp");

    // 静态资源 / theme.js / 404
    let (status, headers, bytes) = send(&app, Method::GET, "/theme.js", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        header(&headers, "content-type"),
        "application/javascript; charset=utf-8"
    );
    assert_eq!(header(&headers, "cache-control"), "no-store");
    assert!(String::from_utf8_lossy(&bytes).contains("__noobaiThemeBridge"));

    let (status, headers, bytes) = send(&app, Method::GET, "/", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "content-type"), "text/html; charset=utf-8");
    assert_eq!(header(&headers, "cache-control"), "no-store");
    assert!(String::from_utf8_lossy(&bytes).contains("<html"));

    for uri in [
        "/presets/pools_appearance.json",
        "/presets",
        "/presets/",
        "/nope.js",
        "/api/unknown",
        "/api/health/",
    ] {
        let (status, headers, bytes) = send(&app, Method::GET, uri, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(
            header(&headers, "content-type"),
            "text/plain; charset=utf-8",
            "{uri}"
        );
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            "404 page not found\n",
            "{uri}"
        );
    }

    // 路径清理重定向：307 Temporary Redirect
    let (status, headers, bytes) = send(&app, Method::GET, "/api//health", None).await;
    assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(header(&headers, "location"), "/api/health");
    assert_eq!(header(&headers, "content-type"), "text/html; charset=utf-8");
    assert_eq!(
        String::from_utf8(bytes).unwrap(),
        "<a href=\"/api/health\">Temporary Redirect</a>.\n\n"
    );
    let (status, headers, bytes) = send(&app, Method::GET, "/js/../index.html", None).await;
    assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(header(&headers, "location"), "/index.html");
    assert_eq!(
        String::from_utf8(bytes).unwrap(),
        "<a href=\"/index.html\">Temporary Redirect</a>.\n\n"
    );
    let (status, headers, bytes) = send(&app, Method::POST, "/js/../index.html", Some("{}")).await;
    assert_eq!(status, StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(header(&headers, "location"), "/index.html");
    assert_eq!(header(&headers, "content-type"), "");
    assert!(bytes.is_empty());

    // 方法不允许
    let (status, headers, bytes) = send(&app, Method::PUT, "/api/state", Some("{}")).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        header(&headers, "content-type"),
        "text/plain; charset=utf-8"
    );
    assert_eq!(String::from_utf8(bytes).unwrap(), "method not allowed\n");
    let (status, _, _) = send(&app, Method::GET, "/api/roll", None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn state_settings_roll_and_assemble() {
    let root = tmp_root("state");
    let srv = server(&root, "", "", None);
    let app = noobai_router(srv);

    // state
    let (_, _, bytes) = send(&app, Method::GET, "/api/state", None).await;
    let raw = String::from_utf8(bytes).unwrap();
    assert!(
        raw.starts_with(r#"{"ok":true,"state":{"active_outfit":"","overrides":{"bottom":"","top":""},"char_favorites":[],"#),
        "{raw}"
    );
    let state: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(state["state"]["ui"], json!({}));

    let res = post_json(
        &app,
        "/api/state",
        r#"{"active_outfit":"sailor_uniform","overrides":{"top":"white shirt"},"char_favorites":["a","a","b"],"recent_chars":["1","2"],"ui":{"k":1,"nested":{"z":true}}}"#,
    )
    .await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["state"]["active_outfit"], "sailor_uniform");
    assert_eq!(
        res["state"]["overrides"],
        json!({"bottom": "", "top": "white shirt"})
    );
    assert_eq!(res["state"]["char_favorites"], json!(["a", "b"]));
    assert_eq!(res["state"]["recent_chars"], json!(["1", "2"]));
    assert_eq!(res["state"]["ui"], json!({"k": 1, "nested": {"z": true}}));
    assert_eq!(res["outfits"]["_meta"]["active"], "sailor_uniform");
    assert_eq!(res["outfits"]["_meta"]["overrides"]["top"], "white shirt");
    let raw = serde_json::to_string(&res).unwrap();
    assert!(raw.starts_with(r#"{"ok":true,"outfits":{"_meta":{"active":"sailor_uniform","count":381,"overrides":{"bottom":"","top":"white shirt"},"schema":"noobai-lib/outfits@1","version":"1.4.0"},"categories":"#), "{raw}");
    let saved = fs::read_to_string(root.join("noobai-state.json")).unwrap();
    assert!(saved.contains("\"active_outfit\": \"sailor_uniform\""));

    let res = post_json(&app, "/api/state", "null").await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["state"]["active_outfit"], "sailor_uniform");

    for body in ["{bad", "[]", ""] {
        let res = post_json(&app, "/api/state", body).await;
        assert_eq!(res["ok"], false, "{body}");
        assert!(
            res["error"].as_str().unwrap().starts_with("请求格式无效: "),
            "{body}"
        );
    }

    // settings
    let (_, _, bytes) = send(&app, Method::GET, "/api/settings", None).await;
    let raw = String::from_utf8(bytes).unwrap();
    assert!(
        raw.starts_with(r#"{"ok":true,"settings":{"nsfw_level":"sfw","seed":-1,"tag_cap":"自动","base_prob":0.6,"quality_profile":"NoobAI 标准","#),
        "{raw}"
    );
    let settings: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(settings["settings"]["appearance_follow"], true);
    assert_eq!(settings["settings"]["outfit_prob"], 60);
    assert_eq!(settings["settings"]["artist_scope"], "curated");

    let res = post_json(
        &app,
        "/api/settings",
        r#"{"nsfw_level":"suggestive","seed":42,"tag_cap":"32","base_prob":0.7,"quality_profile":"极简","extra_body":"smile","outfit_style":"校园","appearance_follow":false,"role_pick":true,"scene_pick":true,"pick_pool_mode":"scene","pick_pool_ids":"sc_cafe_window","appearance_mode":"仅发色瞳色","negative_profile":"WAI 官方","negative_extra":"foo","rating_tag":false,"outfit_prob":80,"avoid_repeat":true,"artist_pick":true,"artist_style":"唯美厚涂","selected_artists":"wlop","force_artist":"ciloranko","artist_scope":"all","selected_roles":"kafka","weights_json":"{\"options\":{\"hair.color|silver hair\":3}}","lock_fields":"hair.color","disabled_sections":"style"}"#,
    )
    .await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["settings"]["nsfw_level"], "suggestive");
    assert_eq!(res["settings"]["seed"], 42);
    assert_eq!(res["settings"]["base_prob"], 0.7);
    assert_eq!(res["settings"]["appearance_follow"], false);
    assert_eq!(res["settings"]["artist_scope"], "all");
    assert_eq!(res["settings"]["outfit_prob"], 80);
    assert!(root.join("noobai-settings.json").exists());

    let res = post_json(&app, "/api/settings", "{}").await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["settings"]["nsfw_level"], "sfw");
    assert_eq!(res["settings"]["seed"], 0);
    assert_eq!(res["settings"]["tag_cap"], "自动");
    assert_eq!(res["settings"]["quality_profile"], "NoobAI 标准");
    assert_eq!(res["settings"]["artist_scope"], "curated");
    assert_eq!(res["settings"]["appearance_follow"], false);

    let res = post_json(&app, "/api/settings", "null").await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["settings"]["seed"], 0);
    assert_eq!(res["settings"]["nsfw_level"], "sfw");

    for body in ["{bad", r#"{"seed":"abc"}"#] {
        let res = post_json(&app, "/api/settings", body).await;
        assert_eq!(res["ok"], false, "{body}");
        assert!(
            res["error"].as_str().unwrap().starts_with("请求格式无效: "),
            "{body}"
        );
    }
    let (status, _, _) = send(&app, Method::PUT, "/api/settings", Some("{}")).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);

    let res = post_json(
        &app,
        "/api/settings",
        r#"{"nsfw_level":"sfw","seed":1234,"tag_cap":"自动","base_prob":0.6,"quality_profile":"NoobAI 标准","extra_body":"","outfit_style":"随机","appearance_follow":true,"role_pick":false,"scene_pick":false,"pick_pool_mode":"","pick_pool_ids":"","appearance_mode":"完整核心","negative_profile":"自动（按档位）","negative_extra":"","rating_tag":true,"outfit_prob":60,"avoid_repeat":false,"artist_pick":false,"artist_style":"随机","selected_artists":"","force_artist":"","artist_scope":"curated","selected_roles":"","weights_json":"","lock_fields":"","disabled_sections":""}"#,
    )
    .await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["settings"]["seed"], 1234);

    // roll
    let (_, _, bytes) = send(&app, Method::POST, "/api/roll", Some(r#"{"seed":1}"#)).await;
    let raw = String::from_utf8(bytes).unwrap();
    assert!(raw.starts_with(r#"{"chunks":"#), "{raw}");
    let roll: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(roll["ok"], true);
    assert_eq!(roll["level"], "sfw");
    assert!(!roll["text"].as_str().unwrap().is_empty());
    assert!(roll["tags"].is_array());
    assert!(roll["picked"].is_object());
    assert!(roll["report"].is_object());
    assert!(roll["report"]["checks"].is_array());
    assert!(roll["negative"].is_string());
    let roll2 = post_json(&app, "/api/roll", r#"{"seed":1}"#).await;
    assert_eq!(roll["text"], roll2["text"]);
    for body in ["{bad", "[]"] {
        let res = post_json(&app, "/api/roll", body).await;
        assert_eq!(res["ok"], false, "{body}");
        assert!(
            res["error"].as_str().unwrap().starts_with("请求格式无效: "),
            "{body}"
        );
    }

    // assemble
    let res = post_json(
        &app,
        "/api/assemble",
        r#"{"main":"1girl, solo","supplement":"red eyes, 1girl","mode":"合并去重"}"#,
    )
    .await;
    assert_eq!(res["ok"], true);
    let text = res["text"].as_str().unwrap();
    assert!(
        text.contains("1girl") && text.contains("red eyes"),
        "{text}"
    );
    assert_eq!(text.matches("1girl").count(), 1, "{text}");
    let res = post_json(&app, "/api/assemble", "null").await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["text"], "");
    let (status, _, _) = send(&app, Method::GET, "/api/assemble", None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn gen_flow_with_mock_comfy() {
    let root = tmp_root("gen");
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(".scratch")
        .join("noobai-fixtures");
    let loras_root = root.join("models").join("loras");
    fs::create_dir_all(loras_root.join("SDXL")).unwrap();
    fs::create_dir_all(loras_root.join("AnimaLora").join("cs")).unwrap();
    fs::copy(
        fixtures.join("styleA.safetensors"),
        loras_root.join("SDXL").join("styleA.safetensors"),
    )
    .unwrap();
    fs::copy(
        fixtures.join("fengyao.safetensors"),
        loras_root
            .join("AnimaLora")
            .join("cs")
            .join("fengyao.safetensors"),
    )
    .unwrap();
    let mock = MockComfy {
        fixtures_root: Arc::new(root.clone()),
        ..Default::default()
    };
    let comfy_url = start_mock_comfy(mock.clone()).await;
    let opened: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let opened_clone = opened.clone();
    let open_url: OpenUrl = Arc::new(move |target: &str| {
        opened_clone.lock().unwrap().push(target.to_owned());
        Ok(())
    });
    let srv = server(&root, &comfy_url, "http://127.0.0.1:5999/", Some(open_url));
    let app = noobai_router(srv);

    // gen options
    let (_, _, bytes) = send(&app, Method::GET, "/api/gen/options", None).await;
    let raw = String::from_utf8(bytes).unwrap();
    assert!(
        raw.starts_with(r#"{"can_open_images":true,"checkpoints":["demoA.safetensors","demoB.safetensors"],"comfy":true,"loras":["SDXL/styleA.safetensors","AnimaLora/cs/fengyao.safetensors"],"ok":true,"samplers":["euler_ancestral","euler"],"schedulers":["normal","karras"],"settings":{"checkpoint":"","width":816,"height":1216,"resolution":{"aspectRatio":"2:3 (Portrait Photo)","megapixels":0.95,"multiple":16},"#),
        "{raw}"
    );
    let options: Value = serde_json::from_str(&raw).unwrap();
    assert!(options.get("error").is_none());
    assert_eq!(options["settings"]["seed"], -1);
    let options2 = get_json(&app, "/api/gen/options?refresh=1").await;
    assert_eq!(options, options2);
    let (status, _, _) = send(&app, Method::POST, "/api/gen/options", Some("{}")).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);

    // gen loras
    let (_, _, bytes) = send(&app, Method::GET, "/api/gen/loras", None).await;
    let raw = String::from_utf8(bytes).unwrap();
    assert!(
        raw.starts_with(r#"{"comfy":true,"items":[{"name":"SDXL/styleA.safetensors","display_name":"Style A","base_model":"Illustrious","folder":"SDXL","size":123456,"preview":"/api/gen/lora-preview?path="#),
        "{raw}"
    );
    let loras: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(loras["ok"], true);
    assert_eq!(loras["total"], 2);
    assert_eq!(loras["items"][0]["nsfw_level"], 0);
    assert_eq!(
        loras["items"][0]["trigger_words"],
        json!(["styleA trigger", "styleA"])
    );
    assert_eq!(
        loras["items"][1]["name"],
        "AnimaLora/cs/fengyao.safetensors"
    );
    assert_eq!(loras["items"][1]["display_name"], "fengyao.safetensors");
    assert_eq!(loras["items"][1]["base_model"], "Anima");
    assert_eq!(loras["items"][1]["folder"], "AnimaLora/cs");
    assert_eq!(loras["items"][1]["size"], 999);
    assert_eq!(loras["items"][1]["nsfw_level"], 16);
    assert_eq!(loras["items"][1]["trigger_words"], json!([]));
    let loras2 = get_json(&app, "/api/gen/loras?refresh=1").await;
    assert_eq!(loras, loras2);

    // lora preview
    let preview_path = loras["items"][0]["preview"].as_str().unwrap();
    let (status, headers, bytes) = send(&app, Method::GET, preview_path, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "content-type"), "image/jpeg");
    assert_eq!(header(&headers, "cache-control"), "public, max-age=86400");
    assert_eq!(bytes, JPEG);
    let (status, _, bytes) = send(
        &app,
        Method::GET,
        "/api/gen/lora-preview?path=%2Fother",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(String::from_utf8(bytes).unwrap(), "path 无效\n");
    let (status, _, bytes) = send(
        &app,
        Method::GET,
        "/api/gen/lora-preview?path=%2Fapi%2Flm%2Fmissing",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(String::from_utf8(bytes).unwrap(), "404 Not Found\n");

    // lora words
    let res = get_json(&app, "/api/gen/lora-words?name=SDXL%2FstyleA.safetensors").await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["name"], "SDXL/styleA.safetensors");
    assert_eq!(res["trigger_words"], json!(["styleA trigger", "styleA"]));
    let res = get_json(
        &app,
        "/api/gen/lora-words?name=AnimaLora%2Fcs%2Ffengyao.safetensors",
    )
    .await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["trigger_words"], json!(["fengyao"]));
    let res = get_json(&app, "/api/gen/lora-words?name=nope").await;
    assert_eq!(res["ok"], false);
    assert_eq!(res["error"], "未在 LoRA 管理器中找到该文件");
    assert_eq!(res["trigger_words"], Value::Null);
    let (status, _, bytes) = send(&app, Method::GET, "/api/gen/lora-words", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(String::from_utf8(bytes).unwrap(), "缺少 name\n");
    let (status, _, _) = send(&app, Method::POST, "/api/gen/lora-words?name=x", Some("{}")).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);

    // gen settings
    let (_, _, bytes) = send(&app, Method::GET, "/api/gen/settings", None).await;
    let raw = String::from_utf8(bytes).unwrap();
    assert!(
        raw.starts_with(r#"{"ok":true,"settings":{"checkpoint":"","width":816,"height":1216,"resolution":{"aspectRatio":"2:3 (Portrait Photo)","megapixels":0.95,"multiple":16},"steps":28,"cfg":5.5,"sampler":"euler_ancestral","scheduler":"normal","seed":-1,"hires_enabled":false,"hires_scale":1.5,"hires_steps":12,"hires_denoise":0.5,"hires_sampler":"","negative_extra":"","repeat":1,"loras":[]}}"#),
        "{raw}"
    );
    let res = post_json(
        &app,
        "/api/gen/settings",
        r#"{"checkpoint":"demoB.safetensors","width":100,"height":5000,"steps":0,"cfg":-3,"hires_scale":9,"hires_denoise":3,"repeat":99,"loras":[{"name":"a","strength":9,"clip_strength":-9},{"name":"a"},{"name":"b","strength":0.5,"clip_strength":0.5,"trigger_words":" x ","auto_trigger":true,"disabled":true}]}"#,
    )
    .await;
    assert_eq!(res["ok"], true);
    let s = &res["settings"];
    assert_eq!(s["checkpoint"], "demoB.safetensors");
    assert_eq!(s["resolution"]["aspectRatio"], "9:16 (Portrait Widescreen)");
    assert_eq!(s["resolution"]["megapixels"], 2.2);
    assert_eq!(s["resolution"]["multiple"], 16);
    assert_eq!(s["width"], 1136);
    assert_eq!(s["height"], 2032);
    assert_eq!(s["steps"], 28);
    assert_eq!(s["cfg"], 0);
    assert_eq!(s["sampler"], "euler_ancestral");
    assert_eq!(s["scheduler"], "normal");
    assert_eq!(s["seed"], 0);
    assert_eq!(s["hires_scale"], 2);
    assert_eq!(s["hires_denoise"], 1);
    assert_eq!(s["repeat"], 12);
    assert_eq!(s["loras"].as_array().unwrap().len(), 2);
    assert_eq!(
        s["loras"][0],
        json!({"name": "a", "strength": 2, "clip_strength": -2, "trigger_words": "", "auto_trigger": false})
    );
    assert_eq!(
        s["loras"][1],
        json!({"name": "b", "strength": 0.5, "clip_strength": 0.5, "trigger_words": "x", "auto_trigger": true, "disabled": true})
    );
    assert!(root.join("noobai-generation.json").exists());

    let res = post_json(&app, "/api/gen/settings", "null").await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["settings"]["checkpoint"], "");
    assert_eq!(
        res["settings"]["resolution"]["aspectRatio"],
        "2:3 (Portrait Photo)"
    );
    assert_eq!(res["settings"]["resolution"]["megapixels"], 0.95);
    assert_eq!(res["settings"]["resolution"]["multiple"], 16);
    assert_eq!(res["settings"]["width"], 816);
    assert_eq!(res["settings"]["height"], 1216);
    assert_eq!(res["settings"]["steps"], 28);
    assert_eq!(res["settings"]["cfg"], 0);
    assert_eq!(res["settings"]["seed"], 0);
    assert_eq!(res["settings"]["hires_scale"], 1.5);
    assert_eq!(res["settings"]["hires_denoise"], 0.5);
    assert_eq!(res["settings"]["repeat"], 1);
    assert_eq!(res["settings"]["loras"], json!([]));

    let res = post_json(
        &app,
        "/api/gen/settings",
        r#"{"resolution":{"aspectRatio":"1:1 (Square)","megapixels":1.0,"multiple":16}}"#,
    )
    .await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["settings"]["resolution"]["aspectRatio"], "1:1 (Square)");
    assert_eq!(res["settings"]["width"], 1024);
    assert_eq!(res["settings"]["height"], 1024);

    let res = post_json(&app, "/api/gen/settings", "{bad").await;
    assert_eq!(res["ok"], false);
    assert!(res["error"].as_str().unwrap().starts_with("请求格式无效: "));
    let (status, _, _) = send(&app, Method::PUT, "/api/gen/settings", Some("{}")).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);

    let res = post_json(
        &app,
        "/api/gen/settings",
        r#"{"checkpoint":"demoA.safetensors","width":832,"height":1216,"steps":28,"cfg":5.5,"sampler":"euler_ancestral","scheduler":"normal","seed":1234,"hires_enabled":false,"hires_scale":1.5,"hires_steps":12,"hires_denoise":0.5,"hires_sampler":"","negative_extra":"","repeat":1,"loras":[]}"#,
    )
    .await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["settings"]["seed"], 1234);
    assert_eq!(
        res["settings"]["resolution"]["aspectRatio"],
        "2:3 (Portrait Photo)"
    );
    assert_eq!(res["settings"]["width"], 816);
    assert_eq!(res["settings"]["height"], 1216);

    // gen job idle
    let job = get_json(&app, "/api/gen/job").await;
    assert_eq!(job["ok"], true);
    assert_eq!(job["job"]["status"], "idle");
    assert_eq!(job["job"]["images"], json!([]));

    // gen start
    let (_, _, bytes) = send(
        &app,
        Method::POST,
        "/api/gen/start",
        Some(r#"{"repeat":2,"seed":777,"negative":"bad hands"}"#),
    )
    .await;
    let raw = String::from_utf8(bytes).unwrap();
    assert!(
        raw.starts_with(r#"{"job":{"done":0,"error":"","id":"noobai-"#),
        "{raw}"
    );
    let start: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(start["ok"], true);
    assert_eq!(start["job"]["status"], "running");
    assert_eq!(start["job"]["total"], 2);
    assert_eq!(start["job"]["message"], "准备生成");
    assert_eq!(start["job"]["images"], json!([]));

    let done = wait_job_done(&app).await;
    assert_eq!(done["job"]["status"], "done");
    assert_eq!(done["job"]["done"], 2);
    assert_eq!(done["job"]["total"], 2);
    assert_eq!(done["job"]["message"], "生成完成，共 2 张");
    let (_, _, bytes) = send(&app, Method::GET, "/api/gen/job", None).await;
    let raw = String::from_utf8(bytes).unwrap();
    assert_key_order(
        &raw,
        r#""images":[{"#,
        &[
            "filename",
            "subfolder",
            "type",
            "url",
            "seed",
            "prompt",
            "negative",
            "prompt_id",
        ],
    );
    let images = done["job"]["images"].as_array().unwrap();
    assert_eq!(images.len(), 2);
    assert_eq!(images[0]["filename"], "noobai_00001_.png");
    assert_eq!(images[0]["subfolder"], "NoobAI/2026-12-27");
    assert_eq!(images[0]["type"], "output");
    assert_eq!(
        images[0]["url"],
        "/api/gen/image?filename=noobai_00001_.png&subfolder=NoobAI%2F2026-12-27&type=output"
    );
    assert_eq!(images[0]["seed"], 777);
    assert!(!images[0]["prompt"].as_str().unwrap().is_empty());
    assert_eq!(images[0]["negative"], "bad hands");
    assert_eq!(images[0]["prompt_id"], "p-1");
    assert_eq!(images[1]["seed"], 777);
    assert_eq!(images[1]["prompt_id"], "p-2");
    assert_eq!(mock.prompt_counter.load(Ordering::SeqCst), 2);
    let last_prompt = mock.last_prompt.lock().unwrap().clone().unwrap();
    assert!(last_prompt["prompt"]
        .as_object()
        .unwrap()
        .values()
        .any(|node| node["class_type"] == "ResolutionSelector"));

    // 覆盖值不写回设置
    let settings = get_json(&app, "/api/gen/settings").await;
    assert_eq!(settings["settings"]["seed"], 1234);
    assert_eq!(settings["settings"]["repeat"], 1);

    // interrupt idle
    let res = post_json(&app, "/api/gen/interrupt", "{}").await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["job"]["status"], "done");
    assert_eq!(mock.interrupts.load(Ordering::SeqCst), 0);

    // gen image
    let (status, headers, bytes) = send(
        &app,
        Method::GET,
        "/api/gen/image?filename=noobai_00001_.png&subfolder=NoobAI%2F2026-12-27&type=output",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "content-type"), "image/png");
    assert_eq!(header(&headers, "cache-control"), "public, max-age=86400");
    assert_eq!(bytes, PNG);
    let (status, _, _) = send(
        &app,
        Method::GET,
        "/api/gen/image?filename=noobai_00001_.png&subfolder=NoobAI%2F2026-12-27",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, bytes) = send(&app, Method::GET, "/api/gen/image", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(String::from_utf8(bytes).unwrap(), "缺少 filename\n");
    let (status, _, bytes) = send(
        &app,
        Method::GET,
        "/api/gen/image?filename=a.png&type=bad",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(String::from_utf8(bytes).unwrap(), "type 无效\n");
    let (status, _, bytes) = send(
        &app,
        Method::GET,
        "/api/gen/image?filename=missing.png",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(String::from_utf8(bytes)
        .unwrap()
        .starts_with("ComfyUI 图片读取失败: HTTP 404"));

    // open-images（注入 open_url）
    let res = post_json(&app, "/api/gen/open-images", "{}").await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["url"], "http://127.0.0.1:5999?dir=NoobAI");
    assert_eq!(
        opened.lock().unwrap().as_slice(),
        ["http://127.0.0.1:5999?dir=NoobAI"]
    );
    let (status, _, _) = send(&app, Method::GET, "/api/gen/open-images", None).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    let (status, _, _) = send(&app, Method::POST, "/api/gen/job", Some("{}")).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);

    // gen start 错误与空 body
    let res = post_json(&app, "/api/gen/start", "{bad").await;
    assert_eq!(res["ok"], false);
    assert!(res["error"].as_str().unwrap().starts_with("请求格式无效: "));
    let res = post_json(&app, "/api/gen/start", "").await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["job"]["status"], "running");
    assert_eq!(res["job"]["total"], 1);
    let done = wait_job_done(&app).await;
    assert_eq!(done["job"]["status"], "done");
    assert_eq!(done["job"]["done"], 1);
    let images = done["job"]["images"].as_array().unwrap();
    assert_eq!(images.len(), 3);
    assert_eq!(images[2]["seed"], 1234);
    assert_eq!(images[2]["prompt_id"], "p-3");
}

/// 移植 Go `generation_test.go` 的 `TestLoadGenOptions` / `TestLoadGenOptionsDegraded`。
#[tokio::test]
async fn gen_options_and_degraded() {
    let root = tmp_root("genopts");
    let mock = MockComfy::default();
    let comfy_url = start_mock_comfy(mock).await;
    let srv = server(&root, &comfy_url, "", None);
    let app = noobai_router(srv);
    let options = get_json(&app, "/api/gen/options?refresh=1").await;
    assert_eq!(options["ok"], true);
    assert_eq!(options["comfy"], true);
    assert_eq!(
        options["checkpoints"],
        json!(["demoA.safetensors", "demoB.safetensors"])
    );
    assert_eq!(options["samplers"], json!(["euler_ancestral", "euler"]));
    assert_eq!(options["schedulers"], json!(["normal", "karras"]));
    assert_eq!(
        options["loras"],
        json!([
            "SDXL/styleA.safetensors",
            "AnimaLora/cs/fengyao.safetensors"
        ])
    );
    assert!(options.get("error").is_none());

    // 上游 404（ComfyUI 不可用）→ 返回错误
    let root = tmp_root("genopts-degraded");
    let dead = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_url = format!("http://127.0.0.1:{}", dead.local_addr().unwrap().port());
    drop(dead);
    let srv = server(&root, &dead_url, "", None);
    let app = noobai_router(srv);
    let options = get_json(&app, "/api/gen/options?refresh=1").await;
    assert_eq!(options["ok"], true);
    assert_eq!(options["comfy"], false);
    assert!(options["error"].is_string(), "{options}");
}

#[tokio::test]
async fn gen_running_interrupt_and_unavailable() {
    // 慢 mock：/history 一直返回 {}，作业停在 running 直到 interrupt
    let root = tmp_root("slow");
    let mock = MockComfy::default();
    mock.slow.store(true, Ordering::SeqCst);
    let comfy_url = start_mock_comfy(mock.clone()).await;
    let srv = server(&root, &comfy_url, "", None);
    let app = noobai_router(srv);

    let res = post_json(&app, "/api/gen/start", r#"{"repeat":1,"seed":5}"#).await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["job"]["status"], "running");

    let res = post_json(&app, "/api/gen/start", "{}").await;
    assert_eq!(res["ok"], false);
    assert_eq!(res["error"], "正在生成中，请先停止");
    assert_eq!(res["job"]["status"], "running");

    let res = post_json(&app, "/api/gen/interrupt", "{}").await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["job"]["message"], "正在停止…");
    assert_eq!(mock.interrupts.load(Ordering::SeqCst), 1);

    let done = wait_job_done(&app).await;
    assert_eq!(done["job"]["status"], "stopped");
    assert_eq!(done["job"]["done"], 0);
    assert_eq!(done["job"]["message"], "已停止（完成 0/1）");

    let res = post_json(&app, "/api/gen/interrupt", "{}").await;
    assert_eq!(res["ok"], true);
    assert_eq!(res["job"]["status"], "stopped");
    assert_eq!(mock.interrupts.load(Ordering::SeqCst), 1);

    // 未配置 ComfyUI
    let root = tmp_root("nocomfy");
    let srv = server(&root, "", "http://127.0.0.1:5999/", None);
    let app = noobai_router(srv);

    let options = get_json(&app, "/api/gen/options").await;
    assert_eq!(options["ok"], true);
    assert_eq!(options["comfy"], false);
    assert_eq!(options["error"], "未配置 ComfyUI 地址");
    assert_eq!(options["checkpoints"], json!([]));
    assert_eq!(options["settings"]["checkpoint"], "");

    let loras = get_json(&app, "/api/gen/loras").await;
    assert_eq!(loras["ok"], true);
    assert_eq!(loras["comfy"], false);
    assert_eq!(loras["total"], 0);
    assert_eq!(loras["items"], json!([]));
    assert_eq!(loras["error"], "ComfyUI 未返回 LoRA 列表");

    let res = post_json(&app, "/api/gen/start", "{}").await;
    assert_eq!(res["ok"], false);
    assert_eq!(res["error"], "ComfyUI 不可用：未配置 ComfyUI 地址");

    let (status, _, bytes) = send(&app, Method::GET, "/api/gen/image?filename=a.png", None).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(String::from_utf8(bytes).unwrap(), "ComfyUI 未配置\n");
    let (status, _, bytes) = send(
        &app,
        Method::GET,
        "/api/gen/lora-preview?path=%2Fapi%2Flm%2Fx",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(String::from_utf8(bytes).unwrap(), "ComfyUI 未配置\n");

    // open-images：未配置打开方式
    let res = post_json(&app, "/api/gen/open-images", "{}").await;
    assert_eq!(res["ok"], false);
    assert_eq!(res["error"], "打开图片管理失败: 未配置打开方式");

    // open-images：打开失败
    let root = tmp_root("openfail");
    let open_url: OpenUrl = Arc::new(|_target: &str| Err("boom".to_owned()));
    let srv = server(&root, "", "http://127.0.0.1:5999/", Some(open_url));
    let app = noobai_router(srv);
    let res = post_json(&app, "/api/gen/open-images", "{}").await;
    assert_eq!(res["ok"], false);
    assert_eq!(res["error"], "打开图片管理失败: boom");

    // open-images：图片管理服务未启动
    let root = tmp_root("noimgmgr");
    let srv = server(&root, "", "", None);
    let app = noobai_router(srv);
    let res = post_json(&app, "/api/gen/open-images", "{}").await;
    assert_eq!(res["ok"], false);
    assert_eq!(res["error"], "图片管理服务未启动");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn gen_falls_back_when_resolution_selector_missing() {
    let root = tmp_root("resolution-fallback");
    let mock = MockComfy::default();
    mock.missing_resolution_selector
        .store(true, Ordering::SeqCst);
    let comfy = start_mock_comfy(mock.clone()).await;
    let srv = server(&root, &comfy, "", None);
    let app = noobai_router(srv);
    let res = post_json(&app, "/api/gen/start", r#"{"repeat":1,"seed":5}"#).await;
    assert_eq!(res["ok"], true);
    let done = wait_job_done(&app).await;
    assert_eq!(done["job"]["status"], "done");
    let last_prompt = mock.last_prompt.lock().unwrap().clone().unwrap();
    let prompt = last_prompt["prompt"].as_object().unwrap();
    assert!(prompt
        .values()
        .all(|node| node["class_type"] != "ResolutionSelector"));
    let latent = prompt
        .values()
        .find(|node| node["class_type"] == "EmptyLatentImage")
        .unwrap();
    assert_eq!(latent["inputs"]["width"], 816);
    assert_eq!(latent["inputs"]["height"], 1216);
}

fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((width, height))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "真实提交：需要 ComfyUI 在 127.0.0.1:8188 运行"]
async fn real_gen_resolution_selector() {
    let root = tmp_root("real-gen");
    let comfy_url = std::env::var("COMFYUI_URL")
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:8188".to_owned());
    let srv = server(&root, &comfy_url, "http://127.0.0.1:5999/", None);
    let app = noobai_router(srv);
    let options = get_json(&app, "/api/gen/options").await;
    assert_eq!(options["comfy"], true, "ComfyUI 未连接：{options}");
    let checkpoints: Vec<String> = options["checkpoints"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let checkpoint = checkpoints
        .iter()
        .find(|name| {
            let lower = name.to_lowercase();
            lower.contains("illustrious") || lower.contains("noob")
        })
        .or_else(|| checkpoints.first())
        .cloned()
        .expect("没有可用 checkpoint");
    let body = json!({
        "checkpoint": checkpoint,
        "resolution": {
            "aspectRatio": "3:4 (Portrait Standard)",
            "megapixels": 0.25,
            "multiple": 16
        },
        "steps": 6,
        "cfg": 5.5,
        "sampler": "euler_ancestral",
        "scheduler": "normal",
        "seed": 123,
        "hires_enabled": false,
        "negative_extra": "",
        "repeat": 1,
        "loras": []
    });
    let res = post_json(&app, "/api/gen/settings", &body.to_string()).await;
    assert_eq!(res["ok"], true, "{res}");
    assert_eq!(res["settings"]["width"], 448);
    assert_eq!(res["settings"]["height"], 592);
    let start = post_json(&app, "/api/gen/start", "{}").await;
    assert_eq!(start["ok"], true, "{start}");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(900);
    let done = loop {
        let job = get_json(&app, "/api/gen/job").await;
        let status = job["job"]["status"].as_str().unwrap_or("");
        if status != "running" {
            break job;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("NoobAI 真实生成超时：{job}");
        }
        tokio::time::sleep(Duration::from_millis(1000)).await;
    };
    assert_eq!(done["job"]["status"], "done", "{done}");
    let images = done["job"]["images"].as_array().expect("images");
    assert!(!images.is_empty(), "NoobAI 没有输出图：{done}");
    let url = images[0]["url"].as_str().expect("image url");
    let (status, headers, bytes) = send(&app, Method::GET, url, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "content-type"), "image/png");
    let (w, h) = png_dimensions(&bytes).expect("解析 PNG 尺寸失败");
    assert_eq!((w, h), (448, 592), "NoobAI 输出尺寸");
    eprintln!("[NoobAI 分辨率] {} -> {w}x{h}", images[0]["filename"]);
}
