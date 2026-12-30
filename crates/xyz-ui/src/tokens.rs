//! 设计令牌：由 `assets/tokens.json`（S0.3 抽取）生成 `tokens_data.rs`，这里提供主题查询与 egui 应用。

use std::collections::HashMap;

use egui::{Color32, Context, CornerRadius, Stroke, Visuals};
use serde::{Deserialize, Serialize};

use crate::color::parse_color;
use crate::fonts;
use crate::theme::{self, ThemeDefinition};
use crate::tokens_data;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeBase {
    Light,
    Dark,
}

#[derive(Debug, Clone)]
pub struct Theme {
    pub base: ThemeBase,
    pub name: String,
    colors: HashMap<String, Color32>,
    raw: HashMap<String, String>,
}

impl Theme {
    pub fn light() -> Self {
        Self::from_pairs(ThemeBase::Light, "浅色", tokens_data::LIGHT)
    }

    pub fn dark() -> Self {
        Self::from_pairs(ThemeBase::Dark, "深色", tokens_data::DARK)
    }

    /// 预置主题：在对应 base 上覆盖 palette。
    pub fn preset(id: &str) -> Option<Self> {
        let preset = tokens_data::PRESETS.iter().find(|p| p.id == id)?;
        let base = if preset.base == "dark" {
            ThemeBase::Dark
        } else {
            ThemeBase::Light
        };
        let mut theme = match base {
            ThemeBase::Light => Self::light(),
            ThemeBase::Dark => Self::dark(),
        };
        theme.name = preset.name.to_owned();
        for (key, value) in preset.palette {
            theme.raw.insert((*key).to_owned(), (*value).to_owned());
            if let Some(color) = parse_color(value) {
                theme.colors.insert((*key).to_owned(), color);
            }
        }
        Some(theme)
    }

    /// 由主题库里的定义构建生效主题（palette 覆盖 + 壁纸派生令牌）。
    pub fn from_definition(def: &ThemeDefinition) -> Self {
        let mut theme = match def.base {
            ThemeBase::Light => Self::light(),
            ThemeBase::Dark => Self::dark(),
        };
        theme.name = def.name.clone();
        let wallpaper_on = theme::is_wallpaper_active(&def.wallpaper);
        for (key, value) in theme::derive_palette_vars(def, wallpaper_on) {
            if let Some(color) = parse_color(&value) {
                theme.colors.insert(key.clone(), color);
            }
            theme.raw.insert(key, value);
        }
        theme
    }

    fn from_pairs(base: ThemeBase, name: &str, pairs: &[(&'static str, &'static str)]) -> Self {
        let mut colors = HashMap::with_capacity(pairs.len());
        let mut raw = HashMap::with_capacity(pairs.len());
        for (key, value) in pairs {
            raw.insert((*key).to_owned(), (*value).to_owned());
            if let Some(color) = parse_color(value) {
                colors.insert((*key).to_owned(), color);
            }
        }
        Self {
            base,
            name: name.to_owned(),
            colors,
            raw,
        }
    }

    pub fn is_dark(&self) -> bool {
        self.base == ThemeBase::Dark
    }

    pub fn color(&self, name: &str) -> Color32 {
        self.colors
            .get(name)
            .copied()
            .unwrap_or_else(|| self.text())
    }

    pub fn raw(&self, name: &str) -> &str {
        self.raw.get(name).map(String::as_str).unwrap_or("")
    }

