//! 存储与 HTTP 基础契约（对齐 `internal/storage/storage.go` / `server/utils.ts`）：
//! 原子写（temp+rename）、写前备份（5 分钟一次、保留 30 份）、按文件串行写队列、
//! 2 MB 请求体上限（排干 + 413 文案）、JSON 两空格缩进 / 不转义 HTML / 无尾随换行。
//!
//! 键顺序：Go 的 `map[string]any` 序列化时按 key 排序，`serde_json` 默认 `BTreeMap` 同样排序，
//! 因此不启用 `preserve_order`，输出与 Go 版字节级一致。

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use axum::body::Body;
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use futures_util::StreamExt;
use serde_json::{Map, Value};

pub const DEFAULT_BODY_LIMIT: usize = 2 * 1024 * 1024;
const BACKUP_KEEP: usize = 30;
const BACKUP_MIN_INTERVAL: Duration = Duration::from_secs(5 * 60);
const BACKUP_DIR_NAME: &str = "backups";
const BACKUP_SUFFIX: &str = ".bak";

/// 对齐 `sendJson`：`Content-Type: application/json; charset=utf-8`，紧凑 JSON + 尾随换行（Go Encoder 行为）。
pub fn send_json(status: u16, payload: &Value) -> Response {
    let mut body = serde_json::to_string(payload).unwrap_or_else(|_| "{}".to_owned());
    body.push('\n');
    Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .body(Body::from(body))
        .expect("valid response")
}

/// 发送已序列化好的 JSON 文本（对齐 `sendJson`：追加尾随换行）。
/// 用于需要保留 Go 结构体字段顺序的响应（`Appearance` / `Caps` / `Tool`）。
pub fn send_json_raw(status: u16, text: &str) -> Response {
    let mut body = text.to_owned();
    body.push('\n');
    Response::builder()
        .status(StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .body(Body::from(body))
        .expect("valid response")
}

pub fn send_error(status: u16, message: &str) -> Response {
    send_json(
        status,
        &serde_json::json!({ "success": false, "error": message }),
    )
}

/// 携带 HTTP 状态码的错误（对齐 Go `StatusError`，供 `send_error_for` 尊重）。
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct StatusError {
    pub status: u16,
    pub message: String,
}

impl StatusError {
    pub fn new(status: u16, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }
}

/// 对齐 Go `storage.SendError`：只尊重 `BodyError::TooLarge`（413）与 `StatusError` 的状态码，
/// 其余错误（含 JSON 语法错误）一律用 `fallback_status`。
/// `BodyError::TooLarge { close: true }` 时附加 `Connection: close`（对齐 Go 在 ReadJSONBody 里设置的头）。
pub fn send_error_for(err: &(dyn std::error::Error + 'static), fallback_status: u16) -> Response {
    let mut close = false;
    let status = if let Some(body_err) = err.downcast_ref::<BodyError>() {
        match body_err {
            BodyError::TooLarge { close: c, .. } => {
                close = *c;
                413
            }
            BodyError::Parse(_) => fallback_status,
        }
    } else if let Some(status_err) = err.downcast_ref::<StatusError>() {
        status_err.status
    } else {
        fallback_status
    };
    let mut resp = send_error(status, &err.to_string());
    if close {
        resp.headers_mut()
            .insert(header::CONNECTION, HeaderValue::from_static("close"));
    }
    resp
}

/// 对齐 `marshalJSONIndent`：两空格缩进、不转义 HTML、无尾随换行。
pub fn json_pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_else(|_| "null".to_owned())
}

/// 对齐 `ParseJSONObject`：空输入 / `null` 返回空对象；非对象返回 Go 风格错误；大整数保真（i64/u64）。
pub fn parse_json_object(data: &[u8]) -> Result<Map<String, Value>, BodyError> {
    if data.iter().all(|b| b.is_ascii_whitespace()) {
        return Ok(Map::new());
    }
    match serde_json::from_slice::<Value>(data) {
        Ok(Value::Null) => Ok(Map::new()),
        Ok(Value::Object(map)) => Ok(map),
        Ok(other) => Err(BodyError::Parse(format!(
            "json: cannot unmarshal {} into Go value of type map[string]interface {{}}",
            json_kind(&other)
        ))),
        Err(err) => Err(BodyError::Parse(err.to_string())),
    }
}

fn json_kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// 对齐 `readJsonFile`：不存在、损坏或非对象返回 None。
pub fn read_json_file(path: &Path) -> Option<Map<String, Value>> {
    let data = fs::read(path).ok()?;
    parse_json_object(&data).ok()
}

/// 对齐 `atomicWrite`：同目录临时文件 + rename。
pub fn atomic_write(path: &Path, content: &[u8]) -> io::Result<()> {
    let tmp = format!("{}.{}.tmp", path.display(), std::process::id());
    fs::write(&tmp, content)?;
    fs::rename(&tmp, path)
}

pub fn atomic_write_json(path: &Path, value: &Value) -> io::Result<()> {
    atomic_write(path, json_pretty(value).as_bytes())
}

/// 对齐 `atomicWriteJsonWithBackup`：写前留档 + 原子写。
pub fn atomic_write_json_with_backup(path: &Path, value: &Value) -> io::Result<()> {
    backup_previous_file(path);
    atomic_write_json(path, value)
}

/// 对齐 `backupPreviousFile`：同文件 5 分钟内只留档一次；保留最近 30 份；失败不阻断主流程。
pub fn backup_previous_file(path: &Path) {
    let Ok(prev) = fs::read(path) else {
        return;
    };
    let Some(dir) = path.parent().map(|p| p.join(BACKUP_DIR_NAME)) else {
        return;
    };
    let Some(base) = path.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let Ok(existing) = list_backups(&dir, base) else {
        return;
    };
    if let Some(newest) = existing.last() {
        if let Ok(meta) = fs::metadata(dir.join(newest)) {
            if let Ok(modified) = meta.modified() {
                // 对齐 Go `time.Since(mtime) < 5min`：mtime 在未来（时钟回拨）也视为刚留档过
                if SystemTime::now()
                    .duration_since(modified)
                    .map(|d| d < BACKUP_MIN_INTERVAL)
                    .unwrap_or(true)
                {
                    return;
                }
            }
        }
    }
    let stamp = utc_stamp();
    let _ = fs::write(dir.join(format!("{base}.{stamp}{BACKUP_SUFFIX}")), prev);
    let Ok(all) = list_backups(&dir, base) else {
        return;
    };
    if all.len() > BACKUP_KEEP {
        for old in &all[..all.len() - BACKUP_KEEP] {
            let _ = fs::remove_file(dir.join(old));
        }
    }
}

fn list_backups(dir: &Path, base: &str) -> io::Result<Vec<String>> {
    let mut names: Vec<String> = fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| name.starts_with(&format!("{base}.")) && name.ends_with(BACKUP_SUFFIX))
        .collect();
    names.sort();
    Ok(names)
}

