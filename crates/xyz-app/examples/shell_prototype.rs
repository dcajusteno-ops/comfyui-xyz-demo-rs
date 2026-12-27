//! S0.5 视觉 Gate 原型（保留为示例：cargo run -p xyz-app --example shell_prototype -- --shots <dir>）
//! 原 xyz-app — S0.5 视觉 Gate 原型：egui + glow 外壳（侧栏三组 / 顶栏 / 工作区 / 输出面板 / 明暗主题）。
//!
//! 用法：
//! - 直接运行：打开 1600×1000 窗口（最小 1100×700），三栏布局。
//! - `--shots <dir>`：按 1052×630（与 S0.2 基线视口一致，单栏堆叠）渲染浅色/深色截图后退出。
//! - `--shots <dir> --size 1600x1000`：按指定视口渲染（≥1281 时三栏布局）。

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

use eframe::egui;
use egui::{Align, Align2, Frame, Layout, Margin, Rect, Sense, Stroke, Vec2};
use xyz_ui::fonts;
use xyz_ui::icons::IconCache;
use xyz_ui::tokens::Theme;
use xyz_ui::widgets;

const SIDEBAR_WIDTH: f32 = 220.0;
const TOPBAR_HEIGHT: f32 = 54.0;
const OUTPUT_WIDTH: f32 = 330.0;
const STACK_BREAKPOINT: f32 = 1280.0;

struct TabDef {
    id: &'static str,
    label: &'static str,
    icon: &'static str,
}

struct GroupDef {
    id: &'static str,
    label: &'static str,
    accent: bool,
    tabs: &'static [TabDef],
}

const GENERATE_TABS: &[TabDef] = &[
    TabDef {
        id: "default",
        label: "默认生图",
        icon: "Wand2",
    },
    TabDef {
        id: "multi",
        label: "多人工作流",
        icon: "UserRound",
    },
    TabDef {
        id: "highres",
        label: "高清修复",
        icon: "ImageUp",
    },
    TabDef {
        id: "anima",
        label: "Anima 生图",
        icon: "Sparkles",
    },
    TabDef {
        id: "sheet",
        label: "三视图",
        icon: "Columns3",
    },
    TabDef {
        id: "dataset",
        label: "数据集工作台",
        icon: "Images",
    },
];

const ANIMA_TABS: &[TabDef] = &[
    TabDef {
        id: "anima-library",
        label: "Anima 词库",
        icon: "LibraryBig",
    },
    TabDef {
        id: "wardrobe",
        label: "Anima 造型台",
        icon: "Shirt",
    },
    TabDef {
        id: "workbench",
        label: "Anima 工作台",
        icon: "Blocks",
    },
    TabDef {
        id: "noobai",
        label: "NoobAI 抽取",
        icon: "Tags",
    },
];

const TOOL_TABS: &[TabDef] = &[
    TabDef {
        id: "wd14",
        label: "WD1.4",
        icon: "ScanSearch",
    },
    TabDef {
        id: "text",
        label: "文字特效",
        icon: "Type",
    },
    TabDef {
        id: "xyz",
        label: "XYZ 控制器",
        icon: "SlidersHorizontal",
    },
    TabDef {
        id: "slots",
        label: "幸运大转盘",
        icon: "Disc3",
    },
    TabDef {
        id: "loras",
        label: "LoRA 管理",
        icon: "Boxes",
    },
    TabDef {
        id: "notes",
        label: "记事本",
        icon: "FileText",
    },
];

const GROUPS: &[GroupDef] = &[
    GroupDef {
        id: "generate",
        label: "生成",
        accent: false,
        tabs: GENERATE_TABS,
    },
    GroupDef {
        id: "anima",
        label: "Anima 工坊",
        accent: true,
        tabs: ANIMA_TABS,
    },
    GroupDef {
        id: "tools",
        label: "工具",
        accent: false,
        tabs: TOOL_TABS,
    },
];

