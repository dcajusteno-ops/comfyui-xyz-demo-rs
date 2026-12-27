//! xyz-ui — egui 设计系统：令牌、主题库、字体、图标、控件库、毛玻璃。
//!
//! S2.1：`tokens`（由 `assets/tokens.json` 生成）、`theme`（主题库/壁纸/派生令牌）、
//! `fonts`（系统字体 mmap）、`icons`（Lucide → resvg 图集）、`widgets`（完整控件库）、`glass`（壁纸四层）。

pub mod color;
pub mod fonts;
pub mod glass;
pub mod icons;
pub mod icons_data;
pub mod theme;
pub mod tokens;
pub mod tokens_data;
pub mod widgets;
