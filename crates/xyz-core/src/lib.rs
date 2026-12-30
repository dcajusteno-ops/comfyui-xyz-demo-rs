//! xyz-core — 领域逻辑层（纯逻辑，不依赖 UI / 网络 / 磁盘）。
//!
//! 模块划分见 `docs/RUST_REWRITE_PLAN.md` §5.1。

pub mod anima;
pub mod anima_library;
pub mod dataset;
pub mod exampleimages;
pub mod gojson;
pub mod gopath;
pub mod lora;
pub mod lora_manager;
pub mod mobile;
pub mod moss;
pub mod moss_editorial;
pub mod multi;
pub mod noobai;
pub mod prompt;
pub mod prompt_blocks;
pub mod resolution;
pub mod sheet;
pub mod tagging;
pub mod tipo;
pub mod translation;
pub mod wardrobe;
pub mod wardrobe_workbench;
pub mod watermark;
pub mod wheel;
pub mod window_appearance;
pub mod workflow;
pub mod xyz;
pub mod xyz_review;
