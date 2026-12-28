//! 幸运大转盘页签（S2.14）：扇区配置 / 整盘结果 / 历史随 ui-state 持久化（`comfyui_xyz_wheel`）。
//!
//! 对齐 `LuckyWheelPanel.tsx` / `WheelDisc.tsx`：词库懒加载（内置 1.7 万条 + `/api/prompts` 我的词条），
//! 先定结果再放动画（3.2s 单转 / 1.8s 连转），指针指向 === 实际结果；空格/回车快捷转动。

use std::collections::{BTreeMap, HashMap};

use egui::epaint::TextShape;
use egui::{Align2, Color32, Context, Pos2, Sense, Shape, Stroke, Ui, Vec2};
use serde_json::{json, Value};
use xyz_core::wheel::{
    self as core, HistoryItem, PromptRecord, SectorResult, WheelSector, CHECK_BADGE_UNITS,
    MAX_SECTORS, WHEEL_CENTER, WHEEL_HUB_R, WHEEL_OUTER_R,
};
use xyz_core::workflow::Mulberry32;
use xyz_ui::fonts;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets::{
    button, button_sized, checkbox, divider, ellipsize, icon_button, muted_label, section_title,
    select, text_input, ButtonKind, ButtonSize, UiCtx,
};

use crate::api::LocalApi;
use crate::state::AppState;

pub const WHEEL_STATE_KEY: &str = "comfyui_xyz_wheel";
pub const SPIN_SECS: f64 = 3.2;
pub const CHAIN_SPIN_SECS: f64 = 1.8;
pub const TARGETS: &[(&str, &str)] = &[
    ("default", "默认生图"),
    ("multi", "多人工作流"),
    ("highres", "高清修复"),
    ("anima", "Anima 生图"),
];

pub struct PendingSpin {
    pub sector_id: String,
    pub tag: PromptRecord,
}

pub struct WheelState {
    pub loaded: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub records: Vec<PromptRecord>,
    pub sectors: Vec<WheelSector>,
    pub results: BTreeMap<String, SectorResult>,
    pub history: Vec<HistoryItem>,
    pub rotation: f32,
    pub spin_from: f32,
    pub spin_to: f32,
    pub spin_start: f64,
    pub spin_duration: f64,
    pub spinning: bool,
    pub chaining: bool,
    pub cancel_spin: bool,
    pub chain_drawn: usize,
    pub pending: Option<PendingSpin>,
    pub target: String,
    pub copied_until: f64,
    pub copied_key: Option<i64>,
    pub confirm_reset: bool,
    pub editor_open: bool,
    pub drafts: HashMap<String, String>,
    pub pool_sizes: HashMap<String, usize>,
    pub pools_dirty: bool,
    pub prev_active_key: String,
    pub rng: Mulberry32,
}

impl Default for WheelState {
    fn default() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u32)
            .unwrap_or(0x1234_5678);
        Self {
            loaded: false,
            loading: false,
            error: None,
            records: Vec::new(),
            sectors: core::default_sectors(),
            results: BTreeMap::new(),
            history: Vec::new(),
            rotation: 0.0,
            spin_from: 0.0,
            spin_to: 0.0,
            spin_start: 0.0,
            spin_duration: 0.0,
            spinning: false,
            chaining: false,
            cancel_spin: false,
            chain_drawn: 0,
            pending: None,
            target: "default".to_owned(),
            copied_until: 0.0,
            copied_key: None,
            confirm_reset: false,
            editor_open: false,
            drafts: HashMap::new(),
            pool_sizes: HashMap::new(),
            pools_dirty: true,
            prev_active_key: String::new(),
            rng: Mulberry32::new(seed),
        }
    }
}

impl WheelState {
    pub fn persisted_json(&self) -> Value {
        json!({
            "sectors": self.sectors,
            "results": self.results,
            "history": self.history,
        })
    }

    pub fn load_persisted(&mut self, value: &Value) {
        if let Some(sectors) = value
            .get("sectors")
            .and_then(|v| serde_json::from_value::<Vec<WheelSector>>(v.clone()).ok())
        {
            if !sectors.is_empty() {
                self.sectors = sectors;
            }
        }
        if let Some(results) = value
            .get("results")
            .and_then(|v| serde_json::from_value::<BTreeMap<String, SectorResult>>(v.clone()).ok())
        {
            self.results = results;
        }
        if let Some(history) = value
            .get("history")
            .and_then(|v| serde_json::from_value::<Vec<HistoryItem>>(v.clone()).ok())
        {
            self.history = history;
        }
        self.pools_dirty = true;
    }

