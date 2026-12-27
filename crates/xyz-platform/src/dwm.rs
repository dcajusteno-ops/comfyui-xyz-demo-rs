//! DWM 标题栏 / 边框跟随主题（对齐 `internal/winchrome/winchrome.go`）：
//! `DWMWA_USE_IMMERSIVE_DARK_MODE`（20，旧版 19）、`DWMWA_BORDER_COLOR`（34）、
//! `DWMWA_CAPTION_COLOR`（35）、`DWMWA_TEXT_COLOR`（36）；不支持的属性静默降级。

use std::ffi::c_void;
use std::sync::Mutex;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWINDOWATTRIBUTE,
};

pub use xyz_core::window_appearance::{
    load_persisted_appearance, Appearance, Caps, LEGACY_THEME_KEY, WINDOW_APPEARANCE_KEY,
};

const DWMWA_USE_IMMERSIVE_DARK_MODE_OLD: DWMWINDOWATTRIBUTE = DWMWINDOWATTRIBUTE(19);
/// `DWMWA_COLOR_DEFAULT` = 交还给系统默认。
pub const COLOR_DEFAULT: u32 = 0xFFFF_FFFF;
/// `DWMWA_COLOR_NONE` = 不绘制（对齐 Go `ColorNone`）。
pub const COLOR_NONE: u32 = 0xFFFF_FFFE;

/// 持有窗口句柄并串行地施加外观（HTTP handler 可能并发调用）。
#[derive(Default)]
pub struct Applier {
    state: Mutex<ApplierState>,
}

#[derive(Default)]
struct ApplierState {
    hwnd: isize,
    last: Option<Appearance>,
    caps: Caps,
}

impl Applier {
    pub fn new() -> Self {
        Self::default()
    }

    /// 记下窗口句柄（窗口创建后立刻调用；0 表示无桌面窗口）。
    pub fn attach(&self, hwnd: isize) {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).hwnd = hwnd;
    }

    /// 是否真的挂在桌面窗口上（决定 `/xyz/window/appearance` 返回 `desktop` 真假）。
    pub fn desktop(&self) -> bool {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).hwnd != 0
    }

    /// 累计探测到的能力位。
    pub fn caps(&self) -> Caps {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).caps
    }

    /// 最近一次成功施加的外观。
    pub fn last_applied(&self) -> Option<Appearance> {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .last
            .clone()
    }

    /// 幂等：值没变就什么都不做（前端每次主题变更都会推一次，boot 时还会重复推一次）。
    pub fn apply(&self, app: &Appearance) -> Caps {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.hwnd == 0 {
            return state.caps;
        }
        if state.last.as_ref() == Some(app) {
            return state.caps;
        }
        let applied = apply(state.hwnd, app);
        state.caps.immersive_dark |= applied.immersive_dark;
        state.caps.caption_color |= applied.caption_color;
        state.caps.text_color |= applied.text_color;
        state.caps.border_color |= applied.border_color;
        state.last = Some(app.clone());
        state.caps
    }
}

/// 施加外观；返回各属性本次是否真正生效（Win10 只有 `immersiveDark` 为 true）。
pub fn apply(hwnd: isize, app: &Appearance) -> Caps {
    let hwnd = HWND(hwnd as *mut c_void);
    let mut caps = Caps::default();
    let dark: i32 = if app.dark { 1 } else { 0 };
    unsafe {
        let mut ok = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const c_void,
            4,
        )
        .is_ok();
        if !ok {
            ok = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE_OLD,
                &dark as *const i32 as *const c_void,
                4,
            )
            .is_ok();
        }
        caps.immersive_dark = ok;
    }
    caps.caption_color = set_color(hwnd, DWMWA_CAPTION_COLOR, &app.caption_color);
    caps.text_color = set_color(hwnd, DWMWA_TEXT_COLOR, &app.text_color);
    caps.border_color = set_color(hwnd, DWMWA_BORDER_COLOR, &app.border_color);
    caps
}

fn set_color(hwnd: HWND, attr: DWMWINDOWATTRIBUTE, value: &str) -> bool {
    let color = color_ref(value);
    unsafe { DwmSetWindowAttribute(hwnd, attr, &color as *const u32 as *const c_void, 4).is_ok() }
}

/// 把 `#rgb` / `#rrggbb` / 6 位无 `#` 转成 COLORREF（`0x00BBGGRR`）；空串或非法值返回 `COLOR_DEFAULT`。
pub fn color_ref(value: &str) -> u32 {
    match parse_hex(value) {
        Some((r, g, b)) => (b as u32) << 16 | (g as u32) << 8 | (r as u32),
        None => COLOR_DEFAULT,
    }
}