struct CaptureState {
    dir: PathBuf,
    steps: Vec<(&'static str, bool)>,
    stage: usize,
    frames: u32,
    requested: bool,
}

struct ProtoApp {
    theme: Theme,
    icons: IconCache,
    active_tab: &'static str,
    sidebar_collapsed: bool,
    folded_groups: Vec<&'static str>,
    capture: Option<CaptureState>,
    capture_tx: Option<Sender<std::sync::Arc<egui::ColorImage>>>,
    capture_rx: Option<Receiver<std::sync::Arc<egui::ColorImage>>>,
    diag_frames: u32,
}

impl ProtoApp {
    fn new(cc: &eframe::CreationContext<'_>, capture: Option<CaptureState>) -> Self {
        let loaded = fonts::install(&cc.egui_ctx);
        if loaded.is_empty() {
            eprintln!("[xyz] 系统字体未加载，使用 egui 内置字体");
        }
        let theme = Theme::light();
        theme.apply(&cc.egui_ctx);
        let (tx, rx) = channel();
        Self {
            theme,
            icons: IconCache::new(),
            active_tab: "default",
            sidebar_collapsed: false,
            folded_groups: Vec::new(),
            capture,
            capture_tx: Some(tx),
            capture_rx: Some(rx),
            diag_frames: 0,
        }
    }

    fn advance_capture(&mut self, ctx: &egui::Context) {
        let received = self.capture_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        let Some(config) = &mut self.capture else {
            return;
        };
        if let Some(image) = received {
            if let Some((file, _)) = config.steps.get(config.stage) {
                let path = config.dir.join(file);
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let [width, height] = image.resolution();
                let mut rgba = Vec::with_capacity(width * height * 4);
                for pixel in image.pixels() {
                    rgba.extend_from_slice(&pixel.to_srgba_unmultiplied());
                }
                match image::save_buffer(
                    &path,
                    &rgba,
                    width as u32,
                    height as u32,
                    image::ColorType::Rgba8,
                ) {
                    Ok(()) => eprintln!("[shots] saved {} ({width}x{height})", path.display()),
                    Err(error) => eprintln!("[shots] failed {}: {error}", path.display()),
                }
            }
            config.stage += 1;
            config.frames = 0;
            config.requested = false;
        }

        let Some((_, dark)) = config.steps.get(config.stage).copied() else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        };
        self.theme = if dark { Theme::dark() } else { Theme::light() };
        self.theme.apply(ctx);
        config.frames += 1;
        if config.frames >= 2 && !config.requested {
            if let Some(sender) = &self.capture_tx {
                let sender = sender.clone();
                let ctx_clone = ctx.clone();
                ctx.request_screenshot(move |image| {
                    let _ = sender.send(image);
                    ctx_clone.request_repaint();
                });
                config.requested = true;
            }
        }
        ctx.request_repaint();
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let theme = self.theme.clone();
        let width = if self.sidebar_collapsed {
            64.0
        } else {
            SIDEBAR_WIDTH
        };
        egui::Panel::left("sidebar")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(width)
            .frame(
                Frame::new()
                    .fill(theme.sidebar_bg())
                    .inner_margin(Margin::ZERO),
            )
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let painter = ui.painter().clone();
                painter.line_segment(
                    [rect.right_top(), rect.right_bottom()],
                    Stroke::new(1.0, theme.border()),
                );

                // 品牌区
                let header = Rect::from_min_size(rect.min, Vec2::new(width, TOPBAR_HEIGHT));
                painter.line_segment(
                    [header.left_bottom(), header.right_bottom()],
                    Stroke::new(1.0, theme.border()),
                );
                let mark =
                    Rect::from_min_size(header.min + Vec2::new(16.0, 11.0), Vec2::splat(32.0));
                widgets::rounded_rect(&painter, mark, 8, theme.accent(), None);
                self.icons
                    .draw(&ctx, &painter, "Sparkles", mark.shrink(5.0), theme.white());
                if !self.sidebar_collapsed {
                    painter.text(
                        header.min + Vec2::new(60.0, 27.0),
                        Align2::LEFT_CENTER,
                        "ComfyUI XYZ",
                        fonts::bold(18.0),
                        theme.text(),
                    );
                }

