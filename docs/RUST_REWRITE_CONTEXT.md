# Rust 重构交接记录（AI / 新会话快速恢复用）

最后更新：`2026-12-27`（**Phase 0 + Phase 1（S1.0–S1.12）全部完成**：Rust exe 可开窗加载 React 前端、反代 ComfyUI（含 `/comfy/ws`）与 `/proxy/aliyun/*`、本地数据路由全部落地（notes/prompts/wildcards/fs/window/theme/anima_image/launcher，路由对拍 60/60 一致）、图片管理器 + 外置服务（9124–9133）与 Windows 回收站落地（对拍 47/47、`image-manager.spec.ts` 10/10）、示例图下载队列 + LoRA 元数据 + SSRF 落地（对拍 49/49、`reqwest` 启用 `native-tls` 修复 HTTPS）、反代迁入 `xyz-comfy` + `/proxy/aliyun/*`（对拍 17/17）、手机联动 `/api/mobile/*` + `/api/mobile/gen/*` 落地（对拍 31/31）、NoobAI 服务落地（`xyz-core::noobai` + `xyz-server::noobai` 9135–9145，对拍 177/177，懒加载索引后宿主 72.0 MB WS / 46.4 MB Private vs Go 87.7 / 111.9）、桌面壳完善（`--web` banner 打印 LAN 地址、WebView2 失败降级不自动开浏览器、`winchrome`/`winstate` 测试移植）、构建打包（`appicon.ico` 经 `tauri-winres` 嵌入 exe、`run-exe.bat`）、Go 测试移植（125 条逐条映射见 `docs/TEST_MIGRATION.md`）、E2E 对拍（54/54 全绿，`scripts/run-e2e-rust.ps1`）、Phase 1 内存验收（宿主空载 16.9 MB WS / 9.3 MB Private，进程树 599.9 / 338.4 MB vs Go 734.1 / 506.4）；Phase 1 可交付；Phase 2 已完成 S2.1–S2.15、S2.17–S2.23（原生 UI 空载 15.9 MB WS / 70.8 MB Private））
当前基线：源项目 `v0.9.1`（commit `e12d358`，工作区干净）
项目位置：`F:\demo\comfyui-xyz-demo-rs`（源项目 `F:\demo\comfyui-xyz-demo` 同级）
配套方案：[RUST_REWRITE_PLAN.md](./RUST_REWRITE_PLAN.md) · **切片级执行手册**：[PORTING_ROADMAP.md](./PORTING_ROADMAP.md) · **UI 迁移方案**：[UI_MIGRATION_PLAN.md](./UI_MIGRATION_PLAN.md) · 硬约束：[AGENTS.md](../AGENTS.md)

> 这份文档是给后续会话 / 其他 AI 的「上下文快照」：读完本文件 §0 + `RUST_REWRITE_PLAN.md` 即可继续工作，不需要重新通读整个源项目。
>
> **硬规则：所有产物写在项目内（`F:\demo\comfyui-xyz-demo-rs`），禁止写 C 盘 / 用户目录（含 `~/.capy/work`、`%TEMP%`）；临时文件用项目内 `.scratch/` 或 `target/`。**

---

## 0. 最新交接总结（新会话先读这里）

### 0.1 当前状态

- 用户（Qijiu）要求：评估 `F:\demo\comfyui-xyz-demo` 用 Rust 重构的可能性（目标：内存消耗降到最低），给出 **UI 布局不变、功能不变** 的 Rust 重构方案，并加一份记录文档供换会话 / 换 AI 快速恢复。
- 已完成：通读源项目（Go 后端、TS 中间件、React 前端、docs、测试、data/），实测内存基线，产出方案、**从零到完全运行的切片级路线图**（`docs/PORTING_ROADMAP.md`）、**UI 迁移方案**（`docs/UI_MIGRATION_PLAN.md`）、**架构决策记录**（`docs/ARCHITECTURE_DECISIONS.md`）、**路由契约**（`docs/ROUTE_CONTRACT.md`）、**数据 schema**（`docs/DATA_SCHEMA.md`）、**全量文件映射**（`docs/FILE_MAP.md`）与交接文档，建好 Cargo workspace 骨架。
- **Phase 0 已完成（2026-12-27）**：
  - S0.1：`.github/workflows/rust-ci.yml`、`rust-toolchain.toml`、`docs/DEPENDENCIES.md`；门禁全过。
  - S0.2：`docs/BASELINE.md` + `docs/baseline/`（16 页签 + 主题面板截图、逐页内存 `memory.json`）；空载 734.1 MB WS / 506.4 MB Private，页签间 632.9–1044.9 MB WS。
  - S0.3：`assets/{tokens,icons,routes}.json`（75 浅色 / 44 深色 CSS 变量、4 预置主题、125 Lucide 图标、41+7+27 路由）；`scripts/extract-contracts.mjs` + `verify-contracts.mjs` 全量校验 PASS；`docs/CONTRACT_EXTRACTION.md`。
  - S0.4：`crates/xyz-core/tests/fixtures/`（11 个 JSON 夹具 2.1 MB，含造型台 201 对拍 = 121+80）；`fixtures_load.rs` 4 通过 + 1 ignored 占位；`docs/FIXTURE_INVENTORY.md`。
  - S0.5：`xyz-ui`（tokens/fonts/icons/widgets）+ `xyz-app` 外壳原型（egui 0.38.1 + glow）；`docs/visual-gate/*.png`；与基线对比 mean 13.03 / 差异像素 8.5%（PASS）；空载 **125.0 MB WS / 69.7 MB Private**（≤ 80 目标）；`docs/VISUAL_GATE.md`、`docs/PORT_DIFF_AND_TODO.md`。
  - S0.6：`scripts/compare-screenshots.py`、`scripts/measure-rust.ps1`、`scripts/parity.mjs`、`scripts/parity-selfcheck.ps1`（Go vs Go 17/17 通过）。
- **S1.0 walking skeleton 已完成（2026-12-27）**：
  - `xyz-server`：`storage`（原子写/备份 5min+30 份/写队列/2 MB 上限/JSON 两空格无尾换行）、`uistate`（GET/PUT/DELETE/405、key ≤120、null 删除、in-memory 模式）、`static_files`（`/assets/*` immutable、`/data/*` no-cache + SHA256 前 16 位 ETag/304、Range/HEAD/404）、`wildcards`（seed + 用户版优先 + 内嵌回退）、`proxy`（`/comfy/*` 去前缀/保留 Host/流式转发、`/api/interrupt` 先清队列再中断、`/api/queue` DELETE/POST 兼容、上游不可达 502、**`/comfy/ws` WebSocket 透传**）、`app`（`build_router`/`serve`）；`include_dir!` 内嵌 `assets/dist`（64 MB，3214 文件）。
  - `xyz-platform`：`dpi`（Per-Monitor V2 → 降级 System）、`single_instance`（`Local\ComfyUI-XYZ-Web.SingleInstance` + MessageBoxW）、`window`（1600×1000 默认、主屏 95%/92% 钳制、2 s 采样 `GetWindowRect` 外框写 `window-state.json`、MIN 1100×700）、`dwm`（`load_persisted_appearance` + `DwmSetWindowAttribute` 20/19/34/35/36）、`firewall`（netsh 静默）、`shell`（`open_url` rundll32、`open_external_local` 仅 127.0.0.1/localhost）、`webview`（**`wry` 0.57 + `tao` 0.37**，`WebContext::new(Some(root/.webview2))`，注入 `window.openExternal` + IPC handler，`on_created(hwnd)` 回调，外框尺寸换算修复）。
  - `xyz-app/src/main.rs`：`--web`/`DSH_WEB=1`/`DSH_E2E=1` → 浏览器模式（PORT 默认 9999、0.0.0.0、banner、非 E2E 打开浏览器）；桌面模式 → DPI → 单实例 → 窗口尺寸/外观 → 固定端口 9123 +20 顺延（0.0.0.0）→ axum → 防火墙 → WebView2 窗口 → DWM → 窗口尺寸采样；WebView2 失败降级浏览器模式。
  - `scripts/build-exe.ps1`（cargo 版）：同步源项目 `dist` → `assets/dist`（robocopy /MIR）→ `cargo build --release -p xyz-app` → 复制为 `ComfyUI-XYZ-Web.exe`（58.2 MB）。
  - 验证：`cargo fmt --all -- --check` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo test --workspace` 全绿（xyz-core 4+1 ignored、xyz-platform 2、xyz-server 3 单测 + 6 集成、xyz-ui 5）；`--web` 模式 GET `/` 200、ui-state GET/PUT、`/wildcards/styles.txt` 200、`/comfy/system_stats` 200（真实 ComfyUI 8188）；桌面模式（debug + release exe）窗口打开、标题 `ComfyUI XYZ Web`、页面 `ComfyUI XYZ 控制台`、16 个 `.nav-item`、WS 已连接（无断连遮罩，显示真实显存 6.9/7.9 GB 与模型列表）、`data/{ui-state.json,wildcards/,backups/}` 正常写入、外框 1600×1000（客户区 1052×630 CSS @dpr 1.5）且 resize→`window-state.json` 1800×1200 后重启恢复；`e2e/smoke.spec.ts` 对 release `ComfyUI-XYZ-Web.exe`（`DSH_E2E=1 PORT=5199`）10/10 通过；release 桌面空载（ComfyUI 已连接，10 s）宿主 **38.2 MB WS / 5.2 MB Private**，7 进程合计 **567.9 MB WS / 311.9 MB Private**（Go 基线 734.1 / 506.4）。
- **S1.1 `xyz-server` 基础已完成（2026-12-27）**：
  - `storage.rs`：`parse_json_object`（空/`null` → 空对象、非对象返回 Go 风格错误、大整数保真）、`read_json_file` 返回 `Option<Map>`、`read_json_body` 流式化（最多缓存 `limit+1` 字节，超限只计数排干，排干达 32 倍上限才 `close: true`）、`StatusError` + `send_error_for`（尊重 `BodyError` 413 / `StatusError`，`close` 时附 `Connection: close`）、备份防抖对未来 mtime 按 Go `time.Since` 语义跳过。
  - `static_files.rs`：对齐 Go `http.FileServerFS` + `staticHandler`：`/index.html` → 301 `./`、目录无斜杠 → 301 `<base>/`、目录无 `index.html` → Go 风格目录列表、未知尾斜杠路径 → 404（S1.4 对拍修正，原误实现为 301 `../<base>`）、`..` 折叠、`If-None-Match` 弱比较/逗号列表/`*`、HEAD 带 `Content-Length`、单段 206 / 多段 206 `multipart/byteranges` / 越界 416、错误响应按 Go `serveError` 去掉 `Cache-Control`/`ETag`、`.js` 内容类型对齐 Go 在本机的 `application/javascript`。
  - 测试：`xyz-server` 单测 9 条（storage 7 + static 2）+ 集成 6 条；`cargo fmt/clippy/test` 全绿。
  - 对拍：Go vs Rust 静态 22/22 一致（状态码/关键头/body）；`/api/ui-state` 13/13 一致（含 413 超限、非对象、非法 key、405）；Rust 写出的 `ui-state.json` 与 Go 版格式一致（无尾换行、两空格、键排序）；smoke E2E 10/10 对 release exe 通过。
- **S1.2 本地数据路由已完成（2026-12-27）**：
  - 新增 `xyz-server` 模块：`notes`（`/api/notes` GET/POST/404，baseRevision 乐观并发 + 409 附最新 data + 备份）、`prompts`（`/api/prompts` 四字段合并 + 409）、`wildcards::handle_api`（`/xyz/wildcards` GET/POST + 409）、`fs_browse`（`/xyz/fs/folders` 子目录列表 + 错误 200 + Go 英文 errno 文案）、`theme`（`/xyz/theme/wallpaper` 列表/multipart 上传/按 ref 服务/删除，sha256 命名、MIME 白名单、20 MB 上限、内存态）、`window`（`/xyz/window/appearance` GET/POST/405，`WindowChrome` trait + 落盘 ui-state）、`anima_image`（`/xyz/anima/image` donmai.us 白名单 + 20 s 超时 + 20 MB 上限 + 重定向终址校验）、`launcher`（`/xyz/launcher` CRUD + `/run` 启动 + `/icon` PowerShell 提取 + md5 缓存）、`query`（查询串解析）。
  - 共享类型：`xyz-core::window_appearance`（`Appearance`/`Caps`/`load_persisted_appearance`）；`xyz-platform::dwm::Applier`（对齐 `winchrome.Applier`：attach/desktop/caps/last_applied/apply 幂等 + 能力位累计；`parse_hex` 支持 `#rgb`/`#rrggbb`/无 `#` 6 位，非法值回退 `COLOR_DEFAULT`）；`xyz-app` 用 `ChromeAdapter` 适配 `xyz-server::WindowChrome`。
  - 对齐细节：结构体字段顺序（`Appearance`/`Caps`/`Tool` 直接序列化，不经过排序的 `Value`）、`launcher-tools.json` 用结构体序列化（`args`/`icon` 空省略）、`fsBrowse` 错误文案按 Go `zerrors_windows.go` 映射（2/3/5/267）、`/wildcards/<name>.txt` 白名单外 404 不带 `Cache-Control`（白名单内缺失保留）。
  - 测试：`xyz-server` 单测 15（storage 7 + static 2 + query 1 + launcher 4 + anima 1）+ 集成 14（`tests/routes.rs`）+ skeleton 6；`xyz-core` 2 + 4 + 1 ignored；`xyz-platform` 2；`xyz-ui` 5；`cargo fmt/clippy/test` 全绿。
  - 对拍：Go vs Rust 路由 60/60 一致（notes/prompts/wildcards/fs/window/theme/anima/launcher/静态词库，含 409/400/404/405/413/415、multipart、Range/HEAD、UUID 归一化）；桌面模式实机验证 `/xyz/window/appearance` 返回 `desktop:true`、caps 全 true（Win11），POST 后落盘 `ui-state.json` 且 GET 返回最近施加外观；release exe smoke E2E 10/10。
- **S1.3 图片管理器 + 外置服务已完成（2026-12-27）**：
  - `xyz-server::imagemgr`：`/xyz/images/{config,browse,file,delete,service}`（配置读写 + 盘符列表、ComfyUI `/api/system_stats` argv 探测输出目录（60 s 缓存 / 3 s 超时 / 1 MiB 上限）、目录浏览（5000 扫描 / 2000 返回、`nearest` 最近存在祖先）、`ServeContent` 子集（ETag/Last-Modified/If-None-Match/If-Modified-Since/If-Range/If-Match/单段与多段 Range/416/HEAD，流式读盘）、删除计划（绝对路径/根内/扩展名/常规文件/去重/500 上限）+ 回收站或永久删除、回环 + 同源 + JSON 校验）；`ImageService` 独立服务 127.0.0.1:9124–9133（`/`、`/standalone`、`/standalone.html` 发内嵌 `standalone.html`，挂同一套 `/xyz/images/*` + `/api/ui-state` + 内嵌静态兜底）。
  - `xyz-server::gopath`：Go Windows `Clean`/`Abs`/`Dir`/`Base`/`Join`/`VolumeName`/`IsAbs` + 英文 errno 文案（2/3/5/32/33/80/112/123/145/183/206/267）；`fs_browse` 复用同一套错误文案。
  - `xyz-platform::recycle`：`SHFileOperationW` 回收站（`SHFILEOPSTRUCTW` 56 字节布局断言、双 NUL 列表、30 KB 分块、`untrashableReason`、STA 线程 + `CoInitializeEx`/`CoUninitialize`、逐条复验）；`windows` 新增 `Win32_Storage_FileSystem`、`Win32_System_Com` 特性。
  - 接入：`AppConfig` 新增 `recycle_bin: Option<Arc<dyn RecycleBin>>` 与 `image_service: bool`；`AppState` 新增 `image`/`image_service`；`serve()` 改用 `into_make_service_with_connect_info::<SocketAddr>()` 供回环校验；`xyz-app` 用 `PlatformRecycle` 注入 `xyz-platform::recycle`；`send_error_for` 改为对齐 Go `SendError`（仅 413/StatusError 覆盖，其余用 fallback）。
  - 对齐细节：`ImageEntry`（name/size/mtime）与 `FailedFile`（path/error）保留结构体字段顺序（手拼外层排序 JSON）；416 清掉 Cache-Control/ETag/Last-Modified（Go 1.26 `serveError`）；`image-settings.json` 两空格/键排序/无尾换行；`/api/ui-state/{*rest}` 与 `/xyz/images/*/{*rest}` 子树匹配。
  - 测试：`xyz-server` 单测 20（storage 7 + static 2 + query 1 + launcher 4 + anima 1 + imagemgr 3 + gopath 2）+ 集成 16（`tests/imagemgr.rs`）+ 14 路由 + 6 skeleton；`xyz-platform` 7（dwm 2 + recycle 5）；`cargo fmt/clippy/test` 全绿。
  - 对拍：Go vs Rust 图片管理器 47/47 一致（config/browse/file/delete/service + 独立服务 `standalone.html`/静态资源/`/api/ui-state`/404 + 永久删除与真实回收站删除 + Range/304/416/多段 Range）；`image-settings.json` 字节级一致（除路径）；`e2e/image-manager.spec.ts` 对 release exe 10/10、`smoke.spec.ts` 10/10；桌面实机：`/xyz/images/service` → `http://127.0.0.1:9124/`，外置页渲染真实 ComfyUI 输出目录（自动探测、61 子目录、子目录 48 缩略图加载成功、`/api/ui-state` 与主应用共用）。
