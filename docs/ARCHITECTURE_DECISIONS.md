# 架构决策记录（ADR）与工程规范

> 2026-12-26 · 配套：[RUST_REWRITE_PLAN.md](./RUST_REWRITE_PLAN.md) · [PORTING_ROADMAP.md](./PORTING_ROADMAP.md) · [UI_MIGRATION_PLAN.md](./UI_MIGRATION_PLAN.md) · [ROUTE_CONTRACT.md](./ROUTE_CONTRACT.md) · [DATA_SCHEMA.md](./DATA_SCHEMA.md) · [FILE_MAP.md](./FILE_MAP.md)
> 目的：把「为什么这么选、边界在哪、怎么落地」写死，避免后续会话反复推翻或走偏。

---

## 1. 架构总览

### 1.1 Crate 依赖图

```text
                 ┌─────────────────────────────────────────────┐
                 │                  xyz-app                    │
                 │  eframe 入口 / AppState / Command / AppEvent │
                 │  workers / shell / 16 页签 / 弹窗            │
                 └───────┬──────────┬──────────┬──────────┬────┘
                         │          │          │          │
              ┌──────────▼──┐ ┌─────▼─────┐ ┌──▼───────┐ ┌▼─────────────┐
              │   xyz-ui    │ │ xyz-server│ │xyz-comfy │ │ xyz-platform │
              │ 设计系统/控件│ │ axum 路由 │ │ ComfyUI  │ │ Windows 壳/  │
              │ 主题/毛玻璃 │ │ 静态/反代 │ │ REST+WS  │ │ DWM/回收站等 │
              └──────┬──────┘ └─────┬─────┘ └────┬─────┘ └──────┬───────┘
                     │              │            │              │
                     └──────────────┴─────┬──────┴──────────────┘
                                          │
                              ┌───────────▼───────────┐
                              │       xyz-core        │
                              │ 纯领域逻辑（无 UI/IO） │
                              │ workflow/prompt/      │
                              │ wardrobe/anima/dataset│
                              │ noobai/xyz/wheel/...  │
                              └───────────┬───────────┘
                                          │
                              ┌───────────▼───────────┐
                              │       xyz-media       │
                              │ 解码/缩放/纹理 LRU/   │
                              │ 壁纸模糊/图标栅格化   │
                              └───────────────────────┘
```

- `xyz-core`：纯逻辑 + 数据模型，不依赖 UI/网络/磁盘（可单测、可被 server 与 app 共用）。
- `xyz-comfy`：ComfyUI REST + WebSocket 客户端、`/comfy` 与 `/proxy/aliyun` 反代语义、LoRA Manager API 封装。
- `xyz-media`：`image` + `fast_image_resize` 解码缩放、缩略图/预览缓存、纹理 LRU、壁纸预模糊、`resvg` 图标。
- `xyz-platform`：Windows 能力（Phase 1 WebView2 壳 / Phase 2 winit 窗口、DWM、单实例、DPI、回收站、ShellExecute、图标提取、防火墙、进程内存）。
- `xyz-server`：axum HTTP 服务（静态内嵌、全部本地路由、反代、独立服务 9124–9133 / 9135–9145、SSE、multipart、Range、WebSocket 代理）。
- `xyz-ui`：egui 设计系统（tokens / fonts / icons / widgets / glass）。
- `xyz-app`：eframe 入口、AppState、Command/AppEvent、workers、shell、16 页签、弹窗。

### 1.2 进程与线程模型

```text
进程（单 exe）
├─ 主线程：winit/eframe 事件循环 + egui update（只读 AppState 渲染；禁止阻塞 IO）
├─ tokio runtime（2–4 worker 线程）
│   ├─ axum HTTP 服务（主端口 9123 / --web PORT；外置图片服务 9124–9133；NoobAI 服务 9135–9145）
│   ├─ ComfyUI WebSocket 读取（进度/预览/execution_* 事件）
│   ├─ 手机任务轮询 / 示例图下载队列 / NoobAI 生图进度
│   └─ 文件写队列（按文件串行；原子写 + 备份）
├─ 图片解码线程池（1–2 线程，有界队列；解码后缩放到目标尺寸再上传纹理）
└─ 可选：日志/遥测线程（tracing）
```