    pub fn active_key(&self) -> String {
        self.sectors
            .iter()
            .filter(|s| s.enabled)
            .map(|s| s.id.as_str())
            .collect::<Vec<_>>()
            .join("|")
    }

    pub fn ensure_pools(&mut self) {
        if !self.pools_dirty {
            return;
        }
        self.pools_dirty = false;
        self.pool_sizes.clear();
        for sector in &self.sectors {
            let size = core::build_sector_pool(sector, &self.records).len();
            self.pool_sizes.insert(sector.id.clone(), size);
        }
    }

    pub fn pool_size(&self, sector_id: &str) -> usize {
        self.pool_sizes.get(sector_id).copied().unwrap_or(0)
    }

    pub fn any_candidates(&self) -> bool {
        self.sectors.iter().any(|s| {
            s.enabled
                && self.pool_size(&s.id) > 0
                && !self.results.get(&s.id).is_some_and(|r| r.locked)
        })
    }

    pub fn empty_candidates(&self) -> bool {
        self.sectors
            .iter()
            .any(|s| s.enabled && self.pool_size(&s.id) > 0 && !self.results.contains_key(&s.id))
    }

    pub fn visible_tags(&self) -> Vec<PromptRecord> {
        core::collect_result_tags(&self.results, &self.sectors)
    }

    /// 最近一次抽中的结果（按 `at` 最大者），用于圆心 hub 与指针高亮。
    pub fn last_draw(&self) -> Option<(String, PromptRecord)> {
        let mut best: Option<(&str, &SectorResult)> = None;
        for sector in &self.sectors {
            if !sector.enabled {
                continue;
            }
            if let Some(result) = self.results.get(&sector.id) {
                if best.is_none_or(|(_, b)| result.at >= b.at) {
                    best = Some((sector.label.as_str(), result));
                }
            }
        }
        best.map(|(label, result)| (label.to_owned(), result.tag.clone()))
    }
}

/// 加载词库：内置 `/data/prompt-library/all_prompts_merged.cleaned.json` + `/api/prompts` 的 `customEntries`。
/// 只保留候选词条（放行 R18，负面词恒剔）；我的词条排在前面。
pub fn load_wheel_library(api: &LocalApi) -> Result<Vec<PromptRecord>, String> {
    let text = api.get_text("/data/prompt-library/all_prompts_merged.cleaned.json")?;
    let builtin: Vec<PromptRecord> = serde_json::from_str(&text).map_err(|err| err.to_string())?;
    let mut out: Vec<PromptRecord> = Vec::with_capacity(builtin.len() + 64);
    if let Ok(value) = api.get_json("/api/prompts") {
        if let Some(entries) = value
            .pointer("/data/customEntries")
            .and_then(Value::as_array)
        {
            for entry in entries {
                if let Ok(record) = serde_json::from_value::<PromptRecord>(entry.clone()) {
                    if core::is_candidate_record(&record, true) {
                        out.push(record);
                    }
                }
            }
        }
    }
    out.extend(
        builtin
            .into_iter()
            .filter(|record| core::is_candidate_record(record, true)),
    );
    Ok(out)
}

pub fn show_header(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    state.wheel.ensure_pools();
    let active_key = state.wheel.active_key();
    if active_key != state.wheel.prev_active_key {
        state.wheel.prev_active_key = active_key;
        state.wheel.rotation = 0.0;
        state.wheel.spin_from = 0.0;
        state.wheel.spin_to = 0.0;
        state.wheel.spin_duration = 0.0;
    }

    header(ui, cx);
    ui.add_space(8.0);
    divider(ui, &theme);
    ui.add_space(10.0);
}