/// 对齐 TS `new Date().toISOString().replace(/[:.]/g, "-")` → `2026-09-23T13-03-26-153Z`。
fn utc_stamp() -> String {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs() as i64;
    let millis = now.subsec_millis();
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;
    format!("{year:04}-{month:02}-{day:02}T{hh:02}-{mm:02}-{ss:02}-{millis:03}Z")
}

/// HTTP 日期格式（`Mon, 02 Jan 2006 15:04:05 GMT`，对齐 Go `http.TimeFormat`）。
pub(crate) fn http_date(time: SystemTime) -> String {
    let secs = time
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let weekday =
        ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][(days + 4).rem_euclid(7) as usize];
    let month_name = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][(month as usize).saturating_sub(1).min(11)];
    format!(
        "{weekday}, {day:02} {month_name} {year:04} {:02}:{:02}:{:02} GMT",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

/// Howard Hinnant 的 civil_from_days 算法（UTC 日期）。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 对齐 `enqueueFileWrite`：同一文件的写操作串行化。
#[derive(Default)]
pub struct WriteQueue {
    locks: Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>,
}

impl WriteQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn do_write<T>(&self, path: &Path, f: impl FnOnce() -> T) -> T {
        let lock = {
            let mut map = self.locks.lock().unwrap_or_else(|e| e.into_inner());
            map.entry(path.to_path_buf())
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        };
        let _guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        f()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BodyError {
    #[error("Request body exceeds limit of {}KB", .limit / 1024)]
    TooLarge { limit: usize, close: bool },
    #[error("{0}")]
    Parse(String),
}

impl BodyError {
    pub fn status(&self) -> u16 {
        match self {
            BodyError::TooLarge { .. } => 413,
            BodyError::Parse(_) => 500,
        }
    }
}

/// 对齐 `readJsonBody`：
/// - 最多缓存 `limit + 1` 字节；超限后只计数排干（不把超大流读进内存）；
/// - 排干达到 32 倍上限 → `close: true`（响应带 `Connection: close`）；
/// - 空体返回空对象。
pub async fn read_json_body(body: Body, limit: usize) -> Result<Map<String, Value>, BodyError> {
    let limit = if limit == 0 {
        DEFAULT_BODY_LIMIT
    } else {
        limit
    };
    let cap = limit.saturating_mul(32);
    let mut stream = body.into_data_stream();
    let mut buf: Vec<u8> = Vec::new();
    let mut overflow = false;
    let mut drained: usize = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(chunk) => chunk,
            Err(err) => return Err(BodyError::Parse(err.to_string())),
        };
        if overflow {
            drained = drained.saturating_add(chunk.len());
        } else {
            let need = limit + 1 - buf.len();
            if chunk.len() < need {
                buf.extend_from_slice(&chunk);
                continue;
            }
            buf.extend_from_slice(&chunk[..need]);
            overflow = true;
            drained = chunk.len() - need;
        }
        if drained >= cap {
            return Err(BodyError::TooLarge { limit, close: true });
        }
    }
    if overflow {
        return Err(BodyError::TooLarge {
            limit,
            close: drained >= cap,
        });
    }
    parse_json_object(&buf)
}