- UI 线程**禁止**：磁盘扫描、图片解码、大 JSON 解析、同步网络请求、`block_on`。
- 后台 → UI：`crossbeam-channel` 发 `AppEvent`，并调用 `egui::Context::request_repaint()`。
- UI → 后台：`Command` 枚举经 channel 发往 worker；异步请求带代际号（generation），过期结果丢弃。
- 共享状态：优先消息传递；必须共享时用 `Arc<RwLock<...>>` / `parking_lot`，不在持锁期间做 IO。

### 1.3 运行形态

| 形态 | 入口 | 端口 | 说明 |
|---|---|---|---|
| 桌面窗口（默认） | `xyz-app` 主线程 | 9123（+20 顺延，0.0.0.0） | Phase 1：WebView2 壳；Phase 2：egui 原生窗口 |
| 浏览器模式 | `--web` / `DSH_WEB=1` / `DSH_E2E=1` | `PORT`（默认 9999） | 本地服务 + 系统浏览器；E2E 用 |
| 外置图片管理页 | `xyz-server::imagemgr` | 9124–9133（127.0.0.1） | 发 `standalone.html` + `/xyz/images/*` + `/api/ui-state` |
| NoobAI 服务 | `xyz-server::noobai` | 9135–9145（127.0.0.1） | 内嵌 assets + `/api/*` + `/theme.js` |
| 手机页 | 主服务静态路由 | 主端口 | `#/mobile-tag`、`#/mobile-gen`（浏览器访问） |

---

## 2. ADR 列表

### ADR-01 路线：B 方案（纯 Rust 原生 UI + Rust 后端）
- **状态**：已定（2026-12-26，用户批准）。
- **背景**：实测 v0.9.1 exe 空载 734.1 MB WS / 506.4 MB Private，WebView2 6 进程占 618.0 MB WS（84.2%）；Go 宿主 116.1 MB WS。
- **决定**：最终形态用 egui + glow 原生 UI + Rust 后端，去掉 WebView2 / Go / React 运行时；过渡期 Phase 1 先做 Rust 后端 + WebView2 壳，直接替换 Go exe。
- **备选**：A（只换后端，-10~13%，不解决大头）；C（现有栈优化，450–550 MB WS 天花板）。
- **后果**：前端 56k 行 TS/TSX + 12.5k 行 CSS 是工作量主体；Phase 1 可独立交付；Go exe 与 `data/` 保留作回滚。

### ADR-02 UI 框架：egui + eframe + glow（OpenGL）
- **状态**：已定。
- **决定**：`eframe`/`egui`，渲染后端 **glow**；关闭 `system_font_fallback`；字体 `memmap2` 映射；纹理 LRU 128 MB。
- **理由**：同机 `comfy-manager-rs` 已验证（真实 1.4 万张图库 140–200 MB RSS / 64–100 MB PrivateWS）；自绘控件可还原圆角/阴影/渐变/毛玻璃近似/画布；wgpu 初始化实测 400–600 MB 已否决。
- **备选**：Slint（备选，DSL/控件生态弱）；iced / Dioxus-Blitz / gpui / Qt 否决（理由见 PLAN §3.2）。
- **后果**：无 CSS，布局/控件需手写；毛玻璃/动画为近似；中文 IME 需实机验证。

### ADR-03 Phase 1 WebView2 绑定：`wry` 0.57 + `tao` 0.37（S1.0 定稿）
- **状态**：已定（2026-12-27，S1.0 spike 定稿）。
- **背景**：原倾向 `webview2-com` + `windows` 直接写 COM 样板；S1.0 spike 用 `wry` 0.57（内部 `webview2-com` 0.39）+ `tao` 0.37 一次跑通，所需控制粒度全部满足，故改选 `wry`。
- **决定**：Phase 1 用 `wry` 0.57（`default-features = false`）+ `tao` 0.37 创建窗口与 WebView2：
  - `WebContext::new(Some(root/.webview2))` 固定用户数据目录（对齐 Go `DataPath`）；
  - `with_initialization_script` 注入 `window.openExternal` + `with_ipc_handler` 接收（对齐 Go `w.Bind("openExternal", ...)`，Rust 侧仍只放行 `http://127.0.0.1:` / `http://localhost:`）；
  - `tao` 事件循环 + `window.hwnd()` 交给 `xyz-platform::dwm` 施加 DWM 标题栏外观（`on_created` 回调，在显示前着色）；
  - 窗口尺寸：Go `WindowOptions.Width/Height` 与 `SetSize(HintMin)` 都是**外框尺寸**，tao 的 `with_inner_size` 是客户区尺寸 → 创建后量出边框+标题栏差值换算 `set_inner_size` / `set_min_inner_size`，避免每次启动窗口变大一圈（S1.0 实测修复：外框 1600×1000 → 客户区 1052×630 CSS @dpr 1.5，`window-state.json` 记外框 1600×1000 稳定不漂移）。
