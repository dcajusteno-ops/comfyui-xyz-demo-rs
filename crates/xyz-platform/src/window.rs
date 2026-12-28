//! 窗口尺寸记忆（对齐 `main.go` 的 `loadWindowSize` / `watchWindowSize` / `primaryScreenSize`）：
//! 默认 1600×1000，读 `data/window-state.json`，按主屏 95% / 92% 钳制；每 2 秒采样窗口矩形变化落盘。

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, GetWindowRect, SM_CXSCREEN, SM_CYSCREEN, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
};

pub const DEFAULT_WIDTH: i32 = 1600;
pub const DEFAULT_HEIGHT: i32 = 1000;
pub const MIN_WIDTH: i32 = 1100;
pub const MIN_HEIGHT: i32 = 700;

/// 按标题查找顶层窗口句柄（egui/eframe 窗口创建后取 HWND 用）。
pub fn find_window_by_title(title: &str) -> Option<isize> {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    let wide = HSTRING::from(title);
    let hwnd = unsafe { FindWindowW(None, &wide) }.ok()?;
    if hwnd.0.is_null() {
        None
    } else {
        Some(hwnd.0 as isize)
    }
}

pub fn primary_screen_size() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// 系统 DPI 缩放（96 DPI = 1.0）。`window-state.json` 存的是物理像素外框（与 Go 版一致），
/// 而 eframe 的 `with_inner_size` 用逻辑点，换算必须除以该缩放。
pub fn dpi_scale() -> f32 {
    let dpi = unsafe { GetDpiForSystem() };
    if dpi == 0 {
        1.0
    } else {
        dpi as f32 / 96.0
    }
}

/// 把 `window-state.json` 里的物理外框尺寸换算成 `with_inner_size` 需要的逻辑客户区尺寸
/// （按标准 `WS_OVERLAPPEDWINDOW` 边框 + 标题栏扣除 chrome，再除以 DPI 缩放）。
pub fn outer_to_inner_logical(outer_w: i32, outer_h: i32) -> (f32, f32) {
    let dpi = unsafe { GetDpiForSystem() }.max(96);
    let mut rect = RECT::default();
    let ok = unsafe {
        AdjustWindowRectExForDpi(
            &mut rect,
            WS_OVERLAPPEDWINDOW,
            false,
            WINDOW_EX_STYLE(0),
            dpi,
        )
    }
    .is_ok();
    let (chrome_w, chrome_h) = if ok {
        (rect.right - rect.left, rect.bottom - rect.top)
    } else {
        (0, 0)
    };
    let scale = dpi as f32 / 96.0;
    (
        (outer_w - chrome_w).max(200) as f32 / scale,
        (outer_h - chrome_h).max(200) as f32 / scale,
    )
}

/// 主屏工作区（扣除任务栏）内居中一个 `inner_w × inner_h`（逻辑点）客户区的窗口左上角位置
/// （逻辑点，对齐 Go 版 WebView2 窗口的 `Center: true`）。
pub fn center_position_logical(inner_w: f32, inner_h: f32) -> (f32, f32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let dpi = unsafe { GetDpiForSystem() }.max(96);
    let scale = dpi as f32 / 96.0;
    let mut work = RECT::default();
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut work as *mut RECT as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok();
    let (wx, wy, ww, wh) = if ok && work.right > work.left && work.bottom > work.top {
        (
            work.left as f32,
            work.top as f32,
            (work.right - work.left) as f32,
            (work.bottom - work.top) as f32,
        )
    } else {
        let (sw, sh) = primary_screen_size();
        (0.0, 0.0, sw as f32, sh as f32)
    };
    let mut rect = RECT::default();
    let ok = unsafe {
        AdjustWindowRectExForDpi(
            &mut rect,
            WS_OVERLAPPEDWINDOW,
            false,
            WINDOW_EX_STYLE(0),
            dpi,
        )
    }
    .is_ok();
    let (chrome_w, chrome_h) = if ok {
        (
            (rect.right - rect.left) as f32,
            (rect.bottom - rect.top) as f32,
        )
    } else {
        (0.0, 0.0)
    };
    let outer_w = inner_w * scale + chrome_w;
    let outer_h = inner_h * scale + chrome_h;
    let x = wx + ((ww - outer_w) / 2.0).max(0.0);
    let y = wy + ((wh - outer_h) / 2.0).max(0.0);
    (x / scale, y / scale)
}

