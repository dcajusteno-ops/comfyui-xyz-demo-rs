#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! xyz-app — 应用入口：
//! - 桌面模式（默认）：DPI 感知 → 单实例 → 固定端口 9123（+20 顺延）→ 本地服务 + egui 原生界面（S2.2 起）；
//!   `DSH_UI=webview` 可回退到 Phase 1 的 WebView2 壳（过渡期保留，S2.24 移除）；
//! - 浏览器模式（`--web` / `DSH_WEB=1` / `DSH_E2E=1`）：本地服务 + 系统浏览器（`PORT` 默认 9999）。

mod api;
mod app;
mod generation;
mod modals;
mod screens;
mod state;
mod tabs;
mod theme_panel;
mod xyz_grid;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use xyz_platform::{dpi, dwm, firewall, shell, single_instance, webview, window};
use xyz_server::{build_router, serve, AppConfig};

use crate::api::LocalApi;
use crate::app::{CaptureState, XyzApp, APP_TITLE};

const APP_PORT_BASE: u16 = 9123;
const WEB_PORT_DEFAULT: u16 = 9999;

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key)
        .ok()
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| default.to_owned())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let web_flag = args.iter().any(|arg| arg == "--web");
    let web_mode = web_flag || env_or("DSH_WEB", "") == "1" || env_or("DSH_E2E", "") == "1";
    let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let comfy_url = env_or("COMFYUI_URL", "http://127.0.0.1:8188");
    let in_memory = env_or("DSH_E2E", "") == "1";

    if web_mode {
        run_web_mode(root, comfy_url, in_memory, true);
    } else {
        run_desktop_mode(root, comfy_url, in_memory);
    }
}

fn build_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("build tokio runtime")
}

fn run_web_mode(root: PathBuf, comfy_url: String, in_memory: bool, open_browser: bool) {
    let port: u16 = env_or("PORT", &WEB_PORT_DEFAULT.to_string())
        .parse()
        .unwrap_or(WEB_PORT_DEFAULT);
    let runtime = build_runtime();
    let listener =
        match runtime.block_on(async { tokio::net::TcpListener::bind(("0.0.0.0", port)).await }) {
            Ok(listener) => listener,
            Err(err) => {
                eprintln!("端口 {port} 监听失败（可能被占用）: {err}");
                std::process::exit(1);
            }
        };
    let router = build_router(AppConfig {
        root,
        comfy_url: comfy_url.clone(),
        in_memory,
        chrome: None,
        recycle_bin: Some(Arc::new(PlatformRecycle)),
        image_service: true,
        aliyun_url: xyz_server::ALIYUN_TARGET.to_owned(),
        lan_ip: Some(Arc::new(xyz_platform::net::lan_ip)),
        noobai_service: true,
        open_url: Some(Arc::new(shell::open_external_local)),
    });
    let base = format!("http://127.0.0.1:{port}");
    println!("==================================================");
    println!("        ComfyUI XYZ Web (Rust 版) 启动成功");
    println!("==================================================");
    println!("  本机访问:   {base}");
    for lan in xyz_platform::net::lan_addresses(port) {
        println!("  局域网访问: {lan}/#/mobile-tag （手机同 Wi-Fi 可用）");
    }
    println!("  ComfyUI:    {comfy_url}（COMFYUI_URL 可覆盖）");

    firewall::try_add_rule(port);
    if open_browser && !in_memory {
        let base_clone = base.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            shell::open_url(&base_clone);
        });
    }
    runtime.block_on(async move {
        if let Err(err) = serve(listener, router).await {
            eprintln!("[server] {err}");
        }
    });
}

fn run_desktop_mode(root: PathBuf, comfy_url: String, in_memory: bool) {
    dpi::set_dpi_aware();
    if env_or("DSH_APP_PORT", "").is_empty()
        && single_instance::another_instance_running(
            APP_TITLE,
            "ComfyUI XYZ Web 已在运行，请使用已打开的窗口。",
        )
    {
        return;
    }

    let data_dir = root.join("data");
    let (width, height) = window::load_window_size(&data_dir.join("window-state.json"));
    let appearance = dwm::load_persisted_appearance(&data_dir.join("ui-state.json"));

    let runtime = build_runtime();
    let base_port: u16 = env_or("DSH_APP_PORT", &APP_PORT_BASE.to_string())
        .parse()
        .unwrap_or(APP_PORT_BASE);
    let (listener, actual_port) = match runtime.block_on(listen_stable(base_port)) {
        Ok(pair) => pair,
        Err(err) => {
            eprintln!("监听失败（基础端口 {base_port} 与随机端口均不可用）: {err}");
            std::process::exit(1);
        }
    };
    let applier = Arc::new(dwm::Applier::new());
    let router = build_router(AppConfig {
        root: root.clone(),
        comfy_url,
        in_memory,
        chrome: Some(Arc::new(ChromeAdapter(applier.clone()))),
        recycle_bin: Some(Arc::new(PlatformRecycle)),
        image_service: true,
        aliyun_url: xyz_server::ALIYUN_TARGET.to_owned(),
        lan_ip: Some(Arc::new(xyz_platform::net::lan_ip)),
        noobai_service: true,
        open_url: Some(Arc::new(shell::open_external_local)),
    });
    runtime.spawn(async move {
        if let Err(err) = serve(listener, router).await {
            eprintln!("[server] {err}");
        }
    });
    firewall::try_add_rule(actual_port);

    let base_url = format!("http://127.0.0.1:{actual_port}");
    if env_or("DSH_UI", "") == "webview" {
        run_webview_shell(root, base_url, width, height, appearance, runtime, applier);
    } else {
        run_native_ui(root, base_url, width, height, appearance, runtime, applier);
    }
}

