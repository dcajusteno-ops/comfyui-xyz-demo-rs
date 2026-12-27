//! `/xyz/fs/folders`（对齐 `internal/api/api.go` 的 `HandleFsBrowse` / `server/fsBrowse.ts`）：
//! 列出目录下的子目录；错误也返回 200 + `success:false`（前端据 `error` 提示）。

use std::fs;
use std::path::{Component, Path, PathBuf};

use axum::extract::Request;
use axum::http::Method;
use axum::response::Response;
use serde_json::json;

use crate::gopath;
use crate::query::query_get;
use crate::storage::send_json;

pub fn handle(root: &Path, req: Request) -> Response {
    if *req.method() != Method::GET {
        return send_json(
            405,
            &json!({"success": false, "error": "Method Not Allowed"}),
        );
    }
    let raw = query_get(req.uri(), "path").unwrap_or_default();
    let target = if raw.is_empty() {
        root.to_path_buf()
    } else {
        absolute_path(Path::new(&raw))
    };
    let entries = match fs::read_dir(&target) {
        Ok(entries) => entries,
        Err(err) => {
            return send_json(
                200,
                &json!({
                    "success": false,
                    "path": target.display().to_string(),
                    "error": go_read_dir_error(&target, &err),
                    "folders": [],
                }),
            );
        }
    };
    let mut folders: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    // TS 用 localeCompare("zh-Hans-CN")；Go 无内建 collation，用字节序（对 ASCII 目录名等价）
    folders.sort();
    let parent = target
        .parent()
        .filter(|p| *p != target.as_path())
        .map(|p| p.display().to_string());
    send_json(
        200,
        &json!({
            "success": true,
            "path": target.display().to_string(),
            "parent": parent,
            "folders": folders,
        }),
    )
}

/// 对齐 Go `filepath.Abs`：相对路径按进程工作目录展开，并做词法 Clean（不解析符号链接）。
fn absolute_path(path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut out = PathBuf::new();
    for comp in joined.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// 对齐 Go `os.ReadDir` 的 `*PathError` 文案：`open <path>: <Windows 消息>`。
/// Go 的 syscall 错误文案固定为英文（不随系统语言变化），Rust 的 `io::Error` 会用系统 UI 语言，
/// 因此常见错误码按 Go 的 `zerrors_windows.go` 映射，其余去掉 `(os error N)` 后缀兜底。
fn go_read_dir_error(target: &Path, err: &std::io::Error) -> String {
    gopath::read_dir_error(target, err)
}