                // 导航区
                let nav_rect = Rect::from_min_max(
                    header.left_bottom(),
                    egui::pos2(rect.right(), rect.bottom() - 104.0),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(nav_rect.shrink2(Vec2::new(12.0, 12.0)))
                        .layout(Layout::top_down(Align::LEFT)),
                );
                egui::ScrollArea::vertical()
                    .id_salt("nav-scroll")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .show(&mut child, |ui| {
                        for group in GROUPS {
                            if !self.sidebar_collapsed {
                                let (head_rect, head_resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 30.0),
                                    Sense::click(),
                                );
                                let folded = self.folded_groups.contains(&group.id);
                                let p = ui.painter();
                                p.text(
                                    head_rect.left_center() + Vec2::new(12.0, 0.0),
                                    Align2::LEFT_CENTER,
                                    group.label,
                                    fonts::bold(11.0),
                                    theme.muted(),
                                );
                                self.icons.draw(
                                    &ctx,
                                    p,
                                    if folded {
                                        "ChevronRight"
                                    } else {
                                        "ChevronDown"
                                    },
                                    Rect::from_center_size(
                                        head_rect.right_center() - Vec2::new(18.0, 0.0),
                                        Vec2::splat(11.0),
                                    ),
                                    theme.muted(),
                                );
                                if head_resp.clicked() {
                                    if folded {
                                        self.folded_groups.retain(|g| *g != group.id);
                                    } else {
                                        self.folded_groups.push(group.id);
                                    }
                                }
                            }
                            if self.folded_groups.contains(&group.id) && !self.sidebar_collapsed {
                                continue;
                            }
                            for tab in group.tabs {
                                let active = self.active_tab == tab.id;
                                let (row, resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 44.0),
                                    Sense::click(),
                                );
                                let p = ui.painter();
                                if active {
                                    widgets::rounded_rect(p, row, 8, theme.accent(), None);
                                } else if resp.hovered() {
                                    widgets::rounded_rect(p, row, 8, theme.surface_hover(), None);
                                }
                                let fg = if active { theme.white() } else { theme.muted() };
                                let icon_rect = Rect::from_center_size(
                                    row.left_center() + Vec2::new(22.0, 0.0),
                                    Vec2::splat(20.0),
                                );
                                self.icons.draw(&ctx, p, tab.icon, icon_rect, fg);
                                if !self.sidebar_collapsed {
                                    p.text(
                                        row.left_center() + Vec2::new(44.0, 0.0),
                                        Align2::LEFT_CENTER,
                                        tab.label,
                                        fonts::regular(14.0),
                                        fg,
                                    );
                                    if group.accent && !active {
                                        p.circle_filled(
                                            row.right_center() - Vec2::new(14.0, 0.0),
                                            3.0,
                                            theme.success(),
                                        );
                                    }
                                }
                                if resp.clicked() {
                                    self.active_tab = tab.id;
                                }
                            }
                            ui.add_space(6.0);
                        }
                    });

                // 底部：主题 / 收起
                let footer_top = rect.bottom() - 104.0;
                painter.line_segment(
                    [
                        egui::pos2(rect.left(), footer_top),
                        egui::pos2(rect.right(), footer_top),
                    ],
                    Stroke::new(1.0, theme.border()),
                );
                let footer_rect = Rect::from_min_max(
                    egui::pos2(rect.left() + 12.0, footer_top + 12.0),
                    egui::pos2(rect.right() - 12.0, rect.bottom() - 12.0),
                );
                let mut footer = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(footer_rect)
                        .layout(Layout::top_down(Align::LEFT)),
                );
                let (theme_row, theme_resp) = footer
                    .allocate_exact_size(Vec2::new(footer_rect.width(), 40.0), Sense::click());
                let p = footer.painter();
                self.icons.draw(
                    &ctx,
                    p,
                    "Palette",
                    Rect::from_center_size(
                        theme_row.left_center() + Vec2::new(10.0, 0.0),
                        Vec2::splat(18.0),
                    ),
                    theme.muted(),
                );
                if !self.sidebar_collapsed {
                    p.text(
                        theme_row.left_center() + Vec2::new(32.0, 0.0),
                        Align2::LEFT_CENTER,
                        "主题",
                        fonts::regular(14.0),
                        theme.muted(),
                    );
                }
                if theme_resp.clicked() {
                    self.theme = if self.theme.is_dark() {
                        Theme::light()
                    } else {
                        Theme::dark()
                    };
                    self.theme.apply(&ctx);
                }
                let (collapse_row, collapse_resp) = footer
                    .allocate_exact_size(Vec2::new(footer_rect.width(), 40.0), Sense::click());
                let p = footer.painter();
                self.icons.draw(
                    &ctx,
                    p,
                    if self.sidebar_collapsed {
                        "ChevronRight"
                    } else {
                        "ChevronLeft"
                    },
                    Rect::from_center_size(
                        collapse_row.left_center() + Vec2::new(10.0, 0.0),
                        Vec2::splat(18.0),
                    ),
                    theme.muted(),
                );
                if !self.sidebar_collapsed {
                    p.text(
                        collapse_row.left_center() + Vec2::new(32.0, 0.0),
                        Align2::LEFT_CENTER,
                        "收起",
                        fonts::regular(14.0),
                        theme.muted(),
                    );
                }
                if collapse_resp.clicked() {
                    self.sidebar_collapsed = !self.sidebar_collapsed;
                }
            });
    }

    fn topbar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let theme = self.theme.clone();
        egui::Panel::top("topbar")
            .show_separator_line(false)
            .exact_size(TOPBAR_HEIGHT)
            .frame(
                Frame::new()
                    .fill(theme.topbar_bg())
                    .inner_margin(Margin::symmetric(18, 8)),
            )
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let painter = ui.painter().clone();
                painter.line_segment(
                    [
                        egui::pos2(rect.left() - 18.0, rect.bottom() + 8.0),
                        egui::pos2(rect.right() + 18.0, rect.bottom() + 8.0),
                    ],
                    Stroke::new(1.0, theme.border()),
                );

                ui.horizontal_centered(|ui| {
                    // 左：连接状态点 + 显存徽标
                    let (badge, _) = ui.allocate_exact_size(Vec2::new(170.0, 28.0), Sense::hover());
                    let p = ui.painter();
                    p.circle_filled(
                        badge.left_center() + Vec2::new(4.0, 0.0),
                        4.0,
                        theme.success(),
                    );
                    self.icons.draw(
                        &ctx,
                        p,
                        "Gpu",
                        Rect::from_center_size(
                            badge.left_center() + Vec2::new(24.0, 0.0),
                            Vec2::splat(16.0),
                        ),
                        theme.muted(),
                    );
                    p.text(
                        badge.left_center() + Vec2::new(38.0, 0.0),
                        Align2::LEFT_CENTER,
                        "显存 6.9/7.9 GB",
                        fonts::regular(12.0),
                        theme.muted(),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // 中断（未运行时 disabled：opacity 0.5，与基线一致）
                        let (interrupt, _) =
                            ui.allocate_exact_size(Vec2::new(84.0, 34.0), Sense::click());
                        let p = ui.painter();
                        let fill = xyz_ui::color::with_alpha_factor(theme.danger(), 0.5);
                        widgets::rounded_rect(p, interrupt, 9, fill, None);
                        self.icons.draw(
                            &ctx,
                            p,
                            "PauseCircle",
                            Rect::from_center_size(
                                interrupt.left_center() + Vec2::new(20.0, 0.0),
                                Vec2::splat(18.0),
                            ),
                            theme.white(),
                        );
                        p.text(
                            interrupt.left_center() + Vec2::new(34.0, 0.0),
                            Align2::LEFT_CENTER,
                            "中断",
                            fonts::regular(13.0),
                            theme.white(),
                        );

                        ui.add_space(10.0);
                        self.action_group(
                            ui,
                            &[
                                ("ListOrdered", Some("队列")),
                                ("ListFilter", None),
                                ("Settings", None),
                            ],
                        );
                        ui.add_space(10.0);
                        self.action_group(
                            ui,
                            &[
                                ("Sparkles", Some("提示词")),
                                ("Bookmark", Some("仓库")),
                                ("Languages", None),
                                ("Wrench", None),
                            ],
                        );
                    });
                });
            });
    }

    fn action_group(&mut self, ui: &mut egui::Ui, items: &[(&str, Option<&str>)]) {
        let ctx = ui.ctx().clone();
        let theme = self.theme.clone();
        let widths: Vec<f32> = items
            .iter()
            .map(|(_, label)| match label {
                Some(text) => 34.0 + 8.0 + text.chars().count() as f32 * 13.0,
                None => 36.0,
            })
            .collect();
        let total: f32 = widths.iter().sum::<f32>() + 6.0 * (items.len() as f32 - 1.0) + 6.0;
        let (group_rect, _) = ui.allocate_exact_size(Vec2::new(total, 40.0), Sense::hover());
        let p = ui.painter().clone();
        widgets::rounded_rect(
            &p,
            group_rect,
            10,
            theme.surface_hover(),
            Some(Stroke::new(1.0, theme.border())),
        );
        let mut x = group_rect.left() + 3.0;
        for ((icon, label), width) in items.iter().zip(widths.iter()) {
            let rect = Rect::from_min_size(
                egui::pos2(x, group_rect.top() + 3.0),
                Vec2::new(*width, 34.0),
            );
            widgets::rounded_rect(
                &p,
                rect,
                8,
                theme.surface(),
                Some(Stroke::new(1.0, theme.border())),
            );
            let icon_rect = Rect::from_center_size(
                rect.left_center() + Vec2::new(18.0, 0.0),
                Vec2::splat(18.0),
            );
            self.icons.draw(&ctx, &p, icon, icon_rect, theme.text());
            if let Some(text) = label {
                p.text(
                    rect.left_center() + Vec2::new(32.0, 0.0),
                    Align2::LEFT_CENTER,
                    text,
                    fonts::regular(13.0),
                    theme.text(),
                );
            }
            x += width + 6.0;
        }
    }

    fn content(&mut self, ui: &mut egui::Ui, stacked: bool) {
        let ctx = ui.ctx().clone();
        let theme = self.theme.clone();
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme.surface_alt())
                    .inner_margin(Margin::ZERO),
            )
            .show(ui, |ui| {
                let rect = ui.max_rect();
                let p = ui.painter().clone();
                if stacked {
                    // 单栏堆叠（≤1280px，与基线 1052×630 一致）：工作区在上，输出面板在下
                    let card = Rect::from_min_max(
                        egui::pos2(rect.left() + 18.0, rect.top() + 14.0),
                        egui::pos2(rect.right() - 18.0, rect.top() + 14.0 + 438.0),
                    );
                    self.draw_workspace_card(&ctx, &p, &theme, card);
                    let output = Rect::from_min_max(
                        egui::pos2(card.left(), card.bottom() + 14.0),
                        egui::pos2(card.right(), card.bottom() + 14.0 + 220.0),
                    );
                    self.draw_output_card(&ctx, &p, &theme, output);
                } else {
                    let output = Rect::from_min_max(
                        egui::pos2(rect.right() - 18.0 - OUTPUT_WIDTH, rect.top() + 14.0),
                        egui::pos2(rect.right() - 18.0, rect.bottom() - 22.0),
                    );
                    let card = Rect::from_min_max(
                        egui::pos2(rect.left() + 18.0, rect.top() + 14.0),
                        egui::pos2(output.left() - 14.0, rect.bottom() - 22.0),
                    );
                    self.draw_workspace_card(&ctx, &p, &theme, card);
                    self.draw_output_card(&ctx, &p, &theme, output);
                }
            });
    }

    fn draw_workspace_card(
        &mut self,
        ctx: &egui::Context,
        p: &egui::Painter,
        theme: &Theme,
        card: Rect,
    ) {
        widgets::rounded_rect(
            p,
            card,
            12,
            theme.surface(),
            Some(Stroke::new(1.0, theme.border())),
        );

        // 标题行
        let header = Rect::from_min_size(card.min, Vec2::new(card.width(), 62.0));
        self.icons.draw(
            ctx,
            p,
            "Wand2",
            Rect::from_center_size(
                header.left_center() + Vec2::new(28.0, 0.0),
                Vec2::splat(20.0),
            ),
            theme.accent(),
        );
        p.text(
            header.left_center() + Vec2::new(46.0, 0.0),
            Align2::LEFT_CENTER,
            "默认生图",
            fonts::bold(18.0),
            theme.text(),
        );

        // 预设条（右对齐）
        let mut x = header.right() - 16.0;
        for (label, icon) in [
            ("导入", Some("Upload")),
            ("导出", Some("Download")),
            ("删除", Some("Trash2")),
            ("改名", Some("Pencil")),
            ("保存", Some("Save")),
        ] {
            let w = 62.0;
            let r = Rect::from_min_size(
                egui::pos2(x - w, header.center().y - 15.0),
                Vec2::new(w, 30.0),
            );
            widgets::rounded_rect(
                p,
                r,
                8,
                theme.surface(),
                Some(Stroke::new(1.0, theme.border())),
            );
            if let Some(icon) = icon {
                self.icons.draw(
                    ctx,
                    p,
                    icon,
                    Rect::from_center_size(
                        r.left_center() + Vec2::new(16.0, 0.0),
                        Vec2::splat(14.0),
                    ),
                    theme.muted(),
                );
            }
            p.text(
                r.left_center() + Vec2::new(28.0, 0.0),
                Align2::LEFT_CENTER,
                label,
                fonts::regular(12.0),
                theme.muted(),
            );
            x -= w + 6.0;
        }
        let apply = Rect::from_min_size(
            egui::pos2(x - 62.0, header.center().y - 15.0),
            Vec2::new(62.0, 30.0),
        );
        widgets::rounded_rect(
            p,
            apply,
            8,
            theme.surface(),
            Some(Stroke::new(1.0, theme.accent())),
        );
        self.icons.draw(
            ctx,
            p,
            "Play",
            Rect::from_center_size(
                apply.left_center() + Vec2::new(16.0, 0.0),
                Vec2::splat(14.0),
            ),
            theme.accent(),
        );
        p.text(
            apply.left_center() + Vec2::new(28.0, 0.0),
            Align2::LEFT_CENTER,
            "应用",
            fonts::regular(12.0),
            theme.accent(),
        );
        x -= 68.0;
        let select = Rect::from_min_size(
            egui::pos2(x - 118.0, header.center().y - 15.0),
            Vec2::new(118.0, 30.0),
        );
        widgets::rounded_rect(
            p,
            select,
            8,
            theme.surface(),
            Some(Stroke::new(1.0, theme.border())),
        );
        p.text(
            select.left_center() + Vec2::new(12.0, 0.0),
            Align2::LEFT_CENTER,
            "暂无预设",
            fonts::regular(13.0),
            theme.text(),
        );
        self.icons.draw(
            ctx,
            p,
            "ChevronDown",
            Rect::from_center_size(
                select.right_center() - Vec2::new(14.0, 0.0),
                Vec2::splat(14.0),
            ),
            theme.muted(),
        );
        p.line_segment(
            [header.left_bottom(), header.right_bottom()],
            Stroke::new(1.0, theme.border()),
        );

        // 图生图分段
        let pad = 20.0;
        let grid_left = card.left() + pad;
        let grid_right = card.right() - pad;
        let seg_y = header.bottom() + 16.0;
        let seg = Rect::from_min_size(egui::pos2(grid_left, seg_y), Vec2::new(160.0, 38.0));
        widgets::rounded_rect(
            p,
            seg,
            8,
            theme.surface(),
            Some(Stroke::new(1.0, theme.border())),
        );
        p.text(
            seg.center(),
            Align2::CENTER_CENTER,
            "图生图",
            fonts::regular(14.0),
            theme.text(),
        );

        // 表单网格
        let col_gap = 14.0;
        let col_w = (grid_right - grid_left - col_gap * 2.0) / 3.0;
        let mut y = seg.bottom() + 22.0;
        draw_field(
            p,
            ctx,
            &mut self.icons,
            theme,
            grid_left,
            y,
            col_w,
            "大模型",
            "JANKUTrainedChenkinNoobai_...",
            true,
        );
        draw_field(
            p,
            ctx,
            &mut self.icons,
            theme,
            grid_left + (col_w + col_gap),
            y,
            col_w,
            "宽高预设",
            "832x1216",
            true,
        );
        draw_field(
            p,
            ctx,
            &mut self.icons,
            theme,
            grid_left + (col_w + col_gap) * 2.0,
            y,
            col_w,
            "宽",
            "832",
            false,
        );
        y += 76.0;
        draw_field(
            p,
            ctx,
            &mut self.icons,
            theme,
            grid_left,
            y,
            col_w,
            "高",
            "1216",
            false,
        );
        // 翻转宽高按钮
        let fx = grid_left + (col_w + col_gap);
        p.text(
            egui::pos2(fx, y),
            Align2::LEFT_TOP,
            "宽高",
            fonts::regular(12.0),
            theme.muted(),
        );
        let flip = Rect::from_min_size(egui::pos2(fx, y + 20.0), Vec2::new(col_w, 38.0));
        widgets::rounded_rect(
            p,
            flip,
            8,
            theme.surface_alt(),
            Some(Stroke::new(1.0, theme.border())),
        );
        self.icons.draw(
            ctx,
            p,
            "RefreshCw",
            Rect::from_center_size(flip.center() - Vec2::new(36.0, 0.0), Vec2::splat(16.0)),
            theme.text(),
        );
        p.text(
            flip.center() + Vec2::new(10.0, 0.0),
            Align2::CENTER_CENTER,
            "翻转宽高",
            fonts::regular(14.0),
            theme.text(),
        );
        draw_field(
            p,
            ctx,
            &mut self.icons,
            theme,
            grid_left + (col_w + col_gap) * 2.0,
            y,
            col_w,
            "批量",
            "1",
            false,
        );
        y += 76.0;
        draw_field(
            p,
            ctx,
            &mut self.icons,
            theme,
            grid_left,
            y,
            col_w,
            "Seed（随机生成）",
            "42",
            false,
        );
        // 随机 seed 复选框
        let fx = grid_left + (col_w + col_gap);
        let cb = Rect::from_min_size(egui::pos2(fx + 4.0, y + 34.0), Vec2::splat(16.0));
        widgets::rounded_rect(p, cb, 3, theme.accent(), None);
        self.icons
            .draw(ctx, p, "Check", cb.shrink(2.0), theme.white());
        p.text(
            egui::pos2(fx + 28.0, y + 42.0),
            Align2::LEFT_CENTER,
            "随机 seed",
            fonts::regular(14.0),
            theme.text(),
        );
        draw_field(
            p,
            ctx,
            &mut self.icons,
            theme,
            grid_left + (col_w + col_gap) * 2.0,
            y,
            col_w,
            "Steps",
            "20",
            false,
        );

        // 底部操作栏
        let bar_y = card.bottom() - 74.0;
        p.line_segment(
            [
                egui::pos2(card.left() + pad, bar_y - 14.0),
                egui::pos2(card.right() - pad, bar_y - 14.0),
            ],
            Stroke::new(1.0, theme.border()),
        );
        let generate = Rect::from_min_size(
            egui::pos2(grid_left, bar_y),
            Vec2::new(col_w * 2.0 + col_gap, 44.0),
        );
        widgets::rounded_rect(p, generate, 10, theme.accent(), None);
        self.icons.draw(
            ctx,
            p,
            "Wand2",
            Rect::from_center_size(generate.center() - Vec2::new(48.0, 0.0), Vec2::splat(18.0)),
            theme.white(),
        );
        p.text(
            generate.center() + Vec2::new(10.0, 0.0),
            Align2::CENTER_CENTER,
            "开始生成",
            fonts::bold(15.0),
            theme.white(),
        );
        let add_lora = Rect::from_min_size(
            egui::pos2(generate.right() + col_gap, bar_y),
            Vec2::new(col_w * 0.48, 44.0),
        );
        widgets::rounded_rect(
            p,
            add_lora,
            10,
            theme.surface(),
            Some(Stroke::new(1.0, theme.border())),
        );
        self.icons.draw(
            ctx,
            p,
            "Plus",
            Rect::from_center_size(add_lora.center() - Vec2::new(34.0, 0.0), Vec2::splat(16.0)),
            theme.text(),
        );
        p.text(
            add_lora.center() + Vec2::new(8.0, 0.0),
            Align2::CENTER_CENTER,
            "添加 LoRA",
            fonts::regular(13.0),
            theme.text(),
        );
        let to_highres = Rect::from_min_size(
            egui::pos2(add_lora.right() + 8.0, bar_y),
            Vec2::new(grid_right - add_lora.right() - 8.0, 44.0),
        );
        widgets::rounded_rect(
            p,
            to_highres,
            10,
            theme.surface(),
            Some(Stroke::new(1.0, theme.border())),
        );
        self.icons.draw(
            ctx,
            p,
            "Send",
            Rect::from_center_size(
                to_highres.center() - Vec2::new(34.0, 0.0),
                Vec2::splat(16.0),
            ),
            theme.text(),
        );
        p.text(
            to_highres.center() + Vec2::new(8.0, 0.0),
            Align2::CENTER_CENTER,
            "送到高修",
            fonts::regular(13.0),
            theme.text(),
        );
    }

    fn draw_output_card(
        &mut self,
        ctx: &egui::Context,
        p: &egui::Painter,
        theme: &Theme,
        card: Rect,
    ) {
        widgets::rounded_rect(
            p,
            card,
            12,
            theme.surface(),
            Some(Stroke::new(1.0, theme.border())),
        );
        let header = Rect::from_min_size(card.min, Vec2::new(card.width(), 48.0));
        p.line_segment(
            [header.left_bottom(), header.right_bottom()],
            Stroke::new(1.0, theme.border()),
        );
        self.icons.draw(
            ctx,
            p,
            "Images",
            Rect::from_center_size(
                header.left_center() + Vec2::new(24.0, 0.0),
                Vec2::splat(18.0),
            ),
            theme.text(),
        );
        p.text(
            header.left_center() + Vec2::new(40.0, 0.0),
            Align2::LEFT_CENTER,
            "输出",
            fonts::bold(16.0),
            theme.text(),
        );
        let cb = Rect::from_center_size(
            header.right_center() - Vec2::new(58.0, 0.0),
            Vec2::splat(14.0),
        );
        widgets::rounded_rect(
            p,
            cb,
            3,
            theme.surface(),
            Some(Stroke::new(1.0, theme.border_strong())),
        );
        p.text(
            header.right_center() - Vec2::new(46.0, 0.0),
            Align2::LEFT_CENTER,
            "自动水印",
            fonts::regular(12.0),
            theme.muted(),
        );

        let empty = Rect::from_min_max(
            egui::pos2(card.left() + 16.0, header.bottom() + 16.0),
            egui::pos2(card.right() - 16.0, header.bottom() + 76.0),
        );
        widgets::rounded_rect(
            p,
            empty,
            8,
            theme.surface_alt(),
            Some(Stroke::new(1.0, theme.border())),
        );
        p.text(
            empty.center(),
            Align2::CENTER_CENTER,
            "暂无输出",
            fonts::regular(14.0),
            theme.muted(),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_field(
    painter: &egui::Painter,
    ctx: &egui::Context,
    icons: &mut IconCache,
    theme: &Theme,
    x: f32,
    y: f32,
    width: f32,
    label: &str,
    value: &str,
    select: bool,
) {
    painter.text(
        egui::pos2(x, y),
        Align2::LEFT_TOP,
        label,
        fonts::regular(12.0),
        theme.muted(),
    );
    let input = Rect::from_min_size(egui::pos2(x, y + 20.0), Vec2::new(width, 38.0));
    widgets::input_box(painter, input, theme, value, fonts::regular(14.0));
    if select {
        icons.draw(
            ctx,
            painter,
            "ChevronDown",
            Rect::from_center_size(
                input.right_center() - Vec2::new(16.0, 0.0),
                Vec2::splat(16.0),
            ),
            theme.muted(),
        );
    }
}

impl eframe::App for ProtoApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let viewport_width = ui.max_rect().width();
        let stacked = viewport_width <= STACK_BREAKPOINT;
        self.sidebar(ui);
        self.topbar(ui);
        self.content(ui, stacked);
        if std::env::var_os("XYZ_DIAG").is_some() {
            self.diag_frames += 1;
            if self.diag_frames.is_multiple_of(60) {
                let atlas = ctx.fonts(|f| f.font_image_resolution());
                eprintln!(
                    "[diag] frame={} atlas={:?} icons={} icon_bytes={}",
                    self.diag_frames,
                    atlas,
                    self.icons.len(),
                    self.icons.bytes()
                );
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if self.capture.is_some() {
            self.advance_capture(&ctx);
        }
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let mut capture = None;
    let mut size = [1600.0_f32, 1000.0_f32];
    if let Some(pos) = args.iter().position(|a| a == "--shots") {
        let dir = args
            .get(pos + 1)
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(".scratch/shots"));
        capture = Some(CaptureState {
            dir,
            steps: vec![("shell-light.png", false), ("shell-dark.png", true)],
            stage: 0,
            frames: 0,
            requested: false,
        });
        size = [1052.0, 630.0];
    }
    if let Some(pos) = args.iter().position(|a| a == "--size") {
        if let Some(value) = args.get(pos + 1) {
            if let Some((w, h)) = value.split_once('x') {
                if let (Ok(w), Ok(h)) = (w.parse::<f32>(), h.parse::<f32>()) {
                    size = [w, h];
                }
            }
        }
    }

    let viewport = egui::ViewportBuilder::default()
        .with_title("ComfyUI XYZ")
        .with_inner_size(size)
        .with_min_inner_size([1100.0, 700.0]);
    let options = eframe::NativeOptions {
        viewport,
        system_font_fallback: false,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        "comfyui-xyz",
        options,
        Box::new(move |cc| Ok(Box::new(ProtoApp::new(cc, capture)))),
    )
}
