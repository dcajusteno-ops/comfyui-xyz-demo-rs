//! 路由装配（对齐 `main.go` 的 `buildMux` 中 S1.0–S1.3 覆盖的部分）：
//! `/api/ui-state`、`/api/notes`、`/api/prompts`、`/xyz/wildcards`、`/xyz/fs/folders`、
//! `/xyz/window/appearance`、`/xyz/theme/wallpaper`、`/xyz/anima/image`、`/xyz/launcher`、
//! `/xyz/images/*` + 外置图片管理服务、`/comfy/*`、`/wildcards/*`、静态兜底。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, FromRequestParts, Request, State};
use axum::http::{header, StatusCode};
use axum::response::Response;
use axum::routing::any;
use axum::Router;

use crate::anima_image;
use crate::fs_browse;
use crate::imagemgr::{ImageHandler, ImageService, RecycleBin};
use crate::launcher::LauncherStore;
use crate::media::{self, MediaManager};
use crate::mobile::{self, GenManager, SyncManager};
use crate::noobai::{NoobaiService, OpenUrl};
use crate::notes;
use crate::prompts;
use crate::proxy::{AliyunProxy, ComfyProxy};
use crate::static_files;
use crate::storage::WriteQueue;
use crate::theme::ThemeStore;
use crate::uistate::UiStateStore;
use crate::wildcards;
use crate::window::{self, WindowChrome};

#[derive(Clone)]
pub struct AppConfig {
    pub root: PathBuf,
    pub comfy_url: String,
    pub in_memory: bool,
    /// 桌面窗口外观施加器；`None` 表示浏览器模式（`/xyz/window/appearance` 返回 `desktop:false`）。
    pub chrome: Option<Arc<dyn WindowChrome>>,
    /// 回收站实现（`xyz-app` 注入 `xyz-platform::recycle`）；`None` 时删除接口按非 Windows 语义逐条报错。
    pub recycle_bin: Option<Arc<dyn RecycleBin>>,
    /// 是否启动外置图片管理服务（127.0.0.1:9124–9133）；测试默认关闭。
    pub image_service: bool,
    /// `/proxy/aliyun/*` 反代目标（Go 固定 `https://mt.cn-hangzhou.aliyuncs.com`；测试可指向 mock）。
    pub aliyun_url: String,
    /// 本机 LAN IP 提供者（`xyz-app` 注入 `xyz-platform::net::lan_ip`；`None` 用 UDP 兜底）。
    pub lan_ip: Option<Arc<dyn Fn() -> String + Send + Sync>>,
    /// 是否启动 NoobAI 独立服务（127.0.0.1:9135–9145）；测试默认关闭。
    pub noobai_service: bool,
    /// 打开外部地址（`/api/gen/open-images` 用；`xyz-app` 注入 `xyz-platform::shell::open_external_local`）。
    pub open_url: Option<OpenUrl>,
}

impl AppConfig {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            comfy_url: std::env::var("COMFYUI_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:8188".to_owned()),
            in_memory: std::env::var("DSH_E2E").map(|v| v == "1").unwrap_or(false),
            chrome: None,
            recycle_bin: None,
            image_service: true,
            aliyun_url: xyz_comfy::proxy::ALIYUN_TARGET.to_owned(),
            lan_ip: None,
            noobai_service: true,
            open_url: None,
        }
    }
}

pub struct AppState {
    pub root: PathBuf,
    pub in_memory: bool,
    pub queue: Arc<WriteQueue>,
    pub ui_state: Arc<UiStateStore>,
    pub comfy: Arc<ComfyProxy>,
    pub chrome: Option<Arc<dyn WindowChrome>>,
    pub http: reqwest::Client,
    pub theme: Arc<ThemeStore>,
    pub launcher: Arc<LauncherStore>,
    pub image: Arc<ImageHandler>,
    pub image_service: Option<Arc<ImageService>>,
    pub media: Arc<MediaManager>,
    pub aliyun: Arc<AliyunProxy>,
    pub mobile_sync: Arc<SyncManager>,
    pub mobile_gen: Arc<GenManager>,
    pub noobai: Option<Arc<NoobaiService>>,
}