/// Phase 1 过渡期的 WebView2 壳（`DSH_UI=webview` 回退路径）。
fn run_webview_shell(
    root: PathBuf,
    base_url: String,
    width: i32,
    height: i32,
    appearance: dwm::Appearance,
    runtime: tokio::runtime::Runtime,
    applier: Arc<dwm::Applier>,
) {
    let data_dir = root.join("data");
    let background = if appearance.dark {
        [28, 25, 23, 255]
    } else {
        [250, 250, 249, 255]
    };
    let config = webview::WindowConfig {
        title: APP_TITLE.to_owned(),
        url: base_url,
        width,
        height,
        min_width: window::MIN_WIDTH,
        min_height: window::MIN_HEIGHT,
        data_dir: root.join(".webview2"),
        background,
        on_open_external: Some(Arc::new(|target: &str| {
            if let Err(err) = shell::open_external_local(target) {
                eprintln!("[openExternal] {err}");
            }
        })),
    };
    let state_file = data_dir.join("window-state.json");
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(4));
        window::trim_working_set();
    });
    let result = webview::run(config, move |hwnd| {
        applier.attach(hwnd);
        applier.apply(&appearance);
        window::watch_window_size(hwnd, state_file, (width, height));
    });
    runtime.shutdown_timeout(Duration::from_secs(2));
    if let Err(err) = result {
        eprintln!("WebView2 窗口创建失败（降级为浏览器模式）: {err}");
        run_web_mode(
            root,
            env_or("COMFYUI_URL", "http://127.0.0.1:8188"),
            false,
            false,
        );
    }
}

/// Phase 2 原生界面（egui + glow）。
fn run_native_ui(
    root: PathBuf,
    base_url: String,
    width: i32,
    height: i32,
    appearance: dwm::Appearance,
    runtime: tokio::runtime::Runtime,
    applier: Arc<dwm::Applier>,
) {
    let args: Vec<String> = std::env::args().collect();
    let mut capture = None;
    let mut size = [width as f32, height as f32];
    let shots_dir = args
        .iter()
        .position(|a| a == "--shots")
        .and_then(|pos| args.get(pos + 1).map(PathBuf::from))
        .or_else(|| std::env::var_os("XYZ_SHOTS").map(PathBuf::from));
    if let Some(dir) = shots_dir {
        capture = Some(CaptureState {
            dir,
            steps: vec![("shell-light.png", false), ("shell-dark.png", true)],
            stage: 0,
            frames: 0,
            requested: false,
        });
        size = [1052.0, 630.0];
    }
    if let Some(pos) = args.iter().position(|a| a == "--size") {
        if let Some(value) = args.get(pos + 1) {
            if let Some((w, h)) = value.split_once('x') {
                if let (Ok(w), Ok(h)) = (w.parse::<f32>(), h.parse::<f32>()) {
                    size = [w, h];
                }
            }
        }
    }
    let viewport = egui::ViewportBuilder::default()
        .with_title(APP_TITLE)
        .with_inner_size(size)
        .with_min_inner_size([window::MIN_WIDTH as f32, window::MIN_HEIGHT as f32]);
    let options = eframe::NativeOptions {
        viewport,
        system_font_fallback: false,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    let api = LocalApi::new(base_url);
    let handle = runtime.handle().clone();
    let state_file = root.join("data").join("window-state.json");
    let result = eframe::run_native(
        "comfyui-xyz",
        options,
        Box::new(move |cc| {
            Ok(Box::new(XyzApp::new(
                cc,
                api,
                handle,
                appearance.dark,
                applier,
                state_file,
                (width, height),
                capture,
            )))
        }),
    );
    runtime.shutdown_timeout(Duration::from_secs(2));
    if let Err(err) = result {
        eprintln!("egui 窗口创建失败（降级为浏览器模式）: {err}");
        run_web_mode(
            root,
            env_or("COMFYUI_URL", "http://127.0.0.1:8188"),
            false,
            false,
        );
    }
}

/// 把 `xyz-platform::recycle` 适配成 `xyz-server::imagemgr::RecycleBin`（`/xyz/images/delete` 用）。
struct PlatformRecycle;

impl xyz_server::imagemgr::RecycleBin for PlatformRecycle {
    fn move_to_recycle_bin(&self, paths: &[String]) -> Vec<xyz_server::imagemgr::FailedFile> {
        xyz_platform::recycle::move_to_recycle_bin(paths)
            .into_iter()
            .map(|item| xyz_server::imagemgr::FailedFile {
                path: item.path,
                error: item.error,
            })
            .collect()
    }
}

/// 把 `xyz-platform::dwm::Applier` 适配成 `xyz-server::WindowChrome`（`/xyz/window/appearance` 用）。
struct ChromeAdapter(Arc<dwm::Applier>);

impl xyz_server::WindowChrome for ChromeAdapter {
    fn desktop(&self) -> bool {
        self.0.desktop()
    }

    fn caps(&self) -> dwm::Caps {
        self.0.caps()
    }

    fn last_applied(&self) -> Option<dwm::Appearance> {
        self.0.last_applied()
    }

    fn apply(&self, app: &dwm::Appearance) -> dwm::Caps {
        self.0.apply(app)
    }
}

/// 从 base 开始逐个 +1 尝试绑定 0.0.0.0（最多 20 个）；全部被占才退到 127.0.0.1 随机端口。
async fn listen_stable(base: u16) -> std::io::Result<(tokio::net::TcpListener, u16)> {
    for offset in 0..20u16 {
        let port = base.saturating_add(offset);
        if let Ok(listener) = tokio::net::TcpListener::bind(("0.0.0.0", port)).await {
            return Ok((listener, port));
        }
    }
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?;
    let port = listener.local_addr()?.port();
    Ok((listener, port))
}
