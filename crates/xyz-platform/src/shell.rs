//! Shell 能力：`--web` 模式打开系统浏览器；WebView2 的 `openExternal` 仅允许本机地址。

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::process::{Command, Stdio};

use windows::core::PCWSTR;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn wide(value: &str) -> Vec<u16> {
    OsStr::new(value)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// 用系统默认浏览器打开 URL（rundll32 不弹额外控制台窗口；失败静默）。
/// 系统提示音（`MessageBeep(MB_OK)`；对齐前端 `beep()` 的完成提示音）。
pub fn beep() {
    #[cfg(windows)]
    unsafe {
        let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(
            windows::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE(0),
        );
    }
}

pub fn open_url(url: &str) {
    let _ = Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// 仅允许打开本机地址（http://127.0.0.1:* 或 http://localhost:*）。
pub fn open_external_local(target: &str) -> Result<(), String> {
    if !(target.starts_with("http://127.0.0.1:") || target.starts_with("http://localhost:")) {
        return Err("只允许打开本机地址".to_owned());
    }
    let operation = wide("open");
    let file = wide(target);
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(operation.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        return Err("打开外部程序失败".to_owned());
    }
    Ok(())
}