pub fn show_body(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let ctx = ui.ctx().clone();
    let now = ui.input(|i| i.time);

    if state.wheel.loading {
        muted_label(ui, &theme, "正在加载词库（约 1.7 万词条）…");
        return;
    }
    if let Some(err) = state.wheel.error.clone() {
        ui.label(
            egui::RichText::new(err)
                .font(fonts::regular(13.0))
                .color(theme.danger()),
        );
        ui.add_space(8.0);
        if button(
            ui,
            cx,
            ButtonKind::Secondary,
            "重试",
            Some("Sparkles"),
            true,
        )
        .clicked()
        {
            state.wheel.error = None;
            state.open_wheel(&ctx);
        }
        return;
    }

    wheel_disc(ui, cx, state);
    ui.add_space(10.0);
    actions(ui, cx, state, &ctx, now);
    if !state.wheel.any_candidates() {
        ui.add_space(6.0);
        muted_label(
            ui,
            &theme,
            "当前没有可转的扇区：请检查扇区是否启用、分类是否命中词库，或在下方「编辑扇区」里补充候选词。",
        );
    }
    ui.add_space(10.0);
    results_list(ui, cx, state, &ctx, now);
    ui.add_space(10.0);
    apply_bar(ui, cx, state, &ctx, now);
    history_list(ui, cx, state, &ctx, now);
    ui.add_space(10.0);
    sector_editor(ui, cx, state, &ctx);
}

fn header(ui: &mut Ui, cx: &mut UiCtx) {
    let theme = cx.theme.clone();
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
        cx.icon(ui, "Disc3", rect, theme.accent());
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new("幸运大转盘")
                .font(fonts::bold(17.0))
                .color(theme.text()),
        );
    });
}

fn sector_color(theme: &Theme, index: usize, drawn: bool) -> Color32 {
    // 对齐 TS `--char-1..6` + `color-mix(in srgb, hue 22%/12%/46%, surface-solid)`
    const HUES: [(u8, u8, u8); 6] = [
        (225, 112, 85),
        (116, 185, 255),
        (209, 126, 71),
        (69, 183, 209),
        (150, 206, 180),
        (162, 155, 254),
    ];
    let (r, g, b) = HUES[index % HUES.len()];
    let pct = if drawn {
        0.46
    } else if index % 2 == 1 {
        0.12
    } else {
        0.22
    };
    let base = theme.surface_solid();
    let mix = |a: u8, b: u8| (a as f32 * (1.0 - pct) + b as f32 * pct).round() as u8;
    Color32::from_rgb(mix(base.r(), r), mix(base.g(), g), mix(base.b(), b))
}