- **备选**：`webview2-com` 直接写 COM（样板多、收益低）；`winit` + `wry`（tao 已随 wry 生态验证，且 tao 的 `WindowExtWindows::hwnd()` 直接可用）。
- **后果**：Phase 1 仍带 WebView2（S1.12 实测 7 进程合计 599.9 MB WS / 338.4 MB Private，宿主 16.9 MB WS / 9.3 MB Private，启动 4 s 后修剪工作集；Go 版基线 734.1 / 506.4 MB），仅作为过渡与后端验证；Phase 2 去掉 WebView2 后由 egui + glow 接管。

### ADR-04 HTTP 栈：axum + tokio + reqwest + tokio-tungstenite
- **状态**：已定。
- **决定**：`axum`（路由/提取器/SSE/WebSocket/multipart/Range 响应）+ `tokio` 运行时；上游反代用 `reqwest`（流式 body、连接池）；WebSocket 反代用 `tokio-tungstenite` 连接上游 + `axum::extract::ws` 桥接；静态内嵌用 `include_dir`。
- **理由**：axum 生态成熟、类型安全、支持 WebSocket/SSE/multipart；`include_dir` 提供 `&'static [u8]` 零拷贝切片（不把 64 MB dist 读进堆）。
- **备选**：`hyper` 手写（样板多）；`actix-web`（运行时/生态耦合重）；`tiny_http`（缺 WS/SSE 支持）。
- **实现备注（S1.4）**：`reqwest` 启用 `native-tls`（Windows 走 `schannel`）以支持 HTTPS（`/xyz/anima/image` 的 donmai.us、示例图 civitai 下载）；`xyz-server::media` 用两个 client（ComfyUI API 120 s、媒体下载 60 s）；`xyz-server::file_serve` 抽出通用 `serve_content` 供 `/xyz/images/file` 与 `/xyz/example-images/file/*` 共用。
- **实现备注（S1.5）**：反代整体迁入 `xyz-comfy::proxy`（`ComfyProxy` + `AliyunProxy`，`xyz-server` 以 `pub use xyz_comfy::proxy` 兼容）；`AliyunProxy` 不跟随上游 3xx、改写 Host；`/comfy` 与 `/proxy/aliyun` 的 307 尾斜杠重定向对齐 Go `http.Redirect`。
- **实现备注（S1.7）**：NoobAI 服务用独立线程 + current_thread tokio runtime（同 `ImageService`），绑定 127.0.0.1:9135–9145；`xyz-comfy::client::ComfyClient` 封装 ComfyUI REST（object_info/queue_prompt/history/interrupt/view_image/lora_list_page）；`open_url` 通过 `AppConfig` 注入（测试 mock，`xyz-app` 注入 `xyz_platform::shell::open_external_local`）；`xyz-server::noobai::router` 暴露给集成测试用 `oneshot` 调用。
- **实现备注（S1.6）**：LAN IP 用 `GetAdaptersAddresses`（`Win32_NetworkManagement_IpHelper` + `Ndis` + `WinSock` 特性）枚举已启用非回环网卡 IPv4，再走 `xyz_core::mobile::pick_lan_ip`；`xyz-server` 通过 `AppConfig.lan_ip` 注入（未注入时 UDP 兜底）；手机联动 SSE 用 `mpsc` + `Body::from_stream`（未启用 axum `sse` 特性）。
- **后果**：需自行实现 Go `http.ServeMux` 的最长前缀/精确路径语义（用 `Router` 显式注册，注意 `/api/mobile/gen` 先于 `/api/mobile`、`/wildcards/` 先于静态兜底）。