    pub fn accent(&self) -> Color32 {
        self.color("accent")
    }
    pub fn accent_hover(&self) -> Color32 {
        self.color("accent-hover")
    }
    pub fn accent_soft(&self) -> Color32 {
        self.color("accent-soft")
    }
    pub fn surface(&self) -> Color32 {
        self.color("surface")
    }
    pub fn surface_alt(&self) -> Color32 {
        self.color("surface-alt")
    }
    pub fn surface_hover(&self) -> Color32 {
        self.color("surface-hover")
    }
    /// 壁纸模式下的玻璃面板底（`--surface-glass`）；非壁纸模式回退到 `surface`。
    pub fn surface_glass(&self) -> Color32 {
        self.colors
            .get("surface-glass")
            .copied()
            .unwrap_or_else(|| self.surface())
    }
    pub fn surface_alt_glass(&self) -> Color32 {
        self.colors
            .get("surface-alt-glass")
            .copied()
            .unwrap_or_else(|| self.surface_alt())
    }
    pub fn surface_solid(&self) -> Color32 {
        self.colors
            .get("surface-solid")
            .copied()
            .unwrap_or_else(|| self.surface())
    }
    pub fn surface_alt_solid(&self) -> Color32 {
        self.colors
            .get("surface-alt-solid")
            .copied()
            .unwrap_or_else(|| self.surface_alt())
    }
    pub fn wallpaper_base(&self) -> Color32 {
        self.colors
            .get(theme::WALLPAPER_BASE_VAR)
            .copied()
            .unwrap_or_else(|| self.surface_alt())
    }
    pub fn wallpaper_page(&self) -> Color32 {
        self.colors
            .get(theme::WALLPAPER_PAGE_VAR)
            .copied()
            .unwrap_or_else(|| self.surface_alt())
    }
    pub fn border(&self) -> Color32 {
        self.color("border")
    }
    pub fn border_strong(&self) -> Color32 {
        self.color("border-strong")
    }
    pub fn text(&self) -> Color32 {
        self.color("text")
    }
    pub fn muted(&self) -> Color32 {
        self.color("muted")
    }
    pub fn danger(&self) -> Color32 {
        self.color("danger")
    }
    pub fn danger_soft(&self) -> Color32 {
        self.color("danger-soft")
    }
    pub fn success(&self) -> Color32 {
        self.color("success")
    }
    pub fn success_soft(&self) -> Color32 {
        self.color("success-soft")
    }
    pub fn warning(&self) -> Color32 {
        self.color("warning")
    }
    pub fn warning_soft(&self) -> Color32 {
        self.color("warning-soft")
    }
    pub fn info(&self) -> Color32 {
        self.color("info")
    }
    pub fn info_soft(&self) -> Color32 {
        self.color("info-soft")
    }
    pub fn sidebar_bg(&self) -> Color32 {
        self.color("sidebar-bg")
    }
    pub fn topbar_bg(&self) -> Color32 {
        self.color("topbar-bg")
    }
    pub fn input_bg(&self) -> Color32 {
        self.color("input-bg")
    }
    pub fn modal_bg(&self) -> Color32 {
        self.color("modal-bg")
    }
    pub fn preview_bg(&self) -> Color32 {
        self.color("preview-bg")
    }
    pub fn badge_bg(&self) -> Color32 {
        self.color("badge-bg")
    }
    pub fn badge_text(&self) -> Color32 {
        self.color("badge-text")
    }
    pub fn row_bg(&self) -> Color32 {
        self.color("row-bg")
    }
    pub fn row_hover(&self) -> Color32 {
        self.color("row-hover")
    }
    pub fn toast_bg(&self) -> Color32 {
        self.color("toast-bg")
    }
    pub fn toast_text(&self) -> Color32 {
        self.color("toast-text")
    }
    pub fn toast_muted(&self) -> Color32 {
        self.color("toast-muted")
    }
    pub fn toast_border(&self) -> Color32 {
        self.color("toast-border")
    }
    pub fn overlay_dark(&self) -> Color32 {
        self.color("overlay-dark")
    }
    pub fn white(&self) -> Color32 {
        self.color("white")
    }