fn wheel_disc(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState) {
    let theme = cx.theme.clone();
    let active: Vec<WheelSector> = state
        .wheel
        .sectors
        .iter()
        .filter(|s| s.enabled)
        .cloned()
        .collect();
    let count = active.len();
    let last = state.wheel.last_draw();
    let winner_id = last
        .as_ref()
        .and_then(|(_, tag)| {
            state
                .wheel
                .results
                .values()
                .find(|r| r.tag.text_en == tag.text_en)
                .map(|r| r.sector_id.clone())
        })
        .unwrap_or_default();
    let rotation = state.wheel.rotation;
    let spinning = state.wheel.spinning;

    let width = ui.available_width();
    let stage = width.min(320.0);
    let radius = stage * 0.48;
    let hub_r = stage * 0.17;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, stage + 20.0), Sense::hover());
    let painter = ui.painter().clone();
    let center = Pos2::new(rect.center().x, rect.center().y + 6.0);
    let scale = radius / WHEEL_OUTER_R;

    // 指针（固定在 12 点方向）
    let pointer = vec![
        Pos2::new(center.x - 9.0, center.y - radius - 16.0),
        Pos2::new(center.x + 9.0, center.y - radius - 16.0),
        Pos2::new(center.x, center.y - radius + 4.0),
    ];
    painter.add(Shape::convex_polygon(
        pointer,
        theme.accent(),
        Stroke::new(1.0, theme.accent_hover()),
    ));

    if count == 0 {
        painter.circle_filled(center, radius, theme.surface_alt());
        painter.text(
            center,
            Align2::CENTER_CENTER,
            "没有启用的扇区",
            fonts::regular(13.0),
            theme.muted(),
        );
        return;
    }

    let section = 360.0 / count as f32;
    for (index, sector) in active.iter().enumerate() {
        let start = rotation + index as f32 * section;
        let end = start + section;
        let mut points: Vec<Pos2> = Vec::with_capacity(24);
        points.push(center);
        let steps = ((section / 4.0).ceil() as usize).max(2);
        for step in 0..=steps {
            let angle = start + (end - start) * step as f32 / steps as f32;
            let (x, y) = core::polar_to_cartesian(center.x, center.y, radius, angle);
            points.push(Pos2::new(x, y));
        }
        let drawn = state.wheel.results.contains_key(&sector.id);
        let fill = sector_color(&theme, index, drawn);
        let is_winner = !spinning && sector.id == winner_id;
        let stroke = if is_winner {
            Stroke::new(2.0, theme.accent())
        } else {
            Stroke::new(1.0, theme.surface())
        };
        painter.add(Shape::convex_polygon(points, fill, stroke));
    }

    // 扇区标签（径向排布，左半侧翻转）
    for (index, sector) in active.iter().enumerate() {
        let layout = core::wheel_label_layout(index, count, WHEEL_HUB_R, WHEEL_OUTER_R);
        let drawn = state.wheel.results.contains_key(&sector.id);
        let budget = if drawn {
            layout.max_chars.saturating_sub(CHECK_BADGE_UNITS).max(2)
        } else {
            layout.max_chars
        };
        let mut text = core::truncate_label(&sector.label, budget);
        if drawn {
            text.push_str(" •");
        }
        if text.is_empty() {
            continue;
        }
        let pos = Pos2::new(
            center.x + (layout.x - WHEEL_CENTER) * scale,
            center.y + (layout.y - WHEEL_CENTER) * scale,
        );
        let font = fonts::bold((layout.font_size * scale).round());
        let color = theme.text();
        let halo = theme.surface_solid();
        let galley = painter.layout_no_wrap(text, font, color);
        let anchor = if layout.anchor_end {
            Align2::RIGHT_CENTER
        } else {
            Align2::LEFT_CENTER
        };
        let angle = (layout.rotate + rotation).to_radians();
        let a0 = anchor.pos_in_rect(&galley.rect).to_vec2();
        let a1 = egui::emath::Rot2::from_angle(angle) * a0;
        let pos = pos - a1;
        for (dx, dy) in [
            (-1.6, 0.0),
            (1.6, 0.0),
            (0.0, -1.6),
            (0.0, 1.6),
            (-1.2, -1.2),
            (1.2, -1.2),
            (-1.2, 1.2),
            (1.2, 1.2),
        ] {
            painter.add(Shape::Text(
                TextShape::new(pos + Vec2::new(dx, dy), galley.clone(), halo)
                    .with_override_text_color(halo)
                    .with_angle(angle),
            ));
        }
        painter.add(Shape::Text(
            TextShape::new(pos, galley, color).with_angle(angle),
        ));
    }

    // 圆心 hub
    painter.circle_filled(center, hub_r, theme.surface_solid());
    painter.circle_stroke(center, hub_r, Stroke::new(2.0, theme.accent()));
    if spinning {
        painter.text(
            center,
            Align2::CENTER_CENTER,
            "转动中…",
            fonts::regular(11.0),
            theme.muted(),
        );
    } else if let Some((label, tag)) = last {
        painter.text(
            Pos2::new(center.x, center.y - 14.0),
            Align2::CENTER_CENTER,
            label,
            fonts::regular(10.0),
            theme.muted(),
        );
        let text = ellipsize(ui, &tag.text_en, fonts::bold(12.0), hub_r * 1.7);
        painter.text(
            Pos2::new(center.x, center.y),
            Align2::CENTER_CENTER,
            text,
            fonts::bold(12.0),
            theme.accent(),
        );
        if let Some(zh) = tag.text_zh.as_deref() {
            let zh = ellipsize(ui, zh, fonts::regular(10.0), hub_r * 1.7);
            painter.text(
                Pos2::new(center.x, center.y + 14.0),
                Align2::CENTER_CENTER,
                zh,
                fonts::regular(10.0),
                theme.muted(),
            );
        }
    } else {
        painter.text(
            center,
            Align2::CENTER_CENTER,
            "点「转动」开始",
            fonts::regular(11.0),
            theme.muted(),
        );
    }
}