- **S1.4 媒体：示例图 + LoRA 元数据 + SSRF 已完成（2026-12-27）**：
  - `xyz-core::exampleimages`：SSRF `is_private_ip`/`is_allowed_media_url`/`parse_http_url`/`percent_decode_path`/`path_escape`/`query_escape`；`ExampleProgress`/`LocalExampleFile`/`DownloadMedia`/`DownloadResult`/`LoraItem` 结构体（字段顺序对齐 Go）；`make_progress`、模型类型/哈希归一化、`normalize_download_item`/`dedupe_download_items`/`parse_remote_media`/`media_from_source`/`extract_remote_media`/`dedupe_remote_media`、`media_stem_candidates`/`safe_name_part`/`media_sort_value`/`safe_resolve`。
  - `xyz-core::lora`：`is_allowed_safetensors_path`（`XYZ_LORA_ALLOWED_ROOTS` 可选白名单）、`allowed_roots`、`extract_safetensors_metadata`（8 字节小端 header 长度 >100MB 拒绝、`__metadata__` 解析、`io.ReadFull` 的 `EOF`/`unexpected EOF` 语义）。
  - `xyz-core::gopath`：从 `xyz-server` 迁入供 core/server 共用，新增 `ext`/`is_inside`/`system_time_millis`。
  - `xyz-server::file_serve`：从 `imagemgr` 抽出的通用 `serve_content`（`/xyz/images/file` 与 `/xyz/example-images/file/*` 共用，Go `http.ServeContent` 子集）。
  - `xyz-server::media`：`MediaManager`（120 s ComfyUI client + 60 s 媒体 client、`Mutex<ManagerState{active,last_prog,last_results,cached_root}>`、`JobState`）；`/xyz/example*` 全部端点（status/check/download/force-download/pause/resume/stop/open-folder/example-image-files/file）+ `POST /xyz/lora/extract-metadata`；`example_images_root` 缓存、`comfy_get_json`、`list_all_models` 分页、`resolve_download_items`、`check_example_images_needed`、`get_model_metadata`、`download_examples_for_item`、`download_media_file`（`assert_public_media_host` DNS 复查 + 临时文件 + rename 重试）、`list_local_example_files`（目录不存在 → `[]`，存在但空 → `null` 对齐 Go nil 切片）、`serve_example_file`、`open_folder`。
  - 接入：`AppState.media: Arc<MediaManager>`；路由 `/xyz/lora/extract-metadata`（精确）、`/xyz/example`、`/xyz/example/` + `{*rest}`、`/xyz/example-images`、`/xyz/example-images/` + `{*rest}`、`/xyz/example-image-files`（精确，与 Go 注册一致）。
  - 依赖：根 `Cargo.toml` 的 `reqwest` 启用 `native-tls`（Windows 走 `schannel`），修复 HTTPS（`/xyz/anima/image` 的 donmai.us 与示例图 civitai 下载）；未引入 `regex`（手写 hash/排序解析）。
  - 对齐细节：含 Go 结构体的响应手拼外层排序 JSON、结构体字段保持 Go 声明顺序；`DownloadResult.files`/`errors` 用 `Option` 匹配 Go nil → `null`；`os.Stat` 错误 op 对齐 Go Windows 的 `GetFileAttributesEx`；`force-download` 保留 `last_results` 确定性返回每个模型结果（Go `waitActive` 竞态见 PORT_DIFF P1-28）；顺带修正 S1.1 静态兜底：未知尾斜杠路径返回 404（原误实现为 301 `../<base>`）。
  - 测试：`xyz-core` 9 单测（exampleimages 3 + lora 2 + gopath 4）；`xyz-server` 25 单测（含 media 6 + file_serve 1）+ 集成 6（`tests/media.rs`，mock ComfyUI LoRA Manager 上游）+ 16 imagemgr + 14 路由 + 6 skeleton；`cargo fmt/clippy/test` 全绿。
  - 对拍：Go vs Rust 媒体 49/49 一致（status/check/files/file 200/206/304/416/多段 Range/HEAD/415/400/404/500、force-download 无媒体/skip/model_hashes、pause/resume/stop、异步 download 轮询、非法 JSON/413、lora 提取 400/403/200/500/EOF/unexpected EOF、尾斜杠路由；`force-download.result` 归一化，见 P1-28）；release exe 重建（59 MB）后 `smoke.spec.ts` 10/10 + `image-manager.spec.ts` 10/10；HTTPS 实测 `/xyz/anima/image?url=https://cdn.donmai.us/` 返回上游 403（TLS 握手成功）。
- **S1.5 代理已完成（2026-12-27）**：
  - 迁移：`xyz-server::proxy` 整体迁入 `xyz-comfy::proxy`（`xyz-server` 以 `pub use xyz_comfy::proxy` 兼容旧路径；`xyz-comfy` 新增 axum/tokio/reqwest/tokio-tungstenite/futures-util/serde_json 依赖，`xyz-server` 新增 `xyz-comfy` 路径依赖）。
  - 新增：`AliyunProxy`（`ALIYUN_TARGET = https://mt.cn-hangzhou.aliyuncs.com`，去 `/proxy/aliyun` 前缀、改写 Host（changeOrigin=true）、流式转发、不跟随上游 3xx、上游不可达 502）；`ComfyProxy::call` 改用 8 s 超时 client（对齐 Go `http.Client{Timeout: 8s}`）；`delete_queue` 对齐 Go：非对象 JSON → 400 `队列请求不是合法 JSON`，对象重新序列化（键排序），`null` 转发 `null`；`post_queue` 非法 JSON 原样转发。
  - 接入：`AppConfig` 新增 `aliyun_url: String`（默认 `ALIYUN_TARGET`，测试可指向 mock）；`AppState.aliyun: Arc<AliyunProxy>`；路由 `/proxy/aliyun`（307 尾斜杠重定向）、`/proxy/aliyun/` + `{*rest}`；`/comfy` 补 307 尾斜杠重定向（对齐 Go `ServeMux` + `http.Redirect`：GET/HEAD 带 `text/html; charset=utf-8`，GET 带 `<a href="...">Temporary Redirect</a>.\n\n`）。
  - 测试：`xyz-comfy` 集成 11（`tests/proxy.rs`：移植 Go `proxy_test.go` 三条 + 非法 JSON + Host 保留/改写 + 不跟随 3xx + 502 + 默认目标）；`xyz-server` 新增 `tests/proxy_routes.rs`（307 重定向 GET/HEAD/POST + `/proxy/aliyun/*` 与 `/comfy/*` 转发到 mock）；`cargo fmt/clippy/test` 全绿。
  - 对拍：Go vs Rust 反代 17/17 一致（`/comfy`、`/proxy/aliyun` 307 重定向含查询串、`/comfy/` 与 `/comfy/*` 转发、queue 旧清空写法/clear/delete（含空格 JSON、null、数组）/非法 JSON、interrupt、`/comfyfoo` 与 `/proxy/aliyunfoo` 静态 404）；`/proxy/aliyun/*` 真实目标（HTTPS）由 Rust 侧 mock 单测 + release exe 实测覆盖（Go 目标硬编码无法指向 mock）。
- **S1.6 手机联动已完成（2026-12-27）**：
  - 新增模块：`xyz-core::mobile`（常量、`pick_lan_ip`、`parse_multipart`、`extract_texts_from_history`、`build_wd14_workflow`、`wd14_defaults`、`GenParams`/`GenImage`/`GenTask`、`clamp_dim`、`sanitize_gen_params`、`build_text2img_workflow`、`format_iso_utc`/`now_iso`）；`xyz-platform::net::lan_ip`（`GetAdaptersAddresses` 枚举已启用非回环网卡 IPv4 → `pick_lan_ip`）；`xyz-server::mobile`（`SyncManager`：SSE 事件流 + 20 s 心跳线程、`/api/mobile/info`、tasks CRUD、multipart 上传（20 MB + 64 KB 上限）、WD14 工作流执行（system_stats 5 s → 上传 60 s → prompt 15 s → history 轮询 180 s）、图片字节；`GenManager`：`/api/mobile/gen` 提交/列表/详情/删除/成图代理（`/api/view` 60 s）、checkpoint 解析（`/api/object_info/CheckpointLoaderSimple` 精确/模糊/首项）、文生图工作流执行与 300 s 轮询）。
  - 接入：`AppConfig` 新增 `lan_ip: Option<Arc<dyn Fn() -> String + Send + Sync>>`（`xyz-app` 注入 `xyz-platform::net::lan_ip`，测试/未注入用 UDP 兜底）；`AppState` 新增 `mobile_sync`/`mobile_gen`；路由 `/api/mobile/gen`、`/api/mobile/gen/`、`/api/mobile/gen/{*rest}`（先于 `/api/mobile`）与 `/api/mobile`、`/api/mobile/`、`/api/mobile/{*rest}`。
  - 对齐细节：`MobileTask`/`GenTask`/`GenParams`/`GenImage` 结构体字段顺序与 `omitempty` 对齐 Go；`tasks`/`task` 响应手拼外层排序 JSON；`params` 用 `serde_json::Deserializer` 只读首个 JSON 值（对齐 Go `json.Decoder`）；`DELETE /api/mobile/tasks` 清空队列/任务/顺序；`/api/mobile/gen/tasks/<id>` 按 Go 语义（`segments[3]` 为 id）返回 404 `任务不存在`（见 PORT_DIFF P1-38）。
  - 测试：`xyz-core` 15 单测（新增 mobile 6）；`xyz-server` 27 单测（新增 mobile 2）+ 集成 6（`tests/mobile.rs`，mock ComfyUI 上游）+ 16 imagemgr + 6 media + 1 proxy_routes + 14 路由 + 6 skeleton；`xyz-platform` 8（新增 net 1）；`cargo fmt/clippy/test` 全绿。
  - 对拍：Go vs Rust 手机联动 31/31 一致（info、tasks 空/非法 body、gen 空列表/未知方法/空提示词/非法 JSON/413、sync 创建→轮询→图片→列表→删除→404、gen 创建→轮询→成图 0/缺省 index/越界/`tasks` 别名 404/列表/删除、seed 取模与负数、SSE 首帧）；release exe 重建后 `smoke.spec.ts` 10/10。
- **S1.7 NoobAI 服务已完成（2026-12-27）**：
  - 资源：`assets/noobai/`（31 MB，1161 文件，来自源项目 `internal/noobai/assets`）；`crates/xyz-core/build.rs` 打包为 `OUT_DIR/noobai_assets.bin` + `OUT_DIR/noobai_assets.rs`（`FILES: &[(&str,u32,u32)]` 按名排序）。
  - `xyz-core::noobai`：`assets`（内嵌切片）、`rng`（完整复刻 Go `math/rand` rngSource + `rng_cooked.rs` 607 项表）、`pinyin`（`encoding_rs::GBK` + 61 项 pinyinExtra + 96 项别名表，全量 0..0x10000 与 Go 0 差异）、`dataset`（类型/加载/懒加载 `character_index`/`artist_index`/搜索/响应结构体）、`state`（State/Settings/GenerationSettings/LoraRef/GenImage/GenJob/load/save/coerce/normalize/patch 解析）、`engine`（Roll/Assemble/UpdateState/apply_core/apply_mutex/apply_cap/trim_core_to_cap/summary）、`regexes`（`regex` crate + `(?-u:\b)` 对齐 Go ASCII 词边界）、`util`、`lora`、`lora_words`、`progress`、`workflow`（build_noobai_workflow/apply_lora_triggers/extract_enum/ComfyHistoryEntry/extract_gen_images/gen_image_url/pick_negative/now_rfc3339/gen_filename_prefix，`time` crate `local-offset`+`formatting`）；`gojson`（`go_float` 整数不带 `.0`、`go_number_value`、`escape_html_json` 对齐 Go `json.Encoder` 的 `<>&` 转义）。
  - `xyz-comfy::client`：`ComfyClient`（get/get_json/post_json/object_info/queue_prompt/history/interrupt/view_image/lora_list_page/status_text）；`xyz-comfy` 新增 `xyz-core` 路径依赖。
  - `xyz-server::noobai`：`NoobaiServer`（全部 `/api/*` 处理器、静态资源、artist_thumb 三级回退、gen job 运行/轮询/中断、进度 ws watcher、`clean_path_middleware` 307 对齐 ServeMux 路径清理）+ `NoobaiService`（9135–9145 独立线程 + current_thread runtime）+ `service_payload`；`noobai_theme.js`；`AppConfig` 新增 `noobai_service: bool`、`open_url: Option<OpenUrl>`；`AppState.noobai`；路由 `/xyz/noobai/service`。
  - 对齐细节：响应结构体（`HealthResponse`/`PoolsResponse`/`CharactersResponse`/`ArtistsResponse`/`OutfitsResponse`/`ScenesResponse`/`CharacterSearchResponse`/`ArtistSearchResponse`/`GenJobPayload` 等）直接 `Serialize` 保留 Go 结构体字段顺序（`json!` 会把结构体转成排序 `Value`）；`artist_search` 无命中时 `artists: null` 对齐 Go nil 切片；`settings`/`gen settings` POST `null` 按 Go 零值 normalize；`LoraRef` 全字段 `#[serde(default)]`；`/api//health` 等路径清理重定向 307 + `Temporary Redirect`（Go 1.26 exe 实测）。
  - 测试：`xyz-core` 新增 `tests/noobai_dataset.rs` 9 条 + `tests/noobai_engine.rs` 29 条（移植 engine_test/generation_test/lora_test）；`xyz-server` 新增 `tests/noobai.rs` 4 条（mock ComfyUI：health/pools/search/state/settings/roll/assemble/gen 全流程/慢生成与中断/open-images 注入/静态资源/artist_thumb/路径清理 307）；`cargo fmt/clippy/test` 全绿。
  - 对拍：Go vs Rust NoobAI 177/177 一致（health/pools/characters/artists/outfits/scenes/搜索/random/thumb/state/settings/roll 70+ 用例/assemble/gen options/loras/lora-preview/lora-words/gen settings/gen start-job-image/open-images 错误路径/theme/static/路径清理；`roll artist pick all` 因 Go `ArtistIndexRows` 同 post_count 排序不确定只比结构，见 PORT_DIFF P1-44）。
  - 内存：release exe（89.5 MB，内嵌 31 MB NoobAI 资源）`--web` 模式宿主：启动后（未触发索引）**29.5 MB WS / 5.9 MB Private**；`/api/health` 触发懒加载索引后 **72.0 MB WS / 46.4 MB Private**；同机 Go exe 宿主 **87.7 MB WS / 111.9 MB Private**（启动即加载全量索引）。
  - release exe 重建（89.5 MB）后 `smoke.spec.ts` 10/10；无残留进程。
- **S1.8 桌面壳（WebView2）已完成（2026-12-27）**：
  - `xyz-platform::net::lan_addresses(port)`：枚举全部非回环、非链路本地 IPv4（`GetAdaptersAddresses`），`--web` banner 逐条打印 `局域网访问: http://<ip>:<port>/#/mobile-tag （手机同 Wi-Fi 可用）`（与 Go `lanAddresses` 同机实测 4 条一致）。
  - `xyz-app`：`run_web_mode(..., open_browser)`；桌面模式 WebView2 创建失败降级浏览器模式时 `open_browser=false`（对齐 Go `runWebMode(..., false)`，不自动开浏览器）；`openExternal` 注入保持（图片服务始终启动，P1-3 已复核）。
  - 测试移植：`xyz-platform::window::load_window_size`（移植 Go `winstate_test.go`：默认钳制/合法恢复/超大钳制/损坏回落/过小回落）、`dwm::attach_and_detach_detection`（移植 Go `TestAttachAndDetachDetection`）、`net::lan_addresses_are_local_ipv4_urls`；`xyz-platform` 11 单测全过。
  - 实机：release exe 桌面模式窗口标题 `ComfyUI XYZ Web`，宿主 45.6 MB WS / 9.2 MB Private（未加载 NoobAI 索引）；`/xyz/noobai/service` 与 `/api/mobile/info` 正常。
- **S1.9 构建与打包已完成（2026-12-27）**：
  - `crates/xyz-app/appicon.ico`（从源项目 `desktop-source/scripts/appicon.ico` 复制，7 帧 16–256px）+ `crates/xyz-app/build.rs`（`tauri-winres` 0.3.7 → `embed-resource` 3.0.12 编译 `.rc` 链接图标资源）；release exe 内 7/7 帧图标字节校验通过。
  - `run-exe.bat`（项目根，UTF-8 + `chcp 65001` + CRLF）：检查 exe 存在、可选 `[端口]` 参数（仅 `--web` 生效）、透传 `%*`；`scripts/build-exe.ps1` 文案更新（图标 + NoobAI 资源 + `run-exe.bat`）。
  - release exe 重建 **89.6 MB**；`smoke.spec.ts` 10/10；无残留进程。