### ADR-05 静态资源与内嵌策略
- **状态**：已定。
- **决定**：`include_dir!` 内嵌 `dist/`（64 MB）与 NoobAI assets（31 MB）；图片（webp/png）原样内嵌、按需切片返回；JSON 资源（词库 5.3 MB、anima 6.7 MB、wardrobe JSON 3.6 MB）原样内嵌，Phase 2 原生 UI 按需 `serde_json` 解析（不整包常驻）；不默认压缩（图片已压缩，JSON 压缩收益有限，后续可评估 zstd）。
- **缓存语义**：`/assets/*` → `Cache-Control: public, max-age=31536000, immutable`；`/data/*` → `no-cache` + 内容 SHA256 前 16 位强 ETag（命中 304）；其余 `no-cache`；Range 支持（壁纸/示例图/视频）。
- **后果**：exe 体积约 90–100 MB（与 Go 版相当）；宿主内存不因内嵌资源整包常驻（只计被访问页）。

### ADR-06 JSON 与持久化
- **状态**：已定。
- **决定**：
  - `serde_json` **不启用** `preserve_order`：Go 的 `map[string]any` 序列化按 key 排序，`serde_json` 默认 `BTreeMap` 同样排序，输出与 Go 版字节级一致（S1.1 实测 `ui-state.json` 键序一致）；未知字段用 `#[serde(flatten)] extra: Map<String, Value>` 或直接 `Value` 保留。
  - 输出格式对齐 `JSON.stringify(data, null, 2)`：两空格缩进、不转义 HTML、无尾随换行（`serde_json::to_string_pretty` 后去尾换行；serde_json 默认不转义 `<>&`）。
  - 原子写：同目录临时文件 + `rename`；写前备份到 `backups/`（同文件 5 分钟内只留一次、保留最近 30 份）；按文件串行写队列（`tokio::sync::Mutex` 或专用 writer）。
  - 请求体上限 2 MB：超限先排干（最多 32 倍）再回 413，文案 `Request body exceeds limit of 2048KB`；超过 32 倍置 `Connection: close`。
  - `DSH_E2E=1`：ui-state / theme 等走内存态，不读写真实 `data/`。
- **实现备注（S1.7）**：NoobAI 响应含 Go 结构体时用 `#[derive(Serialize)]` 响应结构体直接序列化（`json!` 会把结构体转成排序后的 `Value`，丢失字段顺序）；`gojson::{go_float, escape_html_json}` 对齐 Go 数字（整数不带 `.0`）与 `json.Encoder` 的 `<>&` 转义；`settings`/`gen settings` POST `null` 按 Go 零值 normalize；`LoraRef` 全字段 `#[serde(default)]`。
- **后果**：与 Go 版文件字节级兼容（除时间戳/备份）；parity 测试覆盖。

### ADR-07 状态管理：AppState + Command/AppEvent
- **状态**：已定。
- **决定**：`xyz-app::state::AppState` 单一状态源；UI 只读渲染；用户操作 → `Command` 枚举 → worker/core；worker → `AppEvent` → 更新状态 → `request_repaint`。异步请求带代际号丢弃过期结果；输入防抖 200 ms；ui-state 保存防抖 800 ms；记事本自动保存 2 s。
- **理由**：egui 立即模式，状态集中便于测试/截图/内存控制；避免 React hooks 的隐式依赖。
- **后果**：需要设计完整的 `Command`/`AppEvent` 枚举（见 §5），并在切片中逐步补齐。

### ADR-08 并发模型
- **状态**：已定。
- **决定**：tokio runtime 承载 HTTP/WS/轮询/下载；图片解码用独立有界线程池（1–2 线程）；写队列按文件串行；UI 线程独立；所有跨线程通信走 channel；不在持锁期间做 IO。
- **后果**：解码并发受限，4K 图峰值可控；大列表只解码可见项。

### ADR-09 图片/纹理
- **状态**：已定。
- **决定**：`image`（png/jpeg/webp/gif）+ `fast_image_resize`；缩略图 640 / 预览 1600（沿用源项目尺寸与命名）；同一原图同时需要 thumb+preview 时只解码一次；纹理 LRU 128 MB 预算（按 `w×h×4` 计，淘汰最久未使用且不可见）；壁纸加载后只模糊一次生成模糊纹理；`resvg` 栅格化 Lucide 图标并缓存。
- **后果**：图片页内存可控；关闭重面板 30 s 内回落。

