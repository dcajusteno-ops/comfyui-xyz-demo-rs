//! 窗口外观（DWM 标题栏 / 边框）共享类型与持久化读取
//! （对齐 `internal/winchrome/winchrome.go` 的 `Appearance`/`Caps` 与 `internal/api/window.go` 的 `LoadPersistedAppearance`）。

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// ui-state 里的键名（`comfyui_` 前缀才能被 ErrorBoundary 的「重置本地配置」一并清掉）。
pub const WINDOW_APPEARANCE_KEY: &str = "comfyui_xyz_window_appearance";
/// 改造前的旧键（值只有 `light`/`dark`），仅用于首启兜底。
pub const LEGACY_THEME_KEY: &str = "comfyui_xyz_theme";

/// 窗口外观请求体（同时也是 `/xyz/window/appearance` 的 JSON 结构）。
/// 颜色为 `#rrggbb`；空字符串表示该属性复位为系统默认。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Appearance {
    #[serde(default)]
    pub dark: bool,
    #[serde(default)]
    pub caption_color: String,
    #[serde(default)]
    pub text_color: String,
    #[serde(default)]
    pub border_color: String,
}

/// 如实反映各属性在当前系统上是否真的生效（Win10 只有 `immersiveDark` 为 true）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Caps {
    pub immersive_dark: bool,
    pub caption_color: bool,
    pub text_color: bool,
    pub border_color: bool,
}

/// 读上次落盘的外观，供创建窗口之前调用（把「窗口显示 → 上色」间隔压到最小）。
/// 没有任何记录时退回旧键 `comfyui_xyz_theme` 的明暗值，让从旧版本升上来的用户也能一开窗就对色。
pub fn load_persisted_appearance(ui_state_file: &Path) -> Appearance {
    let Ok(raw) = fs::read_to_string(ui_state_file) else {
        return Appearance::default();
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Appearance::default();
    };
    let Some(data) = value.get("data").and_then(|v| v.as_object()) else {
        return Appearance::default();
    };
    if let Some(raw_app) = data.get(WINDOW_APPEARANCE_KEY).and_then(|v| v.as_object()) {
        let string_of = |key: &str| {
            raw_app
                .get(key)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned()
        };
        return Appearance {
            dark: raw_app
                .get("dark")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            caption_color: string_of("captionColor"),
            text_color: string_of("textColor"),
            border_color: string_of("borderColor"),
        };
    }
    if let Some(legacy) = data.get(LEGACY_THEME_KEY).and_then(|v| v.as_str()) {
        return Appearance {
            dark: legacy == "dark",
            ..Appearance::default()
        };
    }
    Appearance::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp_file(name: &str) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("target")
            .join("test-tmp")
            .join(format!("window-appearance-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join("ui-state.json")
    }

    fn summary(app: &Appearance) -> String {
        format!(
            "dark={} caption={} text={} border={}",
            app.dark, app.caption_color, app.text_color, app.border_color
        )
    }

    #[test]
    fn loads_persisted_appearance_cases() {
        let cases = [
            (
                r##"{"revision":7,"data":{"comfyui_xyz_window_appearance":{"dark":true,"captionColor":"#16121f","textColor":"#ece9f5","borderColor":"#3b2f52"}}}"##,
                "dark=true caption=#16121f text=#ece9f5 border=#3b2f52",
            ),
            (
                r#"{"revision":464,"data":{"comfyui_xyz_theme":"dark"}}"#,
                "dark=true caption= text= border=",
            ),
            (
                r#"{"revision":1,"data":{"comfyui_xyz_theme":"light"}}"#,
                "dark=false caption= text= border=",
            ),
            (
                r#"{"revision":2,"data":{"comfyui_xyz_window_appearance":{"dark":false,"captionColor":"","textColor":"","borderColor":""}}}"#,
                "dark=false caption= text= border=",
            ),
            (
                r#"{"revision":3,"data":{"comfyui_active_tab":"default"}}"#,
                "dark=false caption= text= border=",
            ),
            (
                r#"{"revision":4,"data":"坏数据"}"#,
                "dark=false caption= text= border=",
            ),
        ];
        for (i, (contents, want)) in cases.iter().enumerate() {
            let file = tmp_file(&format!("case{i}"));
            fs::write(&file, contents).unwrap();
            let got = load_persisted_appearance(&file);
            assert_eq!(&summary(&got), want, "case {i}");
            let _ = fs::remove_dir_all(file.parent().unwrap());
        }
    }

    #[test]
    fn missing_file_returns_zero_value() {
        let file = tmp_file("missing");
        let got = load_persisted_appearance(&file);
        assert_eq!(got, Appearance::default());
        let _ = fs::remove_dir_all(file.parent().unwrap());
    }
}