/// 读取上次窗口尺寸并钳制到主屏（95% 宽 / 92% 高）。
pub fn load_window_size(state_file: &Path) -> (i32, i32) {
    let (mut width, mut height) = (DEFAULT_WIDTH, DEFAULT_HEIGHT);
    if let Ok(raw) = fs::read_to_string(state_file) {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) {
            let w = value.get("width").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            let h = value.get("height").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            if w >= 400 && h >= 300 {
                width = w;
                height = h;
            }
        }
    }
    let (sw, sh) = primary_screen_size();
    let max_w = sw * 95 / 100;
    let max_h = sh * 92 / 100;
    if width > max_w || height > max_h {
        width = width.min(max_w);
        height = height.min(max_h);
    }
    (width, height)
}

/// 修剪进程工作集（启动完成后调用一次）：把已不再访问的文件映射页（exe 镜像 / DLL）
/// 交还系统，降低空载 Working Set；私有内存不变，后续访问会按需缺页载入。
pub fn trim_working_set() {
    unsafe {
        let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// 当前进程 Working Set（RSS，MB），侧栏内存指示用。
pub fn process_rss_mb() -> f32 {
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
    };
    if ok.is_ok() {
        counters.WorkingSetSize as f32 / (1024.0 * 1024.0)
    } else {
        0.0
    }
}

/// 周期采样窗口矩形，变化即原子写 `window-state.json`（最小化时坐标为 -32000，跳过）。
pub fn watch_window_size(hwnd: isize, state_file: PathBuf, initial: (i32, i32)) {
    thread::spawn(move || {
        let mut last = initial;
        loop {
            thread::sleep(Duration::from_secs(2));
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(HWND(hwnd as *mut _), &mut rect) }.is_err() {
                continue;
            }
            if rect.left < -30000 || rect.top < -30000 {
                continue;
            }
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            if width < 200 || height < 200 || (width, height) == last {
                continue;
            }
            last = (width, height);
            if let Some(parent) = state_file.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let value = serde_json::json!({"width": width, "height": height});
            let text = serde_json::to_string_pretty(&value).unwrap_or_default();
            let tmp = state_file.with_extension(format!("tmp{}", std::process::id()));
            if fs::write(&tmp, text).is_ok() {
                let _ = fs::rename(&tmp, &state_file);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_state(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("target")
            .join("test-tmp")
            .join(format!("window-it-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create tmp dir");
        dir.join("window-state.json")
    }

    #[test]
    fn outer_to_inner_logical_subtracts_chrome_and_scales() {
        let scale = dpi_scale();
        assert!(scale >= 1.0);
        let (w, h) = outer_to_inner_logical(1600, 1000);
        assert!(w > 200.0 && w <= 1600.0 / scale, "{w}");
        assert!(h > 200.0 && h <= 1000.0 / scale, "{h}");
        let (small_w, small_h) = outer_to_inner_logical(300, 300);
        assert!(small_w >= 200.0 && small_h >= 200.0);
    }

    #[test]
    fn center_position_is_within_work_area() {
        let (sw, sh) = primary_screen_size();
        let scale = dpi_scale();
        let (x, y) = center_position_logical(1200.0, 700.0);
        assert!(x >= 0.0 && y >= 0.0, "{x},{y}");
        assert!(x * scale < sw as f32, "{x}");
        assert!(y * scale < sh as f32, "{y}");
        let (ox, oy) = center_position_logical(sw as f32 / scale, sh as f32 / scale);
        assert!(ox >= 0.0 && oy >= 0.0);
    }

    /// 移植 Go `winstate_test.go` 的 `TestLoadWindowSize`：恢复 / 钳制 / 容错。
    #[test]
    fn load_window_size_restores_clamps_and_falls_back() {
        let file = tmp_state("load");
        let (sw, sh) = primary_screen_size();
        let def_w = DEFAULT_WIDTH.min(sw * 95 / 100);
        let def_h = DEFAULT_HEIGHT.min(sh * 92 / 100);

        // 无文件 → 钳制后的默认尺寸
        assert_eq!(load_window_size(&file), (def_w, def_h));

        // 合法记忆 → 原样恢复
        fs::write(&file, r#"{"width":1400,"height":900}"#).unwrap();
        assert_eq!(load_window_size(&file), (1400, 900));

        // 超大值 → 钳制到主屏 95% 宽 / 92% 高
        fs::write(&file, r#"{"width":99999,"height":99999}"#).unwrap();
        let (w, h) = load_window_size(&file);
        assert!(w <= sw * 95 / 100 && h <= sh * 92 / 100, "{w}x{h}");

        // 损坏文件 → 钳制后的默认尺寸
        fs::write(&file, "not json").unwrap();
        assert_eq!(load_window_size(&file), (def_w, def_h));

        // 过小值 → 钳制后的默认尺寸
        fs::write(&file, r#"{"width":10,"height":10}"#).unwrap();
        assert_eq!(load_window_size(&file), (def_w, def_h));
    }
}