### ADR-10 字体与图标
- **状态**：已定。
- **决定**：`memmap2` 映射系统「微软雅黑」（Regular/Medium/SemiBold/Bold 按需）+ 内置 Noto Sans SC 子集兜底；等宽 Consolas/Cascadia Mono；**关闭 `system_font_fallback`**；字形图集上限约 16 MB；图标用 Lucide SVG path（S0.3 抽取）→ `resvg` 栅格化 → 按 `(name,size,color)` 缓存。
- **后果**：避免枚举系统字体多占约 50 MB；中文显示与源项目近似（度量略有差异）。

### ADR-11 Windows 集成
- **状态**：已定。
- **决定**：`windows` crate 直接调用：DWM（`DWMWA_USE_IMMERSIVE_DARK_MODE` / `BORDER_COLOR` / `CAPTION_COLOR` / `TEXT_COLOR`）、单实例命名互斥体 `Local\ComfyUI-XYZ-Web.SingleInstance`、DPI（`SetProcessDpiAwarenessContext` Per-Monitor V2，降级 Shcore/System）、`ShellExecuteW` 打开外部/浏览器、回收站（`IFileOperation`/`SHFileOperation`）、图标提取（`ExtractIconExW`/`SHGetFileInfoW` 或 PowerShell 兜底）、`GetSystemMetrics` 屏幕尺寸、`netsh` 防火墙规则（失败静默）；`rfd` 文件/目录对话框；`arboard` 剪贴板。
- **实现备注（S1.2）**：窗口外观共享类型（`Appearance`/`Caps`/`load_persisted_appearance`）在 `xyz-core::window_appearance`；`xyz-platform::dwm::Applier` 对齐 Go `winchrome.Applier`（attach/desktop/caps/last_applied/apply 幂等 + 能力位累计）；`xyz-server` 通过 `WindowChrome` trait 解耦，`xyz-app` 用 `ChromeAdapter` 适配。
- **实现备注（S1.3）**：回收站选 `SHFileOperationW`（与 Go 一致，`FOF_ALLOWUNDO|FOF_NOCONFIRMATION|FOF_SILENT|FOF_NOERRORUI`、`SHFILEOPSTRUCTW` 56 字节布局断言、双 NUL 列表、30 KB 分块、STA 线程 + `CoInitializeEx`/`CoUninitialize`、逐条复验）；`xyz-server::imagemgr::RecycleBin` trait 解耦，`xyz-app` 用 `PlatformRecycle` 注入；`xyz-server::gopath` 复刻 Go Windows 路径语义与英文 errno 文案。
- **后果**：仅 Windows 交付；架构保持可移植（`cfg(windows)` 隔离）。

### ADR-12 错误处理与日志
- **状态**：已定。
- **决定**：领域错误用 `thiserror` 枚举；边界用 `anyhow`；HTTP 错误统一 `{success:false,error:"..."}` + 状态码（见 ROUTE_CONTRACT）；`tracing` 日志（默认 stderr；GUI 无控制台时可写 `data/logs/app.log`，按大小轮转）；不吞错（写盘/删除/启动失败要有反馈）。
- **后果**：错误文案与 Go 版逐条对齐（parity 测试）。

### ADR-13 安全边界
- **状态**：已定。
- **决定**：SSRF 白名单（Danbooru 仅 `*.donmai.us` https；示例图仅公网地址、私网 fail-closed）；图片管理器写接口仅回环 + 同源校验；路径穿越校验（`..`、绝对路径、白名单扩展名）；请求体上限；壁纸 MIME 白名单；`openExternal` 仅 `http://127.0.0.1:` / `http://localhost:`；LoRA 元数据仅 `.safetensors` + 可选根目录白名单。
- **后果**：与 Go/TS 版安全契约一致。

