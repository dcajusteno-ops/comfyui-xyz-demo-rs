//! `/xyz/window/appearance`（对齐 `internal/api/window.go`）：桌面窗口原生标题栏 / 边框外观。
//!
//! - `GET`  → `{ success, desktop, appearance, caps }`
//! - `POST { dark, captionColor, textColor, borderColor }` → `{ success, desktop, caps }`
//!
//! 外观的推导在前端（`deriveWindowAppearance`），这里只负责施加 + 落盘（写进 `data/ui-state.json`
//! 的 `comfyui_xyz_window_appearance` 键，与 ui-state 共用写队列）。

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::extract::Request;
use axum::http::Method;
use axum::response::Response;
use serde_json::{json, Map, Value};
use xyz_core::window_appearance::{load_persisted_appearance, Appearance, Caps};

use crate::storage::{
    read_json_body, send_error_for, send_json, send_json_raw, WriteQueue, DEFAULT_BODY_LIMIT,
};
use crate::uistate::persist_entries;

/// 桌面窗口外观施加器（`xyz-app` 用 `xyz-platform::dwm::Applier` 适配）。
pub trait WindowChrome: Send + Sync {
    fn desktop(&self) -> bool;
    fn caps(&self) -> Caps;
    fn last_applied(&self) -> Option<Appearance>;
    fn apply(&self, app: &Appearance) -> Caps;
}

fn ui_state_file(root: &Path) -> PathBuf {
    root.join("data").join("ui-state.json")
}

pub async fn handle(
    root: &Path,
    queue: &WriteQueue,
    in_memory: bool,
    chrome: Option<&Arc<dyn WindowChrome>>,
    req: Request,
) -> Response {
    match *req.method() {
        Method::GET => {
            let app = match chrome {
                Some(chrome) => match chrome.last_applied() {
                    Some(last) => last,
                    None => load_persisted_appearance(&ui_state_file(root)),
                },
                None => Appearance::default(),
            };
            // 外层 map 按 key 排序（appearance/caps/desktop/success），内层结构体保留 Go 字段顺序
            let body = format!(
                r#"{{"appearance":{},"caps":{},"desktop":{},"success":true}}"#,
                struct_json(&app),
                struct_json(&caps(chrome)),
                desktop(chrome),
            );
            send_json_raw(200, &body)
        }
        Method::POST => {
            let payload = match read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
                Ok(payload) => payload,
                Err(err) => return send_error_for(&err, 500),
            };
            let app = Appearance {
                dark: payload
                    .get("dark")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false),
                caption_color: string_or(&payload, "captionColor"),
                text_color: string_or(&payload, "textColor"),
                border_color: string_or(&payload, "borderColor"),
            };
            if let Some(chrome) = chrome {
                chrome.apply(&app);
                // 落盘：下次冷启动时能在窗口显示前就把标题栏染对
                persist_appearance(root, queue, in_memory, &app);
            }
            let body = format!(
                r#"{{"caps":{},"desktop":{},"success":true}}"#,
                struct_json(&caps(chrome)),
                desktop(chrome),
            );
            send_json_raw(200, &body)
        }
        _ => send_json(
            405,
            &json!({"success": false, "error": "Method Not Allowed"}),
        ),
    }
}

fn desktop(chrome: Option<&Arc<dyn WindowChrome>>) -> bool {
    chrome.map(|c| c.desktop()).unwrap_or(false)
}

fn caps(chrome: Option<&Arc<dyn WindowChrome>>) -> Caps {
    chrome.map(|c| c.caps()).unwrap_or_default()
}

fn struct_json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "{}".to_owned())
}

fn string_or(payload: &Map<String, Value>, key: &str) -> String {
    payload
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned()
}

/// 把外观写进 `data/ui-state.json`（只动 `comfyui_xyz_window_appearance` 一个键，revision + 1）。
pub fn persist_appearance(root: &Path, queue: &WriteQueue, in_memory: bool, app: &Appearance) {
    let mut entries = Map::new();
    entries.insert(
        xyz_core::window_appearance::WINDOW_APPEARANCE_KEY.to_owned(),
        json!({
            "dark": app.dark,
            "captionColor": app.caption_color,
            "textColor": app.text_color,
            "borderColor": app.border_color,
        }),
    );
    persist_entries(root, queue, in_memory, &entries);
}
