//! NoobAI 标签抽取模块（对齐 `internal/noobai/*.go`）：
//! 词库/索引（懒加载）、抽取引擎、生图设置与工作流、LoRA 元数据/触发词、采样进度。

pub mod assets;
pub mod dataset;
pub mod engine;
pub mod lora;
pub mod lora_words;
pub mod pinyin;
mod pinyin_data;
pub mod progress;
pub mod regexes;
pub mod rng;
mod rng_cooked;
pub mod state;
pub mod util;
pub mod workflow;

pub use dataset::VERSION;