fn actions(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, ctx: &Context, now: f64) {
    let spinning = state.wheel.spinning;
    let chaining = state.wheel.chaining;
    let can_spin = state.wheel.any_candidates();
    let has_results = !state.wheel.visible_tags().is_empty();
    let empty_candidates = state.wheel.empty_candidates();
    ui.horizontal(|ui| {
        let label = if spinning { "转动中…" } else { "转动" };
        if button(
            ui,
            cx,
            ButtonKind::Primary,
            label,
            Some("Sparkles"),
            can_spin && !spinning && !chaining,
        )
        .clicked()
        {
            state.spin_wheel_once(ctx, now);
        }
        let chain_label = if chaining {
            "停止连转"
        } else {
            "转满整套"
        };
        if button(
            ui,
            cx,
            ButtonKind::Secondary,
            chain_label,
            Some("Disc3"),
            chaining || (!spinning && empty_candidates),
        )
        .clicked()
        {
            if chaining {
                state.stop_wheel_chain();
            } else {
                state.spin_wheel_all(ctx, now);
            }
        }
        if button(
            ui,
            cx,
            ButtonKind::Danger,
            "清空结果",
            Some("Trash2"),
            has_results && !chaining,
        )
        .clicked()
        {
            state.wheel.results.clear();
            state.persist_wheel();
        }
    });
}

fn results_list(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, ctx: &Context, now: f64) {
    let theme = cx.theme.clone();
    let active: Vec<WheelSector> = state
        .wheel
        .sectors
        .iter()
        .filter(|s| s.enabled)
        .cloned()
        .collect();
    let mut changed = false;
    for sector in &active {
        let drawn = state.wheel.results.get(&sector.id).cloned();
        let empty_pool = state.wheel.pool_size(&sector.id) == 0;
        ui.horizontal(|ui| {
            let (label_rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 28.0), Sense::hover());
            ui.painter().text(
                Pos2::new(label_rect.left(), label_rect.center().y),
                Align2::LEFT_CENTER,
                &sector.label,
                fonts::regular(13.0),
                theme.text(),
            );
            if let Some(result) = drawn {
                let tag = &result.tag;
                let avail = (ui.available_width() - 80.0).max(80.0);
                let en = ellipsize(ui, &tag.text_en, fonts::regular(13.0), avail * 0.6);
                ui.label(
                    egui::RichText::new(en)
                        .font(fonts::regular(13.0))
                        .color(theme.text()),
                );
                if let Some(zh) = tag.text_zh.as_deref() {
                    let zh = ellipsize(ui, zh, fonts::regular(11.0), avail * 0.35);
                    ui.label(
                        egui::RichText::new(zh)
                            .font(fonts::regular(11.0))
                            .color(theme.muted()),
                    );
                }
                let lock_icon = if result.locked { "Lock" } else { "Unlock" };
                let lock_tip = if result.locked {
                    "解除锁定（重转会覆盖）"
                } else {
                    "锁定结果（重转不会覆盖）"
                };
                if icon_button(ui, cx, lock_icon, None, lock_tip, result.locked, true).clicked() {
                    if let Some(entry) = state.wheel.results.get_mut(&sector.id) {
                        entry.locked = !entry.locked;
                    }
                    changed = true;
                }
                if icon_button(ui, cx, "X", None, "移除该结果", false, true).clicked() {
                    state.wheel.results.remove(&sector.id);
                    changed = true;
                }
            } else {
                muted_label(
                    ui,
                    &theme,
                    if empty_pool {
                        "该扇区分类未命中词库"
                    } else {
                        "未抽取"
                    },
                );
            }
        });
    }
    if changed {
        state.persist_wheel();
    }
    let _ = (ctx, now);
}

fn apply_bar(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, ctx: &Context, now: f64) {
    let theme = cx.theme.clone();
    let has_results = !state.wheel.visible_tags().is_empty();
    ui.horizontal(|ui| {
        let mut target = state.wheel.target.clone();
        let options: Vec<(String, &str)> = TARGETS
            .iter()
            .map(|(id, label)| ((*id).to_owned(), *label))
            .collect();
        if select(ui, &theme, "wheel-target", &mut target, &options, 150.0) {
            state.wheel.target = target;
        }
        if button(
            ui,
            cx,
            ButtonKind::Secondary,
            "应用",
            Some("Send"),
            has_results,
        )
        .clicked()
        {
            state.apply_wheel_prompt(now);
        }
        let copied = now < state.wheel.copied_until;
        let label = if copied { "已复制" } else { "复制" };
        if button(
            ui,
            cx,
            ButtonKind::Secondary,
            label,
            Some("Copy"),
            has_results,
        )
        .clicked()
        {
            let text = core::join_result_tags(&state.wheel.results, &state.wheel.sectors);
            if !text.is_empty() {
                ctx.copy_text(text);
                state.wheel.copied_until = now + 1.5;
            }
        }
    });
}

