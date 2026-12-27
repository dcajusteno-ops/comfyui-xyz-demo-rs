//! `/api/prompts`（对齐 `internal/api/api.go` 的 `HandlePrompts` / `server/prompts.ts`）：
//! 提示词收藏 / 最近 / 自定义词条 / 模板存 `data/prompts_state.json`；逐字段校验后整体落盘。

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

const FIELDS: [&str; 4] = ["favorites", "recents", "customEntries", "templates"];

pub fn prompts_file(root: &Path) -> PathBuf {
    root.join("data").join("prompts_state.json")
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
            let file = prompts_file(root);
            match read_json_file(&file) {
                Some(existing) => send_json(
                    200,
                    &json!({"success": true, "data": Value::Object(existing)}),
                ),
                None => send_json(
                    200,
                    &json!({
                        "success": true,
                        "data": {
                            "revision": 0,
                            "favorites": [],
                            "recents": [],
                            "customEntries": [],
                            "templates": [],
                        }
                    }),
                ),
            }
        }
        Method::POST => {
            let payload = match read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
                Ok(payload) => payload,
                Err(err) => return send_error_for(&err, 500),
            };
            let base_revision = payload.get("baseRevision").and_then(|v| v.as_i64());
            let file = prompts_file(root);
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
                // 逐字段校验后整体落盘（沿用原有 schema 校验），并递增 revision
                let mut next = Map::new();
                next.insert("revision".into(), json!(current + 1));
                for field in FIELDS {
                    next.insert(field.into(), json!([]));
                }
                for field in FIELDS {
                    if let Some(arr) = payload.get(field).and_then(|v| v.as_array()) {
                        next.insert(field.into(), Value::Array(arr.clone()));
                    }
                }
                atomic_write_json_with_backup(&file, &Value::Object(next))?;
                Ok(Outcome::Ok(current + 1))
            });
            match result {
                Ok(Outcome::Conflict { current, data }) => send_json(
                    409,
                    &json!({
                        "success": false,
                        "error": "Prompts state was modified in another window",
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
            &json!({"success": false, "error": "Unknown prompts endpoint"}),
        ),
    }
}
