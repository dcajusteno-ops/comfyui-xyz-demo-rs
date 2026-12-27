//! WebView2 桌面窗口（Phase 1 过渡壳）：tao 窗口 + wry WebView2。
//! 选型见 ADR-03：`wry` 0.57 + `tao` 0.37（内部用 `webview2-com` 0.39 托管 WebView2）。

use std::path::PathBuf;
use std::sync::Arc;

use tao::dpi::{PhysicalPosition, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::platform::windows::WindowExtWindows;
use tao::window::WindowBuilder;
use wry::{WebContext, WebViewBuilder};

use crate::window::primary_screen_size;

/// 注入 `window.openExternal`（对齐 Go 版 `w.Bind("openExternal", ...)`）：
/// 通过 wry IPC 把目标地址交给 Rust 侧校验并 ShellExecute。
const OPEN_EXTERNAL_JS: &str = r#"(function () {
  if (typeof window.openExternal === "function") return;
  window.openExternal = function (target) {
    try {
      window.ipc.postMessage(JSON.stringify({ cmd: "openExternal", target: String(target) }));
    } catch (e) {}
    return Promise.resolve();
  };
})();"#;

pub type OpenExternalHandler = Arc<dyn Fn(&str) + Send + Sync>;

pub struct WindowConfig {
    pub title: String,
    pub url: String,
    pub width: i32,
    pub height: i32,
    pub min_width: i32,
    pub min_height: i32,
    pub data_dir: PathBuf,
    pub background: [u8; 4],
    pub on_open_external: Option<OpenExternalHandler>,
}

/// 创建窗口 + WebView2 并运行事件循环（阻塞到窗口关闭）。
/// `on_created` 在窗口创建后、显示前调用（用于施加 DWM 标题栏外观）。
pub fn run(config: WindowConfig, on_created: impl FnOnce(isize) + 'static) -> anyhow::Result<()> {
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title(&config.title)
        .with_inner_size(PhysicalSize::new(config.width as u32, config.height as u32))
        .with_visible(false)
        .build(&event_loop)?;

    // Go 版 WindowOptions.Width/Height 与 SetSize(HintMin) 都是窗口外框尺寸（CreateWindowEx / WM_GETMINMAXINFO），
    // 而 tao 的 with_inner_size 是客户区尺寸：先量出边框+标题栏差值再换算，避免每次启动窗口变大一圈。
    let outer = window.outer_size();
    let inner = window.inner_size();
    let frame_w = outer.width as i32 - inner.width as i32;
    let frame_h = outer.height as i32 - inner.height as i32;
    window.set_inner_size(PhysicalSize::new(
        (config.width - frame_w).max(1) as u32,
        (config.height - frame_h).max(1) as u32,
    ));
    window.set_min_inner_size(Some(PhysicalSize::new(
        (config.min_width - frame_w).max(1) as u32,
        (config.min_height - frame_h).max(1) as u32,
    )));

    // 居中到主屏（按外框尺寸）
    let outer = window.outer_size();
    let (screen_w, screen_h) = primary_screen_size();
    let x = ((screen_w - outer.width as i32) / 2).max(0);
    let y = ((screen_h - outer.height as i32) / 2).max(0);
    window.set_outer_position(PhysicalPosition::new(x, y));

    let hwnd = window.hwnd();
    on_created(hwnd);

    let mut context = WebContext::new(Some(config.data_dir.clone()));
    let handler = config.on_open_external.clone();
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(&config.url)
        .with_background_color((
            config.background[0],
            config.background[1],
            config.background[2],
            config.background[3],
        ))
        .with_initialization_script(OPEN_EXTERNAL_JS)
        .with_ipc_handler(move |request| {
            let Some(handler) = &handler else {
                return;
            };
            let Ok(value) = serde_json::from_str::<serde_json::Value>(request.body()) else {
                return;
            };
            if value.get("cmd").and_then(|v| v.as_str()) == Some("openExternal") {
                if let Some(target) = value.get("target").and_then(|v| v.as_str()) {
                    handler(target);
                }
            }
        });
    let _webview = builder.build(&window)?;

    window.set_visible(true);
    window.set_focus();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    });
}
