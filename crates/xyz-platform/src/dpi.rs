//! 进程级 DPI 感知（对齐 `main.go` 的 `setDPIAware`）：优先 Per-Monitor V2，失败降级 System Aware。
//! 必须在创建任何窗口之前调用，否则 WebView2 内容会被系统按 96 DPI 渲染再拉伸。

use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::SetProcessDPIAware;

pub fn set_dpi_aware() {
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_ok() {
            return;
        }
        let _ = SetProcessDPIAware();
    }
}
