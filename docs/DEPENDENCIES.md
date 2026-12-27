# 依赖清单与策略（S0.1）

> 2026-12-26 · 配套：[ARCHITECTURE_DECISIONS.md](./ARCHITECTURE_DECISIONS.md) §3（规划清单）· [PORTING_ROADMAP.md](./PORTING_ROADMAP.md)（切片顺序）
> 原则：**按切片引入，不提前加业务依赖**；每个切片只引入该切片真正用到的 crate，并在本文件登记版本与理由。

## 1. 当前状态（S1.9 完成）

根 `Cargo.toml` 的 `[workspace.dependencies]` 登记：

| crate | 版本 | 用途 | 引入切片 |
|---|---|---|---|
| `serde` | 1（`derive`） | 数据模型序列化 | S1.0（`xyz-server`） |
| `serde_json` | 1 | JSON 读写（`preserve_order` 在 S1.1 评估） | S0.4（`xyz-core` dev-dependency）、S1.0（`xyz-server`） |
| `anyhow` | 1 | 应用层错误 | S0.5（`xyz-app`）、S1.0（`xyz-platform`） |
| `thiserror` | 2 | 库层错误枚举 | 已登记，待 S1.x 使用 |
| `tracing` | 0.1 | 日志门面 | 已登记，待 S1.x 使用 |
| `egui` | 0.38.1 | 原生 UI | S0.5（`xyz-ui`、`xyz-app`） |
| `eframe` | 0.38.1（`glow` + `clipboard`，关闭 `default_fonts`） | 窗口/事件循环/OpenGL 渲染 | S0.5（`xyz-app`） |
| `memmap2` | 0.9 | 系统字体 mmap | S0.5（`xyz-ui::fonts`） |
| `resvg` | 0.51 | Lucide SVG 栅格化 | S0.5（`xyz-ui::icons`） |
| `image` | 0.25（仅 `png`） | 截图保存 | S0.5（`xyz-app` `--shots`） |
| `axum` | 0.8（`ws`、`multipart` 特性） | HTTP 路由 + WebSocket 升级（`/comfy/ws`）+ 壁纸 multipart 上传 | S1.0 / S1.2（`xyz-server`） |
| `tokio` | 1（`rt-multi-thread`、`macros`、`net`、`time`、`sync`、`fs`、`io-util`） | 异步运行时 | S1.0（`xyz-server`、`xyz-app`） |
| `reqwest` | 0.12（`default-features = false`，`stream`、`native-tls`） | `/comfy/*` 流式反代、ComfyUI LoRA Manager API、示例图下载、`/xyz/anima/image`（HTTPS 走 `native-tls`/`schannel`） | S1.0 / S1.4（`xyz-server`） |
| `tokio-tungstenite` | 0.29 | 连接上游 ComfyUI WebSocket（与 axum 0.8.9 的 `ws` 依赖同版本） | S1.0（`xyz-server`，原计划 S1.5 提前） |
| `futures-util` | 0.3 | WebSocket 双向桥接（`StreamExt`/`SinkExt`） | S1.0（`xyz-server`） |
| `include_dir` | 0.7 | 内嵌 `assets/dist`（64 MB，`&'static [u8]` 零拷贝） | S1.0（`xyz-server`） |
| `sha2` | 0.10 | `/data/*` 内容 ETag（SHA256 前 16 位）+ 壁纸 ref 命名 | S1.0 / S1.2（`xyz-server`） |
| `md-5` | 0.10 | 启动器图标缓存文件名 `md5(path).png` | S1.2（`xyz-server::launcher`） |
| `base64` | 0.22 | 启动器图标 data URL 编码 | S1.2（`xyz-server::launcher`） |
| `uuid` | 1（`v4`） | 启动器工具 ID | S1.2（`xyz-server::launcher`） |
| `wry` | 0.57（`default-features = false`） | Phase 1 WebView2 壳（ADR-03） | S1.0（`xyz-platform`） |
| `tao` | 0.37 | 窗口 + 事件循环 + `hwnd`（DWM） | S1.0（`xyz-platform`） |
| `windows` | 0.62（`Win32_Foundation`、`Win32_Graphics_Dwm`、`Win32_NetworkManagement_IpHelper`、`Win32_NetworkManagement_Ndis`、`Win32_Networking_WinSock`、`Win32_Security`、`Win32_Storage_FileSystem`、`Win32_System_Com`、`Win32_System_LibraryLoader`、`Win32_System_SystemInformation`、`Win32_System_Threading`、`Win32_UI_HiDpi`、`Win32_UI_Shell`、`Win32_UI_WindowsAndMessaging`） | DPI / 单实例互斥体 / 窗口矩形 / DWM / ShellExecute / 回收站（`SHFileOperationW`、`CoInitializeEx`、`GetDriveTypeW`）/ LAN IP（`GetAdaptersAddresses`） | S1.0 / S1.3 / S1.6（`xyz-platform`） |
| `regex` | 1（1.13.2） | NoobAI 正则（`regexes.rs`，用 `(?-u:\b)` 对齐 Go ASCII 词边界） | S1.7（`xyz-core`） |
| `encoding_rs` | 0.8（0.8.44） | NoobAI 拼音首字母的 GBK 编码（与 Go `golang.org/x/text/encoding/simplifiedchinese` 全量 0..0x10000 对拍 0 差异） | S1.7（`xyz-core`） |
| `time` | 0.3（0.3.55，`local-offset` + `formatting`） | NoobAI 生图文件名前缀的本地时区 RFC3339（对齐 Go `time.Now().Format(time.RFC3339)`） | S1.7（`xyz-core`） |
| `tauri-winres` | 0.3（0.3.7，build-dependency，拉入 `embed-resource` 3.0.12） | `xyz-app/build.rs` 把 `appicon.ico` 编译为 Windows 资源并链接进 exe（替代 Go 的 `rsrc`） | S1.9（`xyz-app`） |
| `tower` | 0.5（`util`，dev-dependency） | `oneshot` 路由测试 | S1.0（`xyz-server` tests） |