pub fn build_router(config: AppConfig) -> Router {
    if let Err(err) = wildcards::seed_wildcards(&config.root) {
        eprintln!("[server] seed wildcards: {err}");
    }
    let queue = Arc::new(WriteQueue::new());
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .expect("build reqwest client");
    let ui_state = Arc::new(UiStateStore::new(
        config.root.clone(),
        queue.clone(),
        config.in_memory,
    ));
    let mut image = ImageHandler::new(config.root.clone(), config.comfy_url.clone());
    if let Some(recycle) = config.recycle_bin.clone() {
        image = image.with_recycle_bin(recycle);
    }
    let image = Arc::new(image);
    let image_service = if config.image_service {
        let service = Arc::new(ImageService::new(image.clone(), Some(ui_state.clone())));
        let url = service.start();
        image.set_service_url(url);
        Some(service)
    } else {
        None
    };
    let noobai = if config.noobai_service {
        match NoobaiService::new(
            config.root.clone(),
            &config.comfy_url,
            image.service_url(),
            config.open_url.clone(),
        ) {
            Ok(service) => {
                service.start();
                Some(Arc::new(service))
            }
            Err(err) => {
                eprintln!("noobai service init: {err}");
                None
            }
        }
    } else {
        None
    };
    let state = Arc::new(AppState {
        root: config.root.clone(),
        in_memory: config.in_memory,
        queue: queue.clone(),
        ui_state,
        comfy: Arc::new(ComfyProxy::new(&config.comfy_url)),
        chrome: config.chrome.clone(),
        http,
        theme: Arc::new(ThemeStore::new(config.root.clone(), config.in_memory)),
        launcher: Arc::new(LauncherStore::new(config.root.clone(), queue)),
        image,
        image_service,
        media: Arc::new(MediaManager::new(config.comfy_url.clone())),
        aliyun: Arc::new(AliyunProxy::with_target(&config.aliyun_url)),
        mobile_sync: SyncManager::new(
            &config.comfy_url,
            config
                .lan_ip
                .clone()
                .unwrap_or_else(|| Arc::new(mobile::fallback_lan_ip)),
        ),
        mobile_gen: GenManager::new(&config.comfy_url),
        noobai,
    });

    Router::new()
        .route("/api/ui-state", any(ui_state_handler))
        .route("/api/ui-state/", any(ui_state_handler))
        .route("/api/ui-state/{*rest}", any(ui_state_handler))
        .route("/api/notes", any(notes_handler))
        .route("/api/notes/", any(notes_handler))
        .route("/api/notes/{*rest}", any(notes_handler))
        .route("/api/prompts", any(prompts_handler))
        .route("/api/prompts/", any(prompts_handler))
        .route("/api/prompts/{*rest}", any(prompts_handler))
        .route("/xyz/wildcards", any(wildcards_api_handler))
        .route("/xyz/wildcards/", any(wildcards_api_handler))
        .route("/xyz/wildcards/{*rest}", any(wildcards_api_handler))
        .route("/xyz/fs/folders", any(fs_browse_handler))
        .route("/xyz/fs/folders/", any(fs_browse_handler))
        .route("/xyz/fs/folders/{*rest}", any(fs_browse_handler))
        .route("/xyz/window/appearance", any(window_appearance_handler))
        // ThemeStore 自行按字段限制 20MB；axum Multipart 默认 2MB body 上限会截断大图（回归：本地壁纸上传失败）
        .route(
            "/xyz/theme/wallpaper",
            any(theme_handler).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/xyz/theme/wallpaper/",
            any(theme_handler).layer(DefaultBodyLimit::disable()),
        )
        .route(
            "/xyz/theme/wallpaper/{*rest}",
            any(theme_handler).layer(DefaultBodyLimit::disable()),
        )
        .route("/xyz/anima/image", any(anima_image_handler))
        .route("/xyz/anima/image/", any(anima_image_handler))
        .route("/xyz/anima/image/{*rest}", any(anima_image_handler))
        .route("/xyz/launcher", any(launcher_handler))
        .route("/xyz/launcher/", any(launcher_handler))
        .route("/xyz/launcher/{*rest}", any(launcher_handler))
        .route("/xyz/images/config", any(image_config_handler))
        .route("/xyz/images/config/", any(image_config_handler))
        .route("/xyz/images/config/{*rest}", any(image_config_handler))
        .route("/xyz/images/browse", any(image_browse_handler))
        .route("/xyz/images/browse/", any(image_browse_handler))
        .route("/xyz/images/browse/{*rest}", any(image_browse_handler))
        .route("/xyz/images/file", any(image_file_handler))
        .route("/xyz/images/file/", any(image_file_handler))
        .route("/xyz/images/file/{*rest}", any(image_file_handler))
        .route("/xyz/images/delete", any(image_delete_handler))
        .route("/xyz/images/delete/", any(image_delete_handler))
        .route("/xyz/images/delete/{*rest}", any(image_delete_handler))
        .route("/xyz/images/service", any(image_service_handler))
        .route("/xyz/noobai/service", any(noobai_service_handler))
        .route(
            "/xyz/lora/extract-metadata",
            any(lora_extract_metadata_handler),
        )
        .route("/xyz/example", any(example_handler))
        .route("/xyz/example/", any(example_handler))
        .route("/xyz/example/{*rest}", any(example_handler))
        .route("/xyz/example-images", any(example_handler))
        .route("/xyz/example-images/", any(example_handler))
        .route("/xyz/example-images/{*rest}", any(example_handler))
        .route("/xyz/example-image-files", any(example_handler))
        .route("/comfy", any(slash_redirect_handler))
        .route("/comfy/", any(comfy_handler))
        .route("/comfy/{*rest}", any(comfy_handler))
        .route("/proxy/aliyun", any(slash_redirect_handler))
        .route("/proxy/aliyun/", any(aliyun_handler))
        .route("/proxy/aliyun/{*rest}", any(aliyun_handler))
        .route("/api/mobile/gen", any(mobile_gen_handler))
        .route("/api/mobile/gen/", any(mobile_gen_handler))
        .route("/api/mobile/gen/{*rest}", any(mobile_gen_handler))
        .route("/api/mobile", any(mobile_sync_handler))
        .route("/api/mobile/", any(mobile_sync_handler))
        .route("/api/mobile/{*rest}", any(mobile_sync_handler))
        .route("/wildcards/{*rest}", any(wildcards_handler))
        .fallback(static_files::serve)
        .with_state(state)
}

