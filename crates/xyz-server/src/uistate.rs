//! `/api/ui-state`（对齐 `internal/api/uistate.go` / `server/uiState.ts`）：
//! 前端持久化状态存 `data/ui-state.json`（原子写 + 留档 + 写队列）；`DSH_E2E=1` 走内存态。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::Request;
use axum::http::Method;
use axum::response::Response;
use serde_json::{json, Map, Value};

use crate::storage::{
    atomic_write_json_with_backup, read_json_body, read_json_file, send_error, send_error_for,
    send_json, WriteQueue, DEFAULT_BODY_LIMIT,
};

pub const UI_STATE_KEY_MAX_LENGTH: usize = 120;

#[derive(Default)]
struct MemState {
    revision: i64,
    data: Map<String, Value>,
}

pub struct UiStateStore {
    root: PathBuf,
    queue: Arc<WriteQueue>,
    in_memory: bool,
    mem: Mutex<MemState>,
}

impl UiStateStore {
    pub fn new(root: PathBuf, queue: Arc<WriteQueue>, in_memory: bool) -> Self {
        Self {
            root,
            queue,
            in_memory,
            mem: Mutex::new(MemState::default()),
        }
    }

    pub fn file(&self) -> PathBuf {
        self.root.join("data").join("ui-state.json")
    }

    pub async fn handle(&self, req: Request) -> Response {
        match *req.method() {
            Method::GET => self.get(),
            Method::PUT => self.put(req.into_body()).await,
            Method::DELETE => self.delete(),
            _ => send_json(
                405,
                &json!({"success": false, "error": "Method Not Allowed"}),
            ),
        }
    }

    fn get(&self) -> Response {
        if self.in_memory {
            let mem = self.mem.lock().unwrap_or_else(|e| e.into_inner());
            return send_json(
                200,
                &json!({"success": true, "data": Value::Object(mem.data.clone()), "revision": mem.revision}),
            );
        }
        if let Some(existing) = read_json_file(&self.file()) {
            if let Some(data) = existing.get("data").and_then(|v| v.as_object()) {
                let revision = existing
                    .get("revision")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                return send_json(
                    200,
                    &json!({"success": true, "data": Value::Object(data.clone()), "revision": revision}),
                );
            }
        }
        send_json(200, &json!({"success": true, "data": {}, "revision": 0}))
    }

    async fn put(&self, body: Body) -> Response {
        let payload = match read_json_body(body, DEFAULT_BODY_LIMIT).await {
            Ok(payload) => payload,
            Err(err) => return send_error_for(&err, 500),
        };
        let Some(entries) = payload.get("entries").and_then(|v| v.as_object()) else {
            return send_json(
                400,
                &json!({"success": false, "error": "payload.entries must be an object"}),
            );
        };
        for key in entries.keys() {
            if !is_valid_key(key) {
                // 对齐 Go：按字节截断前 40 字节（非法 UTF-8 由 JSON 编码替换为 U+FFFD）
                let bytes = key.as_bytes();
                let preview = String::from_utf8_lossy(&bytes[..bytes.len().min(40)]).into_owned();
                return send_json(
                    400,
                    &json!({"success": false, "error": format!("invalid ui-state key: {preview}")}),
                );
            }
        }

        if self.in_memory {
            let mut mem = self.mem.lock().unwrap_or_else(|e| e.into_inner());
            merge_entries(&mut mem.data, entries);
            mem.revision += 1;
            return send_json(200, &json!({"success": true, "revision": mem.revision}));
        }

        let file = self.file();
        let entries = entries.clone();
        let result = self.queue.do_write(&file, || -> Result<i64, String> {
            if let Some(parent) = file.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            // 对齐 Go：只有 data 是对象时才沿用旧 revision / data
            let (base_revision, mut base_data) = match read_json_file(&file) {
                Some(existing) => match existing.get("data").and_then(|v| v.as_object()) {
                    Some(data) => (
                        existing
                            .get("revision")
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0),
                        data.clone(),
                    ),
                    None => (0, Map::new()),
                },
                None => (0, Map::new()),
            };
            merge_entries(&mut base_data, &entries);
            let next_revision = base_revision + 1;
            let next = json!({"revision": next_revision, "data": Value::Object(base_data)});
            atomic_write_json_with_backup(&file, &next).map_err(|e| e.to_string())?;
            Ok(next_revision)
        });
        match result {
            Ok(revision) => send_json(200, &json!({"success": true, "revision": revision})),
            Err(err) => send_error(500, &err),
        }
    }

    fn delete(&self) -> Response {
        if self.in_memory {
            let mut mem = self.mem.lock().unwrap_or_else(|e| e.into_inner());
            mem.data = Map::new();
            mem.revision += 1;
            return send_json(200, &json!({"success": true, "revision": mem.revision}));
        }
        let file = self.file();
        let result = self.queue.do_write(&file, || -> Result<i64, String> {
            if let Some(parent) = file.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            // 对齐 Go：DELETE 只要文件可解析就沿用旧 revision（不要求 data 是对象）
            let prev = read_json_file(&file)
                .and_then(|m| m.get("revision").and_then(|v| v.as_i64()))
                .unwrap_or(0);
            let next_revision = prev + 1;
            let next = json!({"revision": next_revision, "data": {}});
            atomic_write_json_with_backup(&file, &next).map_err(|e| e.to_string())?;
            Ok(next_revision)
        });
        match result {
            Ok(revision) => send_json(200, &json!({"success": true, "revision": revision})),
            Err(err) => send_error(500, &err),
        }
    }
}

/// 把若干 entries 合并进 `data/ui-state.json`（读-改-合并-原子写，revision + 1）。
/// 供 `/xyz/window/appearance` 落盘外观（与 ui-state 共用同一个文件与写队列契约）；`in_memory` 时不落盘。
pub fn persist_entries(
    root: &Path,
    queue: &WriteQueue,
    in_memory: bool,
    entries: &Map<String, Value>,
) {
    if in_memory {
        return;
    }
    let file = root.join("data").join("ui-state.json");
    let _ = queue.do_write(&file, || -> std::io::Result<()> {
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        let existing = read_json_file(&file);
        let base_revision = existing
            .as_ref()
            .and_then(|m| m.get("revision"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let mut base_data = existing
            .as_ref()
            .and_then(|m| m.get("data"))
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default();
        merge_entries(&mut base_data, entries);
        let next = json!({"revision": base_revision + 1, "data": Value::Object(base_data)});
        atomic_write_json_with_backup(&file, &next)
    });
}

pub fn is_valid_key(key: &str) -> bool {
    !key.is_empty() && key.len() <= UI_STATE_KEY_MAX_LENGTH
}

/// 逐 key 合并，`null` 删除该 key。
pub fn merge_entries(data: &mut Map<String, Value>, entries: &Map<String, Value>) {
    for (k, v) in entries {
        if v.is_null() {
            data.remove(k);
        } else {
            data.insert(k.clone(), v.clone());
        }
    }
}