fn history_list(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, ctx: &Context, now: f64) {
    let theme = cx.theme.clone();
    if state.wheel.history.is_empty() {
        return;
    }
    ui.add_space(10.0);
    section_title(
        ui,
        &theme,
        &format!(
            "历史（最近 {} 次，点击复制并回填）",
            state.wheel.history.len()
        ),
    );
    ui.add_space(4.0);
    let items: Vec<HistoryItem> = state.wheel.history.clone();
    let mut restore: Option<HistoryItem> = None;
    for (index, item) in items.iter().enumerate() {
        let joined = core::join_result_tags(&item.snapshot, &state.wheel.sectors);
        let text = if joined.is_empty() {
            "（空）".to_owned()
        } else {
            joined
        };
        let is_copied = state.wheel.copied_key == Some(item.time) && now < state.wheel.copied_until;
        let label = format!(
            "{}. {}",
            index + 1,
            ellipsize(ui, &text, fonts::regular(12.0), 520.0)
        );
        let kind = if is_copied {
            ButtonKind::Primary
        } else {
            ButtonKind::Ghost
        };
        if button_sized(ui, cx, kind, ButtonSize::Sm, &label, None, true).clicked() {
            restore = Some(item.clone());
        }
    }
    if let Some(item) = restore {
        let text = core::join_result_tags(&item.snapshot, &state.wheel.sectors);
        state.wheel.results = item.snapshot.clone();
        if !text.is_empty() {
            ctx.copy_text(text);
            state.wheel.copied_key = Some(item.time);
            state.wheel.copied_until = now + 1.5;
        }
        state.persist_wheel();
    }
}