- S1.1 未新增依赖（复用 S1.0 的 `futures-util` 做流式请求体读取）。
- S1.2 新增：`axum` 的 `multipart` 特性（拉入 `multer` 3.1）、`md-5`、`base64`、`uuid`（v4）；`xyz-core` 新增 `serde`/`serde_json`（共享 `window_appearance` 类型），`xyz-platform`/`xyz-server` 新增 `xyz-core` 路径依赖。
- S1.3 未新增 crate；`windows` 新增特性 `Win32_Storage_FileSystem`（`GetDriveTypeW`）与 `Win32_System_Com`（`CoInitializeEx`/`CoUninitialize`），用于 `xyz-platform::recycle` 的 `SHFileOperationW` 回收站（`Win32_UI_Shell` 已在 S1.0 启用）。
- S1.4 未新增 crate：不引入 `regex`（示例图哈希/文件名排序手写解析）；`reqwest` 启用 `native-tls` 特性（Windows 走 `schannel`，拉入 `native-tls` 0.2 / `tokio-native-tls` 0.3 / `hyper-tls` 0.6 / `schannel` 0.1 / `zeroize` 1），修复 HTTPS（S1.2 的 `/xyz/anima/image` 之前无 TLS 会失败；S1.4 示例图下载 civitai 需要 HTTPS）。
- S1.5 未新增 crate：`xyz-comfy` 从空壳启用（axum/tokio/reqwest/tokio-tungstenite/futures-util/serde_json，均为 workspace 已有依赖；dev 加 `tower`），`xyz-server` 新增 `xyz-comfy` 路径依赖；`xyz-server::proxy` 迁入 `xyz-comfy::proxy`（`xyz-server` 以 `pub use xyz_comfy::proxy` 兼容旧路径）。
- S1.6 未新增 crate：`windows` 新增特性 `Win32_NetworkManagement_IpHelper`、`Win32_NetworkManagement_Ndis`、`Win32_Networking_WinSock`（`GetAdaptersAddresses` 枚举网卡 IPv4 → `xyz-platform::net::lan_ip`）；`xyz-core::mobile` 复用 `serde`/`serde_json`；`xyz-server::mobile` 复用 `uuid`/`reqwest`/`futures-util`。
- S1.7 新增 3 个 crate：`regex` 1.13.2（NoobAI 正则语义与 Go `regexp` 对齐，含 `(?-u:\b)` ASCII 词边界；手写解析无法覆盖全部模式）、`encoding_rs` 0.8.44（GBK 编码查拼音首字母，与 Go 全量对拍 0 差异）、`time` 0.3.55（`local-offset` + `formatting`，本地时区 RFC3339 文件名前缀）；`xyz-comfy` 新增 `xyz-core` 路径依赖（`ComfyClient` 复用 `xyz_core::noobai::{workflow,lora}` 类型与 `exampleimages::{path_escape,query_escape}`）；`xyz-server` 复用 `xyz-core`/`xyz-comfy` 已有依赖；`windows` 无新增特性。NoobAI 资源（31 MB）由 `xyz-core/build.rs` 打包进 `OUT_DIR/noobai_assets.bin`（`include_bytes!` 零拷贝切片），exe 由 59.2 MB 增至 89.5 MB。
- S1.9 新增 1 个 build-dependency：`tauri-winres` 0.3.7（`embed-resource` 3.0.12，调用 MSVC `rc.exe` 编译 `appicon.ico` 资源；纯 Rust 封装、无需 Go `rsrc`）；release exe 89.6 MB（含 31 MB NoobAI 资源 + 图标）。
- 镜像：`.cargo/config.toml` 配 rsproxy 稀疏镜像（与 `comfy-manager-rs` 一致；离线缓存已含上述 crate 及依赖）。
- 实测：egui 0.38 的 `eframe::App` 入口是 `fn ui(&mut self, ui: &mut Ui, frame: &mut Frame)`，面板用 `egui::Panel::{left,right,top,bottom}(id).exact_size(..).show(ui, ..)`（`SidePanel`/`TopBottomPanel` 已合并为 `Panel`）。