- **S1.10 Go 测试移植（125 条）已完成（2026-12-27）**：
  - 新增 `docs/TEST_MIGRATION.md`：21 个 `*_test.go` / 125 条 `Test*` 逐条映射到 Rust 测试（`xyz-core` 单测 + 集成、`xyz-server` 单测 + 集成、`xyz-comfy` 集成、`xyz-platform` 单测）。
  - 补齐缺口：`xyz-platform::dwm` 新增 `COLOR_NONE` + `special_color_constants` + `#[ignore]` 的 `dwm_round_trip_probe`（移植 Go `TestDwmRoundTrip`，本机实测 caps 四项全 true、immersive dark 读回 1）；`xyz-server/tests/skeleton.rs` 新增 `ui_state_validation_cases`（`TestUiState_Validation`）与 `ui_state_corrupt_file_falls_back_to_empty`（`TestUiState_CorruptFile_FallsBackToEmpty`）；`xyz-server/tests/noobai.rs` 新增 `gen_options_and_degraded`（`TestLoadGenOptions`/`TestLoadGenOptionsDegraded`）。
  - 其余 119 条已在 S1.0–S1.9 覆盖（见映射表）；`cargo fmt/clippy/test` 全绿。
- **S1.11 E2E 对拍（54 条）已完成（2026-12-27）**：
  - 新增 `scripts/run-e2e-rust.ps1`（启动 release exe 于 `.scratch/e2e-rust` `DSH_E2E=1 PORT=5199`，在源项目 `desktop-source` 跑 Playwright，结束清理进程）。
  - 6 个 spec / 54 条对 Rust release exe 全绿：`smoke` 10、`image-manager` 10、`theme` 10、`dataset` 8、`wardrobe` 11、`wheel` 5（39–40 s）。
- **S1.12 Phase 1 内存测量与验收已完成（2026-12-27）**：
  - `xyz-platform::window::trim_working_set()`（`SetProcessWorkingSetSize(-1,-1)`）+ `xyz-app` 桌面模式启动 4 s 后调用一次（修剪文件映射页，私有内存不变）。
  - 桌面模式（15 s 空载，7 进程）：宿主 **16.9 MB WS / 9.3 MB Private**（≤ 35 MB WS 目标）；进程树 **599.9 MB WS / 338.4 MB Private**（Go 基线 734.1 / 506.4，WS -18% / Private -33%）；访问 `/api/health` 触发 NoobAI 索引懒加载后宿主 61.4 / 49.8 MB、进程树 654.3 / 388.4 MB。
  - `--web` 模式宿主：启动 29.5 MB WS / 5.9 MB Private；索引加载后 72.0 / 46.4 MB（Go 87.7 / 111.9 MB）。
  - `docs/BASELINE.md` 已增加 Rust Phase 1 行；release exe 89.6 MB；无残留进程。
- **Phase 1 完成**：Rust 后端 + WebView2 壳可直接替换 Go exe（同一套 React 前端、同一套 HTTP 契约、同一份 `data/`）；下一步 Phase 2（S2.1 设计系统起，逐面板 egui 原生 UI）。
- 用户已批准路线：**B 方案**（纯 Rust 原生 UI：egui + glow/OpenGL + Rust 后端，去掉 WebView2）；不 commit/push 除非用户明确要求。

### 0.2 已确定的关键决策（不要反复推翻）

| 项 | 决定 |
|---|---|
| 路线 | **B 方案**：纯 Rust 原生 UI（egui + eframe + glow/OpenGL）+ Rust 后端，彻底去掉 WebView2 / Go / React 运行时 |
| 过渡 | **Phase 1** 先做 Rust 后端 + WebView2 壳，直接替换 Go exe（同一套 React 前端、同一套 HTTP 契约、同一份 `data/`），本身即可交付；**Phase 2** 再逐面板换成 egui 原生 UI |
| 渲染后端 | 固定 **glow（OpenGL）**；wgpu 初始化实测 400–600 MB，禁止改回；关闭 `system_font_fallback`；字体 mmap |
| 硬约束 | UI 布局不变、功能不变、`data/` 数据格式不变、端口与 HTTP 契约不变（详见方案 §4） |
| 内存目标 | 空载 40–80 MB Private；文本页 60–100 MB；图片页 150–250 MB；4K 灯箱峰值 ≤ 300 MB；Phase 1 宿主 ≤ 35 MB WS |
| 工作区 | `F:\demo\comfyui-xyz-demo-rs`（7 个 crate：`xyz-core` / `xyz-comfy` / `xyz-media` / `xyz-platform` / `xyz-server` / `xyz-ui` / `xyz-app`） |
| 文档位置 | 方案 + 交接记录在 `comfyui-xyz-demo-rs\docs\`；源项目 `docs\Rust重构方案.md` 只放指针，`docs\文档导航.md` / `docs\待办与遗留事项.md` 各加一行 |
| 文件写入约束 | **所有产物写项目内，禁止写 C 盘 / 用户目录**；临时文件用项目内 `.scratch/`（已 gitignore）或 `target/` |
| 源项目 | 只允许改 `F:\demo\comfyui-xyz-demo\docs\` 下的文档；不改代码、不改 `data/`；不 commit/push 除非用户明确要求 |

### 0.3 内存基线（2026-12-26 本机实测，v0.9.1 exe，启动 15 秒空载）

| 进程 | Working Set | Private |
|---|---:|---:|
| `ComfyUI-XYZ-Web.exe`（Go 宿主） | 116.1 MB | 120.8 MB |
| WebView2 × 6（browser 127.9 / GPU 221.5 / renderer 189.5 / network 46.4 / storage 21.8 / crashpad 10.9） | 618.0 MB | 385.6 MB |
| **合计（7 进程）** | **734.1 MB** | **506.4 MB** |

- WebView2 占 WS 的 **84.2%**、Private 的 **76.1%**；Go 宿主只占 15.8%。
- 单独 `--web` 模式（无 WebView2）：Go 宿主 **83.2 MB WS / 107.4 MB Private**（97 MB 内嵌资源 + 启动时全量解析 NoobAI 索引 + Go GC）。
- 同机 `comfy-manager-rs` 参考：Go/Wails + WebView2 空载 640 MB WS / 456 MB Private → Rust egui 原生版真实 1.4 万张图库 140–200 MB RSS / 64–100 MB PrivateWS；空载原型 127–166 MB WS / 62–82 MB Private。
- 结论：只换后端（A 方案）只能降到约 640–660 MB WS（-10~13%）；只有去掉 WebView2 的 B 方案能把内存降到 100–250 MB 量级（约 1/3–1/2，不是 1/10）。

### 0.4 本次完成与验证

- 新建 `docs/RUST_REWRITE_PLAN.md`（约 40 KB：评估、路线/语言对比、架构、模块映射、阶段摘要、验证、风险）。
- 新建 `docs/PORTING_ROADMAP.md`（**从零到完全运行的切片级执行手册**：完成定义 DoD、前置环境、S0.1–S0.6 / S1.1–S1.12 / S2.1–S2.24 / S3.1–S3.3 每切片的目标/输入/产出/验收、测试夹具清单、新会话执行协议）。
- 新建 `docs/UI_MIGRATION_PLAN.md`（**UI 迁移方案**：三栏布局骨架与实测尺寸、颜色/字体/圆角/图标/壁纸四层玻璃/动效令牌、React 组件 → egui 控件映射、16 页签 UI 拆解、组件清单与切片归属、视觉近似项、UI 切片验收、可访问性与 IME 验证）。
- 新建 `docs/ARCHITECTURE_DECISIONS.md`（**ADR 15 条**：路线/egui+glow/WebView2 绑定/axum/内嵌/JSON 持久化/状态管理/并发/图片纹理/字体图标/Windows 集成/错误日志/安全/测试/构建 + 依赖清单 + Command/AppEvent 草案 + 风险登记表 + 未决问题）。
- 新建 `docs/ROUTE_CONTRACT.md`（**HTTP 路由契约**：主应用全部路由、外置图片服务、NoobAI 服务、代理语义、ComfyUI 客户端端点、静态缓存、端口行为）。
- 新建 `docs/DATA_SCHEMA.md`（**数据文件 schema**：ui-state 全部 key、prompts_state、notes、launcher-tools、wildcards、wallpapers、window-state、noobai-*、兼容性检查清单）。
- 新建 `docs/FILE_MAP.md`（**全量文件映射**：Go 33 文件 / TS 中间件 15 文件 / lib 72 文件 / hooks 23 文件 / components 105 文件 / 测试夹具 → Rust 目标 + 切片）。
- 更新 `docs/PORTING_ROADMAP.md`：新增 **S1.0 walking skeleton**、依赖图/并行策略、预估表、Definition of Ready/Done、前三个会话开工顺序。
- 新建 `docs/RUST_REWRITE_CONTEXT.md`（本文件）。
- 新建 `README.md`、`AGENTS.md`、`.gitignore`。
- 新建 Cargo workspace 骨架：根 `Cargo.toml` + 7 个 crate 空壳（`xyz-app` 有最小 `main.rs` 占位）。
- 新建 `scripts/measure-memory.ps1`、`scripts/measure-memory-web.ps1`（项目内 `.scratch/mem-baseline` 运行，不写 C 盘）。
- 源项目 `docs/Rust重构方案.md` 指针 + `docs/文档导航.md` / `docs/待办与遗留事项.md` 更新（仅 docs）。
- 验证：`cargo check --workspace` 通过；源项目 `git status` 干净（docs 被 `.gitignore` 忽略）；无残留 `ComfyUI-XYZ-Web.exe` 进程；C 盘临时文件已清理。
- **Phase 0（2026-12-27）**：S0.1–S0.6 全部完成（详见 §6 日志）；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline`（9 通过 + 1 ignored）全绿；`cargo build --release -p xyz-app --offline` 产出 8.5 MB exe；空载 125.0 MB WS / 69.7 MB Private；源项目 `git status` 干净；无残留进程。
- **S1.0（2026-12-27）**：walking skeleton 完成（详见 §6 日志与 `PORTING_ROADMAP.md` S1.0）；`cargo fmt/clippy/test` 全绿；`scripts/build-exe.ps1` 产出 `ComfyUI-XYZ-Web.exe`（58.2 MB）；smoke E2E 10/10；桌面模式实机验证通过（WS 已连接）；release 桌面空载宿主 38.2 MB WS / 5.2 MB Private（7 进程合计 567.9 / 311.9 MB）；源项目 `git status` 干净；无残留进程。
- **S1.1（2026-12-27）**：`xyz-server::{storage,static_files}` 对齐 Go 测试与边界（流式 2 MB 上限排干、`StatusError`/`send_error_for`、目录列表、多段 Range、If-None-Match 弱比较、错误响应去缓存头、`.js` 内容类型）；`cargo fmt/clippy/test` 全绿（xyz-server 9 单测 + 6 集成）；Go vs Rust 静态 22/22、ui-state 13/13 对拍一致；release exe 重建后 smoke E2E 10/10；无残留进程。
- **S1.2（2026-12-27）**：本地数据路由全部落地（notes/prompts/wildcards/fs/window/theme/anima_image/launcher + `xyz-core::window_appearance` + `xyz-platform::dwm::Applier`）；`cargo fmt/clippy/test` 全绿（xyz-server 15 单测 + 14 路由集成 + 6 skeleton）；Go vs Rust 路由对拍 60/60 一致；桌面模式实机验证 `/xyz/window/appearance`（desktop:true、caps 全 true、POST 落盘）；release exe 重建后 smoke E2E 10/10；无残留进程。
- **S1.3（2026-12-27）**：图片管理器 + 外置服务（`xyz-server::imagemgr` + `gopath`、`xyz-platform::recycle`、`ImageService` 9124–9133、`standalone.html`）；`cargo fmt/clippy/test` 全绿（xyz-server 20 单测 + 16 imagemgr 集成 + 14 路由 + 6 skeleton；xyz-platform 7）；Go vs Rust 图片管理器对拍 47/47 一致；`e2e/image-manager.spec.ts` 10/10 + `smoke.spec.ts` 10/10 对 release exe；桌面实机外置页渲染真实 ComfyUI 输出目录（61 子目录、48 缩略图加载）；无残留进程。
- **S1.4（2026-12-27）**：媒体（示例图下载队列 + LoRA 元数据 + SSRF）：`xyz-core::{exampleimages,lora}`、`xyz-core::gopath` 迁入、`xyz-server::{file_serve,media}`、`AppState.media` + `/xyz/example*` + `/xyz/lora/extract-metadata` 路由；`reqwest` 启用 `native-tls` 修复 HTTPS；修正 S1.1 静态未知尾斜杠 404；`cargo fmt/clippy/test` 全绿（xyz-core 9 单测；xyz-server 25 单测 + 6 media 集成 + 16 imagemgr + 14 路由 + 6 skeleton）；Go vs Rust 媒体对拍 49/49 一致；release exe 重建（59 MB）后 `smoke.spec.ts` 10/10 + `image-manager.spec.ts` 10/10；HTTPS 实测通过；无残留进程。
- **S1.5（2026-12-27）**：代理：`xyz-server::proxy` 迁入 `xyz-comfy::proxy` + `AliyunProxy`（`/proxy/aliyun/*` 去前缀/改 Host/不跟随 3xx）；`AppConfig.aliyun_url`、`AppState.aliyun`、`/proxy/aliyun` 与 `/comfy` 307 尾斜杠重定向（对齐 Go `http.Redirect`）；`delete_queue` JSON 归一化对齐 Go；`cargo fmt/clippy/test` 全绿（xyz-comfy 11 集成；xyz-server 新增 proxy_routes 1）；Go vs Rust 反代对拍 17/17 一致；release exe 重建后 smoke E2E 10/10；无残留进程。
- **S1.6（2026-12-27）**：手机联动：`xyz-core::mobile`（multipart/history 提取/LAN IP/WD14 与文生图工作流/参数清洗/ISO 时间）+ `xyz-platform::net::lan_ip`（`GetAdaptersAddresses`）+ `xyz-server::mobile`（`SyncManager` SSE/tasks/图片、`GenManager` 提交/轮询/成图代理）；`AppConfig.lan_ip`、`AppState.{mobile_sync,mobile_gen}`、`/api/mobile*` 路由；`cargo fmt/clippy/test` 全绿（xyz-core 15 单测；xyz-server 27 单测 + 6 mobile 集成 + 16 imagemgr + 6 media + 1 proxy_routes + 14 路由 + 6 skeleton；xyz-platform 8）；Go vs Rust 手机联动对拍 31/31 一致；release exe 重建后 smoke E2E 10/10；无残留进程。
- **S1.7（2026-12-27）**：NoobAI 服务：`xyz-core::noobai`（assets/rng/pinyin/dataset/state/engine/regexes/util/lora/lora_words/progress/workflow + `gojson`）+ `xyz-comfy::client::ComfyClient` + `xyz-server::noobai`（`NoobaiServer` + `NoobaiService` 9135–9145 + `/xyz/noobai/service`）；`AppConfig.{noobai_service,open_url}`、`AppState.noobai`；`cargo fmt/clippy/test` 全绿（xyz-core 36 单测 + 9 dataset + 29 engine；xyz-server 30 单测 + 4 noobai 集成 + 6 mobile + 16 imagemgr + 6 media + 1 proxy_routes + 14 路由 + 6 skeleton；xyz-comfy 11；xyz-platform 8；xyz-ui 5）；Go vs Rust NoobAI 对拍 177/177 一致；release exe 89.5 MB + smoke E2E 10/10；内存：Rust 宿主启动 29.5 MB WS / 5.9 MB Private → 加载索引后 72.0 / 46.4 MB（Go 87.7 / 111.9 MB）；无残留进程。
- **S1.8（2026-12-27）**：桌面壳：`xyz-platform::net::lan_addresses` + `--web` banner 打印 LAN 地址；WebView2 失败降级 `open_browser=false`；移植 `winstate_test`/`TestAttachAndDetachDetection` + `lan_addresses` 测试（xyz-platform 11 单测）；桌面实机窗口标题 `ComfyUI XYZ Web`、宿主 45.6 MB WS / 9.2 MB Private；无残留进程。
- **S1.9（2026-12-27）**：构建打包：`crates/xyz-app/appicon.ico` + `build.rs`（`tauri-winres` 0.3.7）嵌入图标（7/7 帧校验）；`run-exe.bat`；`scripts/build-exe.ps1` 文案；release exe 89.6 MB + smoke E2E 10/10；无残留进程。
- **S1.10（2026-12-27）**：Go 测试移植：`docs/TEST_MIGRATION.md`（125 条逐条映射）；补齐 `dwm_round_trip_probe`（ignored）/`special_color_constants`、`ui_state_validation_cases`、`ui_state_corrupt_file_falls_back_to_empty`、`gen_options_and_degraded`；`cargo fmt/clippy/test` 全绿。
- **S1.11（2026-12-27）**：E2E 对拍：`scripts/run-e2e-rust.ps1`；6 spec / 54 条对 Rust release exe 全绿（smoke 10 + image-manager 10 + theme 10 + dataset 8 + wardrobe 11 + wheel 5）；无残留进程。
- **S1.12（2026-12-27）**：Phase 1 内存验收：`window::trim_working_set`（启动 4 s 后修剪工作集）；桌面空载宿主 16.9 MB WS / 9.3 MB Private（≤ 35 MB 目标）、进程树 599.9 / 338.4 MB（Go 734.1 / 506.4）；索引加载后宿主 61.4 / 49.8 MB、进程树 654.3 / 388.4 MB；`--web` 宿主 29.5 / 5.9 → 72.0 / 46.4 MB；`docs/BASELINE.md` 已更新；无残留进程。

