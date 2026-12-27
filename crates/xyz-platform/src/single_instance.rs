//! 单实例保护（对齐 `main.go` 的 `anotherInstanceRunning`）：命名互斥体 + 原生提示框。

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};

const MUTEX_NAME: windows::core::PCWSTR = w!("Local\\ComfyUI-XYZ-Web.SingleInstance");

/// 已有实例在跑时弹原生提示框并返回 true；否则持有互斥体（随进程生命周期）并返回 false。
pub fn another_instance_running(title: &str, message: &str) -> bool {
    unsafe {
        match CreateMutexW(None, false, MUTEX_NAME) {
            Ok(handle) => {
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let text: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
                    let caption: Vec<u16> =
                        title.encode_utf16().chain(std::iter::once(0)).collect();
                    MessageBoxW(
                        None,
                        PCWSTR(text.as_ptr()),
                        PCWSTR(caption.as_ptr()),
                        MB_OK | MB_ICONINFORMATION,
                    );
                    true
                } else {
                    // HANDLE 无 Drop，不 CloseHandle：互斥体随进程退出释放
                    let _ = handle;
                    false
                }
            }
            Err(_) => false,
        }
    }
}