fn sector_editor(ui: &mut Ui, cx: &mut UiCtx, state: &mut AppState, ctx: &Context) {
    let theme = cx.theme.clone();
    let open = state.wheel.editor_open;
    let label = if open {
        "收起扇区编辑"
    } else {
        "编辑扇区"
    };
    if button_sized(
        ui,
        cx,
        ButtonKind::Secondary,
        ButtonSize::Sm,
        label,
        Some("SlidersHorizontal"),
        true,
    )
    .clicked()
    {
        state.wheel.editor_open = !open;
    }
    if !open {
        return;
    }
    ui.add_space(8.0);
    let mut changed = false;
    let mut remove_id: Option<String> = None;
    let sectors = state.wheel.sectors.clone();
    for sector in &sectors {
        ui.horizontal(|ui| {
            let mut label = sector.label.clone();
            if text_input(ui, &theme, &mut label, "扇区名", 96.0).changed() {
                if let Some(entry) = state.wheel.sectors.iter_mut().find(|s| s.id == sector.id) {
                    entry.label = label;
                }
                changed = true;
            }
            let cats_key = format!("{}:cats", sector.id);
            let mut cats_text = state
                .wheel
                .drafts
                .get(&cats_key)
                .cloned()
                .unwrap_or_else(|| sector.categories.join(", "));
            if text_input(
                ui,
                &theme,
                &mut cats_text,
                "词库分类，逗号分隔（如：人物, face）",
                230.0,
            )
            .changed()
            {
                state.wheel.drafts.insert(cats_key, cats_text.clone());
                if let Some(entry) = state.wheel.sectors.iter_mut().find(|s| s.id == sector.id) {
                    entry.categories = core::parse_list(&cats_text);
                }
                changed = true;
            }
            let extra_key = format!("{}:extra", sector.id);
            let mut extra_text = state
                .wheel
                .drafts
                .get(&extra_key)
                .cloned()
                .unwrap_or_else(|| sector.extra_tags.join(", "));
            if text_input(
                ui,
                &theme,
                &mut extra_text,
                "手填候选词，逗号分隔（可选）",
                170.0,
            )
            .changed()
            {
                state.wheel.drafts.insert(extra_key, extra_text.clone());
                if let Some(entry) = state.wheel.sectors.iter_mut().find(|s| s.id == sector.id) {
                    entry.extra_tags = core::parse_list(&extra_text);
                }
                changed = true;
            }
            let pool = state.wheel.pool_size(&sector.id);
            let pool_color = if pool == 0 {
                theme.danger()
            } else {
                theme.muted()
            };
            ui.label(
                egui::RichText::new(format!("{pool} 个候选"))
                    .font(fonts::regular(11.0))
                    .color(pool_color),
            );
            let mut enabled = sector.enabled;
            if checkbox(ui, &theme, &mut enabled, "启用").changed() {
                if let Some(entry) = state.wheel.sectors.iter_mut().find(|s| s.id == sector.id) {
                    entry.enabled = enabled;
                }
                changed = true;
            }
            let mut allow_r18 = sector.allow_r18;
            if checkbox(ui, &theme, &mut allow_r18, "允许R18").changed() {
                if let Some(entry) = state.wheel.sectors.iter_mut().find(|s| s.id == sector.id) {
                    entry.allow_r18 = allow_r18;
                }
                changed = true;
            }
            if icon_button(
                ui,
                cx,
                "Trash2",
                None,
                "删除此扇区",
                false,
                state.wheel.sectors.len() > 1,
            )
            .clicked()
            {
                remove_id = Some(sector.id.clone());
            }
        });
    }
    if let Some(id) = remove_id {
        state.wheel.sectors.retain(|s| s.id != id);
        state.wheel.results.remove(&id);
        state
            .wheel
            .drafts
            .retain(|k, _| !k.starts_with(&format!("{id}:")));
        changed = true;
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if button_sized(
            ui,
            cx,
            ButtonKind::Secondary,
            ButtonSize::Sm,
            "新增扇区",
            Some("Plus"),
            state.wheel.sectors.len() < MAX_SECTORS,
        )
        .clicked()
        {
            let mut n = state.wheel.sectors.len() + 1;
            let mut id = format!("custom{n}");
            while state.wheel.sectors.iter().any(|s| s.id == id) {
                n += 1;
                id = format!("custom{n}");
            }
            let custom_index = state
                .wheel
                .sectors
                .iter()
                .filter(|s| s.id.starts_with("custom"))
                .count()
                + 1;
            state.wheel.sectors.push(WheelSector {
                id,
                label: format!("自定义{custom_index}"),
                categories: Vec::new(),
                extra_tags: Vec::new(),
                enabled: true,
                allow_r18: false,
            });
            changed = true;
        }
        let reset_label = if state.wheel.confirm_reset {
            "再点一次确认恢复"
        } else {
            "恢复默认"
        };
        if button_sized(
            ui,
            cx,
            if state.wheel.confirm_reset {
                ButtonKind::Danger
            } else {
                ButtonKind::Secondary
            },
            ButtonSize::Sm,
            reset_label,
            Some("RotateCcw"),
            true,
        )
        .clicked()
        {
            if state.wheel.confirm_reset {
                state.wheel.sectors = core::default_sectors();
                state.wheel.results.clear();
                state.wheel.drafts.clear();
                state.wheel.confirm_reset = false;
                changed = true;
            } else {
                state.wheel.confirm_reset = true;
            }
        }
        if state.wheel.sectors.len() >= MAX_SECTORS {
            muted_label(
                ui,
                &theme,
                &format!("已达上限 {MAX_SECTORS} 个扇区，再多标签就不易读清了"),
            );
        }
    });
    if changed {
        state.wheel.pools_dirty = true;
        state.persist_wheel();
    }
    let _ = ctx;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persisted_state_roundtrips() {
        let mut state = WheelState {
            sectors: {
                let mut sectors = core::default_sectors();
                sectors[0].label = "自定义角色".to_owned();
                sectors[1].enabled = false;
                sectors
            },
            ..WheelState::default()
        };
        state.results.insert(
            "character".to_owned(),
            SectorResult {
                sector_id: "character".to_owned(),
                tag: PromptRecord {
                    text_en: "1girl".to_owned(),
                    text_zh: Some("一个女孩".to_owned()),
                    category: Some("人物".to_owned()),
                    scope: None,
                },
                locked: true,
                at: 42,
            },
        );
        state.history.push(HistoryItem {
            time: 100,
            snapshot: state.results.clone(),
        });
        let value = state.persisted_json();
        assert_eq!(value["sectors"][0]["label"], "自定义角色");
        assert_eq!(value["sectors"][1]["enabled"], false);
        assert!(value["sectors"][0].get("allowR18").is_none());
        assert_eq!(value["results"]["character"]["sectorId"], "character");
        assert_eq!(value["results"]["character"]["tag"]["text_en"], "1girl");
        assert_eq!(value["history"][0]["time"], 100);

        let mut restored = WheelState::default();
        restored.load_persisted(&value);
        assert_eq!(restored.sectors[0].label, "自定义角色");
        assert!(!restored.sectors[1].enabled);
        assert!(restored.results["character"].locked);
        assert_eq!(restored.history.len(), 1);
        assert!(restored.pools_dirty);
    }

    #[test]
    fn pool_sizes_and_candidates_track_records() {
        let mut state = WheelState {
            records: vec![
                PromptRecord {
                    text_en: "1girl".to_owned(),
                    text_zh: None,
                    category: Some("人物".to_owned()),
                    scope: None,
                },
                PromptRecord {
                    text_en: "smile".to_owned(),
                    text_zh: None,
                    category: Some("表情".to_owned()),
                    scope: None,
                },
            ],
            ..WheelState::default()
        };
        state.ensure_pools();
        assert_eq!(state.pool_size("character"), 1);
        assert_eq!(state.pool_size("expression"), 1);
        assert_eq!(state.pool_size("clothing"), 0);
        assert!(state.any_candidates());
        assert!(state.empty_candidates());
        state.results.insert(
            "character".to_owned(),
            SectorResult {
                sector_id: "character".to_owned(),
                tag: PromptRecord {
                    text_en: "1girl".to_owned(),
                    text_zh: None,
                    category: None,
                    scope: None,
                },
                locked: true,
                at: 1,
            },
        );
        state.results.insert(
            "expression".to_owned(),
            SectorResult {
                sector_id: "expression".to_owned(),
                tag: PromptRecord {
                    text_en: "smile".to_owned(),
                    text_zh: None,
                    category: None,
                    scope: None,
                },
                locked: false,
                at: 2,
            },
        );
        assert!(state.any_candidates());
        assert!(!state.empty_candidates());
        state.results.get_mut("expression").unwrap().locked = true;
        assert!(!state.any_candidates());
        let (label, tag) = state.last_draw().unwrap();
        assert_eq!(label, "表情");
        assert_eq!(tag.text_en, "smile");
    }

    #[test]
    fn library_merges_custom_entries_first_and_filters_candidates() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let listener = runtime.block_on(async {
            tokio::net::TcpListener::bind(("127.0.0.1", 0))
                .await
                .unwrap()
        });
        let port = listener.local_addr().unwrap().port();
        let router = axum::Router::new()
            .route(
                "/data/prompt-library/all_prompts_merged.cleaned.json",
                axum::routing::get(|| async {
                    axum::Json(json!([
                        {"text_en": "1girl", "category": "人物", "scope": "sfw"},
                        {"text_en": "bad hands", "category": "负面", "scope": "negative_default"},
                        {"text_en": "a, b", "category": "人物"},
                        {"text_en": "nsfw tag", "category": "人物", "scope": "r18"}
                    ]))
                }),
            )
            .route(
                "/api/prompts",
                axum::routing::get(|| async {
                    axum::Json(json!({"success": true, "data": {"customEntries": [
                        {"text_en": "my tag", "text_zh": "我的词", "category": "人物"}
                    ]}}))
                }),
            );
        runtime.spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        let api = LocalApi::new(format!("http://127.0.0.1:{port}"));
        let records = load_wheel_library(&api).unwrap();
        let texts: Vec<&str> = records.iter().map(|r| r.text_en.as_str()).collect();
        assert_eq!(texts, vec!["my tag", "1girl", "nsfw tag"]);
        assert_eq!(records[0].text_zh.as_deref(), Some("我的词"));
    }
}