async fn ui_state_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    state.ui_state.handle(req).await
}

async fn notes_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    notes::handle(&state.root, &state.queue, req).await
}

async fn prompts_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    prompts::handle(&state.root, &state.queue, req).await
}

async fn wildcards_api_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    wildcards::handle_api(&state.root, &state.queue, req).await
}

async fn fs_browse_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    fs_browse::handle(&state.root, req)
}

async fn window_appearance_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    window::handle(
        &state.root,
        &state.queue,
        state.in_memory,
        state.chrome.as_ref(),
        req,
    )
    .await
}

async fn theme_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    state.theme.handle(req).await
}

async fn anima_image_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    anima_image::handle(&state.http, req).await
}

async fn launcher_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    state.launcher.handle(req).await
}

async fn image_config_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    state.image.handle_config(req).await
}

async fn image_browse_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    state.image.handle_browse(req).await
}

async fn image_file_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    state.image.handle_file(req).await
}

async fn image_delete_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    state.image.handle_delete(req).await
}

async fn image_service_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    state.image.handle_service(req).await
}

async fn noobai_service_handler(State(state): State<Arc<AppState>>, _req: Request) -> Response {
    match &state.noobai {
        Some(service) => crate::noobai::service_payload(&service.url()),
        None => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
            .header("x-content-type-options", "nosniff")
            .body(Body::from("404 page not found\n"))
            .expect("valid response"),
    }
}

async fn lora_extract_metadata_handler(req: Request) -> Response {
    media::handle_lora_extract_metadata(req).await
}

async fn example_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    state.media.handle(req).await
}

async fn comfy_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    let is_ws = req
        .headers()
        .get(axum::http::header::UPGRADE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    if is_ws {
        let (mut parts, body) = req.into_parts();
        return match axum::extract::ws::WebSocketUpgrade::from_request_parts(&mut parts, &state)
            .await
        {
            Ok(ws) => {
                state
                    .comfy
                    .handle_ws(ws, Request::from_parts(parts, body))
                    .await
            }
            Err(rej) => axum::response::IntoResponse::into_response(rej),
        };
    }
    state.comfy.handle(req).await
}

async fn aliyun_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    state.aliyun.handle(req).await
}

/// 对齐 Go `ServeMux` + `http.Redirect`：注册了 `/x/` 子树但请求 `/x` 时
/// 307 到 `/x/`（保留查询串）；GET/HEAD 带 `text/html; charset=utf-8`，GET 带 HTML 跳转正文。
async fn slash_redirect_handler(req: Request) -> Response {
    let path = req.uri().path();
    let location = match req.uri().query() {
        Some(query) => format!("{path}/?{query}"),
        None => format!("{path}/"),
    };
    let method = req.method().clone();
    let mut builder = Response::builder()
        .status(StatusCode::TEMPORARY_REDIRECT)
        .header(header::LOCATION, &location);
    if method == axum::http::Method::GET || method == axum::http::Method::HEAD {
        builder = builder.header(header::CONTENT_TYPE, "text/html; charset=utf-8");
    }
    let body = if method == axum::http::Method::GET {
        Body::from(format!(
            "<a href=\"{}\">Temporary Redirect</a>.\n\n",
            html_escape(&location)
        ))
    } else {
        Body::empty()
    };
    builder.body(body).expect("valid response")
}

fn html_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&#34;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

async fn mobile_sync_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    state.mobile_sync.handle(req).await
}

async fn mobile_gen_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    state.mobile_gen.handle(req).await
}

async fn wildcards_handler(State(state): State<Arc<AppState>>, req: Request) -> Response {
    wildcards::handle(req, &state.root)
}

/// 启动 axum 服务（阻塞直到 listener 关闭）；附带对端地址供回环校验（`/xyz/images/config`、`/delete`）。
pub async fn serve(listener: tokio::net::TcpListener, router: Router) -> std::io::Result<()> {
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await
}
