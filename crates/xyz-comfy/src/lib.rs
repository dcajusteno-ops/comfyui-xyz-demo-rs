//! xyz-comfy — ComfyUI REST + WebSocket 客户端与 `/comfy`、`/proxy/aliyun` 反代。
//!
//! S1.5：反代从 `xyz-server::proxy` 迁入本 crate（`xyz-server` 以 `pub use xyz_comfy::proxy` 兼容旧路径）。

pub mod client;
pub mod proxy;
