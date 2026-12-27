//! xyz-server — axum HTTP 服务：静态内嵌、本地数据路由、反代、独立服务。
//!
//! S1.0–S1.3：`/api/ui-state`、`/api/notes`、`/api/prompts`、`/xyz/wildcards`、`/xyz/fs/folders`、
//! `/xyz/window/appearance`、`/xyz/theme/wallpaper`、`/xyz/anima/image`、`/xyz/launcher`、
//! `/xyz/images/*` + 外置图片管理服务、`/comfy/*` 反代、`/wildcards/*`、内嵌 dist 静态资源。

pub mod anima_image;
pub mod app;
pub mod file_serve;
pub mod fs_browse;
pub mod imagemgr;
pub mod launcher;
pub mod media;
pub mod mobile;
pub mod noobai;
pub mod notes;
pub mod prompts;
pub mod query;
pub mod static_files;
pub mod storage;
pub mod theme;
pub mod uistate;
pub mod wildcards;
pub mod window;

pub use app::{build_router, serve, AppConfig, AppState};
pub use window::WindowChrome;
pub use xyz_comfy::proxy;
pub use xyz_comfy::proxy::ALIYUN_TARGET;
pub use xyz_core::gopath;
