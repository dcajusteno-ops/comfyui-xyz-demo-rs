//! 外部工具启动器（`/xyz/launcher`，对齐 `internal/launcher/launcher.go` / `server/launcher.ts`）：
//! CRUD + `/run` 启动 + `/icon` 从 .exe 提取图标（PowerShell ExtractAssociatedIcon → data/icons/<md5>.png 缓存）。
//! 功能不依赖 ComfyUI——离线时照常可用。

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use axum::extract::Request;
use axum::http::Method;
use axum::response::Response;
use base64::Engine;
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::query::query_get;
use crate::storage::{
    atomic_write, read_json_body, send_error_for, send_json, send_json_raw, WriteQueue,
    DEFAULT_BODY_LIMIT,
};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tool {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub path: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub args: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
}

pub struct LauncherStore {
    root: PathBuf,
    queue: Arc<WriteQueue>,
}

impl LauncherStore {
    pub fn new(root: PathBuf, queue: Arc<WriteQueue>) -> Self {
        Self { root, queue }
    }

    fn tools_file(&self) -> PathBuf {
        self.root.join("data").join("launcher-tools.json")
    }

    fn icons_dir(&self) -> PathBuf {
        self.root.join("data").join("icons")
    }

    fn read_tools(&self) -> Vec<Tool> {
        let Ok(raw) = fs::read(self.tools_file()) else {
            return Vec::new();
        };
        serde_json::from_slice::<Vec<Tool>>(&raw).unwrap_or_default()
    }

    fn write_tools(&self, tools: &[Tool]) -> std::io::Result<()> {
        let file = self.tools_file();
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        // 直接序列化结构体（保留 Go Tool 字段顺序 id/name/path/args/icon，两空格缩进、无尾随换行）
        let text = serde_json::to_string_pretty(tools).map_err(std::io::Error::other)?;
        atomic_write(&file, text.as_bytes())
    }