### 0.5 关键路径

- 源项目：`F:\demo\comfyui-xyz-demo`（`desktop-source\{main.go,internal,server,src,scripts,e2e}`、`docs\`、`data\`、`ComfyUI-XYZ-Web.exe`、`run-exe.bat`）
- 目标工作区：`F:\demo\comfyui-xyz-demo-rs`（`Cargo.toml`、`crates\`、`docs\`、`scripts\`、`.scratch\`）
- 切片级执行手册：`F:\demo\comfyui-xyz-demo-rs\docs\PORTING_ROADMAP.md`（完成定义 §0、切片 §3–§6、夹具清单 §7、执行协议 §8）
- UI 迁移方案：`F:\demo\comfyui-xyz-demo-rs\docs\UI_MIGRATION_PLAN.md`（布局骨架 §2、设计系统 §3、组件映射 §4、16 页签拆解 §5、近似项 §6、UI 切片 §7、验证 §8）
- 架构决策：`F:\demo\comfyui-xyz-demo-rs\docs\ARCHITECTURE_DECISIONS.md`（ADR §2、依赖 §3、状态/事件 §4–§5、错误 §6、风险 §7、未决问题 §8）
- 路由契约：`F:\demo\comfyui-xyz-demo-rs\docs\ROUTE_CONTRACT.md`（通用约定 §1、主应用 §2、NoobAI §3、ComfyUI 客户端 §4、启动/端口 §5）
- 数据 schema：`F:\demo\comfyui-xyz-demo-rs\docs\DATA_SCHEMA.md`（目录 §1、ui-state §2、prompts/notes/launcher/wildcards/wallpapers/window/noobai §3–§9、兼容清单 §10）
- 全量文件映射：`F:\demo\comfyui-xyz-demo-rs\docs\FILE_MAP.md`（Go §1、TS 中间件 §2、lib §3、hooks §4、components §5、测试 §6、内置数据 §7）
- 参考先例：`F:\demo\comfy-manager-rs\docs\{RUST_REWRITE_PLAN.md,RUST_REWRITE_CONTEXT.md,PROJECT_SUMMARY.md,PORT_DIFF_AND_TODO.md,ORIGINAL_VS_RUST_AUDIT.md}`
- 内存测量脚本：`F:\demo\comfyui-xyz-demo-rs\scripts\measure-memory.ps1`、`measure-memory-web.ps1`

### 0.6 约束与注意事项

- **不写 C 盘**：所有文件（含临时文件、测量副本、截图、日志）写项目内；临时目录用 `.scratch/`（已 gitignore）或 `target/`。
- 不改源项目代码与 `data/`；源项目只允许改 `docs/` 下文档。
- 不 commit / push，除非用户明确要求。
- 真实 ComfyUI output / 用户数据只读；测量、演示、测试用项目内 `.scratch/` 副本。
- 渲染后端保持 glow；关闭 `system_font_fallback`；字体 mmap。
- 每切片完成：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`，并更新本文件 §6 切片进度日志。
- 源项目 `docs/待办与遗留事项.md` 是源项目待办的唯一事实来源；Rust 重构进度以本文件为准。

### 0.7 下一步（Phase 1，按 `PORTING_ROADMAP.md` §4 执行）

1. **Phase 2（S2.1 设计系统）**（下一步）：按 `PORTING_ROADMAP.md` §5 与 `UI_MIGRATION_PLAN.md` 推进 egui 原生 UI（S2.1 设计系统 → S2.2 外壳 → S2.3 ComfyUI 客户端/生成核心 → … → S2.24 收尾）；每切片：实现 → 门禁 → 截图对比 → 内存实测 → 更新记录。
2. **Phase 3（S3.1–S3.3）**：全量回归 / 文档发布 / 回滚演练。
   - 注意：`.cargo/config.toml` 已配 rsproxy 镜像；新增依赖先确认缓存或联网 `cargo fetch`。
   - 注意：`xyz-ui::icons` 用单张 1024×1024 图集（每张独立 GL 纹理约 0.8 MB 私有内存，已实测）；后续纹理沿用图集/LRU 策略。
   - 注意：S1.5 已把反代迁入 `xyz-comfy::proxy`；S1.7 已把 NoobAI 服务接入 `AppState.noobai`（`AppConfig.noobai_service` 默认 true 于 `xyz-app`，测试默认 false）。

> 之后按 `PORTING_ROADMAP.md` 顺序推进：Phase 2（S2.1–S2.24，egui 原生 UI 逐面板）→ Phase 3（S3.1–S3.3，全量回归与发布）。

---

## 1. 一句话现状

用户要把 ComfyUI XYZ Demo（Go + WebView2 + React 19，空载 734 MB WS / 506 MB Private）用 Rust 重写为低内存原生桌面应用（egui + glow），要求 UI 布局不变、功能不变、数据格式不变；Phase 0 完成，Phase 1 的 S1.0（walking skeleton）、S1.1（storage/static 对齐，静态 22/22、ui-state 13/13）、S1.2（本地数据路由，路由对拍 60/60）、S1.3（图片管理器 + 外置服务 + 回收站，对拍 47/47、`image-manager.spec.ts` 10/10）、S1.4（示例图下载队列 + LoRA 元数据 + SSRF，对拍 49/49、`reqwest` 启用 `native-tls`）、S1.5（反代迁入 `xyz-comfy` + `/proxy/aliyun/*`，对拍 17/17）、S1.6（手机联动 `/api/mobile/*` + `/api/mobile/gen/*`，对拍 31/31）、S1.7（NoobAI 服务 `xyz-core::noobai` + `xyz-server::noobai` 9135–9145，对拍 177/177，懒加载索引后宿主 72.0 MB WS / 46.4 MB Private vs Go 87.7 / 111.9）、S1.8（桌面壳：`--web` LAN banner、WebView2 降级语义、winchrome/winstate 测试）、S1.9（`appicon.ico` 经 `tauri-winres` 嵌入、`run-exe.bat`、release exe 89.6 MB）、S1.10（Go 测试 125 条逐条映射 `docs/TEST_MIGRATION.md`）、S1.11（54 条 Playwright E2E 对 Rust exe 全绿）、S1.12（Phase 1 内存验收：桌面空载宿主 16.9 MB WS / 9.3 MB Private，进程树 599.9 / 338.4 MB vs Go 734.1 / 506.4）已完成——**Phase 1 可交付**，下一步 Phase 2（S2.1 设计系统）。

---

## 2. 源项目画像（2026-12-26 统计）

| 项 | 值 |
|---|---|
| 版本 / 基线 | v0.9.1，commit `e12d358`，master，工作区干净 |
| 桌面壳 | Go 1.26 单文件 exe，97,284,096 B（92.8 MiB），`go:embed` dist 64 MB + NoobAI 资源 31 MB；WebView2 窗口；`-H windowsgui` |
| Go 后端 | 13,317 行非测试（`main.go` 477 + `api` 2,423 + `launcher` 373 + `media` 1,578 + `mobile` 1,376 + `noobai` 6,470 + `proxy` 156 + `storage` 247 + `winchrome` 217）+ 4,012 行测试（125 个 `Test*`） |
| TS 中间件 | `server/*.ts` 4,056 行非测试（dev SSOT，Go 侧逐条对齐） |
| 前端 | 56,269 行非测试 TS/TSX（`lib` 22,255 / `components` 26,394 / `hooks` 4,293 / 其它 3,044）+ 12,456 行 `styles.css`（84 个去重 CSS 变量、14 个 `@keyframes`、23 处 `backdrop-filter`） |
| 测试 | vitest 1,189 条 / 86 文件（文档口径）；Playwright E2E 54 条（7 spec）；Go 测试 125 条 |
| 页签 | 16 个：default / multi / highres / anima / sheet / dataset / anima-library / wardrobe / workbench / noobai / wd14 / text / xyz / slots / loras / notes |
| 端口 | 桌面 9123（+20 顺延，0.0.0.0）；`--web` 9999；外置图片管理 9124–9133（127.0.0.1）；NoobAI 9135–9145（127.0.0.1）；ComfyUI 8188（`COMFYUI_URL` 可覆盖） |
| 运行数据 | `data/`：`ui-state.json` 28 KB、`prompts_state.json` 1.79 MB、`notes.json`、`launcher-tools.json`、`wildcards/`、`wildcards_state.json`、`theme/wallpapers/`、`icons/`、`backups/`、`window-state.json`；NoobAI `noobai-{state,settings,generation}.json` |
| 构建 | `desktop-source/scripts/build-exe.ps1`：`vite build` → `go build -trimpath -ldflags "-s -w -H windowsgui"` → 根目录 `ComfyUI-XYZ-Web.exe`；启动 `run-exe.bat` |

---

## 3. 决策记录

| # | 决策 | 理由 | 日期 |
|---|---|---|---|
| 1 | 采用 B 方案（纯 Rust 原生 UI + Rust 后端） | WebView2 占 84% WS；只换后端收益太小 | 2026-12-26 |
| 2 | 分阶段：Phase 1 Rust 后端 + WebView2 壳 → Phase 2 egui 原生 UI | Phase 1 可独立交付、风险低、是 Phase 2 的后端 | 2026-12-26 |
| 3 | egui + eframe + glow/OpenGL | 同机 `comfy-manager-rs` 已验证；wgpu 初始化 400–600 MB 已否决；Slint 备选；iced/Dioxus/gpui/Qt 否决 | 2026-12-26 |
| 4 | 数据格式不变，复用 `data/` | Go 旧版可继续读写同一份数据，回滚只需切回旧 exe | 2026-12-26 |
| 5 | 外置图片管理页与手机页保留为 Rust 服务端发的网页 | 系统浏览器 / 手机浏览器访问，不占桌面内存，省掉两套 UI 移植 | 2026-12-26 |
| 6 | 所有产物写项目内，禁止写 C 盘 / 用户目录 | 用户 2026-12-26 明确要求 | 2026-12-26 |
| 7 | 源项目只改 `docs/` 文档，不改代码与 `data/` | 保留回滚基线，避免污染源项目 | 2026-12-26 |

---

## 4. 内存基线（复现方式）

```powershell
# 桌面窗口模式（Go 宿主 + WebView2 进程树）
powershell -NoProfile -ExecutionPolicy Bypass -File F:\demo\comfyui-xyz-demo-rs\scripts\measure-memory.ps1
# 仅 Go 宿主（--web + DSH_E2E=1）
powershell -NoProfile -ExecutionPolicy Bypass -File F:\demo\comfyui-xyz-demo-rs\scripts\measure-memory-web.ps1
```

