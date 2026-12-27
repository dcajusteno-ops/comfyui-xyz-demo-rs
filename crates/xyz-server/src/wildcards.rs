//! `/wildcards/<name>.txt`（对齐 `internal/api/api.go` 的 `SeedWildcards` / `ServeWildcardFile`）：
//! 优先返回工作目录里用户编辑过的版本（`data/wildcards`，dev 布局下为 `public/wildcards`），
//! 缺失时回退内嵌 dist 的内置版本。

use std::fs;
use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::extract::Request;
use axum::http::{header, Method, StatusCode};
use axum::response::Response;
use serde_json::{json, Value};

use crate::static_files::embedded_file;
use crate::storage::{
    atomic_write, atomic_write_json_with_backup, read_json_body, read_json_file, send_error,
    send_error_for, send_json, WriteQueue, DEFAULT_BODY_LIMIT,
};

pub const WILDCARD_NAMES: [&str; 4] = ["styles", "lighting", "camera", "quality"];

pub fn is_wildcard_name(name: &str) -> bool {
    WILDCARD_NAMES.contains(&name)
}

fn source_wildcard_dir(root: &Path) -> PathBuf {
    root.join("public").join("wildcards")
}

fn runtime_wildcard_dir(root: &Path) -> PathBuf {
    root.join("data").join("wildcards")
}

/// 选词库工作目录：`public/wildcards` 在就用它（dev/测试），否则退回 `data/wildcards`（exe 布局）。
pub fn wildcard_dir(root: &Path) -> PathBuf {
    if source_wildcard_dir(root).is_dir() {
        source_wildcard_dir(root)
    } else {
        runtime_wildcard_dir(root)
    }
}

/// 首次运行时把内嵌的内置词库播种到运行时目录；已存在的文件不覆盖（保留用户改动）。
pub fn seed_wildcards(root: &Path) -> std::io::Result<()> {
    if source_wildcard_dir(root).is_dir() {
        return Ok(());
    }
    let dir = runtime_wildcard_dir(root);
    for name in WILDCARD_NAMES {
        let target = dir.join(format!("{name}.txt"));
        if target.exists() {
            continue;
        }
        let Some(bytes) = embedded_file(&format!("wildcards/{name}.txt")) else {
            continue;
        };
        fs::create_dir_all(&dir)?;
        atomic_write(&target, bytes)?;
    }
    Ok(())
}

pub fn handle(req: Request, root: &Path) -> Response {
    let method = req.method().clone();
    if method != Method::GET && method != Method::HEAD {
        return send_json(
            405,
            &json!({"success": false, "error": "Method Not Allowed"}),
        );
    }
    let path = req.uri().path();
    let base = path.rsplit('/').next().unwrap_or("");
    let name = base.strip_suffix(".txt").unwrap_or(base);
    if !is_wildcard_name(name) {
        return not_found();
    }
    let mut headers = vec![
        ("content-type", "text/plain; charset=utf-8"),
        ("cache-control", "no-cache"),
    ];
    let user_file = wildcard_dir(root).join(format!("{name}.txt"));
    let bytes: Option<Vec<u8>> = fs::read(&user_file)
        .ok()
        .or_else(|| embedded_file(&format!("wildcards/{name}.txt")).map(|b| b.to_vec()));
    let Some(bytes) = bytes else {
        // 对齐 Go：白名单内的词库缺失时已设过 Content-Type / Cache-Control，404 保留这些头
        let mut builder = Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header("x-content-type-options", "nosniff");
        for (k, v) in headers.drain(..) {
            builder = builder.header(k, v);
        }
        return builder
            .body(Body::from("404 page not found\n"))
            .expect("valid response");
    };
    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        Body::from(bytes)
    };
    let mut builder = Response::builder().status(StatusCode::OK);
    for (k, v) in headers.drain(..) {
        builder = builder.header(k, v);
    }
    builder.body(body).expect("valid response")
}

fn not_found() -> Response {
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header("x-content-type-options", "nosniff")
        .body(Body::from("404 page not found\n"))
        .expect("valid response")
}

fn state_file(root: &Path) -> PathBuf {
    root.join("data").join("wildcards_state.json")
}

enum Outcome {
    Conflict { current: i64 },
    Ok(i64),
}

/// `/xyz/wildcards`（对齐 `internal/api/api.go` 的 `HandleWildcards` / `server/wildcards.ts`）：
/// GET 返回四个词库的内容 / missing / revision；POST 写入 txt 并递增该词库 revision（可选 baseRevision 冲突检测）。
pub async fn handle_api(root: &Path, queue: &WriteQueue, req: Request) -> Response {
    match *req.method() {
        Method::GET => {
            let state = read_json_file(&state_file(root));
            let files_rev = state
                .as_ref()
                .and_then(|s| s.get("files"))
                .and_then(|v| v.as_object())
                .cloned()
                .unwrap_or_default();
            let dir = wildcard_dir(root);
            let mut files = Vec::with_capacity(WILDCARD_NAMES.len());
            for name in WILDCARD_NAMES {
                let content = fs::read(dir.join(format!("{name}.txt")));
                let missing = content.is_err();
                let text = content
                    .map(|b| String::from_utf8_lossy(&b).into_owned())
                    .unwrap_or_default();
                let revision = files_rev.get(name).and_then(|v| v.as_i64()).unwrap_or(0);
                files.push(json!({
                    "name": name,
                    "content": text,
                    "missing": missing,
                    "revision": revision,
                }));
            }
            send_json(200, &json!({"success": true, "files": files}))
        }
        Method::POST => {
            let payload = match read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
                Ok(payload) => payload,
                Err(err) => return send_error_for(&err, 500),
            };
            let name = payload
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            let content = payload
                .get("content")
                .and_then(|v| v.as_str())
                .map(str::to_owned);
            if !is_wildcard_name(&name) {
                return send_json(
                    400,
                    &json!({"success": false, "error": format!("未知词库「{name}」")}),
                );
            }
            let Some(content) = content else {
                return send_json(
                    400,
                    &json!({"success": false, "error": "缺少 content 字段"}),
                );
            };
            let base_revision = payload.get("baseRevision").and_then(|v| v.as_i64());
            let state_file = state_file(root);
            if let Some(parent) = state_file.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let dir = wildcard_dir(root);
            let result = queue.do_write(&state_file, || -> std::io::Result<Outcome> {
                let state = read_json_file(&state_file);
                let mut files_rev = state
                    .as_ref()
                    .and_then(|s| s.get("files"))
                    .and_then(|v| v.as_object())
                    .cloned()
                    .unwrap_or_default();
                let current = files_rev.get(&name).and_then(|v| v.as_i64()).unwrap_or(0);
                if let Some(base) = base_revision {
                    if base != current {
                        return Ok(Outcome::Conflict { current });
                    }
                }
                atomic_write(&dir.join(format!("{name}.txt")), content.as_bytes())?;
                let next = current + 1;
                files_rev.insert(name.clone(), json!(next));
                let next_state = json!({"revision": next, "files": Value::Object(files_rev)});
                atomic_write_json_with_backup(&state_file, &next_state)?;
                Ok(Outcome::Ok(next))
            });
            match result {
                Ok(Outcome::Conflict { current }) => send_json(
                    409,
                    &json!({
                        "success": false,
                        "error": "词库已在其它窗口被修改，请刷新后重试",
                        "revision": current,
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
            &json!({"success": false, "error": "Unknown wildcards endpoint"}),
        ),
    }
}