    pub async fn handle(&self, req: Request) -> Response {
        let pathname = req.uri().path().to_owned();
        let method = req.method().clone();

        if pathname.ends_with("/run") {
            if method != Method::POST {
                return method_not_allowed();
            }
            return self.handle_run(req).await;
        }
        if pathname.ends_with("/icon") {
            if method != Method::POST {
                return method_not_allowed();
            }
            return self.handle_extract_icon(req).await;
        }

        match method {
            Method::GET => {
                let tools = self.read_tools();
                let body = format!(
                    r#"{{"success":true,"tools":{}}}"#,
                    serde_json::to_string(&tools).unwrap_or_else(|_| "[]".to_owned())
                );
                send_json_raw(200, &body)
            }
            Method::POST => {
                let payload = match read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
                    Ok(payload) => payload,
                    Err(err) => return send_error_for(&err, 500),
                };
                let Some(mut tool) = sanitize_tool_input(&payload) else {
                    return send_json(
                        400,
                        &json!({"success": false, "error": "缺少 name 或 path 字段"}),
                    );
                };
                tool.id = uuid::Uuid::new_v4().to_string();
                let file = self.tools_file();
                let result = self.queue.do_write(&file, || -> std::io::Result<()> {
                    let mut tools = self.read_tools();
                    tools.push(tool.clone());
                    self.write_tools(&tools)
                });
                if let Err(err) = result {
                    return send_json(500, &json!({"success": false, "error": err.to_string()}));
                }
                let body = format!(
                    r#"{{"success":true,"tool":{}}}"#,
                    serde_json::to_string(&tool).unwrap_or_else(|_| "{}".to_owned())
                );
                send_json_raw(200, &body)
            }
            Method::PUT => {
                let payload = match read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
                    Ok(payload) => payload,
                    Err(err) => return send_error_for(&err, 500),
                };
                let id = payload
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_owned();
                let Some(mut tool) = sanitize_tool_input(&payload) else {
                    return send_json(
                        400,
                        &json!({"success": false, "error": "缺少 id 或 name/path 字段"}),
                    );
                };
                if id.is_empty() {
                    return send_json(
                        400,
                        &json!({"success": false, "error": "缺少 id 或 name/path 字段"}),
                    );
                }
                tool.id = id.clone();
                let file = self.tools_file();
                let mut updated = false;
                let result = self.queue.do_write(&file, || -> std::io::Result<()> {
                    let mut tools = self.read_tools();
                    if let Some(pos) = tools.iter().position(|t| t.id == id) {
                        tools[pos] = tool.clone();
                        updated = true;
                        return self.write_tools(&tools);
                    }
                    Ok(())
                });
                if let Err(err) = result {
                    return send_json(500, &json!({"success": false, "error": err.to_string()}));
                }
                if !updated {
                    return send_json(404, &json!({"success": false, "error": "tool not found"}));
                }
                send_json(200, &json!({"success": true}))
            }
            Method::DELETE => {
                let mut id = query_get(req.uri(), "id").unwrap_or_default();
                if id.is_empty() {
                    if let Ok(payload) = read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
                        id = payload
                            .get("id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_owned();
                    }
                }
                if id.is_empty() {
                    return send_json(400, &json!({"success": false, "error": "缺少 id 参数"}));
                }
                let file = self.tools_file();
                let mut removed = false;
                let result = self.queue.do_write(&file, || -> std::io::Result<()> {
                    let mut tools = self.read_tools();
                    let before = tools.len();
                    tools.retain(|t| t.id != id);
                    removed = tools.len() != before;
                    if !removed {
                        return Ok(());
                    }
                    self.write_tools(&tools)
                });
                if let Err(err) = result {
                    return send_json(500, &json!({"success": false, "error": err.to_string()}));
                }
                if !removed {
                    return send_json(404, &json!({"success": false, "error": "tool not found"}));
                }
                send_json(200, &json!({"success": true}))
            }
            _ => send_json(
                404,
                &json!({"success": false, "error": "Unknown launcher endpoint"}),
            ),
        }
    }

    async fn handle_run(&self, req: Request) -> Response {
        let payload = match read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
            Ok(payload) => payload,
            Err(err) => return send_error_for(&err, 500),
        };
        let id = payload.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let tools = self.read_tools();
        let Some(tool) = tools.iter().find(|t| t.id == id) else {
            return send_json(404, &json!({"success": false, "error": "tool not found"}));
        };
        let target_path = tool.path.trim().to_owned();
        if target_path.is_empty() {
            return send_json(
                400,
                &json!({"success": false, "error": "tool path is empty"}),
            );
        }
        // 网址无文件可查，跳过存在性检查（本地路径仍要求存在，防拼错路径静默起不来）
        if !is_web_url(&target_path) {
            match fs::metadata(&target_path) {
                Ok(_) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                    return send_json(
                        404,
                        &json!({"success": false, "error": "tool file not found"}),
                    );
                }
                Err(err) => {
                    return send_json(500, &json!({"success": false, "error": err.to_string()}));
                }
            }
        }

        let (file, args, cwd) = resolve_launch_command(&target_path, &tool.args);
        let mut command = Command::new(&file);
        command
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if !cwd.is_empty() {
            command.current_dir(&cwd);
        }
        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
        match command.spawn() {
            Ok(mut child) => {
                // 回收句柄，不阻塞请求
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                send_json(200, &json!({"success": true}))
            }
            Err(err) => send_json(500, &json!({"success": false, "error": err.to_string()})),
        }
    }

    async fn handle_extract_icon(&self, req: Request) -> Response {
        let payload = match read_json_body(req.into_body(), DEFAULT_BODY_LIMIT).await {
            Ok(payload) => payload,
            Err(err) => return send_error_for(&err, 500),
        };
        let target_path = payload
            .get("path")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_owned();
        if target_path.is_empty() || !has_exe_extension(&target_path) {
            return send_json(
                400,
                &json!({"success": false, "error": "仅支持从 .exe 提取图标"}),
            );
        }
        match self.extract_exe_icon(&target_path) {
            Ok(icon) => send_json(200, &json!({"success": true, "icon": icon})),
            Err(err) => send_json(500, &json!({"success": false, "error": err})),
        }
    }

    /// 对齐 TS `extractExeIcon`：PowerShell `ExtractAssociatedIcon` →
    /// `data/icons/<md5(path)>.png` 缓存 → base64 data URL。
    fn extract_exe_icon(&self, target_path: &str) -> Result<String, String> {
        let icons_dir = self.icons_dir();
        fs::create_dir_all(&icons_dir).map_err(|e| e.to_string())?;
        let mut hasher = Md5::new();
        hasher.update(target_path.as_bytes());
        let digest = hasher.finalize();
        let hash: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        let icon_path = icons_dir.join(format!("{hash}.png"));

        if !icon_path.exists() {
            // PowerShell 单引号串的转义是成对单引号（对齐 TS 的 replace(/'/g, "''")）
            let ps_path = target_path.replace('\'', "''");
            let ps_icon_path = icon_path.display().to_string().replace('\'', "''");
            let script = format!(
                "Add-Type -AssemblyName System.Drawing;\
                 $icon = [System.Drawing.Icon]::ExtractAssociatedIcon('{ps_path}');\
                 if ($icon) {{ $b = $icon.ToBitmap(); $b.Save('{ps_icon_path}', [System.Drawing.Imaging.ImageFormat]::Png); $b.Dispose(); $icon.Dispose() }}"
            );
            let mut command = Command::new("powershell");
            command.args(["-NoProfile", "-Command", &script]);
            #[cfg(windows)]
            command.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
            let output = command
                .output()
                .map_err(|e| format!("图标提取失败: {e}: "))?;
            if !output.status.success() {
                let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
                text.push_str(&String::from_utf8_lossy(&output.stderr));
                let code = output.status.code().unwrap_or(-1);
                return Err(format!("图标提取失败: exit status {code}: {}", text.trim()));
            }
        }

        let bytes = fs::read(&icon_path).map_err(|e| e.to_string())?;
        Ok(format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        ))
    }
}

fn method_not_allowed() -> Response {
    send_json(
        405,
        &json!({"success": false, "error": "Method Not Allowed"}),
    )
}