pub fn num_or(value: &Value, key: &str) -> Option<i64> {
    value.get(key).and_then(|v| v.as_i64())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::sync::Arc;
    use std::thread;

    fn tmp_dir(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("target")
            .join("test-tmp")
            .join(format!("{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create tmp dir");
        dir
    }

    #[test]
    fn marshal_indent_no_html_no_trailing_newline() {
        let value = serde_json::json!({"s": "<a>&b", "n": 123});
        let text = json_pretty(&value);
        assert!(!text.contains("\\u003c"), "HTML 不应被转义: {text}");
        assert!(!text.ends_with('\n'), "不应有尾随换行: {text:?}");
        let parsed: Value = serde_json::from_str(&text).expect("产出必须是合法 JSON");
        assert_eq!(parsed["s"], "<a>&b");
    }

    #[test]
    fn parse_json_object_empty_big_int_and_non_object() {
        // 空体 → 空对象
        assert!(parse_json_object(b"").unwrap().is_empty());
        assert!(parse_json_object(b"  \n\t").unwrap().is_empty());
        assert!(parse_json_object(b"null").unwrap().is_empty());
        // 大整数保真（对齐 Go UseNumber）
        let obj = parse_json_object(br#"{"revision":9007199254740993}"#).unwrap();
        assert_eq!(obj["revision"].as_i64(), Some(9_007_199_254_740_993));
        // 非对象 → Go 风格错误
        let err = parse_json_object(b"[1,2]").unwrap_err();
        assert_eq!(
            err.to_string(),
            "json: cannot unmarshal array into Go value of type map[string]interface {}"
        );
        assert_eq!(err.status(), 500);
        assert!(parse_json_object(b"{bad").is_err());
    }

    #[tokio::test]
    async fn read_json_body_limit() {
        // 空体
        let obj = read_json_body(Body::empty(), 1024).await.unwrap();
        assert!(obj.is_empty());
        // 超限 → 413 BodyLimitError，文案含 KB 数
        let big = vec![b'x'; 2048];
        let err = read_json_body(Body::from(big), 1024).await.unwrap_err();
        match &err {
            BodyError::TooLarge { limit, close } => {
                assert_eq!(*limit, 1024);
                assert!(!*close, "未超过 32 倍上限不应要求断开");
            }
            other => panic!("应得 TooLarge: {other:?}"),
        }
        assert_eq!(err.status(), 413);
        assert!(err.to_string().contains("1KB"), "错误文案应含 KB 数: {err}");
        // 正常解析
        let obj = read_json_body(Body::from(r#"{"a":1}"#), 1024)
            .await
            .unwrap();
        assert_eq!(obj["a"], 1);
        // 恰好 limit+1 字节 → 超限但不 close
        let err = read_json_body(Body::from(vec![b' '; 1025]), 1024)
            .await
            .unwrap_err();
        assert!(matches!(err, BodyError::TooLarge { close: false, .. }));
        // 排干达到 32 倍上限（limit+1 + 32*limit）→ close
        let err = read_json_body(Body::from(vec![b' '; 1024 + 1 + 1024 * 32]), 1024)
            .await
            .unwrap_err();
        assert!(matches!(err, BodyError::TooLarge { close: true, .. }));
        // 非对象 → Parse
        let err = read_json_body(Body::from("[1]"), 1024).await.unwrap_err();
        assert!(matches!(err, BodyError::Parse(_)));
    }

    #[test]
    fn atomic_write_json_with_backup_and_prune() {
        let dir = tmp_dir("storage-backup");
        let file = dir.join("notes.json");

        // 首次写：无上一版 → 不产生备份
        atomic_write_json_with_backup(&file, &serde_json::json!({"v": 1})).unwrap();
        assert!(file.exists(), "主文件未写入");
        assert!(list_backups(&dir.join("backups"), "notes.json")
            .map(|b| b.is_empty())
            .unwrap_or(true));
        // 第二次写：留档 v1
        atomic_write_json_with_backup(&file, &serde_json::json!({"v": 2})).unwrap();
        // 第三次写：距上次留档不足 5 分钟 → 防抖跳过（仍成功写主文件）
        atomic_write_json_with_backup(&file, &serde_json::json!({"v": 3})).unwrap();
        let backups = list_backups(&dir.join("backups"), "notes.json").unwrap();
        assert_eq!(backups.len(), 1, "防抖后应只有 1 份留档: {backups:?}");
        let data = fs::read_to_string(&file).unwrap();
        assert!(data.contains("\"v\": 3"), "主文件应为最新版: {data}");
        // 留档内容是 v1（跳过了 v2 的留档）
        let bak = fs::read_to_string(dir.join("backups").join(&backups[0])).unwrap();
        assert!(bak.contains("\"v\": 1"), "留档应是上一版 v1: {bak}");

        // 修剪：手工塞 35 份旧留档，把 mtime 全部拨到 10 分钟前以绕过防抖，再写一次 → 保留 30
        let bak_dir = dir.join(BACKUP_DIR_NAME);
        let old = SystemTime::now() - Duration::from_secs(600);
        for i in 0..35 {
            let name = format!("notes.json.2026-01-01T00-00-{i:02}-000Z.bak");
            fs::write(bak_dir.join(name), "old").unwrap();
        }
        for entry in fs::read_dir(&bak_dir).unwrap() {
            let path = entry.unwrap().path();
            fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(old)
                .unwrap();
        }
        atomic_write_json_with_backup(&file, &serde_json::json!({"v": 4})).unwrap();
        let backups = list_backups(&bak_dir, "notes.json").unwrap();
        assert_eq!(backups.len(), BACKUP_KEEP, "应修剪为 {BACKUP_KEEP} 份");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_queue_serializes_and_isolates_failures() {
        let q = Arc::new(WriteQueue::new());
        let counter = Arc::new(AtomicI64::new(0));
        let ok_count = Arc::new(AtomicI64::new(0));
        let err_count = Arc::new(AtomicI64::new(0));
        let mut handles = Vec::new();
        for i in 0..50 {
            let q = q.clone();
            let counter = counter.clone();
            let ok_count = ok_count.clone();
            let err_count = err_count.clone();
            handles.push(thread::spawn(move || {
                let result = q.do_write(Path::new("same-file"), || {
                    let v = counter.fetch_add(1, Ordering::SeqCst) + 1;
                    thread::sleep(Duration::from_millis(1));
                    assert_eq!(v, counter.load(Ordering::SeqCst), "写队列未串行化");
                    if i % 2 == 0 {
                        Err("boom")
                    } else {
                        Ok(())
                    }
                });
                match result {
                    Ok(()) => ok_count.fetch_add(1, Ordering::SeqCst),
                    Err(_) => err_count.fetch_add(1, Ordering::SeqCst),
                };
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(counter.load(Ordering::SeqCst), 50, "50 个任务都应执行");
        assert_eq!(ok_count.load(Ordering::SeqCst), 25);
        assert_eq!(err_count.load(Ordering::SeqCst), 25);
        // 失败之后队列仍然可用
        q.do_write(Path::new("same-file"), || Ok::<(), &str>(()))
            .expect("失败后队列卡死");
        // 不同文件互不阻塞
        let done = Arc::new(AtomicI64::new(0));
        let done2 = done.clone();
        let q2 = q.clone();
        let handle = thread::spawn(move || {
            q2.do_write(Path::new("file-a"), || {
                thread::sleep(Duration::from_millis(20));
            });
            done2.store(1, Ordering::SeqCst);
        });
        handle.join().unwrap();
        assert_eq!(done.load(Ordering::SeqCst), 1, "跨文件被意外阻塞");
    }

    #[test]
    fn send_error_respects_status() {
        let resp = send_error_for(
            &BodyError::TooLarge {
                limit: 2048,
                close: false,
            },
            500,
        );
        assert_eq!(resp.status(), StatusCode::PAYLOAD_TOO_LARGE);
        let resp = send_error_for(&io::Error::other("plain"), 500);
        assert_eq!(resp.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let resp = send_error_for(&StatusError::new(403, "forbidden"), 500);
        assert_eq!(resp.status(), StatusCode::FORBIDDEN);
        let resp = send_error_for(
            &BodyError::TooLarge {
                limit: 2048,
                close: true,
            },
            500,
        );
        assert_eq!(resp.headers()[header::CONNECTION], "close");
    }

    #[test]
    fn utc_stamp_shape() {
        let stamp = utc_stamp();
        assert_eq!(stamp.len(), 24, "{stamp}");
        assert!(stamp.ends_with('Z'));
        assert!(!stamp.contains(':') && !stamp.contains('.'));
    }
}