- 脚本把源项目 `ComfyUI-XYZ-Web.exe` 复制到项目内 `.scratch\mem-baseline\` 运行，测完结束进程树；不写源项目 `data/`，不写 C 盘。
- 2026-12-26 结果：桌面 734.1 MB WS / 506.4 MB Private（Go 宿主 116.1 / 120.8；WebView2 6 进程 618.0 / 385.6）；`--web` 宿主 83.2 / 107.4（复测 88.3 / 112.3，运行波动）。
- 逐页内存（16 页签 + 弹窗）待 Phase 0 S0.2 补测，结果写入 `docs/BASELINE.md`。

---

## 5. 架构与 crate 映射（摘要，完整见方案 §5–§6）

```text
comfyui-xyz-demo-rs/
├─ crates/xyz-core/       领域逻辑：workflow / prompt / wardrobe / anima / dataset / noobai / xyz / wheel / sheet / canvas / theme / store / imagemgr / mobile / exampleimages / lora
├─ crates/xyz-comfy/      ComfyUI REST + WebSocket + /comfy 与 /proxy/aliyun 反代 + LoRA Manager API
├─ crates/xyz-media/      解码 / 缩略图 / 纹理 LRU（128 MB 预算）/ 壁纸模糊 / 图标
├─ crates/xyz-platform/   WebView2 壳（Phase 1）/ winit 窗口（Phase 2）/ DWM / 单实例 / DPI / 回收站 / ShellExecute / 图标提取 / 防火墙 / 进程内存
├─ crates/xyz-server/     axum：静态内嵌 + ETag/immutable/Range + 原子写/备份/写队列 + 全部路由 + 独立服务（9124–9133 / 9135–9145）
├─ crates/xyz-ui/         egui 设计系统：tokens / fonts / icons / widgets / glass
└─ crates/xyz-app/        eframe 入口 + AppState + Command/AppEvent + workers + shell + 16 页签 + 弹窗
```

- 数据流：UI 线程只读 `AppState` 渲染；用户操作 → `Command` → worker/core；worker → `AppEvent` → 更新状态 → `request_repaint`。UI 线程禁止磁盘扫描、图片解码、大 JSON 解析、同步网络。
- 内存规则：纹理 LRU 128 MB；提示词库 17k 条紧凑结构 4–8 MB；NoobAI 索引懒加载/紧凑；图片内嵌按需切片读取；字体 mmap；关闭 `system_font_fallback`。

---

## 6. 切片进度日志（只追加）

| 切片 | 日期 | 内容 | 验证 | 状态 |
|---|---|---|---|---|
| S0.0 | 2026-12-26 | 方案 + 交接文档 + **切片级路线图 `PORTING_ROADMAP.md`** + README + AGENTS.md + Cargo workspace 骨架（7 crate）+ 内存测量脚本 + 源项目 docs 指针 | `cargo check` / `test` / `clippy` / `fmt` 通过；源项目 `git status` 干净；C 盘临时文件已清理 | ✅ 完成 |
| S0.0b | 2026-12-26 | **深度规划**：`UI_MIGRATION_PLAN.md`、`ARCHITECTURE_DECISIONS.md`（15 ADR）、`ROUTE_CONTRACT.md`、`DATA_SCHEMA.md`、`FILE_MAP.md`；路线图补 S1.0 walking skeleton、依赖/并行、预估、DoR/DoD、前三个会话开工顺序 | 文档交叉链接一致；源项目 `git status` 干净；无 C 盘写入 | ✅ 完成 |
| S0.1 | 2026-12-27 | CI（`.github/workflows/rust-ci.yml`）+ `rust-toolchain.toml` + `docs/DEPENDENCIES.md` | `cargo fmt --check` / `clippy -D warnings` / `test` / `build` 全过 | ✅ 完成 |
| S0.2 | 2026-12-27 | 基线：`scripts/capture-baseline.{ps1,mjs}` + `scripts/measure-tree.ps1`；16 页签 + 主题面板截图、逐页内存 `docs/baseline/memory.json`、`docs/BASELINE.md`（空载 734.1/506.4 MB；页签 632.9–1044.9 MB WS） | 17 张截图齐全；无残留进程；不写 C 盘/不污染源 data | ✅ 完成 |
| S0.3 | 2026-12-27 | 契约抽取：`scripts/extract-contracts.mjs` + `verify-contracts.mjs` → `assets/{tokens,icons,routes}.json`（75/44 CSS 变量、4 预置、125 图标、41+7+27 路由）+ `docs/CONTRACT_EXTRACTION.md` | 全量校验 PASS + 20 条抽查；修正文档口径（84 去重变量 / 23 backdrop-filter / `.dark`） | ✅ 完成 |
| S0.4 | 2026-12-27 | 夹具移植：`scripts/copy-fixtures.mjs` → `crates/xyz-core/tests/fixtures/`（11 文件 2.1 MB）+ `fixtures_load.rs` + `docs/FIXTURE_INVENTORY.md` | `cargo test -p xyz-core`：4 通过 + 1 ignored（201 对拍占位） | ✅ 完成 |
| S0.5 | 2026-12-27 | 视觉 Gate：`xyz-ui`（tokens_data/icons_data 生成、fonts mmap、图标图集、widgets）+ `xyz-app` 外壳原型（egui 0.38.1 + glow）；`docs/visual-gate/*.png`、`docs/VISUAL_GATE.md`、`docs/PORT_DIFF_AND_TODO.md` | 对比基线 mean 13.03 / 8.5%（PASS）；空载 125.0 MB WS / 69.7 MB Private（≤80）；发现每纹理 ~0.8 MB 驱动开销 → 改单图集 | ✅ 完成 |
| S0.6 | 2026-12-27 | 验收脚本：`scripts/compare-screenshots.py`、`scripts/measure-rust.ps1`、`scripts/parity.mjs`、`scripts/parity-selfcheck.ps1` | 截图对比 PASS；Go vs Go parity 17/17 通过 | ✅ 完成 |
| S1.0 | 2026-12-27 | walking skeleton：`xyz-server`（storage/uistate/static_files/wildcards/proxy 含 `/comfy/ws` WS 透传/app，内嵌 `assets/dist`）+ `xyz-platform`（dpi/single_instance/window/dwm/firewall/shell/webview，`wry` 0.57 + `tao` 0.37，ADR-03 定稿）+ `xyz-app` 启动流程 + `scripts/build-exe.ps1`（cargo 版） | fmt/clippy/test 全绿（3+6 server、2 platform、4+1 core、5 ui）；`--web` 与桌面模式实机验证（16 nav、WS 已连接、ui-state/window-state 落盘）；smoke E2E 10/10 对 release exe；release 桌面空载宿主 38.2 MB WS / 5.2 MB Private（合计 567.9 / 311.9 MB） | ✅ 完成 |
| S1.1 | 2026-12-27 | `xyz-server::{storage,static_files}` 对齐 Go：流式 2 MB 上限排干 + 413 文案、`StatusError`/`send_error_for`、`parse_json_object`/`read_json_file`、备份防抖语义；静态 `/index.html` 与目录 301、Go 风格目录列表、If-None-Match 弱比较/列表/`*`、HEAD Content-Length、单/多段 Range（multipart/byteranges）、416、错误响应去缓存头、`.js` 内容类型对齐 | fmt/clippy/test 全绿（xyz-server 9 单测 + 6 集成）；Go vs Rust 静态 22/22、ui-state 13/13 对拍一致；`ui-state.json` 格式与 Go 一致；release exe smoke E2E 10/10 | ✅ 完成 |
| S1.2 | 2026-12-27 | 本地数据路由：`notes`/`prompts`/`wildcards` API/`fs_browse`/`theme`/`window`/`anima_image`/`launcher` + `query`；`xyz-core::window_appearance` + `xyz-platform::dwm::Applier` + `xyz-app::ChromeAdapter`；结构体字段顺序、Go errno 文案、404 头对齐 | fmt/clippy/test 全绿（xyz-server 15 单测 + 14 路由集成 + 6 skeleton）；Go vs Rust 路由对拍 60/60；桌面实机 `/xyz/window/appearance` desktop:true + 落盘；release exe smoke E2E 10/10 | ✅ 完成 |
| S1.3 | 2026-12-27 | 图片管理器 + 外置服务：`xyz-server::imagemgr`（`/xyz/images/{config,browse,file,delete,service}` + `ImageService` 9124–9133 + `standalone.html`）+ `gopath` + `xyz-platform::recycle`（`SHFileOperationW`）；`AppConfig::{recycle_bin,image_service}`、`serve()` ConnectInfo、`send_error_for` 对齐 Go `SendError` | fmt/clippy/test 全绿（xyz-server 20 单测 + 16 imagemgr 集成 + 14 路由 + 6 skeleton；xyz-platform 7）；Go vs Rust 图片管理器对拍 47/47；`image-manager.spec.ts` 10/10 + `smoke.spec.ts` 10/10；桌面实机外置页渲染真实输出目录（61 子目录、48 缩略图） | ✅ 完成 |
| S1.4 | 2026-12-27 | 媒体：`xyz-core::{exampleimages,lora}` + `gopath` 迁入 + `xyz-server::{file_serve,media}`；`/xyz/example*` 全部端点 + `/xyz/lora/extract-metadata`；`AppState.media`；`reqwest` 启用 `native-tls`（修复 HTTPS）；修正 S1.1 静态未知尾斜杠 404 | fmt/clippy/test 全绿（xyz-core 9 单测；xyz-server 25 单测 + 6 media 集成 + 16 imagemgr + 14 路由 + 6 skeleton）；Go vs Rust 媒体对拍 49/49；release exe 59 MB + `smoke.spec.ts` 10/10 + `image-manager.spec.ts` 10/10；HTTPS 实测通过 | ✅ 完成 |
| S1.5 | 2026-12-27 | 代理：`xyz-server::proxy` 迁入 `xyz-comfy::proxy` + `AliyunProxy`（`/proxy/aliyun/*` 去前缀/改 Host/不跟随 3xx）；`AppConfig.aliyun_url`、`AppState.aliyun`、`/proxy/aliyun` 与 `/comfy` 307 尾斜杠重定向（对齐 Go `http.Redirect`）；`delete_queue` JSON 归一化对齐 Go | fmt/clippy/test 全绿（xyz-comfy 11 集成；xyz-server 新增 proxy_routes 1）；Go vs Rust 反代对拍 17/17；release exe 重建 + smoke E2E 10/10 | ✅ 完成 |
| S1.6 | 2026-12-27 | 手机联动：`xyz-core::mobile`（multipart/history 提取/LAN IP/WD14 与文生图工作流/参数清洗/ISO 时间）+ `xyz-platform::net::lan_ip`（`GetAdaptersAddresses`）+ `xyz-server::mobile`（`SyncManager` SSE/tasks/图片、`GenManager` 提交/轮询/成图代理）；`AppConfig.lan_ip`、`AppState.{mobile_sync,mobile_gen}`、`/api/mobile*` 路由 | fmt/clippy/test 全绿（xyz-core 15 单测；xyz-server 27 单测 + 6 mobile 集成 + 16 imagemgr + 6 media + 1 proxy_routes + 14 路由 + 6 skeleton；xyz-platform 8）；Go vs Rust 手机联动对拍 31/31；release exe 重建 + smoke E2E 10/10 | ✅ 完成 |
| S1.7 | 2026-12-27 | NoobAI 服务：`assets/noobai/`（31 MB）+ `build.rs` 打包；`xyz-core::noobai`（assets/rng/pinyin/dataset/state/engine/regexes/util/lora/lora_words/progress/workflow + `gojson`）；`xyz-comfy::client::ComfyClient`；`xyz-server::noobai`（`NoobaiServer` + `NoobaiService` 9135–9145 + `/xyz/noobai/service`）；`AppConfig.{noobai_service,open_url}`、`AppState.noobai`；响应结构体保序、`artist_search` nil 切片、`null` patch、`LoraRef` 默认值、路径清理 307 | fmt/clippy/test 全绿（xyz-core 36 单测 + 9 dataset + 29 engine；xyz-server 30 单测 + 4 noobai 集成 + 6 mobile + 16 imagemgr + 6 media + 1 proxy_routes + 14 路由 + 6 skeleton；xyz-comfy 11；xyz-platform 8；xyz-ui 5）；Go vs Rust NoobAI 对拍 177/177；release exe 89.5 MB + smoke E2E 10/10；内存：Rust 宿主 29.5/5.9 MB → 加载索引后 72.0/46.4 MB（Go 87.7/111.9 MB） | ✅ 完成 |
| S1.8 | 2026-12-27 | 桌面壳：`xyz-platform::net::lan_addresses` + `--web` banner 打印 LAN 地址；WebView2 失败降级 `open_browser=false`；移植 `winstate_test`/`TestAttachAndDetachDetection` + `lan_addresses` 测试 | fmt/clippy/test 全绿（xyz-platform 11 单测）；桌面实机窗口标题 `ComfyUI XYZ Web`、宿主 45.6 MB WS / 9.2 MB Private；无残留进程 | ✅ 完成 |
| S1.9 | 2026-12-27 | 构建打包：`crates/xyz-app/appicon.ico` + `build.rs`（`tauri-winres` 0.3.7）嵌入图标；`run-exe.bat`；`scripts/build-exe.ps1` 文案 | release exe 89.6 MB；图标 7/7 帧字节校验通过；smoke E2E 10/10；无残留进程 | ✅ 完成 |
| S1.10 | 2026-12-27 | Go 测试移植：`docs/TEST_MIGRATION.md`（21 文件 / 125 条逐条映射）；补齐 `dwm_round_trip_probe`（ignored）/`special_color_constants`、`ui_state_validation_cases`、`ui_state_corrupt_file_falls_back_to_empty`、`gen_options_and_degraded` | fmt/clippy/test 全绿；DWM 探针本机实测通过（caps 四项全 true、immersive dark 读回 1） | ✅ 完成 |
| S1.11 | 2026-12-27 | E2E 对拍：`scripts/run-e2e-rust.ps1`（release exe + Playwright 6 spec） | 54/54 全绿（smoke 10 + image-manager 10 + theme 10 + dataset 8 + wardrobe 11 + wheel 5）；无残留进程 | ✅ 完成 |
| S1.12 | 2026-12-27 | Phase 1 内存验收：`window::trim_working_set`（启动 4 s 后修剪工作集）+ `docs/BASELINE.md` Rust Phase 1 行 | 桌面空载宿主 16.9 MB WS / 9.3 MB Private（≤ 35 MB 目标）；进程树 599.9 / 338.4 MB（Go 734.1 / 506.4）；索引加载后宿主 61.4 / 49.8 MB；`--web` 宿主 29.5 / 5.9 → 72.0 / 46.4 MB | ✅ 完成 |
| S2.1 | 2026-12-27 | 设计系统：`xyz-ui::theme`（主题库/预置/自定义调色板/壁纸配置/`derive_palette_vars` 四层派生/`normalize_theme_library` 迁移，格式与前端 `comfyui_xyz_theme_library` 一致）+ `xyz-ui::glass`（壁纸 cover/contain/auto + 压暗 + 单次预模糊 + 四层玻璃 Frame）+ `xyz-ui::widgets`（button/input/select/controls/modal/toast/virtual_grid）+ `xyz-media`（`TextureCache` 128 MB LRU、png/jpeg/webp/gif 解码）+ 图标补 Sun/Moon/XCircle 等 8 个（133 图标） | fmt/clippy/test 全绿（xyz-ui 22 单测、xyz-media 5）；release 原生 UI 空载 **15.9 MB WS / 70.8 MB Private**（≤ 80 MB 目标）；`/api/health` 触发 NoobAI 索引后 63.4 / 110.1 MB | ✅ 完成 |
| S2.2 | 2026-12-27 | 外壳：`xyz-app::{tabs,api,state,app,screens}` — 侧栏三组/折叠/数字键 1–9、顶栏（连接状态/显存/动作组/中断）、RunProgressStrip、工作区 + 输出面板（330px，≤1280 堆叠，全宽页隐藏输出）、连接遮罩、主题面板（明暗 + 主题库切换）、toast、ui-state 读写（`/api/ui-state` 800ms 防抖）、壁纸加载与 DWM 标题栏跟随、`--shots` 截图模式；桌面模式默认走 egui（`DSH_UI=webview` 回退 Phase 1 WebView2 壳） | 截图 `.scratch/s2-shots/out/{shell-light,shell-dark}.png`（1052×630 堆叠 + 1600×1000 三栏）对照基线布局一致；ui-state 落盘格式与前端一致（dim 0.35 等）；release exe 98.5 MB；`--web` 54/54 E2E 全绿；无残留进程 | ✅ 完成 |
| S2.3 | 2026-12-27 | 生成核心：`xyz-core::workflow`（`BaseGenerationParams`/`LoraSelection`/`Img2ImgParams`/`DrawTextParams` 与前端 `comfyui_default_params` 同 JSON；`resolve_seed`/`mulberry32`/`hash_seed`/`resolve_dynamic_prompt`（`{a|b}` + `__通配符__`）/`format_lora_name`/`build_lora_syntax`/`output_prefix`（`%date:…%`）/`build_default_prompt`（含图生图 latent、局部重绘、DrawText、手写层、自动水印、SaveImage））+ `xyz-app::generation`（`fetch_options_blocking` 读 object_info、`spawn_generation` 提交 `/comfy/api/prompt` + WS 进度/预览帧 + history 轮询 + `parse_history` 图片/文本归并） | fmt/clippy/test 全绿（xyz-core 48 单测含 12 条 workflow；xyz-app 11 含 mock ComfyUI 的 worker 集成测试：提交→进度→完成→图片/文本） | ✅ 完成 |
| S2.4 | 2026-12-27 | 默认生图页签：`xyz-app::screens::default`（标题 + 预设条：下拉/应用/保存/改名/删除/导出剪贴板/导入剪贴板，`comfyui_presets` 同格式；文生图/图生图分段 + 参考图上传 multipart；3 列表单：大模型/宽高预设/宽/高/翻转/批量/Seed/随机/Steps/CFG/采样器/调度器/降噪/输出路径预设/输出前缀；正/反向提示词；LoRA 列表（启用/名称/强度/CLIP/移除/添加）；开始生成 + Ctrl+Enter；输出面板结果画廊 + 预览 + 灯箱；`comfyui_default_params` 持久化） | 截图对照基线 `default.png` 布局一致（`.scratch/s2-shots/out/shell-light.png`）；fmt/clippy/test 全绿 | ✅ 完成 |
| S2.13 | 2026-12-27 | 记事本页签：`xyz-app::screens::notes`（左侧 260px 列表：新建/搜索标题正文标签/标签筛选 pills/选中高亮/删除确认；右侧编辑器：标题、标签 chips + 添加、正文多行文本、附件图最多 6 张（`rfd` 选图 → `xyz-media::compress_data_url` 最长边 400px JPEG q72 data URL，缩略图/移除/预览弹窗）、宽屏切换隐藏输出面板；`/api/notes` GET 进入页签刷新、2s 防抖 POST `{notes, baseRevision}`、409 更新 revision + 限流 toast 并重试、离开页签立即落盘；`AppEvent::{NotesLoaded,NotesSaved,NoteImage}`、`AppState::{open_notes,save_notes,tick_notes,leave_notes,add_note_image}`）+ `xyz-media::data_url`（压缩/解码 + 3 单测）+ `LocalApi::post_json_status` | 截图 `.scratch/notes-shots/out/{shell-light,shell-dark}.png`（1600×1000 三栏，列表/标签/编辑器/附件区对照前端布局）；fmt/clippy/test 全绿（xyz-app 19 含 7 notes 单测 + mock `/api/notes` 409→200 冲突重试集成测试；xyz-media 8）；无残留进程 | ✅ 完成 |
| S2.14 | 2026-12-27 | 幸运大转盘页签：`xyz-core::wheel`（扇区模型/默认 10 扇区/候选判据/词池去重/无放回抽词/候选筛选/结果合并/角度与落点换算/标签截断与径向布局/`append_prompt_dedup`，9 单测）+ `xyz-app::screens::wheel`（词库懒加载：内置 1.7 万条 + `/api/prompts` 我的词条；自绘盘面：扇区/径向标签/指针/圆心 hub；转动 3.2s / 转满整套 1.8s 连转/停止连转/清空结果；结果行锁定/移除；应用（默认生图正向提示词去重追加）/复制/历史 20 条回填；扇区编辑：名称/分类/手填词/候选数/启用/R18/删除/新增/恢复默认两步确认；空格/回车快捷转动；`comfyui_xyz_wheel` 持久化）+ `LocalApi::get_text` | 截图 `.scratch/wheel-shots/out/{shell-light,shell-dark}.png`（1600×1000，盘面/结果/历史/编辑区对照前端布局）；fmt/clippy/test 全绿（xyz-core 57 单测含 9 wheel；xyz-app 22 含 3 wheel 单测与 mock 词库合并测试）；无残留进程 | ✅ 完成 |
| S2.20 | 2026-12-27 | 主题面板完整版：`xyz-app::theme_panel`（左侧主题库：色卡/名称/明暗·内置·预置·壁纸标记/选中/复制/重命名/删除确认/只读锁；右侧三页签：配色（基础 6 组 + 高级 3 组令牌，取色器 + hex 输入 + 单项还原 + 全部还原 + 已覆盖计数）、壁纸（不使用/本地上传 multipart `/xyz/theme/wallpaper` ≤20MB/图片 URL + 校验、预览缩略图/移除、填充方式、压暗 0–1、面板不透明度 0.3–1、毛玻璃）、基础（明暗基底、标题栏跟随、取色策略 wallpaper/theme/custom + 自定义色）；实时生效 + 放弃本次修改回滚快照；`xyz-ui::theme::{is_theme_editable,next_theme_name,new_theme_id}`；`AppEvent::WallpaperUploaded`、`AppState::theme_panel_*`；`XYZ_SHOTS_MODAL=theme` 截图钩子） | 截图 `.scratch/theme-shots/out/{shell-light,shell-dark}.png`（1600×1000，主题库/配色页签/底部栏对照前端布局）；fmt/clippy/test 全绿（xyz-ui 25 含 3 panel 单测；xyz-app 26 含 4 theme_panel 单测）；无残留进程 | ✅ 完成 |
| S2.22 | 2026-12-27 | 启动器 + 通知设置 + 欢迎弹窗 + 错误边界：`xyz-app::modals`（外部工具启动器：GET/POST/PUT/DELETE `/xyz/launcher`、`/run`、`/icon` 提取、13 个内置图标选择、data URL 图标纹理预览、双击启动、删除确认；通知弹窗：`comfyui_notifier` 三项设置持久化 + 欢迎入口 + 通知记录 50 条；欢迎弹窗：9 核心插件 + 1 专属节点 + 14 模型下载链接点击开系统浏览器，首次启动自动弹出并写 `comfyui_xyz_welcome_seen`；`XyzApp::ui` 用 `catch_unwind` 包裹渲染，出错显示兜底卡片可重试/重载）+ `xyz-platform::shell::beep`（`MessageBeep`，生成完成按提示音开关播放）+ `AppEvent::{Launcher*,WallpaperUploaded}`、`AppState.notification_log` | 截图 `.scratch/modals-shots/out-{launcher,welcome}/{shell-light,shell-dark}.png`（1600×1000，工具列表/欢迎列表对照前端布局）；fmt/clippy/test 全绿（xyz-app 31 含 5 modals 单测）；无残留进程 | ✅ 完成 |
| S2.23 | 2026-12-27 | 外置图片管理页 + 手机页验证（Rust 服务端继续发这两套网页，不占桌面内存）：`--web` 模式（`PORT=19999`）实测主页面 200（`<title>ComfyUI XYZ 控制台</title>`）、`main-*.js` 含 `mobile-tag` 路由、`/api/mobile/tasks` 200、LAN banner 打印 `#/mobile-tag` 地址；外置图片管理服务绑定 9124（9124–9133 首个可用端口，与 Go 语义一致）返回 200（`<title>图片管理 · ComfyUI XYZ</title>`）、`standalone-*.js` 200、`/xyz/images/service` 返回 `{"success":true,"url":"http://127.0.0.1:9124/"}`；测试后无残留进程 | 实测通过（无需改代码） | ✅ 完成 |
| S2.6 | 2026-12-27 | 高清修复页签：`xyz-core::workflow`（`DetailerParams`/`HighresParams` 与前端同 JSON；`append_detailer_chain`（SEGS 全图/脸/眼/NSFW/手 五阶段、SAM 惰性加载、预览节点、DifferentialDiffusion）；`build_highres_prompt`（基础采样 → LatentUpscaleBy → 高修 KSampler → VAEDecode → 修复链 → Image Comparer → DrawText/手写/水印按放大尺寸 → SaveImage，图生图替换 latent，高修 seed 同步/随机），8 单测）+ `xyz-app::screens::highres`（标题 + 预设条（应用/保存/删除，`comfyui_presets` target=highres）；6 个开关 pills；图生图行；基础表单（大模型/宽高/批量/Seed/Steps/CFG/采样器/调度器/降噪/前缀/正反向提示词/LoRA 列表）；高修参数（同步 seed/高修 seed/放大方法/倍率/步数/CFG/重绘）；5 个修复参数面板（检测器/guide/max/steps/cfg/denoise/阈值/扩张/羽化/裁剪系数/采样器/调度器/独立提示词）；开始修复 + Ctrl+Enter；`comfyui_highres_params` 持久化）+ `Options.detectors`（`UltralyticsDetectorProvider`） | 截图 `.scratch/highres-shots/out/{shell-light,shell-dark}.png`（1600×1000，开关/表单/高修参数/修复面板对照前端布局）；fmt/clippy/test 全绿（xyz-core 65 含 8 highres；xyz-app 33 含 2 highres 单测）；无残留进程 | ✅ 完成 |
| S2.18 | 2026-12-27 | NoobAI 抽取页签：`xyz-app::screens::noobai`（进入页签 GET `/xyz/noobai/service` 解析 `{success,url}`，失败回落 `http://127.0.0.1:9135/`；状态卡：运行中/未就绪指示 + 服务地址 + 错误信息；「打开 NoobAI 抽取」用系统浏览器打开 `?theme=dark|light`、「复制地址」、「重新检测」；功能说明：独立生图/连抽/进度/输出目录由 NoobAI 服务 9135–9145 提供，原生界面不内嵌 WebView）+ `AppEvent::NoobaiService`、`AppState::{open_noobai,tick_noobai}` | 截图 `.scratch/noobai-shots/out/{shell-light,shell-dark}.png`（1600×1000，状态卡/按钮/说明对照前端入口）；fmt/clippy/test 全绿（xyz-app 35 含 2 noobai 单测）；无残留进程 | ✅ 完成 |
| S2.9 | 2026-12-27 | 文字特效页签：`xyz-app::screens::text`（标题「文字特效 & 水印」；启用开关 + 同步尺寸 pills（默认/高清/手动宽高）；手写图层卡（启用/打开手写板/缩略图/清除/尺寸不一致提示）；自绘预览画布（棋盘格 + 背景色 + 文字按对齐/旋转/阴影绘制 + 点击/拖拽紫色准星改 offsetX/offsetY + 偏移读数）；表单（文字内容/字体（`DrawTextAdvanced.font`，`Options.fonts` 新增）/字号/文字颜色/自动换行宽/行间距/字间距/排列方向/水平对齐/垂直对齐/文字方向/文字旋转/文字装饰 60 项）；特效卡（描边粗细/颜色、阴影距离/模糊/颜色、发光模糊/颜色、背景颜色）；渐变卡（模式 5 项/角度/追加颜色/色板增删）；底部 4 按钮（默认生图→`start_default_generation`、多人/Anima 提示未迁移、高清→`start_highres_generation`）；手写板弹窗（画笔/橡皮/粗细/不透明度/颜色/撤销/清空、指针绘制、保存时按画布尺寸渲染彩图+mask 两张 PNG 上传 `/comfy/api/upload/image` overwrite=true 固定名 `xyz_handwriting.png`/`xyz_handwriting_mask.png`，写 `handwriting{enabled,imageName,maskName,drawnWidth,drawnHeight}`）；与默认生图共用 `comfyui_default_params`）+ `xyz-core::workflow::HandwritingParams` 增 `drawnWidth/drawnHeight`（可选）+ `Options.fonts`（`DrawTextAdvanced`）+ `AppEvent::HandwritingUploaded`、`AppState::upload_handwriting` + 截图钩子 `XYZ_SHOTS_MODAL=handwriting`、`XYZ_SHOTS_SCROLL` | 截图 `.scratch/text-shots/out*/`（1600×1000 深/浅色：启用态、滚动到表单/特效/渐变/按钮、关闭态占位、手写板弹窗）；fmt/clippy/test 全绿（xyz-app 43 含 8 text 单测：选项表/同步尺寸/颜色往返/手写渲染/橡皮/空画布/上传名/mock 上传双 PNG）；无残留进程 | ✅ 完成 |
| S2.5 | 2026-12-27 | 多人工作流页签：`xyz-core::multi`（`MultiGenerationParams`/`MultiCharacter`/`MultiCharacterMask` 与前端同 JSON（`blend_mode`/`syntax_type`/`use_mask_syntax`/`use_fill` 保持 snake_case）；`default_multi_params` 复刻 `multiTemplate.ts` 8 个模板角色；`create/add/duplicate/remove/normalize` 角色；`clamp/move/resize_mask_rect`、`get_intersection`、`find_overlap_regions`、`auto_balance_weights`、`round_canvas_mask`）+ `xyz-core::workflow::build_multi_prompt`（MultiCharacterEditorNode `mce_config` → PCLazyLoraLoader → PCLazyTextEncode → ResolutionMasterSimplify → KSampler → VAEDecode → DrawText/手写/水印按 `22` 尺寸链接 → SaveImage；图生图按 `22` 链接缩放；`img2img_latent_sized`/`insert_layer_node` 支持 Value 尺寸）+ `xyz-app::screens::multi`（标题 + 预设条（target=multi）；图生图行；3 列基础表单（大模型/宽高/批量/Seed/Steps/CFG/降噪/采样器/调度器/前缀/反向提示词/LoRA 列表）；多人设置卡（全局 prompt/语法模式/融合算法/画布宽高/use_fill）；角色画布（自绘 mask 区域/名称/四角手柄/重叠虚线区/重叠计数/拖拽移动与四角缩放）；角色控制（角色标签/启用/名称/颜色/prompt/权重/feather/融合模式/x/y/w/h/平衡权重/复制角色/删除）；底部 运行多人工作流/新增角色/添加 LoRA；`comfyui_multi_params` 持久化）+ `AppState::{persist_multi_params,start_multi_generation}` | 截图 `.scratch/multi-shots/out*/`（1600×1000 深/浅色：表单/多人设置/角色画布+重叠区/角色控制卡/底部按钮）；fmt/clippy/test 全绿（xyz-core 76 含 6 multi + 5 multi_tests；xyz-app 47 含 4 multi 单测）；无残留进程 | ✅ 完成 |
| S2.7 | 2026-12-27 | Anima 生图页签：`xyz-core::anima`（`AnimaGenerationParams`/`AnimaModelStack`/`AnimaStageToggles`/`AnimaHiresParams`/`AnimaRefineParams` 与前端同 JSON；`default` 复刻 `makeAnimaParams`（1024×1536/8 步/CFG 1/er_sde/simple/Anima 前缀/模型栈空/12 阶段全开除 wildcardNode/5 个 detailer 按 `makeAnimaDetailerParams` 逐项对齐）；`anima_stage_preset`/`match_anima_preset`/`anima_stage_cost`/`anima_upscale_nominal`/`anima_preview`）+ `xyz-core::workflow::build_anima_prompt`（UNETLoader/CLIPLoader/VAELoader → Lora Loader → CFGZeroStar → 可选 ImpactWildcardProcessor → CLIPTextEncode → ImageResizeKJv2/ImageScale 图生图或 EmptyLatentImage → KSampler → 二次精修 KSampler → VAEDecode → 放大①（easy hiresFix 或 UpscaleModelLoader+ImageUpscaleWithModel+ImageScale 降级）→ DifferentialDiffusion + 修复链（segs→hand→nsfw→face→eyes，SAM 惰性共享）→ 放大② → Image Comparer → DrawText/手写/水印按最终尺寸 → SaveImage/PreviewImage；`AnimaCaps` 能力降级）+ `Options` 新增 `unets/clips/clip_types/vaes/upscale_models/anima_caps/anima_missing_nodes`（`/comfy/api/object_info` 探测 13 个必需节点）+ `xyz-app::screens::anima`（标题 + 预设条（target=anima）；缺少必需节点警告卡；档位预设 select + 恢复完整复刻 + 提示；输出预览（估算）卡（预计尺寸/放大链/预估耗时/分辨率警告/Turbo 提示/VAE 配对提示/放大模型提示）；12 阶段 pills；模型栈 + 3 列基础表单 + 正反向提示词 + LoRA 列表；图生图面板（选择图片/缩放策略/裁剪位置/缩放方式/重绘强度）；放大/精修 6 字段；5 个修复面板；底部 开始生成/词库/造型台/添加 LoRA；`comfyui_anima_params` 持久化）+ `AppState::{persist_anima_params,start_anima_generation}` | 截图 `.scratch/anima-shots/out*/`（1600×1000 深/浅色：档位/预览/阶段 pills/模型栈/表单/图生图/放大精修/修复面板）；fmt/clippy/test 全绿（xyz-core 87 含 5 anima + 6 anima_tests；xyz-app 49 含 2 anima 单测）；无残留进程 | ✅ 完成 |
| S2.8 | 2026-12-27 | 三视图页签：`xyz-core::sheet`（`SheetParams`/`SheetLoraConfig`（`override` 键）/`SheetReference` 与前端同 JSON；`default_sheet_params` 复刻 `makeSheetParams`（1344×1024/三视图前缀/Anima 仅 cfgZeroStar+saveImage/SDXL 修复全关）；`sheet_lora_spec`（Anima 0.7 / SDXL 0.9、触发词/视角/体型/背景词）；`compose_sheet_prompt`（主体→触发词→视角→体型→背景→角色描述→画风，去重且保留加权词）；`resolve_sheet_lora`/`sheet_lora_candidates`/`upsert_sheet_lora`；`to_sheet_anima_params`/`to_sheet_sdxl_params`；`build_sheet_prompt` 按模式分发 `build_anima_prompt`/`build_default_prompt`/`build_highres_prompt`）+ `xyz-app::screens::sheet`（模式 segmented；模型未就绪警告卡；三视图 LoRA 卡（自动挂载/权重 0–2 步进 0.05/补触发词/补背景词/重新检索/改用其它三视图 LoRA/状态行）；主体 select + 固定视角 chips；角色描述/画风附加词；最终正向提示词预览（词条数/固定词数/只读文本/复制）；参考图卡（启用参考图（重绘 >0.95 自动下调 0.6 + toast）/图片名/选择图片 rfd 上传/清除/提示行）；Anima 模型栈 + 3 列基础表单 + 反向提示词 + LoRA 列表；Anima 高级卡（档位预设/放大模型/放大①②百分比/阶段 pills 隐藏 img2img·wildcardNode·saveImage）；SDXL 修复卡（6 开关 + 放大方法/倍率/高修步数/CFG/重绘/同步 seed + 5 个修复面板复用 `anima::detailer_panel`）；底部 开始生成/添加 LoRA；`comfyui_sheet_params` 持久化）+ `AppState::{persist_sheet_params,start_sheet_generation,load_sheet_loras,upload_sheet_reference}`、`AppEvent::{SheetLoras,SheetReferenceUploaded}`（LoRA 检索 `search=sheet` 空结果再按 `folder=AnimaLora/三视图` 兜底，失败降级相对路径） | 截图 `.scratch/sheet-shots/out*/` 与 `.scratch/sheet-shots-sdxl/out*/`（1600×1000 深/浅色：Anima 首屏/滚动/底部、SDXL 首屏/滚动/底部）；fmt/clippy/test 全绿（xyz-core 96 含 9 sheet；xyz-app 52 含 3 sheet 单测）；无残留进程 | ✅ 完成 |
| S2.10 | 2026-12-27 | XYZ 控制器页签：`xyz-core::xyz`（`XyzAxis`/`XyzCombination`/`XyzLoraRef`；`parse_axis_values` 枚举/数值范围（整数端点步进 1、小数端点 0.1，可带第三段步进）/花括号展开/LoRA 库序号范围与通配符（`*`/`?`/`all`，带不带 `.safetensors` 均可命中）；`build_xyz_combinations` 笛卡尔积 + 排除索引保留 originalIndex；`apply_xyz_patch`/`apply_special_xyz_patch`（扁平覆盖、positivePrompt 追加、loras/drawText 合并、stages/hires/refine/img2img 仅目标存在该层时按层合并、LoRA 强度/名称/追加占位回填）；`field_label`/`axis_value_placeholder`/`xyz_fields`/`xyz_presets`（11 项 + Anima 放大）；`build_xyz_prompt` 四目标分发并借用文字特效页 drawText）+ `xyz-core::xyz_review`（`compute_metrics` 四项指标、`normalize_batch` 批内 min-max 加权 0–100、`aggregate_insights` 按轴聚合最优）+ `xyz-app::screens::xyz`（目标模板 select/组合数卡/怎么用/预设条；X/Y/Z 轴行（启用/字段/取值）；组合预览（活跃计数/预计分钟/前 100 条点击排除）；顺序执行 XYZ/中断队列/智能复盘/重试失败/导出结果/导出网格；复盘控制条（热度层/最优/回填到面板/insights chips）；结果网格（缩略图/灯箱/评分角标/错误/重跑）；帮助弹窗）+ `xyz_grid.rs`（SVG + resvg + 系统字体导出网格 PNG，布局对齐 canvas 版）+ `AppState` 队列状态机（`start_xyz_queue`/`advance_xyz_queue`/`stop_xyz_queue`/`rerun_xyz_item`/`retry_failed_xyz`/`start_xyz_review`/`export_xyz_results`/`export_xyz_grid`/`apply_xyz_combo`）与 `AppEvent::{XyzLibrary,XyzReviewProgress,XyzReviewDone}`；`comfyui_xyz_target`/`comfyui_xyz_axes` 持久化 | 截图 `.scratch/xyz-shots/out*/`（1600×1000 深/浅色：Anima 目标首屏/滚动/帮助弹窗）+ 网格导出样例 `.scratch/xyz-shots/xyz-grid-sample.png`；fmt/clippy/test 全绿（xyz-core 113 含 17 xyz + 3 xyz_review；xyz-app 69 含 5 xyz 画面 + 6 xyz_grid + 6 xyz_tests）；无残留进程 | ✅ 完成 |
| S2.11 | 2026-12-27 | 图片识别（WD14/CL 打标）页签：`xyz-core::tagging`（`Wd14Params`/`ClSingleParams`/`ClBatchParams`/`WdBatchParams` 与前端同 JSON 及 `useTagging` 默认值；`build_wd14_prompt` 复用 `mobile::build_wd14_workflow`；`build_cl_single_prompt`/`build_cl_batch_prompt`/`build_wd_batch_prompt` 逐节点对齐 `workflowBuilders.ts`；`split_tags`/`append_prompt_text` 对齐 `promptAppend.ts` 去重追加；`parse_iso_ms`/`time_ago`）+ `xyz-app::screens::tagging`（标题「图片识别」+ 手机连接 + 5 tab；WD 单图/CL 单图：虚线图片框（rfd 选图 + 拖放）、模型/设备/阈值/角色阈值/排除 tags/替换下划线/末尾逗号、CL 模型/General/Character/Categories/替换空格、只读输出框+复制、开始按钮；CL 批量/WD 批量：FolderField（文本 + 浏览 `/xyz/fs/folders` 子目录 chips + 上一级）、前置提示词/处理数量/模型/设备/阈值/Categories/排除 tags/toggles；手机同步：任务卡（缩略图 `/api/mobile/tasks/{id}/image`、状态/时间/模型、复制/删除、tags 折叠/展开、应用目标 select + 应用到工作流、错误条）、清空全部确认、空态二维码；手机连接弹窗（`qrcode` 0.15 生成二维码 + 地址复制）；`AppState` 单图上传→提交、批量顺序队列（进度 `progress.batch`、中断/失败处理）、`apply_mobile_tags`（multi→globalPrompt，其余→positivePrompt，去重追加 + 持久化）、手机任务 1s 轮询（替代 SSE）、文件夹浏览、`AppEvent::{TaggingUploaded,MobileTasks,MobileInfo,MobileTaskDeleted,MobileTasksCleared,FolderBrowse}`；`Options` 新增 `wd_models/wd_devices/cl_models`（探测 `WD14Tagger|pysssss`/`cl_tagger_mira`）；`JobResult::title` 对 steps=0 省略步数/seed；截图钩子 `XYZ_SHOTS_MODAL=mobile-connect`、`XYZ_SHOTS_MOBILE_TASKS`、`XYZ_SHOTS_FOLDER_BROWSE`；`comfyui_wd14_params`/`comfyui_wd_tags`/`comfyui_wd14_tab`/`comfyui_cl_single_params`/`comfyui_cl_batch_params`/`comfyui_wd_batch_params` 持久化 | 截图 `.scratch/tagging-shots*/out*/`（1600×1000 深/浅色：WD 单图/CL 单图/CL 批量/文件夹 chips/WD 批量/手机同步空态二维码/任务卡/手机连接弹窗）；fmt/clippy/test 全绿（xyz-core 123 含 10 tagging；xyz-app 83 含 6 tagging 画面 + 8 state 测试）；无残留进程 | ✅ 完成 |
| S2.12 | 2026-12-27 | LoRA 管理页签：`xyz-core::lora_manager`（`LoraManagerSettings`/`LoraItem`/`LoraListPayload`/`LoraFolder`/`LoraRecipe`/`LoraExampleMedia` 与前端同 JSON；`parse_lora_item`/`parse_example_media` 容错解析；`build_lora_examples`/`parse_trigger_words`/`parse_metadata_response`/`parse_recipe_syntax`/`extract_words_from_metadata`/`parse_extract_metadata`/`parse_settings_saved`/`parse_pull_all_status`/`normalize_lora_settings`/`filter_lora_items`/`lora_facets`/`folder_tree`）+ `xyz-core::translation`（`TranslationSettings` + `TRANSLATION_PROVIDERS` + `normalize_translation_settings`）+ `xyz-app::screens::lora`（标题 + LoRA/Embedding segmented；工具栏 A-Z/刷新/一键拉取示例图；230px 文件夹树（折叠持久化 `comfyui_lora_sidebar_collapsed`）；4 个筛选 select；摘要行；进度条；卡片网格无限滚动（距底 <520 加载下一页）；卡片封面 cover-fit/NSFW 深色遮罩+Show+Eye/视频占位/徽标/悬停 6 个快捷插入按钮/footer 名称·文件夹·大小·触发词；详情弹窗（重命名/Civitai 链接/拉取示例图/标签云/使用语法+强度+复制+6 插入/版本/文件名/本地路径/基础模型/文件大小/触发词面板（读取/提取并保存/编辑/保存/取消/添加/词 chips 复制或删除/插入 5 目标）/配方面板（加载/刷新/一键插入）/版本说明/示例媒体卡片（Local/Preview/Civitai 徽标/查看大图/NSFW 遮罩/参数标签/Prompt/Negative Prompt 复制））；设置弹窗（基本设置/翻译设置两 tab + 保存设置，API Base URL/示例图目录/LoRA 语法格式/模糊限制色/阈值/JSON 预览；翻译 provider mymemory/baidu/aliyun + 字段）；`AppState` 全部 LoRA 动作与 `AppEvent::Lora*` 15 个事件；`ensure_image` 支持 http(s) 外链、404/400 记入 `failed_images` 不再重试；`Options` 新增 `lora_settings`/`translation`（拉取 `/comfy/api/lm/settings`）；截图钩子 `XYZ_SHOTS_MODAL=lora-settings`、`XYZ_SHOTS_LORA_DETAIL` | 截图 `.scratch/lora-shots/out*/`、`.scratch/lora-detail-shots/out*/`、`.scratch/lora-settings-shots/out*/`（1600×1000 深/浅色：真实 ComfyUI LoRA Manager 数据 969 个 LoRA、文件夹树、4 列卡片、NSFW 遮罩、详情弹窗示例图/触发词/配方、设置弹窗）；fmt/clippy/test 全绿（xyz-core 141 含 15 lora_manager + 3 translation；xyz-app 100 含 7 lora 画面 + 10 state 测试）；无残留进程 | ✅ 完成 |
| S2.15 | 2026-12-27 | Anima 词库页签：`xyz-core::anima_library`（`AnimaArtist`/`AnimaCharacter`/`AnimaOfficialCharacter`/`AnimaCostumeItem`/`AnimaDanbooruAttire`/`AnimaManifest` 与 `parse_*` 容错解析；`Rng` mulberry32 与 `sample_items`/`sample_parts`/`pick_one`/`shuffle_in_place`；`split_prompt_tokens`/`split_section_tokens`/`normalize_token_key`/`dedupe_tokens`/`artist_token`/`character_key`/`is_gender_tag`/`is_character_feature_tag`/`split_character_tags`/`character_colour_group`/`collapse_feature_colours`；拼接台 `ComposerSlot`/`AnimaComposerValues`/`composer_tokens`/`build_composer_preview`/`to_apply_text`/`append_tokens_to_slot`/`merge_composer_slots`；抽卡 `AnimaGachaOptions`/`build_character_entry`/`character_entry_parts`/`danbooru_outfit`/`character_tag_outfit`/`resolve_clothing`/`compose_anima_prompt`/`composer_values_from_result`；Danbooru `DanbooruSettings`/`DanbooruPost`/`build_search_tags`/`build_posts_url`/`normalize_danbooru_ratings`/`split_rating_from_query`/`has_block_tags`/`toggle_block_tags`/`choose_image_url`/`is_usable_danbooru_post`/`format_danbooru_groups`/`build_snapshot`/`pick_snapshot`/`parse_posts`/`proxied_danbooru_image_url`；`normalize_*_state` 持久化归一；画廊 `GallerySource` 索引式过滤/排序/去重值（4 万画师不物化全量卡片））+ `xyz-app::screens::anima_library`（标题 + 数据版本 meta + 画廊/拼接台/抽卡/Danbooru segmented；画廊：分区 tabs、搜索/排序/角色三维/分类/特征筛选、收藏、随机 1 个、洗牌、摘要行、每页 24/48/96、卡片网格（封面 cover-fit、选中圆点、收藏星、加入/复制）、分页、全选本页、底部选择条（加入拼接台/复制/收藏/取消收藏/清空）、随机结果条；拼接台：7 分区卡片（词条数/词库/清空/多行输入）、画师快取（聚焦加载 4 万画师、搜索 12 条、点击补 @）、右侧预览（去重开关/追加/覆盖/复制/清空/送入工作台/当前提示词）；抽卡：5 分区开关、种子/数量/角色种子/服装种子/角色细节/随机 Tags 数/服装来源/保留特征、抽一次、结果分组 chips/文本/锁定种子/再抽一次/填入拼接台/追加/覆盖；Danbooru：查询/分级多选/尺寸/5 分组/默认屏蔽/额外屏蔽词/推荐屏蔽词 chips、结果图（代理加载、失败回退重试）、分组 chips 复制、追加/覆盖/填入拼接台/设为 Anima 参考图/换一张；确认弹窗；`AppState` 全部动作与 `AppEvent::{AnimaData,AnimaGachaDone,AnimaDanbooruDone,AnimaDanbooruUploaded}`；`LocalApi::get_url_status`/`get_json_url_status`；`AppState::switch_tab`；`workbench` 状态与 `comfyui_workbench` 持久化；截图钩子 `XYZ_SHOTS_ANIMA_{VIEW,SECTION,SEARCH,COMPOSER,GACHA,DANBOORU}`；Anima 生图页「词库」按钮跳转本页 | 截图 `.scratch/anima-shots/out*/`（画师 40,600 条 8 列卡片 + 真实缩略图）、`.scratch/anima-char-shots/out*/`（角色 8,000 条 + 三维筛选）、`.scratch/anima-composer-shots/out*/`（7 分区 + 画师快取 + 预览）、`.scratch/anima-gacha-shots/out*/`（seed 2026 真实抽卡结果）、`.scratch/anima-danbooru-shots/out*/`（真实 Danbooru 抽图 + 分组 chips）；fmt/clippy/test 全绿（xyz-core 158 含 17 anima_library；xyz-app 110 含 9 anima_library 测试）；无残留进程 | ✅ 完成 |
| S2.17 | 2026-12-27 | Anima 工作台页签：`xyz-core::wardrobe_workbench`（`FIELD_SLOT` 59 字段 / `NO_EMIT_FIELDS` / `slot_to_composer` / `QUALITY_WORDS` / `bare_token` / `bucket_of_unknown` / `WorkbenchSplit`（`Option<Vec<String>>` 区分缺键与空数组，`from_json` 解析 `lastResult.slots`）/ `split_wardrobe_to_workbench`（按 draw 顺序的 state 分桶 + tags 兜底）/ `WORKBENCH_REPLACE_SLOTS` / `apply_wardrobe_split_to_values`（内容五区 replace、extra 追加、画师保留））+ `xyz-app::screens::workbench`（标题「Anima 工作台」+ 副标题 + 右上「← 词库拼接台」「← 造型台上一轮」；复用拼接台 UI（`ComposerTarget::{Library,Workbench}`：7 分区卡片、画师快取、预览面板、去重开关、追加/覆盖/复制/清空）；确认弹窗（覆盖 Anima 提示词 / 清空分区）；`AppState::{workbench_pull_from_library,workbench_pull_from_wardrobe,workbench_apply,workbench_apply_confirm,workbench_clear,workbench_open_gallery,workbench_ready,tick_workbench}`；`AppState::{workbench_confirm,wardrobe_state}`（`apply_ui_state` 读 `comfyui_wardrobe_state`）；`anima_library_retain` 释放画师库时重置 `artist_started/artist_loading`，工作台页签按需重新加载画师库；`AppEvent::AnimaData` 在工作台页签接受 Artists | 截图 `.scratch/workbench-shots/out/{shell-light,shell-dark}.png`（1600×1000：标题/副标题/两个来源按钮、7 分区卡片、画师快取、预览 181 字符、当前提示词）；fmt/clippy/test 全绿（xyz-core 167 含 9 wardrobe_workbench；xyz-app 116 含 6 workbench 测试）；无残留进程 | ✅ 完成 |
| S2.19 | 2026-12-27 | 数据集工作台页签：`xyz-core::dataset`（`DatasetAxisKey`/`DatasetAxisConfig`/`DatasetReference`/`DatasetCaption`/`DatasetConfig`/`DatasetItem`/`DatasetFile`/`DatasetRunState`/`DatasetItemStatus` 与前端同 JSON；内置词池 476 词 + 旧版 162 词迁移表（`default_pool`/`legacy_pool`，由 `pools.ts` 生成）；`AXIS_CONFLICTS`/`DATASET_FORBIDDEN_IN_CAPTION`/`dataset_anima_stages`；`default_dataset_params`（1024×1024、只开 CFGZeroStar+保存、继承模型栈/采样）；`normalize_dataset_params`（深合并 + 逐字段重建 + 旧池迁移 + 夹取）；`normalize_dataset_run`（running→interrupted）；`normalize_pool`/`compose_dataset_prompt`/`build_caption`/`is_forbidden_in_caption`；`build_dataset_plan`（mulberry32 分块洗牌发牌、跨轴冲突避让、固定词屏蔽、指纹去重、确定性；与 TS `buildDatasetPlan` 12 条逐字段对拍一致）；`build_dataset_signature`（FNV-1a 32 位，与 TS 对拍 `c0562b3e`/`af106850`）；`to_dataset_anima_params`/`to_dataset_sdxl_params`/`build_dataset_prompt`（Anima/默认/高修分发）；`dataset_item_prefix`/`dataset_file_stem`/`build_captions_text`/`build_manifest`/`build_dataset_caption_prompt`（`> Text`/`> Save Text` 三节点））+ `xyz-app::screens::dataset`（标题 + Anima/SDXL segmented + 成功/失败/生成中/计划过期/模型缺失警告；工具栏：目标张数/重新规划/开始生成（继续生成）/试跑 3 张/重试失败/停止/补齐未完成/图片管理/caption 清单/manifest；左栏：角色与画风（主体词/角色描述/画风附加词）、角色锚点（LoRA 状态 chip/从 LoRA 管理器添加/触发词/参考图开关+上传+清除+重绘提示）、模型与采样（Anima 模型栈或 SDXL checkpoint + 基础表单 + LoRA 列表）、落盘与 caption（落盘子目录/caption 开关/.txt 开关与内容/第 1 条预览）；右栏：计划过期横幅、变化轴编辑器（8 轴折叠卡：启用/词数/每条取词数/恢复内置词池/草稿式词池编辑失焦或 Ctrl+Enter 提交）、生成计划表（20 条/页、变化词 chips、Seed、Caption、状态、复制 caption、重跑单条）、已出图网格（最近 24 张/展开全部、封面裁切、序号角标、灯箱、复制 caption）；确认弹窗（重新规划/未配置角色锚点）；顺序队列（`DatasetQueueState`：逐条提交、单张 12 分钟超时中断、停止取消、成功/失败/取消/超时处理、出图后按 `> Save Text` 逐文件写同名 .txt、失败计数与首次 toast、完成 toast + 提示音、`补齐未完成` 从 history 捞回、`GenEvent` 路由）；`AppEvent::{DatasetCaptionDone,DatasetRecovered,DatasetImageService,DatasetReferenceUploaded}`；`Options.dataset_caps.save_text`（探测 `> Save Text`）；`lora_insert`/`lora_apply_trigger_words` 的 dataset 目标接线；`comfyui_dataset_params`/`comfyui_dataset_run` 持久化；截图钩子 `XYZ_SHOTS_DATASET` | 截图 `.scratch/dataset-shots/out*/`（1600×1000 深/浅色：首屏 + 滚动计划表 12 条 + 真实输出图 3 张网格 + 落盘与 caption 卡）；TS 对拍：`buildDatasetPlan` 12 条逐字段一致、签名 `c0562b3e`/`af106850` 一致；fmt/clippy/test 全绿（xyz-core 182 含 15 dataset；xyz-app 129 含 13 dataset 测试）；无残留进程 | ✅ 完成 |
| S2.21 | 2026-12-27 | 提示词编辑器 + 提示词侧栏 + 翻译工具 + 通配符助手：`xyz-core::prompt`（`PromptEntry`/`PortablePromptEntry` 与前端同 JSON；`to_portable_entries`/`normalize_imported_entries`/`normalize_network_entries`/`parse_imported_lines`（id `custom-{stamp}-{index}-{fnv}`）；`build_translation_index`/`lookup_translation`（`en:`/`zh:` 前缀、同名保留最先、trim+小写）；`parse_prompt_tags`（顶层逗号切分、`(a,b,c)` 组内各 ×1.1、嵌套累乘、`{a|b, c}` 动态整块、`(a:1.2)` 显式权重、畸形括号 broken、转义逗号；与 `promptUtils.test.ts` 11 条边界用例逐条一致）；`adjust_weight_for_tag`（组内展平逐词权重、权重 1 去包装、`format_weight` 对齐 JS Number→String）；`handle_prompt_weight_adjustment`（光标落块内/选区扩词，返回新文本+新选区）；`lint_prompt`（括号配平/空权重/非法权重/越界/全角逗号/连续逗号/重复词条/未知 LoRA/未知通配符/token 估算，按严重度稳定排序）+ `apply_lint_fix`/`apply_all_lint_fixes`/`cleanup_prompt_separators`/`dedupe_prompt_tags`（保留最高权重、只删单成员、从后往前删）；`resolve_choices`/`resolve_wildcards`/`resolve_dynamic_prompt`（mulberry32 + FNV-1a seed，同 seed 可复现）/`detect_dynamic_syntax`/`parse_wildcard_txt`；`append_prompt`；`POSITIVE_PRESET_PACKS`/`NEGATIVE_PRESET_PACKS`）+ `xyz-core::translation`（`local_translate`/`local_translate_with_index`；`mymemory_url`/`parse_mymemory_response`；`md5_hex`/`baidu_sign`/`baidu_params`/`baidu_url`/`parse_baidu_response`；`aliyun_encode`/`hmac_sha1`/`hmac_sha1_base64`/`aliyun_string_to_sign`/`aliyun_signature`/`aliyun_base_params`/`aliyun_params`/`parse_aliyun_response`（HMAC-SHA1 与 node crypto 参考值 `BG8qpPVA0V9hbziJ6zRzc+YN7XI=` 一致）；`form_encode`/`form_body`（对齐 `URLSearchParams`）；`finalize_translation`（zh2en 小写）/`translate_error`/`iso_timestamp_now`）+ `xyz-app::screens::prompt`（`PromptState`：`Arc<Vec<PromptEntry>>` 词库常驻（17,222 条，实测 7.47 MB，丢弃冗余 `search_text` 省 ~1.3 MB）、`PromptsData`（收藏/最近/我的词条/模板/revision，与侧栏/编辑器共用，每次修改立即 POST `/api/prompts`，409 对齐 revision）、`PromptEditorState`/`PromptSidebarState`/`TranslationToolState`/`WildcardHelperState`/`TagBlocksState`；编辑器弹窗（三栏：左 260 灵动词库/词库管理/批量导入/上传文件/导出我的词库/网络导入/清空/添加到我的词库；中 搜索+来源/分类/子分类/作用域四下拉（facet 计数按首次出现顺序稳定排序）+ 卡片网格（收藏/删除/分类徽标）+ 分页（8/12/24/48 每页、页码窗口）；右 正向/反向编辑区、基础 Prompt（翻译为英文/中文、+0.1/-0.1、清空、Ctrl+↑/↓ 调权重、标签块胶囊 + 翻译、lint 徽标 + 修复可修复项 + 展开列表 + 点击定位）、常用预设词包、手动补充、已选词条（去重/清空/上移下移/移除）、最终 Prompt + 复制、保存模板（正向/反向/组合）；「完成并应用」按当前页签追加（sheet/dataset 落角色描述+当前模型族负向，multi 落 globalPrompt，其余落 positivePrompt/negativePrompt，逗号结尾用空格分隔）；「通配符」打开 WildcardHelper（4 个词库预览/插入/在线编辑保存走 `/xyz/wildcards` + 409 冲突提示、`{a|b|c}` 插入、示例展开预览）；侧栏（右侧 320px 覆盖层：搜索、收藏当前正向/反向、手动填入提示词、收藏/模板/最近/词库四页签、卡片入正向/入反向/应用正向/应用反向/组合应用、24 条/页分页、删除确认）；翻译工具弹窗（中文/英文输入、切换方向并把结果搬回输入、开始翻译、一键复制、只读结果）；`AppEvent::{PromptDictionary,PromptsLoaded,PromptsSaved,TranslationDone,WildcardFiles,WildcardSaved,PromptImportDone}`；`ModalKind::{PromptEditor,TranslationTool}` 顶栏「提示词/仓库/翻译」接线；默认生图页签接入标签块 + lint 徽标（`TagBlockTarget::Default`）；截图钩子 `XYZ_SHOTS_MODAL=prompt-editor|prompt-sidebar|translation|wildcards` + `XYZ_SHOTS_PROMPT_FILL=1|2` | 截图 `.scratch/prompt-shots/out/`（编辑器深/浅色 + 填充态）、`.scratch/prompt-lint-shots/out/`（反向编辑区 + lint 展开）、`.scratch/prompt-sidebar-shots/out/`（侧栏 + 默认生图标签块/lint）、`.scratch/prompt-translation-shots/out/`、`.scratch/prompt-wildcards-shots/out/`（1600×1000）；词库内存实测 7.47 MB（4–8 MB 预算内）；fmt/clippy/test 全绿（xyz-core 200 含 12 prompt + 9 translation；xyz-app 149 含 20 prompt 测试）；无残留进程 | ✅ 完成 |
| S2.16 | 2026-12-27 | Anima 造型台（**完成**）：`xyz-core::wardrobe` 数据层 + 引擎全量移植（rng/slots/weights/nsfw/link/outfit_triplet/overrides/mutex/levels/characters/scenes/draw/sanitize/pose_pack/outfit_style/collect/duo/near/repair/skin_moisture/scene_clothing/outfit_library/text），201/201 对拍全等（`crates/xyz-core/tests/wardrobe_parity.rs`：`parity.json` + `parity-random.json` 的 `text`/`tags`/`level_num`/`dropped`/`state`）；`xyz-app::screens::wardrobe`（`mod.rs` 状态与动作 + `persist.rs` 五件套持久化/归一化/提示词与生图参数构造 + `panel.rs` 标题栏/档位条/工具条/固定高度两栏/结果区粘底 + `tree.rs` 参数树 15 段 57 字段选项抽屉 + `chars.rs` 角色库 2,432 卡与服装预设弹窗 + `outfits.rs` 服装库 167 套 + `scenes.rs` 场景库 782 条五子页签/画幅三态/勾选池 + `presets.rs` 命名预设 + `result.rs` 结果区/干爽过滤 19 条/画廊/LoRA 管理与简易选择器/生图设置/确认弹窗）；缩略图独立 32 MB LRU + 仅可视卡片懒加载（角色 160×160 / 场景与服装 247×440 contain 居中）；LoRA 页签「造型台」插入目标接线（写入 `wardrobe.generation.params.base.loras`，触发词追加 `manual_triggers`）；Anima 页签「造型台」按钮切到造型台；截图 `.scratch/wardrobe-shots/{chars,outfits,scenes,presets,result,dryskin,settings,lora,outfit,lora-picker}/out/`；fmt/clippy/test 全绿（xyz-core 236、xyz-app 155、parity 201/201）；debug exe 造型台页签实测 WS 34.7 MB / Private 145.6 MB（release 见 Phase 3）；差异见 PORT_DIFF P2-102..P2-110 | 201/201 对拍；截图 10 组；单测 155+236；内存实测 | ✅ 完成 |
| S2.24 | 2026-12-28 | 切换与发布（**完成**）：移除 WebView2 壳（删除 `xyz-platform::webview`、`wry`/`tao` 依赖、`DSH_UI=webview` 分支；`Cargo.lock` 减 1,317 行）；`scripts/build-exe.ps1 -SkipDistSync` 产出 release exe 104.4 MB 替换 `ComfyUI-XYZ-Web.exe`；`run-exe.bat` 更新（原生窗口 + 回滚说明）；新增 `CHANGELOG.md`、`docs/RELEASE_NOTES.md`；README 更新；Go 版 exe 与 `data/` 原样保留在源项目（回滚直接运行 Go exe）；release 内存实测：空载 20.7 WS / 70.6 Private，造型台 29.1 / 160.5，Anima 词库 28.8 / 154.5，LoRA 管理 22.8 / 233.6 MB | 构建/文档/回滚路径；DoD §0 勾选 | ✅ 完成 |
| S3.1 | 2026-12-28 | Phase 3 全量回归（**完成**）：16 页签 release exe 逐页截图 `.scratch/p3-shots/<tab>/out/{shell-light,shell-dark}.png`（全部产出 2 张，montage 检查通过）；逐页内存实测（release exe，10s）：default 22.3/77.6、multi 15.3/78.8、highres 15.6/77.5、anima 16.1/79.9、sheet 15.3/79.1、dataset 15.7/79.2、anima-library 25.5/174.4、wardrobe 29.7/171.6、workbench 15.7/78、noobai 12.6/77、wd14 18.8/77.4、text 12.8/75.9、xyz 16.1/79.3、slots 13.2/78.7、loras 22.5/157.9（LoRA 卡片预览改可视懒加载后从 336.5 降下来）、notes 11.9/75.8（WS/Private MB）；`--web` 模式主页面 200、`#/mobile-tag` 200、`/api/mobile/tasks` 200、`/xyz/images/service` 返回 9124；外置图片管理页 9124 返回 200（标题「图片管理 · ComfyUI XYZ」）、`/xyz/images/config` 200；窗口尺寸记忆（`window-state.json` 1200×800 → 客户区 1200×800）；单实例（第二实例弹原生提示框、不启第二个服务）；无残留监听端口 | 截图 16 页签；内存表；--web/图片管理/手机页/窗口/单实例；54/54 E2E 全绿（`scripts/run-e2e-rust.ps1`，32.6s）；loras 页签重拍（列表加载完成）；中文 IME 为人工项 | ✅ 完成 |
| S3.2 | 2026-12-28 | 文档与发布（**完成**）：`README.md`、`CHANGELOG.md`、`docs/RELEASE_NOTES.md`、`docs/PORT_DIFF_AND_TODO.md`（P2-1..P2-110）已更新；`docs/PORTING_ROADMAP.md` §0 DoD 勾选 | 文档齐全 | ✅ 完成 |
| S3.3 | 2026-12-28 | 回滚演练与收尾（**完成**）：Rust `--web` 写入 ui-state（含自定义键）/notes/prompts/wildcards → Go exe `--web` 读取全部一致（自定义键保留）→ Go 追加写入 → Rust 再读全部一致；文件顶层键一致；无残留进程/端口；`.scratch/` 清理大体积临时目录（保留截图证据 123 MB） | 双向读写一致 | ✅ 完成 |
| S3.4 | 2026-12-28 | 移植缺口补齐（**完成**）：① 任务队列面板（`ModalKind::Queue` + `modals::show_queue` + `AppState::{tick_queue_panel,queue_panel_refresh,queue_panel_remove,queue_panel_clear,handle_queue_panel_event}` + `parse_queue_panel`；4s 轮询 `/comfy/api/queue`，运行中/等待中列表、移除、清空等待队列、toast；截图钩子 `XYZ_SHOTS_MODAL=queue`）；② 文字特效页签底部 4 按钮（默认生图/多人/高清/Anima，等宽铺满；`start_multi_generation_with_text`/`start_highres_generation_with_text` 注入 `default_tab.params.draw_text`；新增 `xyz_ui::widgets::button_sized_w`）；③ 转盘四目标应用（`apply_wheel_prompt` 支持 default/multi/highres/anima，multi 写 `globalPrompt`）；④ 默认生图「送到高修」（`send_default_to_highres` 复制正反向提示词 + LoRA 并切页，移除 S2.6 占位提示）；⑤ Anima 生成注入文字特效（`start_anima_generation` 注入 `default_tab.params.draw_text`，对齐 TS `runAnimaGeneration`）；⑥ 全局快捷键补齐（Ctrl/Cmd+Enter 覆盖 multi/anima/sheet；Ctrl/Cmd+S 在 default/multi/highres/anima 打开保存预设弹窗）；⑦ P2-75 核实为 TS 无入口死代码（notifications/settings 均已实现）；新增单测 4 条（`parse_queue_panel`、队列事件、转盘四目标、送到高修）；截图 `.scratch/queue-shots/out/`（文字特效页签四按钮）、`.scratch/queue-modal-shots/out/`（任务队列弹窗深/浅色）；`/comfy/api/queue` 实测 200 `{"queue_running":[],"queue_pending":[]}`；fmt/clippy/test 全绿（xyz-app 159）；差异见 PORT_DIFF P2-112..P2-118 | 截图 2 组；单测 4 条；fmt/clippy/test；实测队列接口 | ✅ 完成 |
| S3.5 | 2026-12-28 | P2-101 生成页签标签块与 lint 徽标（**完成**）：`TagBlockTarget` 扩展为 10 个目标（`Editor/Default/MultiGlobal/MultiNegative/HighresPositive/HighresNegative/AnimaPositive/AnimaNegative/SheetCharacter/SheetNegative`，`Hash`）；`PromptState` 改为 `tab_tag_blocks: HashMap<TagBlockTarget, TagBlocksState>` + `lint_open: HashMap<TagBlockTarget, bool>`（`lint_expanded`/`set_lint_expanded`）；新增 `prompt::lint_context` 与 `prompt::prompt_tag_blocks_pair`（高修/Anima 两列共用，`ui.columns(2)` + `item_spacing.x = 14` 与提示词列对齐）；高修/Anima 正反向标签块+lint；多人 全局 prompt 标签块+lint、反向标签块+lint（`multi_settings` 增加 `cx` 参数）；三视图 角色描述（提示词）标签块、反向标签块+lint（反向从 `base_rows` 移到 `base_form` 分支的 `negative_prompt` 辅助函数；画风附加词按 TS `isPrompt` 规则不渲染标签块）；默认生图改用 `lint_context` 与 `lint_expanded`/`set_lint_expanded`；单测 `tag_block_translations_are_per_target`；截图 `.scratch/p2101-shots/{highres,anima,multi,sheet,sheet-neg}/out/{shell-light,shell-dark}.png`；fmt/clippy/test 全绿（xyz-app 160）；差异见 PORT_DIFF P2-101/P2-119 | 截图 5 组；单测 1 条；fmt/clippy/test | ✅ 完成 |