    /// 把令牌与字体应用到 egui 上下文。
    pub fn apply(&self, ctx: &Context) {
        let mut visuals = if self.is_dark() {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        let fg = self.text();
        let muted = self.muted();
        let border = self.border();
        let accent = self.accent();

        visuals.panel_fill = self.surface_alt();
        visuals.window_fill = self.modal_bg();
        visuals.window_stroke = Stroke::new(1.0, border);
        visuals.window_corner_radius = CornerRadius::same(12);
        visuals.menu_corner_radius = CornerRadius::same(8);
        visuals.extreme_bg_color = self.input_bg();
        visuals.faint_bg_color = self.surface_hover();
        visuals.override_text_color = Some(fg);
        visuals.weak_text_color = Some(muted);
        visuals.hyperlink_color = accent;
        visuals.selection.bg_fill = accent;
        visuals.selection.stroke = Stroke::new(1.0, self.white());

        let widgets = &mut visuals.widgets;
        widgets.noninteractive.bg_fill = self.surface();
        widgets.noninteractive.weak_bg_fill = self.surface();
        widgets.noninteractive.bg_stroke = Stroke::new(1.0, border);
        widgets.noninteractive.fg_stroke = Stroke::new(1.0, fg);
        widgets.noninteractive.corner_radius = CornerRadius::same(10);

        widgets.inactive.bg_fill = self.surface();
        widgets.inactive.weak_bg_fill = self.surface();
        widgets.inactive.bg_stroke = Stroke::new(1.0, border);
        widgets.inactive.fg_stroke = Stroke::new(1.0, fg);
        widgets.inactive.corner_radius = CornerRadius::same(8);

        widgets.hovered.bg_fill = self.surface_hover();
        widgets.hovered.weak_bg_fill = self.surface_hover();
        widgets.hovered.bg_stroke = Stroke::new(1.0, self.border_strong());
        widgets.hovered.fg_stroke = Stroke::new(1.0, fg);
        widgets.hovered.corner_radius = CornerRadius::same(8);

        widgets.active.bg_fill = self.accent_soft();
        widgets.active.weak_bg_fill = self.accent_soft();
        widgets.active.bg_stroke = Stroke::new(1.0, accent);
        widgets.active.fg_stroke = Stroke::new(1.0, fg);
        widgets.active.corner_radius = CornerRadius::same(8);

        widgets.open.bg_fill = self.surface_hover();
        widgets.open.weak_bg_fill = self.surface_hover();
        widgets.open.bg_stroke = Stroke::new(1.0, border);
        widgets.open.fg_stroke = Stroke::new(1.0, fg);
        widgets.open.corner_radius = CornerRadius::same(8);

        ctx.set_theme(if self.is_dark() {
            egui::ThemePreference::Dark
        } else {
            egui::ThemePreference::Light
        });
        ctx.set_visuals(visuals);

        ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(12.0, 6.0);
            style.spacing.interact_size = egui::vec2(32.0, 32.0);
            style.spacing.window_margin = egui::Margin::same(16);
            // 隐藏滚动条（用户 2026-12-30 要求）：保留滚轮 / 拖拽滚动，不绘制滑块也不占宽度。
            style.spacing.scroll = egui::style::ScrollStyle {
                floating: true,
                bar_width: 0.0,
                floating_width: 0.0,
                floating_allocated_width: 0.0,
                bar_inner_margin: 0.0,
                bar_outer_margin: 0.0,
                dormant_background_opacity: 0.0,
                active_background_opacity: 0.0,
                interact_background_opacity: 0.0,
                dormant_handle_opacity: 0.0,
                active_handle_opacity: 0.0,
                interact_handle_opacity: 0.0,
                ..Default::default()
            };
            style
                .text_styles
                .insert(egui::TextStyle::Body, fonts::regular(13.0));
            style
                .text_styles
                .insert(egui::TextStyle::Button, fonts::regular(13.0));
            style
                .text_styles
                .insert(egui::TextStyle::Small, fonts::regular(11.0));
            style
                .text_styles
                .insert(egui::TextStyle::Heading, fonts::bold(18.0));
            style
                .text_styles
                .insert(egui::TextStyle::Monospace, fonts::mono(12.0));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_and_dark_match_extracted_tokens() {
        let light = Theme::light();
        assert_eq!(light.accent(), Color32::from_rgb(217, 119, 6));
        assert_eq!(light.surface(), Color32::from_rgb(255, 255, 255));
        assert_eq!(light.surface_alt(), Color32::from_rgb(250, 250, 249));
        assert_eq!(light.text(), Color32::from_rgb(68, 64, 60));
        assert_eq!(light.muted(), Color32::from_rgb(120, 113, 108));
        assert_eq!(light.sidebar_bg(), Color32::from_rgb(255, 255, 255));

        let dark = Theme::dark();
        assert_eq!(dark.accent(), Color32::from_rgb(245, 158, 11));
        assert_eq!(dark.surface(), Color32::from_rgb(41, 37, 36));
        assert_eq!(dark.surface_alt(), Color32::from_rgb(28, 25, 23));
        assert_eq!(dark.text(), Color32::from_rgb(245, 245, 244));
        assert_eq!(dark.sidebar_bg(), Color32::from_rgb(28, 25, 23));
    }

    #[test]
    fn presets_override_palette() {
        let cyber = Theme::preset("preset-cyber-neon").expect("preset exists");
        assert!(cyber.is_dark());
        assert_eq!(cyber.accent(), Color32::from_rgb(34, 211, 238));
        assert_eq!(cyber.surface(), Color32::from_rgb(22, 18, 31));
        assert_eq!(cyber.name, "赛博霓虹");
    }

    #[test]
    fn from_definition_applies_palette_and_wallpaper_layers() {
        let mut def = theme::builtin_dark();
        def.palette.insert("accent".into(), "#22d3ee".into());
        def.wallpaper = theme::WallpaperConfig {
            kind: theme::WallpaperKind::File,
            reference: Some(format!("{}.png", "d".repeat(64))),
            ..theme::WallpaperConfig::default()
        };
        let theme = Theme::from_definition(&def);
        assert_eq!(theme.accent(), Color32::from_rgb(34, 211, 238));
        assert_eq!(theme.surface_solid(), Color32::from_rgb(41, 37, 36));
        assert_eq!(theme.modal_bg(), Color32::from_rgb(41, 37, 36));
        assert_eq!(theme.input_bg(), Color32::from_rgb(28, 25, 23));
        let glass = theme.surface_glass();
        assert!(glass.a() < 255 && glass.a() > 0);
        assert_eq!(theme.wallpaper_page(), Color32::from_rgb(28, 25, 23));
    }
}