### ADR-14 测试策略
- **状态**：已定。
- **决定**：
  - 单元测试：`xyz-core` 纯逻辑（夹具驱动）；`xyz-server` 契约测试（临时目录，不碰真实 `data/`）。
  - 夹具：造型台 201 对拍、工作流构造、提示词 lint、数据集、XYZ、转盘、主题（见 ROADMAP §7）。
  - Parity：同一请求分别打 Go exe 与 Rust exe，比较状态码/JSON/文件副作用。
  - E2E：Phase 1 用 Playwright 54 条对 Rust exe（`DSH_EXE=1`）；Phase 2 用截图对比 + 交互走查。
  - 内存：每切片用 `scripts/measure-memory*.ps1` 测宿主/总内存/逐页。
  - CI：fmt / clippy -D warnings / test / build。
- **实现备注（S1.7）**：Go vs Rust NoobAI 对拍 177/177（`.scratch/noobai-parity.mjs` + mock ComfyUI 9992 + 两个 exe 9987/9988，覆盖 health/pools/characters/artists/outfits/scenes/搜索/random/thumb/state/settings/roll 70+ 用例/assemble/gen 全流程/静态/路径清理）；Rust 集成测试 `crates/xyz-server/tests/noobai.rs` 4 条（mock ComfyUI + 注入 `open_url`，覆盖慢生成「正在生成中」/interrupt/错误路径）；`xyz-core` 新增 `noobai_dataset` 9 条 + `noobai_engine` 29 条。
- **后果**：每切片有明确验收；回归红线清晰。

### ADR-15 构建与发布
- **状态**：已定。
- **决定**：`[profile.release] lto="thin" codegen-units=1 strip=true panic="abort"`；图标资源用 `winres`/`embed-resource` 嵌入 `.ico`；产物 `ComfyUI-XYZ-Web.exe`（GUI 子系统）；`run-exe.bat` 保持双击启动；`scripts/build-exe.ps1` 改为 `cargo build --release`；Go exe 保留作回滚。
- **实现备注（S1.9）**：图标用 `tauri-winres` 0.3.7（build-dependency，内部 `embed-resource` 3.0.12 调用 MSVC `rc.exe`）在 `crates/xyz-app/build.rs` 编译 `appicon.ico` 并链接进 exe；`run-exe.bat`（UTF-8 + `chcp 65001`）支持可选 `[端口]` 参数并透传 `%*`；`scripts/build-exe.ps1` 产出 `ComfyUI-XYZ-Web.exe`（89.6 MB）。
- **后果**：单文件 exe；构建需 MSVC 工具链。

---

## 3. 依赖清单（实施时以最新稳定版为准）

| crate | 用途 | 阶段 | 备注 |
|---|---|---|---|
| `eframe` / `egui` | 原生 UI（glow 后端） | Phase 2 | 关闭默认不需要的 features；`glow` 必选 |
| `winit` | 窗口/事件循环（eframe 内置） | Phase 2 | 窗口尺寸/DPI/单实例 |
| `egui_extras`（可选） | 表格/图片加载辅助 | Phase 2 | 按需 |
| `image` | 解码 png/jpeg/webp/gif | Phase 2 | 默认 features 裁剪 |
| `fast_image_resize` | 缩放 | Phase 2 | SIMD |
| `resvg` / `tiny-skia` | SVG 图标栅格化 | Phase 2 | |
| `memmap2` | 字体 mmap | Phase 2 | |
| `serde` / `serde_json` | JSON（`preserve_order`） | 全阶段 | |
| `axum` / `tokio` | HTTP 服务 | Phase 1 | `ws`、`multipart`、`sse` |
| `reqwest` | 上游 HTTP（ComfyUI/翻译/示例图/Danbooru） | Phase 1 | 流式、连接池、`native-tls`（S1.4） |
| `tokio-tungstenite` | WebSocket 上游 | Phase 1 | |
| `include_dir` | 静态资源内嵌（零拷贝） | Phase 1 | |
| `windows` | DWM/单实例/DPI/ShellExecute/回收站/图标/屏幕 | Phase 1 | features 按需 |
| `webview2-com`（或 `wry`） | Phase 1 WebView2 壳 | Phase 1 | S1.0 spike 定 |
| `rfd` | 文件/目录对话框 | Phase 2 | |
| `arboard` | 剪贴板 | Phase 2 | |
| `notify` | 文件监听（可选） | Phase 2 | 示例图/壁纸目录 |
| `regex` | 提示词/解析 | 全阶段 | S1.4 未引入（示例图哈希/排序手写解析）；S1.7 引入（NoobAI 正则，`(?-u:\b)` 对齐 Go ASCII 词边界） |
| `md-5` / `sha2` | 哈希（图标缓存/壁纸/ETag） | 全阶段 | |
| `chrono` / `time` | 时间/日期 | 全阶段 | S1.7 引入 `time` 0.3（`local-offset`+`formatting`，NoobAI 文件名前缀 RFC3339） |
| `encoding_rs` | GBK 编码（拼音首字母） | Phase 1 | S1.7 引入（NoobAI 拼音，与 Go 全量对拍 0 差异） |
| `tracing` / `tracing-subscriber` | 日志 | 全阶段 | |
| `thiserror` / `anyhow` | 错误 | 全阶段 | |
| `parking_lot` | 锁 | 全阶段 | |
| `crossbeam-channel` | UI ↔ worker 通道 | Phase 2 | |
| `rand` / `rand_chacha` | 随机/seed（造型台 MT19937 需自实现或 `rand_mt`） | Phase 2 | 造型台同 seed 对拍需 CPython MT19937 兼容 |
| `winres` / `embed-resource` | exe 图标 | Phase 1 | build.rs |
| `zstd`（可选） | JSON 资源压缩 | 后续 | 先不引入 |

