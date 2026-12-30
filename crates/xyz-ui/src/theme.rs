//! 主题库（对齐 `src/lib/theme.ts`）：内置浅色/深色 + 预置配色 + 自定义调色板 + 壁纸配置 + 派生令牌。
//!
//! 持久化格式与前端 `comfyui_xyz_theme_library`（ui-state 键）完全一致，Go/Rust/前端可交替读写。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::tokens::ThemeBase;
use crate::tokens_data;

pub const THEME_LIBRARY_KEY: &str = "comfyui_xyz_theme_library";
pub const THEME_LIBRARY_VERSION: u32 = 2;
pub const BUILTIN_LIGHT_ID: &str = "builtin-light";
pub const BUILTIN_DARK_ID: &str = "builtin-dark";
pub const DEFAULT_SURFACE_ALPHA: f32 = 0.72;
pub const DEFAULT_WALLPAPER_DIM: f32 = 0.35;
pub const WALLPAPER_GLASS_FACTOR: f32 = 0.5;
pub const WALLPAPER_LIGHT_MIN_ALPHA: f32 = 0.80;
pub const WALLPAPER_LIGHT_TEXT: &str = "#1c1917";
pub const WALLPAPER_LIGHT_MUTED: &str = "#44403c";
pub const WALLPAPER_DARK_MUTED: &str = "#d6d3d1";
pub const WALLPAPER_ROUTE_PREFIX: &str = "/xyz/theme/wallpaper";
pub const WALLPAPER_PAGE_VAR: &str = "wallpaper-page";
pub const WALLPAPER_BASE_VAR: &str = "wallpaper-base";