- 工具链：`rust-toolchain.toml` 固定 `stable`（本机 1.99.1，`rust-version = 1.95` 为最低要求），组件 `rustfmt` + `clippy`。
- CI：`.github/workflows/rust-ci.yml`（windows-latest）：`cargo fmt --all -- --check` → `cargo clippy --workspace --all-targets --locked -- -D warnings` → `cargo test --workspace --locked` → `cargo build --workspace --locked`。

## 2. 引入规则

1. **切片驱动**：只在切片「产出」需要时添加；一次切片尽量 ≤ 3 个新 crate。
2. **裁剪 features**：`default-features = false` + 显式 features；禁止引入会拉起重型图形栈的默认特性（尤其 `wgpu`、`webview2` 的无关特性）。
3. **版本锁定**：统一写在根 `Cargo.toml` 的 `[workspace.dependencies]`，成员用 `workspace = true`；提交 `Cargo.lock`。
4. **禁止清单**：`wgpu`（初始化 400–600 MB，已否决）、`tauri`、`slint`、`iced`、`dioxus`、`gpui`、`qt`；任何会隐式启用 `system_font_fallback` 的 egui 配置。
5. **体积/内存审查**：新增依赖需在切片日志记录「为什么不能用 std / 已有依赖」；二进制体积或空载内存明显上升时回退。
6. **离线可构建**：CI 与本地都使用 `--locked`；新增依赖后先 `cargo fetch` 再跑门禁。

## 3. 按切片计划的依赖（实施时以最新稳定版为准）

| 切片 | 计划引入 | 说明 |
|---|---|---|
| S1.0 | ✅ `axum`(ws)、`tokio`、`reqwest`、`tokio-tungstenite`、`futures-util`、`include_dir`、`sha2`、`windows`、`wry`、`tao`、`tower`(dev) | 静态 + ui-state + `/comfy/*` 反代（含 WS 透传）+ WebView2 窗口；`webview2-com` 直接绑定被 `wry`+`tao` 替代（ADR-03） |
| S1.1 | `sha2`、`parking_lot`、`tracing-subscriber` | ETag/哈希、写队列锁、日志落地 |
| S1.3 | ✅ `windows`（新增 `Win32_Storage_FileSystem`、`Win32_System_Com` 特性） | 图片管理器删除进回收站（`SHFileOperationW`） |
| S1.4 | ✅ 未新增 crate（`reqwest` 新增 `native-tls` 特性；不引入 `regex`） | 示例图哈希/排序手写解析、LoRA 元数据解析、HTTPS 下载 |
| S1.5 | ✅ 未新增 crate（`xyz-comfy` 启用既有 workspace 依赖；`xyz-server` 新增 `xyz-comfy` 路径依赖） | `/proxy/aliyun/*` 反代 + `xyz-comfy::proxy` 归位 + `proxy_test` 移植 |
| S1.6 | ✅ 未新增 crate（`windows` 新增 IpHelper/Ndis/WinSock 特性） | 手机联动 SSE 用 `mpsc` + `Body::from_stream`（未启用 axum `sse` 特性）；LAN IP 用 `GetAdaptersAddresses` |
| S1.7 | ✅ `regex`、`encoding_rs`、`time`（`local-offset`+`formatting`） | NoobAI 正则 / GBK 拼音首字母 / 本地时区 RFC3339；资源 31 MB 由 `xyz-core/build.rs` 打包 |
| S1.9 | ✅ `tauri-winres` 0.3（build-dependency） | exe 图标（`crates/xyz-app/build.rs` + `appicon.ico`） |
| S2.1 | `fast_image_resize`（`eframe`/`egui`/`memmap2`/`resvg`/`image` 已在 S0.5 引入） | 缩放；纹理图集/LRU 策略 |
| S2.2+ | `crossbeam-channel`、`rfd`、`arboard`、`notify`、`chrono`/`time`、`rand`/`rand_chacha` | 通道、文件对话框、剪贴板、监听、时间、随机 |

> 完整理由与替代方案见 [ARCHITECTURE_DECISIONS.md](./ARCHITECTURE_DECISIONS.md) §3 与各 ADR。
