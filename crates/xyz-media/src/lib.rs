//! xyz-media — 图片解码与纹理 LRU 缓存（S2.1）。
//!
//! 内存约束：纹理缓存总预算 256 MB（`DEFAULT_TEXTURE_BUDGET`），超出按 LRU 淘汰；
//! 解码只支持 png / jpeg / webp / gif（首帧）；avif 与视频预览不在原生解码范围（记录在 PORT_DIFF）。

pub mod cache;
pub mod data_url;
pub mod decode;

pub use cache::{TextureCache, DEFAULT_TEXTURE_BUDGET};
pub use data_url::{compress_data_url, decode_data_url};
pub use decode::{
    cap_texture_max_edge, cap_texture_size, decode_file, decode_image, image_to_color_image,
    TEXTURE_MAX_EDGE, THUMB_MAX_EDGE,
};