/// 壁纸模式下需要半透明化的表面令牌（`input-bg` / `modal-bg` 有意保持实底）。
const WALLPAPER_SURFACE_TOKENS: [&str; 5] = [
    "surface",
    "surface-alt",
    "surface-hover",
    "sidebar-bg",
    "topbar-bg",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperKind {
    #[default]
    None,
    File,
    Url,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WallpaperFit {
    #[default]
    Cover,
    Contain,
    Auto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CaptionMode {
    #[default]
    Wallpaper,
    Theme,
    Custom,
}

fn round3<S: serde::Serializer>(value: &f32, serializer: S) -> Result<S::Ok, S::Error> {
    let rounded = ((*value as f64) * 1000.0).round() / 1000.0;
    serializer.serialize_f64(rounded)
}

fn round3_f32(value: f32) -> f32 {
    (value * 1000.0).round() / 1000.0
}

fn default_dim() -> f32 {
    DEFAULT_WALLPAPER_DIM
}

fn default_surface_alpha() -> f32 {
    DEFAULT_SURFACE_ALPHA
}

fn default_true() -> bool {
    true
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WallpaperConfig {
    #[serde(default)]
    pub kind: WallpaperKind,
    #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default)]
    pub fit: WallpaperFit,
    #[serde(default = "default_dim", serialize_with = "round3")]
    pub dim: f32,
    #[serde(default = "default_surface_alpha", serialize_with = "round3")]
    pub surface_alpha: f32,
    #[serde(default)]
    pub blur: bool,
}

impl Default for WallpaperConfig {
    fn default() -> Self {
        Self {
            kind: WallpaperKind::None,
            reference: None,
            url: None,
            fit: WallpaperFit::Cover,
            dim: DEFAULT_WALLPAPER_DIM,
            surface_alpha: DEFAULT_SURFACE_ALPHA,
            blur: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeDefinition {
    pub id: String,
    pub name: String,
    pub base: ThemeBase,
    #[serde(default)]
    pub palette: BTreeMap<String, String>,
    #[serde(default)]
    pub wallpaper: WallpaperConfig,
    #[serde(default, skip_serializing_if = "is_false")]
    pub builtin: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeLibraryState {
    pub version: u32,
    pub themes: Vec<ThemeDefinition>,
    pub active_theme_id: String,
    #[serde(default = "default_true")]
    pub window_chrome: bool,
    #[serde(default)]
    pub caption_mode: CaptionMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption_color: Option<String>,
}

fn make_theme(
    id: &str,
    name: &str,
    base: ThemeBase,
    palette: &[(&str, &str)],
    builtin: bool,
    locked: bool,
) -> ThemeDefinition {
    ThemeDefinition {
        id: id.to_owned(),
        name: name.to_owned(),
        base,
        palette: palette
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect(),
        wallpaper: WallpaperConfig::default(),
        builtin,
        locked,
        created_at: 0,
        updated_at: 0,
    }
}

pub fn builtin_light() -> ThemeDefinition {
    make_theme(BUILTIN_LIGHT_ID, "浅色", ThemeBase::Light, &[], true, false)
}

pub fn builtin_dark() -> ThemeDefinition {
    make_theme(BUILTIN_DARK_ID, "深色", ThemeBase::Dark, &[], true, false)
}

pub fn preset_themes() -> Vec<ThemeDefinition> {
    tokens_data::PRESETS
        .iter()
        .map(|preset| {
            let base = if preset.base == "dark" {
                ThemeBase::Dark
            } else {
                ThemeBase::Light
            };
            make_theme(preset.id, preset.name, base, preset.palette, false, true)
        })
        .collect()
}

pub fn create_default_library() -> ThemeLibraryState {
    let mut themes = vec![builtin_light(), builtin_dark()];
    themes.extend(preset_themes());
    ThemeLibraryState {
        version: THEME_LIBRARY_VERSION,
        themes,
        active_theme_id: BUILTIN_LIGHT_ID.to_owned(),
        window_chrome: true,
        caption_mode: CaptionMode::Wallpaper,
        caption_color: None,
    }
}

pub fn get_active_theme(state: &ThemeLibraryState) -> &ThemeDefinition {
    state
        .themes
        .iter()
        .find(|theme| theme.id == state.active_theme_id)
        .or_else(|| state.themes.first())
        .expect("theme library always contains builtin themes")
}

pub fn is_wallpaper_active(wp: &WallpaperConfig) -> bool {
    match wp.kind {
        WallpaperKind::File => wp.reference.as_deref().is_some_and(is_valid_wallpaper_ref),
        WallpaperKind::Url => !sanitize_url(wp.url.as_deref().unwrap_or("")).is_empty(),
        WallpaperKind::None => false,
    }
}

/// 壁纸文件名白名单：64 位小写 hex + 受支持扩展名。
pub fn is_valid_wallpaper_ref(value: &str) -> bool {
    let Some((hash, ext)) = value.split_once('.') else {
        return false;
    };
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif")
}

/// URL 白名单：只放行 http/https/data:image。
pub fn sanitize_url(value: &str) -> String {
    let v = value.trim();
    if v.is_empty() {
        return String::new();
    }
    let lower = v.to_ascii_lowercase();
    if lower.starts_with("data:image/") && v.contains(';') {
        return v.to_owned();
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return v.to_owned();
    }
    String::new()
}

/// 壁纸最终 URL（file → 服务端路由；url → 原样；非法/为空 → ""）。
pub fn wallpaper_url(wp: &WallpaperConfig) -> String {
    match wp.kind {
        WallpaperKind::File => {
            let reference = wp.reference.as_deref().unwrap_or("");
            if is_valid_wallpaper_ref(reference) {
                format!("{WALLPAPER_ROUTE_PREFIX}/{reference}")
            } else {
                String::new()
            }
        }
        WallpaperKind::Url => sanitize_url(wp.url.as_deref().unwrap_or("")),
        WallpaperKind::None => String::new(),
    }
}

pub fn clamp01(value: f32) -> f32 {
    if !value.is_finite() {
        return 0.0;
    }
    value.clamp(0.0, 1.0)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

fn clamp255(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

pub fn parse_hex(value: &str) -> Option<Rgba> {
    let hex = value.trim().strip_prefix('#')?;
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let expanded: String = match hex.len() {
        3 | 4 => hex.chars().flat_map(|c| [c, c]).collect(),
        6 | 8 => hex.to_owned(),
        _ => return None,
    };
    let full = if expanded.len() == 6 {
        format!("{expanded}ff")
    } else {
        expanded
    };
    let n = u32::from_str_radix(&full, 16).ok()?;
    Some(Rgba {
        r: ((n >> 24) & 255) as f32,
        g: ((n >> 16) & 255) as f32,
        b: ((n >> 8) & 255) as f32,
        a: (n & 255) as f32 / 255.0,
    })
}

/// `#rrggbb` → `"217, 119, 6"`（对齐 styles.css 的 `--accent-rgb` 格式）。
pub fn hex_to_rgb(value: &str) -> Option<String> {
    let c = parse_hex(value)?;
    Some(format!(
        "{}, {}, {}",
        clamp255(c.r),
        clamp255(c.g),
        clamp255(c.b)
    ))
}

/// 任意受支持的 CSS 颜色（hex / rgb() / rgba()）→ Rgba。
pub fn parse_rgba(value: &str) -> Option<Rgba> {
    if let Some(hex) = parse_hex(value) {
        return Some(hex);
    }
    let v = value.trim();
    let body = v
        .strip_prefix("rgba(")
        .or_else(|| v.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let parts: Vec<&str> = body.split(',').map(str::trim).collect();
    if parts.len() < 3 {
        return None;
    }
    let channel = |s: &str| s.parse::<f32>().ok().map(clamp255);
    let r = channel(parts[0])? as f32;
    let g = channel(parts[1])? as f32;
    let b = channel(parts[2])? as f32;
    let a = match parts.get(3) {
        Some(raw) => clamp01(raw.parse::<f32>().ok()?),
        None => 1.0,
    };
    Some(Rgba { r, g, b, a })
}

pub fn to_css_rgba(c: Rgba) -> String {
    format!(
        "rgba({}, {}, {}, {:.3})",
        clamp255(c.r),
        clamp255(c.g),
        clamp255(c.b),
        clamp01(c.a)
    )
}

pub fn to_hex(c: Rgba) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        clamp255(c.r),
        clamp255(c.g),
        clamp255(c.b)
    )
}

/// 标准 alpha 合成：fg 叠在 bg 之上。
pub fn composite_over(fg: Rgba, bg: Rgba) -> Rgba {
    let a = fg.a + bg.a * (1.0 - fg.a);
    if a <= 0.0 {
        return Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        };
    }
    let mix = |f: f32, b: f32| (f * fg.a + b * bg.a * (1.0 - fg.a)) / a;
    Rgba {
        r: clamp255(mix(fg.r, bg.r)) as f32,
        g: clamp255(mix(fg.g, bg.g)) as f32,
        b: clamp255(mix(fg.b, bg.b)) as f32,
        a,
    }
}

fn linearize(channel: f32) -> f32 {
    let c = clamp01(channel / 255.0);
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn relative_luminance(c: Rgba) -> f32 {
    0.2126 * linearize(c.r) + 0.7152 * linearize(c.g) + 0.0722 * linearize(c.b)
}

pub fn contrast_ratio(a: Rgba, b: Rgba) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// 内置兜底令牌值（`BASE_FALLBACK[base][token]`）。
pub fn base_fallback(base: ThemeBase, token: &str) -> Option<&'static str> {
    let table = match base {
        ThemeBase::Light => tokens_data::LIGHT,
        ThemeBase::Dark => tokens_data::DARK,
    };
    table
        .iter()
        .find(|(key, _)| *key == token)
        .map(|(_, value)| *value)
}

/// hex/rgb/rgba → `#rrggbb`（带 alpha 的先按 base 底色合成）；解析失败返回 fallback。
pub fn resolve_solid_color(value: &str, fallback: &str, base: ThemeBase) -> String {
    let Some(c) = parse_rgba(value) else {
        return fallback.to_owned();
    };
    if c.a >= 1.0 {
        return to_hex(c);
    }
    let bg = base_fallback(base, "surface-alt").and_then(parse_rgba);
    match bg {
        Some(bg) => to_hex(composite_over(c, bg)),
        None => fallback.to_owned(),
    }
}

/// 某个令牌的「当前生效值」：用户覆盖优先，否则取内置兜底。
pub fn effective_token(theme: &ThemeDefinition, token: &str) -> Option<String> {
    if let Some(own) = theme.palette.get(token) {
        if !own.trim().is_empty() {
            return Some(own.trim().to_owned());
        }
    }
    base_fallback(theme.base, token).map(str::to_owned)
}

/// 计算需要应用的令牌（对齐 `derivePaletteVars`）：
/// - 用户显式覆盖的令牌原样写入；
/// - accent / 语义色额外派生 `-rgb`、`-soft`；
/// - 壁纸模式下把表面令牌按 surfaceAlpha 半透明化，并派生 `-solid` / `-glass` / `wallpaper-page` / `wallpaper-base`。
pub fn derive_palette_vars(
    theme: &ThemeDefinition,
    wallpaper_on: bool,
) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    let soft_alpha = if theme.base == ThemeBase::Dark {
        0.15
    } else {
        0.08
    };

    for (key, value) in &theme.palette {
        if !value.trim().is_empty() {
            out.insert(key.clone(), value.trim().to_owned());
        }
    }

    if let Some(accent_rgb) = out.get("accent").and_then(|v| hex_to_rgb(v)) {
        out.insert("accent-rgb".to_owned(), accent_rgb.clone());
        if !out.contains_key("accent-soft") {
            out.insert(
                "accent-soft".to_owned(),
                format!("rgba({accent_rgb}, {soft_alpha})"),
            );
        }
    }
    for token in ["danger", "success", "warning", "info"] {
        if let Some(rgb) = out.get(token).and_then(|v| hex_to_rgb(v)) {
            let soft_key = format!("{token}-soft");
            out.entry(soft_key)
                .or_insert_with(|| format!("rgba({rgb}, {soft_alpha})"));
        }
    }

    if wallpaper_on {
        let user_alpha = clamp01(theme.wallpaper.surface_alpha);
        let alpha = if theme.base == ThemeBase::Light {
            user_alpha.max(WALLPAPER_LIGHT_MIN_ALPHA)
        } else {
            user_alpha
        };
        let glass_factor = if theme.base == ThemeBase::Light {
            1.0
        } else {
            WALLPAPER_GLASS_FACTOR
        };
        let page_solid = resolve_solid_color(
            out.get("surface-alt")
                .map(String::as_str)
                .unwrap_or_else(|| base_fallback(theme.base, "surface-alt").unwrap_or("#ffffff")),
            base_fallback(theme.base, "surface-alt").unwrap_or("#ffffff"),
            theme.base,
        );
        out.insert(WALLPAPER_PAGE_VAR.to_owned(), page_solid);

        let mut raw_surfaces: BTreeMap<String, String> = BTreeMap::new();
        for token in WALLPAPER_SURFACE_TOKENS {
            let raw = out
                .get(token)
                .cloned()
                .or_else(|| base_fallback(theme.base, token).map(str::to_owned))
                .or_else(|| base_fallback(theme.base, "surface").map(str::to_owned))
                .unwrap_or_else(|| "#ffffff".to_owned());
            if let Some(c) = parse_rgba(&raw) {
                out.insert(
                    token.to_owned(),
                    to_css_rgba(Rgba {
                        a: c.a * alpha,
                        ..c
                    }),
                );
            }
            raw_surfaces.insert(token.to_owned(), raw);
        }

        let modal_raw = out
            .get("modal-bg")
            .cloned()
            .or_else(|| base_fallback(theme.base, "modal-bg").map(str::to_owned))
            .unwrap_or_else(|| {
                base_fallback(theme.base, "surface")
                    .unwrap_or("#ffffff")
                    .to_owned()
            });
        let modal_solid = resolve_solid_color(
            &modal_raw,
            base_fallback(theme.base, "surface").unwrap_or("#ffffff"),
            theme.base,
        );
        out.insert("modal-bg".to_owned(), modal_solid);

        let base_raw = raw_surfaces
            .get("surface-alt")
            .cloned()
            .unwrap_or_else(|| "#ffffff".to_owned());
        if let Some(c) = parse_rgba(&base_raw) {
            out.insert(
                WALLPAPER_BASE_VAR.to_owned(),
                to_css_rgba(Rgba {
                    a: c.a * alpha,
                    ..c
                }),
            );
        }

        for token in ["surface", "surface-alt"] {
            let raw = raw_surfaces.get(token).cloned().unwrap_or_default();
            let solid = resolve_solid_color(
                &raw,
                base_fallback(theme.base, "surface-alt").unwrap_or("#ffffff"),
                theme.base,
            );
            out.insert(format!("{token}-solid"), solid);
            if let Some(c) = parse_rgba(&raw) {
                out.insert(
                    format!("{token}-glass"),
                    to_css_rgba(Rgba {
                        a: c.a * alpha * glass_factor,
                        ..c
                    }),
                );
            }
        }

        let input_raw = out
            .get("input-bg")
            .cloned()
            .or_else(|| base_fallback(theme.base, "input-bg").map(str::to_owned))
            .unwrap_or_else(|| "#ffffff".to_owned());
        let input_bg = resolve_solid_color(
            &input_raw,
            base_fallback(theme.base, "input-bg").unwrap_or("#ffffff"),
            theme.base,
        );
        out.insert("input-bg".to_owned(), input_bg);

        match theme.base {
            ThemeBase::Light => {
                out.entry("text".to_owned())
                    .or_insert_with(|| WALLPAPER_LIGHT_TEXT.to_owned());
                out.entry("muted".to_owned())
                    .or_insert_with(|| WALLPAPER_LIGHT_MUTED.to_owned());
            }
            ThemeBase::Dark => {
                out.entry("muted".to_owned())
                    .or_insert_with(|| WALLPAPER_DARK_MUTED.to_owned());
            }
        }
    }

    out
}

fn is_plain_object(value: &Value) -> bool {
    value.is_object()
}

fn normalize_wallpaper(raw: Option<&Value>) -> WallpaperConfig {
    let Some(obj) = raw.filter(|v| is_plain_object(v)) else {
        return WallpaperConfig::default();
    };
    let kind = match obj.get("kind").and_then(Value::as_str) {
        Some("file") => WallpaperKind::File,
        Some("url") => WallpaperKind::Url,
        _ => WallpaperKind::None,
    };
    let fit = match obj.get("fit").and_then(Value::as_str) {
        Some("contain") => WallpaperFit::Contain,
        Some("auto") => WallpaperFit::Auto,
        _ => WallpaperFit::Cover,
    };
    WallpaperConfig {
        kind,
        reference: obj.get("ref").and_then(Value::as_str).map(str::to_owned),
        url: obj.get("url").and_then(Value::as_str).map(str::to_owned),
        fit,
        dim: round3_f32(clamp01(
            obj.get("dim")
                .and_then(Value::as_f64)
                .map(|v| v as f32)
                .unwrap_or(DEFAULT_WALLPAPER_DIM),
        )),
        surface_alpha: round3_f32(clamp01(
            obj.get("surfaceAlpha")
                .and_then(Value::as_f64)
                .map(|v| v as f32)
                .unwrap_or(DEFAULT_SURFACE_ALPHA),
        )),
        blur: obj.get("blur").and_then(Value::as_bool).unwrap_or(false),
    }
}

fn normalize_theme(raw: &Value, now: i64) -> Option<ThemeDefinition> {
    if !is_plain_object(raw) {
        return None;
    }
    let id = raw
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    let base = match raw.get("base").and_then(Value::as_str) {
        Some("dark") => ThemeBase::Dark,
        _ => ThemeBase::Light,
    };
    let mut palette = BTreeMap::new();
    if let Some(map) = raw.get("palette").and_then(Value::as_object) {
        for (key, value) in map {
            if let Some(text) = value.as_str() {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    palette.insert(key.clone(), trimmed.to_owned());
                }
            }
        }
    }
    let name = raw
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("未命名主题")
        .to_owned();
    Some(ThemeDefinition {
        id: id.to_owned(),
        name,
        base,
        palette,
        wallpaper: normalize_wallpaper(raw.get("wallpaper")),
        builtin: false,
        locked: raw.get("locked").and_then(Value::as_bool).unwrap_or(false),
        created_at: raw.get("createdAt").and_then(Value::as_i64).unwrap_or(now),
        updated_at: raw.get("updatedAt").and_then(Value::as_i64).unwrap_or(now),
    })
}

fn read_library_version(raw: Option<&Value>) -> u32 {
    let Some(obj) = raw.filter(|v| is_plain_object(v)) else {
        return 1;
    };
    match obj.get("version").and_then(Value::as_f64) {
        Some(v) if v.is_finite() && v > 0.0 => v as u32,
        _ => 1,
    }
}

/// 把任意外部输入（ui-state / 旧数据）归一化成合法库（对齐 `normalizeThemeLibrary`）。
pub fn normalize_theme_library(
    raw: Option<&Value>,
    legacy_base: Option<&Value>,
    allow_legacy_migration: bool,
) -> ThemeLibraryState {
    let had_stored = raw.is_some_and(|v| !v.is_null());
    let candidate = raw.filter(|v| is_plain_object(v));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);

    let mut themes = vec![builtin_light(), builtin_dark()];
    let mut seen: Vec<String> = themes.iter().map(|t| t.id.clone()).collect();
    let mut add = |theme: Option<ThemeDefinition>, themes: &mut Vec<ThemeDefinition>| {
        if let Some(theme) = theme {
            if !seen.contains(&theme.id) {
                seen.push(theme.id.clone());
                themes.push(theme);
            }
        }
    };
    if had_stored {
        if let Some(items) = candidate
            .and_then(|c| c.get("themes"))
            .and_then(Value::as_array)
        {
            for item in items {
                add(normalize_theme(item, now), &mut themes);
            }
        }
    } else {
        for preset in preset_themes() {
            add(Some(preset), &mut themes);
        }
    }

    let mut active_theme_id = candidate
        .and_then(|c| c.get("activeThemeId"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(BUILTIN_LIGHT_ID)
        .to_owned();
    if !themes.iter().any(|t| t.id == active_theme_id) {
        active_theme_id = BUILTIN_LIGHT_ID.to_owned();
    }
    if allow_legacy_migration && active_theme_id == BUILTIN_LIGHT_ID {
        let legacy_dark = match legacy_base {
            Some(Value::String(s)) => s == "dark",
            Some(Value::Bool(b)) => *b,
            _ => false,
        };
        if legacy_dark {
            active_theme_id = BUILTIN_DARK_ID.to_owned();
        }
    }

    if had_stored && read_library_version(candidate) < THEME_LIBRARY_VERSION {
        for theme in &mut themes {
            if is_wallpaper_active(&theme.wallpaper) && theme.wallpaper.dim == 0.0 {
                theme.wallpaper.dim = DEFAULT_WALLPAPER_DIM;
            }
        }
    }

    let caption_mode = match candidate
        .and_then(|c| c.get("captionMode"))
        .and_then(Value::as_str)
    {
        Some("theme") => CaptionMode::Theme,
        Some("custom") => CaptionMode::Custom,
        _ => CaptionMode::Wallpaper,
    };
    let caption_color = candidate
        .and_then(|c| c.get("captionColor"))
        .and_then(Value::as_str)
        .filter(|s| parse_hex(s).is_some())
        .map(str::to_owned);

    ThemeLibraryState {
        version: THEME_LIBRARY_VERSION,
        themes,
        active_theme_id,
        window_chrome: candidate
            .and_then(|c| c.get("windowChrome"))
            .and_then(Value::as_bool)
            .unwrap_or(true),
        caption_mode,
        caption_color,
    }
}

/// 能否就地编辑：内置与预置只读，需先「复制」生成可编辑副本。
pub fn is_theme_editable(theme: &ThemeDefinition) -> bool {
    !theme.builtin && !theme.locked
}

/// 给新主题起个不重名的名字：「自定义主题」「自定义主题 2」…
pub fn next_theme_name(existing: &[ThemeDefinition]) -> String {
    let base = "自定义主题";
    if !existing.iter().any(|t| t.name == base) {
        return base.to_owned();
    }
    let mut n = 2;
    loop {
        let candidate = format!("{base} {n}");
        if !existing.iter().any(|t| t.name == candidate) {
            return candidate;
        }
        n += 1;
    }
}

fn to_base36(mut value: u64) -> String {
    if value == 0 {
        return "0".to_owned();
    }
    const ALPHABET: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    while value > 0 {
        out.push(ALPHABET[(value % 36) as usize]);
        value /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// 新主题 id：`theme-<base36 时间>-<6 位随机 base36>`（对齐 `newThemeId`）。
pub fn new_theme_id(now_ms: i64) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let mut x = (nanos as u64) ^ ((now_ms as u64) << 13) ^ 0x9e37_79b9_7f4a_7c15;
    const ALPHABET: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut suffix = String::with_capacity(6);
    for _ in 0..6 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        suffix.push(ALPHABET[(x % 36) as usize] as char);
    }
    format!("theme-{}-{suffix}", to_base36(now_ms.max(0) as u64))
}

/// 复制一份主题（新 id、新名字、清除只读标记）。
pub fn duplicate_theme(
    source: &ThemeDefinition,
    name: &str,
    id: String,
    now: i64,
) -> ThemeDefinition {
    ThemeDefinition {
        id,
        name: name.to_owned(),
        base: source.base,
        palette: source.palette.clone(),
        wallpaper: source.wallpaper.clone(),
        builtin: false,
        locked: false,
        created_at: now,
        updated_at: now,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_library_has_builtins_and_presets() {
        let lib = create_default_library();
        assert_eq!(lib.themes.len(), 2 + tokens_data::PRESETS.len());
        assert_eq!(lib.active_theme_id, BUILTIN_LIGHT_ID);
        assert_eq!(lib.themes[0].id, BUILTIN_LIGHT_ID);
        assert_eq!(lib.themes[1].id, BUILTIN_DARK_ID);
        assert!(lib.themes[0].builtin);
        assert!(lib.themes[2].locked);
    }

    #[test]
    fn normalize_drops_forged_builtin_and_keeps_custom() {
        let raw = serde_json::json!({
            "version": 2,
            "themes": [
                {"id": "builtin-light", "name": "伪造", "base": "dark", "palette": {"accent": "#ff0000"}},
                {"id": "theme-x", "name": " 我的主题 ", "base": "dark", "palette": {"accent": " #123456 ", "bad": 3}, "locked": true},
                {"id": "", "name": "no id"}
            ],
            "activeThemeId": "theme-x",
            "windowChrome": false,
            "captionMode": "custom",
            "captionColor": "#112233"
        });
        let lib = normalize_theme_library(Some(&raw), None, false);
        assert_eq!(lib.themes[0].name, "浅色");
        assert!(lib.themes[0].palette.is_empty());
        let custom = lib.themes.iter().find(|t| t.id == "theme-x").unwrap();
        assert_eq!(custom.name, "我的主题");
        assert_eq!(
            custom.palette.get("accent").map(String::as_str),
            Some("#123456")
        );
        assert!(!custom.palette.contains_key("bad"));
        assert!(custom.locked);
        assert_eq!(lib.active_theme_id, "theme-x");
        assert!(!lib.window_chrome);
        assert_eq!(lib.caption_mode, CaptionMode::Custom);
        assert_eq!(lib.caption_color.as_deref(), Some("#112233"));
    }

    #[test]
    fn legacy_dark_migrates_only_when_allowed() {
        let raw = serde_json::json!({"version": 2, "themes": [], "activeThemeId": "builtin-light"});
        let lib = normalize_theme_library(Some(&raw), Some(&Value::String("dark".into())), true);
        assert_eq!(lib.active_theme_id, BUILTIN_DARK_ID);
        let lib = normalize_theme_library(Some(&raw), Some(&Value::String("dark".into())), false);
        assert_eq!(lib.active_theme_id, BUILTIN_LIGHT_ID);
    }

    #[test]
    fn v1_wallpaper_dim_is_migrated() {
        let raw = serde_json::json!({
            "version": 1,
            "themes": [{
                "id": "theme-w",
                "name": "壁纸",
                "base": "dark",
                "palette": {},
                "wallpaper": {"kind": "file", "ref": format!("{}.png", "a".repeat(64)), "dim": 0}
            }],
            "activeThemeId": "theme-w"
        });
        let lib = normalize_theme_library(Some(&raw), None, false);
        let theme = lib.themes.iter().find(|t| t.id == "theme-w").unwrap();
        assert_eq!(theme.wallpaper.dim, DEFAULT_WALLPAPER_DIM);
    }

    #[test]
    fn derive_vars_wallpaper_layers() {
        let mut theme = builtin_dark();
        theme.wallpaper = WallpaperConfig {
            kind: WallpaperKind::File,
            reference: Some(format!("{}.png", "b".repeat(64))),
            ..WallpaperConfig::default()
        };
        let vars = derive_palette_vars(&theme, true);
        assert_eq!(
            vars.get("surface-solid").map(String::as_str),
            Some("#292524")
        );
        assert_eq!(
            vars.get("surface-alt-solid").map(String::as_str),
            Some("#1c1917")
        );
        assert_eq!(vars.get("modal-bg").map(String::as_str), Some("#292524"));
        assert_eq!(vars.get("input-bg").map(String::as_str), Some("#1c1917"));
        assert_eq!(
            vars.get("surface").map(String::as_str),
            Some("rgba(41, 37, 36, 0.720)")
        );
        assert_eq!(
            vars.get("surface-glass").map(String::as_str),
            Some("rgba(41, 37, 36, 0.360)")
        );
        assert!(vars.contains_key(WALLPAPER_PAGE_VAR));
        assert!(vars.contains_key(WALLPAPER_BASE_VAR));
        assert!(!vars.contains_key("accent-rgb"), "builtin palette is empty");
    }

    #[test]
    fn derive_vars_wallpaper_raises_text_contrast_without_overriding_custom_palette() {
        let mut light = builtin_light();
        light.wallpaper = WallpaperConfig {
            kind: WallpaperKind::File,
            reference: Some(format!("{}.png", "c".repeat(64))),
            ..WallpaperConfig::default()
        };
        let vars = derive_palette_vars(&light, true);
        assert_eq!(
            vars.get("text").map(String::as_str),
            Some(WALLPAPER_LIGHT_TEXT)
        );
        assert_eq!(
            vars.get("muted").map(String::as_str),
            Some(WALLPAPER_LIGHT_MUTED)
        );
        assert_eq!(
            vars.get("surface").map(String::as_str),
            Some("rgba(255, 255, 255, 0.800)")
        );
        assert_eq!(
            vars.get("surface-glass").map(String::as_str),
            Some("rgba(255, 255, 255, 0.800)")
        );

        let mut dark = builtin_dark();
        dark.wallpaper = light.wallpaper.clone();
        let vars = derive_palette_vars(&dark, true);
        assert_eq!(
            vars.get("muted").map(String::as_str),
            Some(WALLPAPER_DARK_MUTED)
        );
        assert!(!vars.contains_key("text"));

        light.palette.insert("text".into(), "#112233".into());
        light.palette.insert("muted".into(), "#223344".into());
        let vars = derive_palette_vars(&light, true);
        assert_eq!(vars.get("text").map(String::as_str), Some("#112233"));
        assert_eq!(vars.get("muted").map(String::as_str), Some("#223344"));
    }

    #[test]
    fn derive_vars_derives_accent_soft() {
        let mut theme = builtin_light();
        theme.palette.insert("accent".into(), "#22d3ee".into());
        let vars = derive_palette_vars(&theme, false);
        assert_eq!(
            vars.get("accent-rgb").map(String::as_str),
            Some("34, 211, 238")
        );
        assert_eq!(
            vars.get("accent-soft").map(String::as_str),
            Some("rgba(34, 211, 238, 0.08)")
        );
    }

    #[test]
    fn wallpaper_url_and_validation() {
        let mut wp = WallpaperConfig::default();
        assert!(!is_wallpaper_active(&wp));
        wp.kind = WallpaperKind::File;
        wp.reference = Some(format!("{}.webp", "c".repeat(64)));
        assert!(is_wallpaper_active(&wp));
        assert_eq!(
            wallpaper_url(&wp),
            format!("/xyz/theme/wallpaper/{}.webp", "c".repeat(64))
        );
        wp.reference = Some("../evil.png".into());
        assert!(!is_wallpaper_active(&wp));
        wp.kind = WallpaperKind::Url;
        wp.url = Some("javascript:alert(1)".into());
        assert!(!is_wallpaper_active(&wp));
        wp.url = Some("https://example.com/a.png".into());
        assert_eq!(wallpaper_url(&wp), "https://example.com/a.png");
    }

    #[test]
    fn contrast_ratio_matches_wcag() {
        let white = parse_hex("#ffffff").unwrap();
        let black = parse_hex("#000000").unwrap();
        assert!((contrast_ratio(white, black) - 21.0).abs() < 0.01);
        assert!((contrast_ratio(white, white) - 1.0).abs() < 0.001);
    }
}

#[cfg(test)]
mod panel_tests {
    use super::*;

    #[test]
    fn editable_only_for_custom_themes() {
        let lib = create_default_library();
        assert!(!is_theme_editable(&lib.themes[0]));
        assert!(!is_theme_editable(&lib.themes[2]));
        let custom = duplicate_theme(&lib.themes[0], "自定义主题", new_theme_id(1), 1);
        assert!(is_theme_editable(&custom));
        assert!(!custom.builtin && !custom.locked);
    }

    #[test]
    fn next_theme_name_avoids_collisions() {
        let mut themes = create_default_library().themes;
        assert_eq!(next_theme_name(&themes), "自定义主题");
        let custom = duplicate_theme(&themes[0], "自定义主题", new_theme_id(1), 1);
        themes.push(custom);
        assert_eq!(next_theme_name(&themes), "自定义主题 2");
        let custom2 = duplicate_theme(&themes[0], "自定义主题 2", new_theme_id(2), 2);
        themes.push(custom2);
        assert_eq!(next_theme_name(&themes), "自定义主题 3");
    }

    #[test]
    fn theme_ids_are_unique_and_prefixed() {
        let a = new_theme_id(1_798_300_000_000);
        let b = new_theme_id(1_798_300_000_000);
        assert!(a.starts_with("theme-"));
        assert_ne!(a, b);
        assert_eq!(to_base36(0), "0");
        assert_eq!(to_base36(35), "z");
        assert_eq!(to_base36(36), "10");
    }
}