fn sanitize_tool_input(payload: &Map<String, Value>) -> Option<Tool> {
    let name = string_field(payload, "name").trim().to_owned();
    let path = string_field(payload, "path").trim().to_owned();
    if name.is_empty() || path.is_empty() {
        return None;
    }
    Some(Tool {
        id: String::new(),
        name,
        path,
        args: string_field(payload, "args").trim().to_owned(),
        icon: string_field(payload, "icon"),
    })
}

fn string_field(payload: &Map<String, Value>, key: &str) -> String {
    payload
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_owned()
}

/// 对齐 Go `strings.EqualFold(filepath.Ext(targetPath), ".exe")`。
fn has_exe_extension(target_path: &str) -> bool {
    let name = target_path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(target_path);
    match name.rfind('.') {
        Some(idx) => name[idx..].eq_ignore_ascii_case(".exe"),
        None => false,
    }
}

/// 对齐 TS `isWebUrl`：http(s):// 网址（大小写不敏感）。
pub fn is_web_url(target_path: &str) -> bool {
    let lower = target_path.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// 对齐 TS `splitLaunchArgs`（Go `strings.Fields` 语义）。
pub fn split_launch_args(args_string: &str) -> Vec<String> {
    args_string.split_whitespace().map(str::to_owned).collect()
}

/// 对齐 TS `buildLaunchCommand`：
/// - `http(s)://` 网址 → `cmd.exe /c start "" <url> <args...>`，cwd 为空（进程工作目录）；
/// - `.bat/.cmd/.html/.htm/.url` → `cmd.exe /c start "" <path> <args...>`，cwd = 目标所在目录；
/// - 其余直接以目标路径启动，cwd = 目标所在目录。
pub fn resolve_launch_command(
    target_path: &str,
    args_string: &str,
) -> (String, Vec<String>, String) {
    let args = split_launch_args(args_string);
    if is_web_url(target_path) {
        let mut cmd_args = vec![
            "/c".to_owned(),
            "start".to_owned(),
            String::new(),
            target_path.to_owned(),
        ];
        cmd_args.extend(args);
        return ("cmd.exe".to_owned(), cmd_args, String::new());
    }
    let ext = Path::new(target_path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    let cwd = Path::new(target_path)
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    if matches!(ext.as_str(), ".bat" | ".cmd" | ".html" | ".htm" | ".url") {
        let mut cmd_args = vec![
            "/c".to_owned(),
            "start".to_owned(),
            String::new(),
            target_path.to_owned(),
        ];
        cmd_args.extend(args);
        return ("cmd.exe".to_owned(), cmd_args, cwd);
    }
    (target_path.to_owned(), args, cwd)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_launch_command_matches_go() {
        let (file, args, cwd) = resolve_launch_command(r"D:\tools\merger.exe", "--listen 0.0.0.0");
        assert_eq!(file, r"D:\tools\merger.exe");
        assert_eq!(cwd, r"D:\tools");
        assert_eq!(args, vec!["--listen", "0.0.0.0"]);

        let (file, args, _) = resolve_launch_command(r"D:\tools\script.bat", "");
        assert_eq!(file, "cmd.exe");
        assert_eq!(args, vec!["/c", "start", "", r"D:\tools\script.bat"]);

        let (file, _, _) = resolve_launch_command(r"D:\t\page.HTML", "");
        assert_eq!(file, "cmd.exe");

        let (file, _, _) = resolve_launch_command(r"D:\notes\readme.txt", "");
        assert_eq!(file, r"D:\notes\readme.txt");

        let (file, args, cwd) =
            resolve_launch_command("https://example.com/preview.html", "--port 3000");
        assert_eq!(file, "cmd.exe");
        assert_eq!(cwd, "");
        assert_eq!(
            args,
            vec![
                "/c",
                "start",
                "",
                "https://example.com/preview.html",
                "--port",
                "3000"
            ]
        );
        let (file, _, _) = resolve_launch_command("HTTP://localhost:5199", "");
        assert_eq!(file, "cmd.exe");
    }

    #[test]
    fn is_web_url_matches_go() {
        assert!(is_web_url("http://localhost:5199"));
        assert!(is_web_url("HTTPS://Example.com/page"));
        assert!(!is_web_url(r"D:\tools\app.exe"));
        assert!(!is_web_url("ftp://example.com"));
        assert!(!is_web_url("httpx://weird"));
        assert!(!is_web_url(""));
    }

    #[test]
    fn split_launch_args_matches_go() {
        assert_eq!(split_launch_args("  --a   --b \t "), vec!["--a", "--b"]);
        assert!(split_launch_args("").is_empty());
    }

    #[test]
    fn exe_extension_check() {
        assert!(has_exe_extension(r"D:\a\b.exe"));
        assert!(has_exe_extension(r"D:\a\b.EXE"));
        assert!(has_exe_extension(".exe"));
        assert!(!has_exe_extension(r"D:\a\b.exe.txt"));
        assert!(!has_exe_extension(r"D:\a\b"));
    }
}
