//! `/api/notes`（对齐 `internal/api/api.go` 的 `HandleNotes` / `server/notes.ts`）：
//! 记事本数据存 `data/notes.json`（原子写 + 留档 + 写队列）；`baseRevision` 可选乐观并发检测。

use std::fs;
use std::path::{Path, PathBuf};

use axum::extract::Request;
use axum::http::Method;
use axum::response::Response;
use serde_json::{json, Map, Value};

use crate::storage::{
    atomic_write_json_with_backup, read_json_body, read_json_file, send_error, send_error_for,
    send_json, WriteQueue, DEFAULT_BODY_LIMIT,
};

pub fn notes_file(root: &Path) -> PathBuf {
    root.join("data").join("notes.json")
}

enum Outcome {
    Conflict {
        current: i64,
        data: Option<Map<String, Value>>,
    },
    Ok(i64),
}

pub async fn handle(root: &Path, queue: &WriteQueue, req: Request) -> Response {
    match *req.method() {
        Method::GET => {
            let file = notes_file(root);
            match read_json_file(&file) {
                Some(existing) => send_json(
                    200,
                    &json!({"success": true, "data": Value::Object(existing)}),
                ),
                None => send_json(
                    200,
                    &json!({"success": true, "data": {"revision": 0, "notes": []}}),
                ),
            }
        }
        Method::POST => {
            let payload = match read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
                Ok(payload) => payload,
                Err(err) => return send_error_for(&err, 500),
            };
            let Some(notes) = payload.get("notes").and_then(|v| v.as_array()).cloned() else {
                return send_json(
                    400,
                    &json!({"success": false, "error": "payload.notes must be an array"}),
                );
            };
            // baseRevision 缺省时保持旧的 last-writer-wins 行为（向后兼容）；携带时做乐观并发检测
            let base_revision = payload.get("baseRevision").and_then(|v| v.as_i64());
            let file = notes_file(root);
            if let Some(parent) = file.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let result = queue.do_write(&file, || -> std::io::Result<Outcome> {
                let existing = read_json_file(&file);
                let current = existing
                    .as_ref()
                    .and_then(|m| m.get("revision"))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                if let Some(base) = base_revision {
                    if base != current {
                        return Ok(Outcome::Conflict {
                            current,
                            data: existing,
                        });
                    }
                }
                let next = json!({"revision": current + 1, "notes": Value::Array(notes)});
                atomic_write_json_with_backup(&file, &next)?;
                Ok(Outcome::Ok(current + 1))
            });
            match result {
                Ok(Outcome::Conflict { current, data }) => send_json(
                    409,
                    &json!({
                        "success": false,
                        "error": "Notes were modified in another window",
                        "revision": current,
                        "data": data.map(Value::Object).unwrap_or(Value::Null),
                    }),
                ),
                Ok(Outcome::Ok(revision)) => {
                    send_json(200, &json!({"success": true, "revision": revision}))
                }
                Err(err) => send_error(500, &err.to_string()),
            }
        }
        _ => send_json(
            404,
            &json!({"success": false, "error": "Unknown notes endpoint"}),
        ),
    }
}