---

## 4. 数据流与状态

```text
用户操作（egui 事件）
  → Command（枚举）
  → 直接调用 xyz-core（纯逻辑，立即返回）或发往 worker（异步）
  → worker 完成 → AppEvent
  → AppState 更新 → ctx.request_repaint()
  → 下一帧渲染
```

- 生成链路：`Command::Generate` → `xyz-core::workflow` 构造工作流 → `xyz-comfy::client::queue_prompt` → WS 进度/预览 → `AppEvent::Progress` / `PreviewFrame` → `history` 拉结果 → `AppEvent::JobDone`。
- 持久化链路：`Command::SaveUiState { key, value }` → 800 ms 防抖批量 `PUT /api/ui-state`（Phase 1）或直接写 `data/ui-state.json`（Phase 2，同一写队列/备份语义）。
- 图片链路：`Command::RequestThumb(path)` → 解码线程池 → 缩放 → 纹理上传 → `AppEvent::TextureReady`；LRU 淘汰不可见纹理。

---

## 5. Command / AppEvent 草案（Phase 2 逐步补齐）

```rust
pub enum Command {
    // 连接/选项
    RefreshOptions, RefreshSystemStats, Interrupt, ClearQueue, RemoveQueueItems(Vec<String>),
    // 生成
    Generate { target: TemplateKind, params: Box<GenerationParams> },
    // 持久化
    SaveUiState { key: String, value: serde_json::Value },
    // 图片/纹理
    RequestThumb { path: PathBuf, size: ThumbSize },
    RequestPreview { path: PathBuf },
    // 主题/窗口
    ApplyTheme(ThemeDefinition), SetWindowAppearance(WindowAppearance),
    // 工具
    DownloadExampleImages { force: bool, hashes: Vec<String> },
    StartMobileTask { .. }, NoobaiRoll { .. }, NoobaiGenerate { .. },
    // 其它
    OpenExternal(String), OpenPath(PathBuf), CopyText(String),
}

pub enum AppEvent {
    ConnectionChanged(ConnectionInfo),
    OptionsLoaded(OptionsState),
    Progress(ProgressState),
    PreviewFrame(Vec<u8>),
    JobDone(JobResult),
    JobFailed { prompt_id: String, error: String },
    LorasLoaded(LoraListResult),
    TextureReady { key: TextureKey, image: egui::ColorImage },
    Toast(Toast),
    UiStateLoaded(serde_json::Value),
    NoobaiProgress(NoobaiProgress),
    MobileTasksUpdated(Vec<MobileTask>),
    MemoryTick { rss_mb: f32, textures_mb: f32, fonts: usize },
}
```

> 实际字段以各切片实现为准；新增事件时同步更新本表。

---

## 6. 错误与响应约定

