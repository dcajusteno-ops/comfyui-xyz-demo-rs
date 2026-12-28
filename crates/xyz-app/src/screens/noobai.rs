//! S2.18 NoobAI 抽取页签：NoobAI 服务（9135–9145）由 Rust 服务端提供，原生界面不内嵌 WebView，
//! 改为展示服务状态 + 用系统浏览器打开（对齐 `NoobaiPanel.tsx` 的 iframe 入口，记录在 PORT_DIFF）。

use egui::{Align, Align2, Layout, Sense, Stroke, Ui, Vec2};
use serde_json::Value;
use xyz_ui::fonts;
use xyz_ui::widgets::{
    button, button_sized, divider, rounded_rect, section_title, ButtonKind, ButtonSize, UiCtx,
};

use crate::state::AppState;

pub const NOOBAI_FALLBACK_URL: &str = "http://127.0.0.1:9135/";

pub struct NoobaiState {
    pub url: Option<String>,
    pub loading: bool,
    pub loaded: bool,
    pub error: Option<String>,
    pub copied_until: f64,
}

impl Default for NoobaiState {
    fn default() -> Self {
        Self {
            url: None,
            loading: false,
            loaded: false,
            error: None,
            copied_until: 0.0,
        }
    }
}

impl NoobaiState {
    pub fn service_url(&self) -> String {
        self.url
            .clone()
            .unwrap_or_else(|| NOOBAI_FALLBACK_URL.to_owned())
    }
}

/// 解析 `/xyz/noobai/service` 的 `{success, url}`。
pub fn parse_service_url(value: &Value) -> Result<String, String> {
    if value.get("success").and_then(Value::as_bool) == Some(false) {
        return Err(value
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("NoobAI 服务不可用")
            .to_owned());
    }
    value
        .get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "服务响应缺少 url".to_owned())
}

/// 带主题参数的浏览器地址（`?theme=dark|light`）。
pub fn browser_url(service_url: &str, dark: bool) -> String {
    let base = service_url.trim_end_matches('/');
    let theme = if dark { "dark" } else { "light" };
    format!("{base}/?theme={theme}")
}

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, _state: &mut AppState) {
    let theme = cx.theme.clone();
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        cx.icon(ui, "Tags", rect, theme.accent());
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("NoobAI 抽取")
                .font(fonts::bold(17.0))
                .color(theme.text()),
        );
    });
    ui.add_space(6.0);
    divider(ui, &theme);
    ui.add_space(10.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ui.input(|i| i.time);

    let service_url = state.noobai.service_url();
    let (card, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 132.0), Sense::hover());
    let painter = ui.painter().clone();
    rounded_rect(
        &painter,
        card,
        12,
        theme.surface_alt(),
        Some(Stroke::new(1.0, theme.border())),
    );
    let status_color = if state.noobai.error.is_some() {
        theme.danger()
    } else {
        theme.success()
    };
    let status_text = if state.noobai.loading {
        "正在连接 NoobAI 服务…"
    } else if state.noobai.error.is_some() {
        "NoobAI 服务未就绪"
    } else {
        "NoobAI 服务运行中"
    };
    painter.circle_filled(
        egui::pos2(card.left() + 22.0, card.top() + 28.0),
        5.0,
        status_color,
    );
    painter.text(
        egui::pos2(card.left() + 36.0, card.top() + 28.0),
        Align2::LEFT_CENTER,
        status_text,
        fonts::bold(14.0),
        theme.text(),
    );
    painter.text(
        egui::pos2(card.left() + 20.0, card.top() + 58.0),
        Align2::LEFT_CENTER,
        &service_url,
        fonts::mono(12.0),
        theme.muted(),
    );
    if let Some(err) = state.noobai.error.clone() {
        painter.text(
            egui::pos2(card.left() + 20.0, card.top() + 80.0),
            Align2::LEFT_CENTER,
            xyz_ui::widgets::ellipsize(ui, &err, fonts::regular(11.0), card.width() - 40.0),
            fonts::regular(11.0),
            theme.danger(),
        );
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_min_max(
                egui::pos2(card.left() + 16.0, card.top() + 92.0),
                egui::pos2(card.right() - 16.0, card.bottom() - 8.0),
            ))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let dark = state.theme.is_dark();
    if button(
        &mut child,
        cx,
        ButtonKind::Primary,
        "打开 NoobAI 抽取",
        Some("ExternalLink"),
        true,
    )
    .clicked()
    {
        xyz_platform::shell::open_url(&browser_url(&service_url, dark));
    }
    let copied = now < state.noobai.copied_until;
    if button_sized(
        &mut child,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Md,
        if copied { "已复制" } else { "复制地址" },
        Some("Copy"),
        true,
    )
    .clicked()
    {
        ctx.copy_text(browser_url(&service_url, dark));
        state.noobai.copied_until = now + 1.5;
    }
    if button_sized(
        &mut child,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Md,
        "重新检测",
        Some("RefreshCw"),
        !state.noobai.loading,
    )
    .clicked()
    {
        state.open_noobai(&ctx);
    }

    ui.add_space(14.0);
    section_title(ui, &theme, "功能说明");
    ui.add_space(6.0);
    for line in [
        "• 独立生图：NoobAI 标签抽取服务（端口 9135–9145）由本地 Rust 服务端提供，与主界面共用同一份 data/。",
        "• 连抽 / 进度 / 输出目录：在 NoobAI 服务页面中操作，生成结果写入 ComfyUI output 并可在输出面板查看。",
        "• 原生界面不内嵌 WebView（避免重新引入 WebView2 内存开销），点击上方按钮用系统默认浏览器打开服务页面。",
        "• 主题：打开链接会带上当前明暗主题（?theme=dark|light），页面跟随主界面明暗。",
    ] {
        ui.label(
            egui::RichText::new(line)
                .font(fonts::regular(12.0))
                .color(theme.muted()),
        );
        ui.add_space(2.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_service_url_and_errors() {
        let url =
            parse_service_url(&json!({"success": true, "url": "http://127.0.0.1:9135/"})).unwrap();
        assert_eq!(url, "http://127.0.0.1:9135/");
        assert!(parse_service_url(&json!({"success": true})).is_err());
        assert_eq!(
            parse_service_url(&json!({"success": false, "error": "down"})).unwrap_err(),
            "down"
        );
    }

    #[test]
    fn browser_url_appends_theme() {
        assert_eq!(
            browser_url("http://127.0.0.1:9135/", true),
            "http://127.0.0.1:9135/?theme=dark"
        );
        assert_eq!(
            browser_url("http://127.0.0.1:9135", false),
            "http://127.0.0.1:9135/?theme=light"
        );
        let state = NoobaiState::default();
        assert_eq!(state.service_url(), NOOBAI_FALLBACK_URL);
    }
}