/// 对齐 Go `ParseHex`：接受 `#rgb` / `#rrggbb`（也接受不带 `#` 的 6 位形式）。
pub fn parse_hex(value: &str) -> Option<(u8, u8, u8)> {
    let s = value.trim();
    if s.is_empty() {
        return None;
    }
    let s = s.strip_prefix('#').unwrap_or(s);
    let expanded: String = match s.len() {
        3 => {
            let bytes = s.as_bytes();
            let mut out = String::with_capacity(6);
            for b in bytes {
                out.push(*b as char);
                out.push(*b as char);
            }
            out
        }
        6 => s.to_owned(),
        _ => return None,
    };
    let bytes = expanded.as_bytes();
    let mut n: u32 = 0;
    for b in bytes {
        let d = hex_digit(*b)?;
        n = (n << 4) | d as u32;
    }
    Some(((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

fn hex_digit(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_colors_like_go() {
        assert_eq!(parse_hex("#d97706"), Some((217, 119, 6)));
        assert_eq!(parse_hex("d97706"), Some((217, 119, 6)));
        assert_eq!(parse_hex("#abc"), Some((0xaa, 0xbb, 0xcc)));
        assert_eq!(parse_hex("  #ABC  "), Some((0xaa, 0xbb, 0xcc)));
        assert_eq!(parse_hex("#fff"), Some((255, 255, 255)));
        assert_eq!(parse_hex(""), None);
        assert_eq!(parse_hex("#ggg"), None);
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(color_ref("#d97706"), 0x0006_77d9);
        assert_eq!(color_ref(""), COLOR_DEFAULT);
        assert_eq!(color_ref("not-a-color"), COLOR_DEFAULT);
    }

    #[test]
    fn applier_without_window_is_noop() {
        let applier = Applier::new();
        assert!(!applier.desktop());
        assert_eq!(applier.caps(), Caps::default());
        assert_eq!(applier.last_applied(), None);
        let app = Appearance {
            dark: true,
            caption_color: "#16121f".into(),
            ..Appearance::default()
        };
        assert_eq!(applier.apply(&app), Caps::default());
        assert_eq!(applier.last_applied(), None);
        applier.attach(0);
        assert!(!applier.desktop());
    }

    /// 移植 Go `winchrome_test.go` 的 `TestAttachAndDetachDetection`。
    #[test]
    fn attach_and_detach_detection() {
        let applier = Applier::new();
        applier.attach(0x1234);
        assert!(applier.desktop());
        applier.attach(0);
        assert!(!applier.desktop());
    }

    /// 移植 Go `winchrome_test.go` 的 `TestSpecialColorConstants`。
    #[test]
    fn special_color_constants() {
        assert_eq!(COLOR_DEFAULT, 0xFFFF_FFFF);
        assert_eq!(COLOR_NONE, 0xFFFF_FFFE);
    }

    /// 移植 Go `dwm_probe_test.go` 的 `TestDwmRoundTrip`（默认忽略）：
    /// 创建离屏顶层窗口，施加外观后用 `DwmGetWindowAttribute` 读回。
    /// 跑法：`cargo test -p xyz-platform dwm_round_trip_probe -- --ignored --nocapture`
    #[test]
    #[ignore = "创建离屏窗口，仅用于本机人工验证 DWM 链路"]
    fn dwm_round_trip_probe() {
        use windows::core::PCWSTR;
        use windows::Win32::Graphics::Dwm::DwmGetWindowAttribute;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        };

        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let name: Vec<u16> = "winchrome probe\0".encode_utf16().collect();
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                PCWSTR(class.as_ptr()),
                PCWSTR(name.as_ptr()),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                -32000,
                -32000,
                400,
                300,
                None,
                None,
                None,
                None,
            )
        }
        .expect("CreateWindowExW");
        let applier = Applier::new();
        applier.attach(hwnd.0 as isize);
        assert!(applier.desktop());
        let want = Appearance {
            dark: true,
            caption_color: "#1c1917".into(),
            text_color: "#f5f5f4".into(),
            border_color: "#292524".into(),
        };
        let caps = applier.apply(&want);
        println!("本机 DWM 能力位：{caps:?}");
        std::thread::sleep(std::time::Duration::from_millis(500));

        let read_back = |attr: DWMWINDOWATTRIBUTE| -> Option<u32> {
            let mut out: u32 = 0;
            let ok = unsafe {
                DwmGetWindowAttribute(hwnd, attr, &mut out as *mut u32 as *mut c_void, 4)
            }
            .is_ok();
            ok.then_some(out)
        };
        if let Some(value) = read_back(DWMWINDOWATTRIBUTE(20)) {
            println!("immersive dark 读回 = {value}（设置值 1）");
            assert_eq!(value, 1, "immersive dark 读回");
        } else {
            println!("immersive dark 读回失败（该属性在本机不可查询）");
        }
        for (label, attr, hex) in [
            (
                "caption color",
                DWMWA_CAPTION_COLOR,
                want.caption_color.as_str(),
            ),
            ("text color", DWMWA_TEXT_COLOR, want.text_color.as_str()),
            (
                "border color",
                DWMWA_BORDER_COLOR,
                want.border_color.as_str(),
            ),
        ] {
            match read_back(attr) {
                Some(got) => {
                    println!(
                        "{label} 读回 = 0x{got:08X}（设置值 {hex} → 0x{:08X}）",
                        color_ref(hex)
                    );
                    assert_eq!(got, color_ref(hex), "{label}");
                }
                None => println!("{label} 读回失败（本机不支持该属性，符合 Win10 预期）"),
            }
        }
        if caps.caption_color {
            let _ = applier.apply(&Appearance::default());
            std::thread::sleep(std::time::Duration::from_millis(300));
            if let Some(got) = read_back(DWMWA_CAPTION_COLOR) {
                println!(
                    "复位后 caption color = 0x{got:08X}（COLOR_DEFAULT = 0x{COLOR_DEFAULT:08X}）"
                );
            }
        }
        unsafe {
            let _ = DestroyWindow(hwnd);
        }
    }
}