- 成功：`{ "success": true, ... }`（部分接口直接返回数据对象，见 ROUTE_CONTRACT）。
- 失败：`{ "success": false, "error": "文案" }` + 对应状态码（400/403/404/405/409/413/415/500）。
- 冲突：409 + `{ success:false, error, revision, data }`（notes/prompts/wildcards/ui-state）。
- 请求体超限：413 + `Request body exceeds limit of 2048KB`（排干后响应）。
- 未知端点：404 + `Unknown <x> endpoint`（与 Go 文案一致）。
- 日志：`tracing`；错误含上下文（路径/状态码/上游 URL），不记录敏感内容。

---

## 7. 风险登记表

| # | 风险 | 概率 | 影响 | 对策 | 触发信号 |
|---|---|---|---|---|---|
| R1 | 前端 56k 行 + 12.5k CSS 工作量大、工期长 | 高 | 高 | 切片推进；Phase 1 可独立交付；高频页签优先 | 某切片超预估 2 倍 |
| R2 | 视觉还原不足（毛玻璃/动画/阴影） | 中高 | 中 | 令牌抽取 + 截图对比 + 近似项记录；布局/交互优先 | 截图对比差异大 |
| R3 | 中文 IME / 文本编辑体验 | 中 | 高 | S0.5/S2.1 早做 IME spike；必要时原生输入层兜底 | 微软拼音候选/提交异常 |
| R4 | ComfyUI 协议/插件版本差异 | 中 | 高 | 夹具 + 真实 ComfyUI 冒烟；错误处理对齐 | 真实提交失败 |
| R5 | 造型台/Anima 同 seed 对拍漂移 | 高 | 高 | 201 对拍夹具逐条移植；CI 守门 | 对拍失败 |
| R6 | Phase 1 WebView2 壳细节（DPI/DWM/单实例/端口） | 中 | 中 | S1.0 walking skeleton 先验证；`--web` 回退 | 窗口/标题栏异常 |
| R7 | 内存回归（纹理/词库/NoobAI 索引） | 中 | 中 | 每切片测内存；LRU；懒加载；紧凑结构 | 超预算 20% |
| R8 | 数据损坏/并发写 | 低 | 高 | 原子写 + 备份 + 写队列 + parity；测试不碰真实 data | 文件校验失败 |
| R9 | 依赖/构建环境（MSVC、crates 网络） | 中 | 中 | 锁 Cargo.lock；CI；离线缓存 | 构建失败 |
| R10 | 违反工作区约束（写 C 盘/改源项目） | 低 | 中 | AGENTS.md + 脚本项目内运行 + 评审 | 发现越界写入 |
| R11 | 会话中断/上下文丢失 | 中 | 中 | CONTEXT §0 + 切片日志 + ROADMAP 勾选 | 新会话无法接续 |
| R12 | 真实 ComfyUI 不可用导致冒烟缺失 | 中 | 中 | 本机已装 `F:\AIimg\ComfyUI-aki-v3.2`（未运行）；可选启动冒烟；否则用 mock/夹具 | 无法启动 |

---

## 8. 未决问题（Open Questions）

| # | 问题 | 当前倾向 | 何时定 |
|---|---|---|---|
| Q1 | Phase 1 用 `webview2-com` 还是 `wry` | `webview2-com`（控制粒度匹配 Go） | S1.0 spike 后 |
| Q2 | dev 模式是否保留 Vite + TS 中间件 | 保留（源项目 dev 不变）；Rust exe 是交付物 | Phase 1 开始前 |
| Q3 | JSON 资源是否压缩内嵌 | 先不压缩（图片占大头）；测 exe 体积后再评估 | S1.9 |
| Q4 | 真实 ComfyUI 冒烟是否纳入每切片验收 | 可选：本机 ComfyUI 启动后做关键切片冒烟 | S1.5 / S2.3 |
| Q5 | 外置图片管理页/手机页是否最终也原生化 | 保留网页（不占桌面内存，省两套 UI 移植） | 已倾向保留 |
| Q6 | TS 中间件测试是否移植 | 以 Go 测试（exe 契约）为主；TS 测试作参考 | S1.10 |
| Q7 | 造型台 MT19937 实现 | 自实现 CPython 兼容 MT19937 或 `rand_mt` 验证 | S0.4 / S2.16 |