---

## 7. 关键路径与命令

### 7.1 源项目（只读参考）

```powershell
cd F:\demo\comfyui-xyz-demo\desktop-source
npm run check                 # tsc + eslint + vitest
npm run test:e2e              # Playwright（vite dev server）
$env:DSH_EXE='1'; $env:PORT='5199'; npm run test:e2e   # 对 Go exe 跑 E2E
go test ./...                 # Go 测试
powershell -ExecutionPolicy Bypass -File scripts\build-exe.ps1   # 构建 Go exe
```

### 7.2 目标工作区

```powershell
cd F:\demo\comfyui-xyz-demo-rs
cargo check --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### 7.3 关键文件

- 源项目入口：`desktop-source\main.go`、`desktop-source\internal\`、`desktop-source\src\App.tsx`、`desktop-source\src\constants\index.ts`、`desktop-source\src\styles.css`、`desktop-source\vite.config.ts`、`desktop-source\server\`。
- 源项目文档：`README.md`（功能全量说明）、`CHANGELOG.md`、`docs\文档导航.md`、`docs\待办与遗留事项.md`、`docs\归档文档\`。
- 目标工作区：`Cargo.toml`、`crates\`、`docs\RUST_REWRITE_PLAN.md`、`docs\RUST_REWRITE_CONTEXT.md`、`scripts\`。

---

## 8. 约束与注意事项

- **不写 C 盘 / 用户目录**：所有文件写项目内；临时目录 `.scratch/`（已 gitignore）或 `target/`。
- 不改源项目代码与 `data/`；源项目只允许改 `docs/` 下文档。
- 不 commit / push，除非用户明确要求。
- 真实 ComfyUI output / 用户数据只读；测试用 `.scratch/` 副本。
- 渲染后端保持 glow；关闭 `system_font_fallback`；字体 mmap。
- 模态框/弹层需全屏 interaction blocker；`egui::Area` 默认 `fade_in(true)` 会导致截图半透明，截图时用 `.fade_in(false)`（沿用 `comfy-manager-rs` 经验）。
- 中文 IME 需实机验证（微软拼音）；原生文件对话框用 `rfd`。
- 每切片更新本文件 §6 与 §0.1/§0.7。

---

## 9. 下一步

1. **全部切片完成**（Phase 0 / Phase 1 / Phase 2 S2.1–S2.24 / Phase 3 S3.1–S3.3）。后续维护：
   - 人工项：中文 IME 输入（微软拼音）在提示词/记事本中的实机确认；真实 ComfyUI 生成链路（提交/进度/中断/输出）在原生界面的实机冒烟（本次仅验证了选项加载、连接状态、显存显示与 mock 集成测试）。
   - 已知近似项见 `docs/PORT_DIFF_AND_TODO.md`（P2-1..P2-119）。
   - 无剩余功能缺口（P2-101 已补齐：全部生成页签接入标签块与 lint 徽标）。
   - 发布：`scripts/build-exe.ps1 -SkipDistSync` → `ComfyUI-XYZ-Web.exe`；回滚：运行源项目 Go 版 exe。

---

## 10. 参考文档

- [RUST_REWRITE_PLAN.md](./RUST_REWRITE_PLAN.md)：完整评估 + 方案 + 模块映射 + 阶段摘要 + 验证/风险。
- [PORTING_ROADMAP.md](./PORTING_ROADMAP.md)：**从零到完全运行的切片级执行手册**（DoD、前置环境、S0/S1/S2/S3 每切片输入/产出/验收、夹具清单、新会话执行协议）。
- [UI_MIGRATION_PLAN.md](./UI_MIGRATION_PLAN.md)：**UI 迁移方案**（布局骨架与尺寸、设计令牌、组件映射、16 页签 UI 拆解、组件清单与切片归属、视觉近似项、UI 切片验收、IME/可访问性/内存验证）。
- [ARCHITECTURE_DECISIONS.md](./ARCHITECTURE_DECISIONS.md)：**ADR 与工程规范**（15 条决策、依赖清单、线程/状态/事件、错误约定、风险登记表、未决问题）。
- [ROUTE_CONTRACT.md](./ROUTE_CONTRACT.md)：**HTTP 路由契约**（主应用/外置图片服务/NoobAI 服务/代理/ComfyUI 客户端/静态缓存/端口）。
- [DATA_SCHEMA.md](./DATA_SCHEMA.md)：**数据文件 schema**（ui-state 全部 key、prompts/notes/launcher/wildcards/wallpapers/window/noobai、兼容性检查清单）。
- [FILE_MAP.md](./FILE_MAP.md)：**源文件 → Rust 目标全量映射**（Go / TS 中间件 / lib / hooks / components / 测试夹具 / 内置数据）。
- [TEST_MIGRATION.md](./TEST_MIGRATION.md)：**Go 测试 → Rust 测试逐条映射**（21 文件 / 125 条）。
- 源项目 `README.md` / `CHANGELOG.md` / `docs/待办与遗留事项.md`：功能与历史细节。
- 源项目 `docs/归档文档/任务书/任务书-Go单文件exe.md`：Go 单文件 exe 的原始设计与偏差记录。
- `F:\demo\comfy-manager-rs\docs\`：同机 Rust egui 重构先例（方案、交接、差异、审计）。
