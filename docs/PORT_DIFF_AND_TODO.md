# 移植差异与待办（视觉 / 行为近似项）

> 记录 Rust 版与 Go + React 原版之间**有意为之的近似**与**待补齐项**；功能/布局/数据格式/HTTP 契约不变是硬约束，本文件只记视觉与实现层面的差异。
> 配套：[UI_MIGRATION_PLAN.md](./UI_MIGRATION_PLAN.md) §6 · [VISUAL_GATE.md](./VISUAL_GATE.md) · [PORTING_ROADMAP.md](./PORTING_ROADMAP.md)

## 1. 视觉近似项（S0.5 起）

| # | 项 | 原版（React/CSS） | Rust 版 | 影响 | 计划 |
|---|---|---|---|---|---|
| V1 | 字体渲染 | 浏览器子像素抗锯齿 + Inter 首选 | egui 灰度抗锯齿 + 微软雅黑（系统无 Inter 时） | 字形边缘略粗/略细，文本宽度 ±1–2px | 可接受；S2.1 评估内置 Inter 子集 |
| V2 | 阴影 | CSS `box-shadow` 多层模糊 | egui `Shadow` 单层近似 | 卡片/弹窗阴影略平 | S2.1 调参 |
| V3 | 毛玻璃 | `backdrop-filter: blur()` 实时背景模糊 | 壁纸预模糊纹理 + 半透明填充（单次模糊） | 壁纸模式下玻璃质感近似 | S2.1/S2.20 |
| V4 | 动画/过渡 | CSS transition/keyframes（14 个） | `animate_*` 插值近似；减少动效开关 | 时长/缓动略有差异 | 逐页签补齐 |
| V5 | 图标栅格化 | 浏览器 SVG 矢量渲染 | resvg 48px 栅格 → 图集 → 线性缩放 | 大尺寸图标（>32pt）略软 | 需要时提高单元尺寸 |
| V6 | 顶栏动作组 | 圆角胶囊容器 + 内嵌按钮 | 同结构，1px 边框/间距近似 | 差异像素约 8.8% | S2.2 精修 |
| V7 | 输入框/按钮圆角与内边距 | CSS 精确值 | 8px/10px 近似，内边距 ±2px | 表单行高略有差异 | S2.1 对齐令牌 |
| V8 | 滚动条 | 自定义细滚动条（4–8px） | egui 默认滚动条（原型隐藏） | 视觉差异 | S2.1 自绘 |
| V9 | 响应式断点 | 1560/1280/1200/1180/1120/1100/980/900/760/700 | 原型仅实现 1280 单栏堆叠 | 中间宽度布局未细分 | S2.2 补齐 |

## 2. 行为/功能待补齐（按切片）

| # | 项 | 现状 | 计划切片 |
|---|---|---|---|
| B1 | 侧栏折叠动画（220↔64，0.3s） | 原型瞬时切换 | S2.2 |
| B2 | 数字键 1–9 切页、Ctrl+↑/↓ 权重、空格摇奖 | 未实现 | S2.2+ |
| B3 | 中文 IME 实机验证 | 未验证 | S2.2（微软拼音） |
| B4 | 壁纸四层玻璃 / 主题面板 / 预置主题切换 | 仅内置明暗 + 4 套预置令牌 | S2.20 |
| B5 | DWM 标题栏跟随主题 | S1.0 已实现（`dwm::load_persisted_appearance` + `apply`，窗口显示前着色）；主题切换实时更新待 S1.2/S2.20 | S1.2 / S2.20 |
| B6 | 窗口尺寸/位置记忆、单实例、DPI Per-Monitor V2 | S1.0 已实现（外框尺寸记忆 + 主屏 95%/92% 钳制 + 居中、命名互斥体 + MessageBoxW、DPI V2→System 降级） | S1.8 补测试 |
| B7 | 外置图片管理页 / 手机页 | 保留为服务端网页 | S2.23 |
| B8 | 全部 16 页签功能 | 仅默认生图外壳静态原型 | S2.4–S2.22 |

## 3. Phase 1（WebView2 壳）差异与待办（S1.0 起）

| # | 项 | 现状 | 计划切片 |
|---|---|---|---|
| P1-1 | exe 图标 | S1.9 已用 `tauri-winres` 0.3.7（`crates/xyz-app/build.rs` + `appicon.ico`）嵌入图标资源，release exe 7/7 帧字节校验通过（Go 用 `rsrc`） | 已对齐（S1.9） |
| P1-2 | `--web` banner | S1.8 已打印局域网地址（`xyz-platform::net::lan_addresses`，同机实测 4 条与 Go 一致） | 已对齐（S1.8） |
| P1-3 | `window.openExternal` 注入 | Rust 始终注入（Go 仅在图片服务 URL 非空时 `Bind`）；Rust 侧仍只放行 `http://127.0.0.1:` / `http://localhost:`。S1.3 复核：图片服务在桌面/浏览器模式都会启动（`image_service: true`），`/xyz/images/service` 返回真实地址，始终注入可接受 | 已复核 |
| P1-4 | WebView2 创建失败降级 | S1.8 已对齐 Go：降级浏览器模式时 `open_browser=false`（不自动开浏览器） | 已对齐（S1.8） |
| P1-5 | 未实现路由 | S1.2–S1.7 已补齐全部后端路由（本地数据/图片管理器/示例图/代理/手机/NoobAI） | 已对齐 |
| P1-6 | 宿主内存 | S1.12 复核：桌面空载 15 s 宿主 16.9 MB WS / 9.3 MB Private（启动 4 s 后 `SetProcessWorkingSetSize(-1,-1)` 修剪文件映射页，私有内存不变）；进程树 599.9 / 338.4 MB（Go 734.1 / 506.4）；加载 NoobAI 索引后宿主 61.4 / 49.8 MB | 已达标（S1.12） |
| P1-7 | Go 壳测试移植 | S1.8 已移植 `winstate_test.go`（`window::load_window_size`）与 `TestAttachAndDetachDetection`（`dwm`）；`winchrome` 的 `ParseHex`/`ColorRef`/no-op 用例已在 S1.2 覆盖 | 已对齐（S1.8） |
| P1-8 | 前端产物同步 | `assets/dist` 是源项目 `desktop-source/dist` 的副本（64 MB，3214 文件），由 `scripts/build-exe.ps1` 自动 `robocopy /MIR` 同步 | 每次前端变更后重跑 |
| P1-9 | 窗口尺寸语义 | 已按 Go 外框语义换算（tao `with_inner_size` + 边框差值）；`window-state.json` 仅在尺寸变化时写入（与 Go 一致） | 已对齐 |
| P1-10 | `/comfy/*` 归属 | 反代与 WS 透传当前在 `xyz-server::proxy`（原计划 `xyz-comfy::proxy`） | S1.5 评估迁移 |
| P1-11 | JSON 语法错误文案 | 非法 JSON 的 500 错误文案来自 `serde_json`（如 `key must be a string at line 1 column 2`），Go 版来自 `encoding/json`；状态码与 `{success:false,error}` 结构一致，前端不会发送非法 JSON | 可接受；如需逐字对齐再映射 |
| P1-12 | `.js` 内容类型 | Go 版在 Windows 经注册表返回 `application/javascript`（内置表为 `text/javascript; charset=utf-8`）；Rust 固定 `application/javascript` 以对齐本机 Go 输出 | 已对齐（S1.1 对拍 22/22） |
| P1-13 | 静态目录列表 / 多段 Range | S1.1 已对齐 Go：目录无 `index.html` 输出 Go 风格列表；多段 Range 输出 `multipart/byteranges`（边界随机，格式/长度一致） | 已对齐 |
| P1-14 | 壁纸 `ServeContent` 子集 | `GET /xyz/theme/wallpaper/<ref>` 已实现 HEAD / 单段 Range / 416 / `Last-Modified`；多段 Range 忽略回 200 全量，`If-Modified-Since` / `If-Range` 未实现（前端只当图片加载，不发这些头） | 可接受 |
| P1-15 | 壁纸 404 头 | 对齐 Go：先设 `Content-Type`/`Cache-Control` 再 `SendJSON`，404 保留 `Cache-Control: private, max-age=31536000, immutable` | 已对齐 |
| P1-16 | `fsBrowse` 错误文案 | 常见 Windows 错误码（2/3/5/267）映射为 Go 的英文 `zerrors_windows.go` 文案（Rust `io::Error` 默认是系统 UI 语言）；其余错误码回退为去掉 `(os error N)` 的本地化消息 | 常见路径已对齐 |
| P1-17 | `anima/image` 上游网络错误文案 | 连接失败/超时的 502 `error` 来自 `reqwest`（Go 来自 `net/http`），状态码与结构一致；白名单/重定向/非图片/超 20 MB 文案逐字对齐 | 可接受 |
| P1-18 | 窗口外观 web 模式 | 对齐 Go：`Chrome == nil` 时 GET 恒返回零值外观、POST 不落盘（TS stub 会记住 lastAppearance） | 已对齐 Go |
| P1-19 | 启动器图标提取失败文案 | PowerShell 脚本与 Go 相同；失败时 `图标提取失败: exit status N: <输出>`（Go 的 `%v` 为 `exit status N`） | 已对齐 |
| P1-20 | 外置页面 `Content-Length` | Rust 显式设置 `Content-Length`；Go `serveApp` 的 `w.Write(data)` 对 2058 字节 body 走 chunked（无 `Content-Length`）。状态码/头/正文一致，仅传输编码不同 | 可接受 |
| P1-21 | 回收站注入 | `xyz-server::imagemgr::RecycleBin` trait 解耦平台；`xyz-app` 注入 `xyz-platform::recycle`（`SHFileOperationW`）。未注入时（单测 / `build_router` 测试）按非 Windows 语义逐条报错「仅 Windows 支持回收站」，绝不降级永久删除 | 已对齐（`xyz-app` 两种模式都注入） |
| P1-22 | 回环校验 | 依赖 `ConnectInfo<SocketAddr>`（`serve()` 改用 `into_make_service_with_connect_info`）；缺失对端地址时 fail-closed 403（Go `httptest` 默认 192.0.2.1 也是非回环） | 已对齐 |
| P1-23 | JSON 字段顺序 | `ImageEntry`（name/size/mtime）与 `FailedFile`（path/error）用 `serde_json::to_string` 手拼外层排序 JSON，保留结构体字段顺序（`json!` 会把结构体转成 BTreeMap 排序） | 已对齐（对拍 47/47） |
| P1-24 | `os` 错误文案 | `xyz-server::gopath` 映射 Go 英文 errno（2/3/5/32/33/80/112/123/145/183/206/267），`open`/`remove`/`mkdir`/`readdir` 文案与 Go 一致；`ImageService` 用独立线程 + current-thread tokio runtime（Go 用 goroutine） | 已对齐 |
| P1-25 | 416 响应头 | 对齐 Go 1.26 `serveError`：416 清掉 `Cache-Control`/`ETag`/`Last-Modified`/`Content-Encoding`，仅 noOverlap 带 `Content-Range: bytes */N` | 已对齐 |
| P1-26 | 子树路由 | 主路由补 `/api/ui-state/{*rest}`（Go 注册 `/api/ui-state/` 子树）；`/xyz/images/{config,browse,file,delete}` 补尾斜杠与 `{*rest}` 子树匹配（`/service` 仅精确路径，与 Go 一致） | 已对齐 |
| P1-27 | `send_error_for` 语义 | 改为对齐 Go `SendError`：仅 `BodyError::TooLarge`（413）与 `StatusError` 覆盖状态码，其余（含 JSON 语法错误）用 fallback；imagemgr 用 fallback 400，其余路由仍 500（行为不变） | 已对齐 |
| P1-28 | `force-download` 的 `result` | Go `waitActive` 存在竞态：任务结束时 `runDownloadJob` 先清空 `active`，`waitActive` 下一轮读到 `active == nil` 就返回空 `results`，所以 Go exe 的 `result` 实际几乎总是 `{}`；Rust 在任务结束时保留 `last_results`，确定性返回每个模型的 `DownloadResult`（字段顺序与 `files`/`errors` 的 `null` 语义与 Go 结构体一致；前端只读 `success`/`error`，不依赖 `result`）。对拍脚本对 `result` 归一化后 49/49 一致 | 有意改进（对齐 TS SSOT 与 Go 意图） |
| P1-29 | `comfy_get_json` 错误文案 | 网络/DNS/JSON 解析错误文案来自 `reqwest`/`serde_json`（Go 来自 `net/http`/`encoding/json`）；状态码与 `{success:false,error}` 结构一致；非 200 文案 `<endpoint> <status>: <body 前 200 字节>` 逐字对齐；非对象 JSON 文案 `json: cannot unmarshal <kind> into Go value of type map[string]interface {}` 对齐 | 可接受（与 P1-11 同类） |
| P1-30 | `assert_public_media_host` 文案 | 私网拦截 `Blocked media host resolving to a private address: <host> → <ip>` 逐字对齐（IPv4-mapped IPv6 归一化为点分 IPv4）；DNS 失败 `DNS lookup failed for <host>: <err>`（Go 的 `%w` 为 `lookup <host> on <server>: ...`）；10 s 超时 | 可接受 |
| P1-31 | 静态兜底未知尾斜杠路径 | S1.1 误实现为 301 `../<base>`；S1.4 对拍发现 Go `FileServer` 对不存在的尾斜杠路径返回 404 `404 page not found\n`（`path.Clean` 后 Open 失败），已修正并补单测；`/xyz/example-image-files/`、`/xyz/lora/extract-metadata/` 因此与 Go 一致落到静态 404 | 已对齐（S1.4 修正） |
| P1-32 | `os.Stat` 错误文案 | Go 在 Windows 的 `os.Stat` 错误 op 是 `GetFileAttributesEx`（不是 `stat`）；示例图文件 500 文案已对齐为 `GetFileAttributesEx <path>: The system cannot find the file specified.` | 已对齐（对拍 49/49） |
| P1-33 | HTTPS 支持 | `reqwest` 启用 `native-tls`（Windows `schannel`）：修复 S1.2 `/xyz/anima/image` 之前无 TLS 的问题，并支持示例图从 civitai 等 HTTPS 源下载；实测 `/xyz/anima/image?url=https://cdn.donmai.us/` 返回上游 403（TLS 握手成功） | 已修复（S1.4） |
| P1-34 | 示例图路由注册 | 与 Go 一致：`/xyz/lora/extract-metadata`、`/xyz/example`、`/xyz/example-images`、`/xyz/example-image-files` 仅精确路径；`/xyz/example/` 与 `/xyz/example-images/` 为子树（`{*rest}`）；`/xyz/example-images/file/*` 在子树内由 `serve_example_file` 处理 | 已对齐 |
| P1-35 | 反代归属 | `xyz-server::proxy` 迁入 `xyz-comfy::proxy`（`xyz-server` 以 `pub use xyz_comfy::proxy` 兼容旧路径）；`ComfyProxy::call` 用 8 s 超时 client 对齐 Go `http.Client{Timeout: 8s}`；`AliyunProxy` 目标默认 `https://mt.cn-hangzhou.aliyuncs.com`（`AppConfig.aliyun_url` 可覆盖，仅测试用） | 已对齐（对拍 17/17） |
| P1-36 | 尾斜杠重定向 | Go `ServeMux` 对 `/comfy`、`/proxy/aliyun`（注册了 `/x/` 子树）返回 307 + `Location: /x/`（保留查询串），GET/HEAD 带 `text/html; charset=utf-8`，GET 带 `<a href="...">Temporary Redirect</a>.\n\n`；Rust 以 `slash_redirect_handler` 逐字对齐（含 HTML 转义） | 已对齐（对拍 17/17） |
| P1-37 | `DELETE /comfy/api/queue` JSON 归一化 | 对齐 Go：非对象 JSON（数组/字符串/数字/布尔/非法）→ 400 `队列请求不是合法 JSON`；对象重新序列化（键排序、紧凑）；`null` 转发 `null`；`POST /comfy/api/queue` 非法 JSON 原样转发 | 已对齐（对拍 17/17） |
| P1-38 | 手机生图详情/成图路径 | Go 与 TS 均把 `/api/mobile/gen/<segments[3]>` 当任务 id（`/api/mobile/gen/<id>`、`/api/mobile/gen/<id>/image/<index>`）；前端 `MobileGenPanel` 调用 `/api/mobile/gen/tasks/:id` 在 Go 与 Rust 下都返回 404 `任务不存在`（源项目既有前后端不一致）。Rust 按 Go 语义实现（ROUTE_CONTRACT 同），未擅自加别名；如需修复应同时改源项目前端与后端 | 已对齐 Go（记录源项目既有问题） |
| P1-39 | 手机联动网络/JSON 错误文案 | `DoJSON` 的网络/JSON 解析错误文案来自 `reqwest`/`serde_json`（Go 来自 `net/http`/`encoding/json`）；业务错误文案（`ComfyUI 请求失败（<url> → <status>）`、`上传图片到 ComfyUI 失败（…）`、`无法连接 ComfyUI（/object_info 不可达）`、`ComfyUI 未返回 prompt_id`、`ComfyUI 执行失败`、`识别超时（180 秒内未完成）`、`识别完成但未解析到 tags`、`生成完成但未解析到图片`、`生成超时（300 秒内未完成）`、`读取成图失败（…）`、`任务不存在`、`成图不存在（任务可能尚未完成）`、`排队任务已达上限（N），请稍后再试`、`提示词不能为空`、`提示词过长（上限 4000 字符）`、`请求体必须是合法 JSON`、`请求体过大`、`params 字段必须是合法 JSON`、`缺少图片字段（image）`、`图片大小需在 1B ~ 20MB 之间`、`图片过大，上限 20MB`、`请求必须为 multipart/form-data`）逐字对齐 | 已对齐（对拍 31/31） |
| P1-40 | `LanIP` 实现 | `xyz-platform::net::lan_ip` 用 `GetAdaptersAddresses` 枚举已启用非回环网卡 IPv4，再走 `xyz_core::mobile::pick_lan_ip`（与 Go `net.Interfaces` + `PickLanIP` 规则一致；网卡枚举顺序可能不同，同机实测一致）；`xyz-server` 未注入时用 UDP connect 兜底（测试用） | 已对齐（同机实测 192.168.13.1） |
| P1-41 | `negativePrompt` 截断 | 与 Go 一致按字节截断到 4000，可能切开 UTF-8 多字节字符：Rust 用 `from_utf8_lossy` 产出 U+FFFD（与 Go JSON 编码无效字节的行为一致） | 已对齐 |
| P1-42 | SSE 心跳与断开清理 | Go 用 goroutine + ticker + `r.Context().Done()`；Rust 用后台线程每 20 s 向无界 channel 广播 `: heartbeat\n\n`，客户端断开后由发送失败在广播/心跳时清理；首帧 `retry: 3000\n\n` 与事件格式 `event: task-updated\ndata: <json>\n\n` 逐字对齐 | 已对齐（对拍 31/31） |
| P1-43 | NoobAI JSON 错误文案 | `请求格式无效: <err>` 中的 `<err>` 来自 `serde_json`（如 `invalid type: string "abc", expected i64`），Go 来自 `encoding/json`（如 `json: cannot unmarshal string into Go struct field Settings.seed of type int`）；状态码与 `{ok:false,error}` 结构一致，前端只展示错误文本；对拍脚本对 `请求格式无效` 前缀做归一化 | 可接受（与 P1-11 同类） |
| P1-44 | `artist_index` 同 post_count 排序 | Go `ArtistIndexRows` 由 map 迭代 + 不稳定排序得到，同 `post_count` 顺序不确定（Go 自身多次运行也不同）；Rust 按 `(post_count desc, tag asc)` 确定性排序。影响 `roll` 的 `artist_pick` + `scope=all` 与 `artist_search?scope=all&sort=hot` 的同分项顺序；对拍对 `roll artist pick all` 只比结构、对 `artist_search all hot` 归一化排序 | 有意改进（确定性） |
| P1-45 | `artist_thumb` 磁盘缓存响应头 | Go 磁盘缓存分支走 `http.ServeFile`（带 `Last-Modified`/`Accept-Ranges`/`Content-Length`）；Rust 直接返回 `image/webp` + `Cache-Control: public, max-age=31536000, immutable` + body（无 `Last-Modified`/`Accept-Ranges`）。前端只当图片加载，无影响 | 可接受 |
| P1-46 | NoobAI 静态资源 MIME 表 | `mime_by_ext` 按本机 Go `mime.TypeByExtension` 探测值（`.js` → `application/javascript`、`.css` → `text/css; charset=utf-8`、`.html`/`.htm` → `text/html; charset=utf-8`、`.webp`/`.json`/`.svg`/`.png`/`.ico`/`.txt`）；未列出的扩展名回退 `application/octet-stream`（Go 会查注册表） | 已对齐（对拍 177/177） |
| P1-47 | `gen/open-images` 打开方式 | `open_url` 通过 `AppConfig` 注入（测试 mock；`xyz-app` 注入 `xyz_platform::shell::open_external_local`，仅放行 127.0.0.1/localhost）；未注入时返回 `打开图片管理失败: 未配置打开方式`；打开失败文案 `打开图片管理失败: <err>`（`<err>` 来自平台/注入实现，Go 为 `ShellExecute` 错误） | 已对齐（Rust 集成测试覆盖 mock/失败/未配置） |
| P1-48 | safetensors 读取错误文案 | `读取失败：<io err>` / `不是有效的 safetensors 文件` / `表头长度异常` / `表头读取不完整` / `表头不是合法 JSON` 逐字对齐 Go；`<io err>` 来自 Rust `std::io::Error`（Go 为 `open <path>: ...`） | 可接受 |
| P1-49 | NoobAI 索引懒加载 | Go 启动即加载全量角色/画师索引；Rust 懒加载（`OnceLock`，首次 `health`/搜索/`roll` 需要时加载），`/api/health` 会触发加载以保证 counts 与 Go 一致；启动后未访问 NoobAI 面板时宿主内存显著更低（Rust 29.5 MB WS / 5.9 MB Private vs Go 87.7 / 111.9 MB；加载索引后 Rust 72.0 / 46.4 MB） | 有意改进（内存） |
| P1-50 | 路径清理重定向状态码 | Go 1.26 exe 对 `/api//health`、`/js/../index.html` 返回 **307 Temporary Redirect**（GET 带 `text/html; charset=utf-8` + `<a href="...">Temporary Redirect</a>.\n\n`，POST 空 body 无 `Content-Type`，保留查询串）；Rust `clean_path_middleware` 逐字对齐（含 HTML 转义） | 已对齐（对拍 177/177） |
| P1-51 | `gen/start` 竞态与慢生成 | Go 的 gen job 在 mock 立即返回 history 时几十毫秒完成；Rust 用 `tokio::spawn` 在 current_thread runtime 上运行，时序略有差异；对拍脚本移除「立即再 start」竞态步骤，「正在生成中」与 interrupt 由 Rust 集成测试用慢 mock 覆盖 | 已对齐（集成测试覆盖） |
| P1-52 | `artist_search` 空结果 `artists: null` | Go 在 `q != ""` 且无命中时 `hits` 为 nil 切片 → `null`；Rust 用 `Option<Vec<&Artist>>` 对齐（有 style 过滤时 Go 的 `filtered` 非 nil → `[]`） | 已对齐（对拍 177/177） |

| P2-1 | 壁纸毛玻璃 | CSS `backdrop-filter: blur()` 实时模糊 → 壁纸加载时降采样 4× + 两次盒式模糊（单次预模糊纹理，GPU 双线性放大）；`saturate(1.12)` 未实现；四层（壁纸+压暗 / `wallpaper-base` / `surface-glass` / `surface-solid`）令牌与派生公式逐项对齐 `derivePaletteVars` | 近似（记录） |
| P2-2 | 阴影/渐变 | `box-shadow` 用 egui `Shadow`（模糊半径近似）；品牌图标渐变用纯 accent 填充 + 边框近似；`linear-gradient` 未做 | 近似（记录） |
| P2-3 | 标题栏取色 | `deriveWindowAppearance` 的壁纸顶部条带取样：原生 UI 取图片顶部 5% 高、中间 60% 宽的平均色（未按 fit 映射视口条带）；其余（topbar alpha 合成、对比度选字色、border 色、windowChrome 关闭复位）逐项对齐 | 近似（记录） |
| P2-4 | 主题切换动画 | CSS View Transition 圆形扩散未实现（直接切换）；`prefers-reduced-motion` 未接系统设置 | 近似（记录） |
| P2-5 | 图片格式 | 原生解码 png/jpeg/webp/gif（首帧）；avif 壁纸与视频预览（LoRA 示例视频）不解码，后续切片以占位/外部打开处理 | 近似（记录） |
| P2-6 | 字体 | 微软雅黑 mmap（Regular/Bold）+ Segoe UI + Consolas；未内置 Noto Sans SC 子集兜底（目标机缺雅黑时回退 egui 内置字体）；字形图集按 egui 默认增长 | 近似（记录） |
| P2-7 | 顶栏连接状态文案 | 原生 UI 显示 `在线 {version}`（与 React 源码一致）；基线截图未显示版本文字（采集时 mock 差异），以源码为准 | 可接受 |
| P2-8 | 主题面板（S2.2 过渡版） | S2.2 仅提供明暗切换 + 主题库切换；调色板编辑 / 壁纸上传与 URL / 标题栏模式 / 主题复制删除在 S2.20 补齐 | 待 S2.20 |

| P2-9 | 预设导出/导入 | 原生 UI 用剪贴板（导出复制 JSON、导入读剪贴板文本）替代浏览器文件下载/上传；JSON 结构（`{version, exportedAt, presets}`）与前端一致 | 近似（记录） |
| P2-10 | 参考图上传 | `rfd` 原生文件对话框 → multipart 上传 `/comfy/api/upload/image`；局部重绘遮罩编辑器（MaskEditorModal）与拖放上传未迁移（S2.4 仅整图/裁剪/拉伸） | 待补（遮罩编辑器） |
| P2-11 | 输出面板「作为输入图」/对比 | 结果画廊 + 预览 + 灯箱已迁移；「作为输入图」下拉与「对比基础图像」按钮待后续切片（S2.5+ 面板联动时补） | 待补 |
| P2-12 | 预设应用校验 | 前端 `applySnapshot` 会校验 checkpoint 是否在可用列表并保留当前模型；原生 UI 直接反序列化快照（checkpoint 不在列表时仍写入，ComfyUI 提交会报错） | 近似（记录） |
| P2-13 | 生成进度条 | WS 进度/预览帧/中断/失败与前端同源；`executed` 节点的中间结果合并（多节点文本）未做，统一以 history 解析结果为准 | 近似（记录） |
| P2-14 | 图片加载 | 输出图经 `/comfy/api/view` 后台线程拉取 → `xyz-media` 解码 → 128 MB LRU 纹理缓存；无磁盘缓存 | 近似（记录） |
| P2-15 | 记事本正文编辑 | 前端 `RichTextEditor`（contenteditable HTML）→ 原生端纯文本 `text_area`；已有笔记中的 HTML 内容原样显示/保存（不解析标签），新建笔记保存为纯文本 | 近似（记录） |
| P2-16 | 记事本离开落盘 | 前端 `beforeunload` 用 `sendBeacon` 兜底；原生端在切换页签时立即保存，进程被强杀时 2s 防抖窗口内的末次编辑可能丢失 | 近似（记录） |
| P2-17 | 记事本附件图 | `rfd` 选图（单张/多选逐张压缩）→ `xyz-media::compress_data_url`（最长边 400px JPEG q72）；拖放上传未迁移；缩略图/预览纹理随当前笔记保留（≤6 张，约 3.8 MB） | 近似（记录） |
| P2-18 | 输出图「保存到笔记」 | 前端 `handleSaveImageToNote`（把输出图 URL 写入新笔记）未接入原生输出面板；可在后续切片补 | 待补 |
| P2-19 | 转盘「应用」目标模板 | 前端可应用到默认/多人/高清/Anima 四个模板；原生端目前仅「默认生图」已迁移（追加正向提示词并去重），其余目标提示「尚未迁移」 | 待补（随 S2.5–S2.7） |
| P2-20 | 转盘词库内存 | 进入转盘页签时懒加载内置词库（约 1.7 万条，仅保留候选字段 text_en/text_zh/category/scope）并常驻；未做退出页签释放 | 近似（记录） |
| P2-21 | 转盘减少动效 | 前端 `prefers-reduced-motion` 时跳过动画；原生端固定 3.2s / 1.8s 动画 | 近似（记录） |
| P2-22 | 转盘扇区编辑草稿 | 分类/手填词输入保留原始文本草稿（`drafts`），失焦后不清理（前端失焦清草稿）；行为等价 | 近似（记录） |
| P2-23 | 主题壁纸拖放 | 前端 WallpaperEditor 支持拖放上传；原生端仅 `rfd` 文件对话框选择（≤20MB，multipart 字段 `image`） | 近似（记录） |
| P2-24 | 主题壁纸预览 | 前端用 `<img>` 显示原图；原生端复用当前已加载的（可能预模糊的）壁纸纹理做缩略预览 | 近似（记录） |
| P2-25 | 主题标题栏自定义色 | 取色器 + hex 文本输入直接写入 `captionColor`（不做格式校验，非法值由 `derive_appearance` 回落）；前端同样直接写入 | 近似（记录） |
| P2-26 | 主题面板尺寸 | 原生弹窗 880px 宽、固定 470px 内容高度（内部滚动）；前端为响应式 `.theme-modal` | 近似（记录） |
| P2-27 | 完成提醒 | 原生端不弹系统通知（浏览器 Notification API 无对应）；完成时应用内 toast + 按「提示音」开关调用 `MessageBeep`；「仅后台提醒」设置仅持久化不生效（原生窗口无页面可见性概念） | 近似（记录） |
| P2-28 | 欢迎弹窗链接 | 点击插件/模型条目用系统默认浏览器打开 URL（`ShellExecuteW`）；前端为 `<a target="_blank">` | 近似（记录） |
| P2-29 | 错误边界 | React ErrorBoundary → 原生 `XyzApp::ui` 用 `catch_unwind` 包裹渲染，出错显示兜底卡片（重试 / 重新加载界面）；panic 仍会打印到 stderr | 近似（记录） |
| P2-30 | 启动器图标 | 内置 13 个图标 + `.exe` 提取的 data URL 图标（单张纹理缓存）；拖放/双击运行已支持（列表行双击 = 启动） | 近似（记录） |
| P2-31 | 高清修复预设条 | 原生端提供下拉 + 应用/保存/删除（target=highres，存 `comfyui_presets`）；改名/导出/导入在默认生图页签的预设条里操作（共享同一列表） | 近似（记录） |
| P2-32 | 高清修复图生图 | 仅启用开关 + 参考图上传 + 拉伸/裁剪选择；局部重绘遮罩编辑器与降噪滑块（基础降噪在表单中）未迁移 | 近似（记录） |
| P2-33 | 高清修复基础表单 | 无宽高预设下拉/翻转按钮/通配符助手；LoRA 列表为紧凑行（启用/名称/强度/CLIP/移除） | 近似（记录） |
| P2-34 | 高清修复修复面板 | 5 个修复面板按开关显示，字段与前端一致（检测器/guide/max/steps/cfg/denoise/阈值/扩张/羽化/裁剪系数/采样器/调度器/独立提示词）；未做折叠 | 近似（记录） |
| P2-35 | NoobAI 抽取入口 | 前端在页签内用 `<iframe>` 嵌入 NoobAI 服务页面并 postMessage 同步主题；原生端不内嵌 WebView（避免重新引入 WebView2 内存），改为状态卡 + 系统浏览器打开 `?theme=dark|light` + 复制地址；NoobAI 服务页面与接口本身不变 | 近似（记录） |
| P2-36 | 文字特效预览画布 | 原生自绘近似（棋盘格/背景色/文字颜色/对齐/旋转/阴影/准星拖拽定位）；渐变、描边、发光与 60 项装饰图形在预览中不渲染，仅作为参数传给 ComfyUI 的 DrawTextAdvanced 节点；空文本时预览显示占位「文字预览位置」 | 近似（记录） |
| P2-37 | 手写板 | 画笔/橡皮/粗细/不透明度/颜色/撤销（上一笔）/清空 + 指针绘制；未迁移移动/缩放工具、多步历史撤销、已上传手写层回显（打开为空白画板）；导出 PNG 与前端同规则（彩图黑底彩字 / mask 白字黑底，固定名 `xyz_handwriting.png`/`xyz_handwriting_mask.png`，overwrite=true） | 近似（记录） |
| P2-38 | 自动水印 | `drawText.watermark` 字段原样保留并随 `comfyui_default_params` 往返；水印弹窗（输出灯箱里的 WatermarkModal：前端叠加 + 烙入双图上传）随输出灯箱切片迁移 | 待迁移（记录） |
| P2-39 | 文字页签底部按钮 | 默认生图/高清直接走对应页签当前参数（与前端 onRunDefault/onRunHighres 一致）；多人/Anima 模板未迁移（S2.5/S2.7），点击提示 toast | 近似（记录） |
| P2-40 | 字体下拉 | `Options.fonts` 来自 `/comfy/api/object_info/DrawTextAdvanced` 的 `font` 枚举，离线回落 `["default"]`；列表为空时退化为文本输入 | 近似（记录） |
| P2-41 | 多人画布 | 自绘 mask 区域（填充/边框/名称/四角手柄/重叠虚线区/重叠计数），支持拖拽移动与四角缩放（坐标 round 4 位）；未迁移 feather 内阴影预览与缩放控制（固定 100%） | 近似（记录） |
| P2-42 | 多人角色面板 | 角色标签/启用/名称/颜色/角色 prompt/权重/feather/融合模式/x/y/w/h/平衡权重/复制角色/删除；未迁移角色拖拽排序 | 近似（记录） |
| P2-43 | 多人基础表单 | 与默认/高清同款紧凑 3 列表单（大模型/宽高/批量/Seed/Steps/CFG/采样器/调度器/降噪/前缀/反向提示词/LoRA 列表）；无提示词侧栏/通配符助手/提示词 lint | 近似（记录） |
| P2-44 | 多人预设条 | 应用/保存/删除（target=multi，存 `comfyui_presets`）；改名/导出/导入在默认生图页签预设条操作 | 近似（记录） |
| P2-45 | Anima 基础表单 | 模型栈（UNET/CLIP/CLIP 类型/VAE 下拉，离线时退化为文本输入）+ 3 列基础表单 + 正反向提示词 + LoRA 列表；无提示词侧栏/通配符助手/提示词 lint | 近似（记录） |
| P2-46 | Anima 图生图 | 参考图上传（rfd）+ 缩放策略/裁剪位置/缩放方式/重绘强度；未迁移拖放上传与参考图缩略图预览 | 近似（记录） |
| P2-47 | Anima 修复面板 | 5 个修复面板按阶段开关显示（检测器/guide/max/steps/cfg/denoise/阈值/扩张/羽化/裁剪系数/采样器/调度器/独立正向提示词）；sam_* / noise_mask_feather / tiled_* / inpaint_model 等高级字段按默认值写入工作流，未在界面暴露 | 近似（记录） |
| P2-48 | Anima 词库/造型台按钮 | 底部「词库」切到 Anima 词库页签（S2.15）、「造型台」切到造型台页签（S2.16） | 完成 |
| P2-49 | Anima 通配符 | 与前端一致：Anima 工作流只展开 `{a|b}` 动态提示词，不展开 `__wildcards__`（前端 `buildAnimaPrompt` 不传 registry）；开启「通配符节点」阶段时生成 `ImpactWildcardProcessor` | 近似（记录） |
| P2-50 | Anima 预设条 | 应用/保存/删除（target=anima，存 `comfyui_presets`）；改名/导出/导入在默认生图页签预设条操作 | 近似（记录） |
| P2-51 | 三视图 LoRA 检索 | 进入页签时 GET `/comfy/api/lm/loras/list?page=1&page_size=100&sort_by=name&search=sheet&fuzzy_search=true&fuzzy=true`，空结果再按 `folder=AnimaLora/三视图` 兜底；失败降级为按相对路径挂载；「重新检索」手动重试（与 `useSheetLora` 一致） | 近似（记录） |
| P2-52 | 三视图参考图 | rfd 选图上传 `/comfy/api/upload/image`（type=input overwrite=true）；启用参考图且当前模式重绘 >0.95 时自动下调到 0.6 并 toast；未迁移拖放上传与参考图缩略图预览 | 近似（记录） |
| P2-53 | 三视图高级区 | Anima 高级与 SDXL 修复在 TS 为 `<details>` 折叠区，Rust 改为常显卡片；Anima 档位预设/放大模型/放大①②百分比/阶段 pills（隐藏 img2img/wildcardNode/saveImage）；SDXL 6 个修复开关 + 放大方法/倍率/高修步数/CFG/重绘/同步 seed + 5 个修复面板（复用 Anima 的 detailer_panel，sam_* 等高级字段按默认值写入工作流） | 近似（记录） |
| P2-54 | 三视图提示词预览 | 只读文本 + 复制按钮（`ctx.copy_text`）；未迁移 `CopyableTextarea` 自动高度、提示词侧栏/通配符助手/lint | 近似（记录） |
| P2-55 | 三视图底部按钮 | 开始生成走 `build_sheet_prompt`（Anima → `build_anima_prompt`；SDXL 修复全关 → `build_default_prompt`，任一开启 → `build_highres_prompt`；loraRef 用 `resolve_sheet_lora` 结果）；添加 LoRA 向当前模式 `base.loras` 追加；无预设条（与前端一致） | 近似（记录） |
| P2-56 | XYZ 轴与组合 | `xyz-core::xyz` 逐函数移植 `parseAxisValues`/`buildXyzCombinations`/`applyXyzPatch`/`applySpecialXyzPatch`/`fieldLabel`/`xyzPresets`/`buildXyzPrompt`；`comfyui_xyz_target`/`comfyui_xyz_axes` 持久化，排除索引不持久化（与前端 useState 一致）；`build_xyz_prompt` 不展开 `__wildcards__`（与前端一致） | 近似（记录） |
| P2-57 | XYZ 队列 | 顺序执行/中断队列/重试失败/单条重跑；进度条复用 `progress.batch`（XYZ i/n + 组合标签）；中断走 `/comfy/api/interrupt`；队列执行中禁用再次开始（前端允许新批次抢占） | 近似（记录） |
| P2-58 | XYZ 智能复盘 | 后台线程拉图 → 解码 → 160px 双线性降采样 → 四项指标 → 批内归一化评分 → 按轴聚合；热度层/最优组合/回填到面板；进度仅文字 `复盘中 done/total`（未迁移旋转图标动画） | 近似（记录） |
| P2-59 | XYZ 导出 | 导出结果 JSON 与导出网格 PNG 改用 rfd 保存对话框（前端为浏览器自动下载）；网格用 SVG + resvg + 系统字体渲染，布局对齐 canvas 版（标题/副标题/列头/行头/单元格/标签/失败占位） | 近似（记录） |
| P2-60 | XYZ LoRA 库 | 进入页签时 GET `/comfy/api/lm/loras/list?page=1&page_size=100&sort_by=name` 取文件名列表供模型轴库序号/通配符展开；失败时库为空（序号写法不展开，与前端 loraNames 为空一致） | 近似（记录） |
| P2-61 | 手机同步实时更新 | 前端用 EventSource 订阅 SSE `/api/mobile/events`（`task-updated` 增量 + 重连全量对账）；原生端在图片识别页签激活时每 1s 轮询 GET `/api/mobile/tasks`（进入页签/切到手机同步立即刷新，删除/清空失败后触发重拉）；服务端 SSE 接口保持不变 | 近似（记录） |
| P2-62 | 手机连接二维码 | 新增 `qrcode` 0.15（纯 Rust，仅 `std` feature）生成模块矩阵，用 egui painter 自绘 190×190 二维码（4 模块静区、白底圆角框）；地址文本 + 复制地址按钮与前端一致；获取 `/api/mobile/info` 失败显示错误条（重开弹窗/切页签重试） | 近似（记录） |
| P2-63 | 图片识别图片选择 | rfd 文件对话框 + 拖放图片文件（png/jpg/jpeg/webp/bmp/gif）；虚线框显示本地文件名或「已选：{imageName}」+ 提示；未迁移浏览器 File 对象语义 | 近似（记录） |
| P2-64 | 单图识别上传与结果 | 本地文件先 POST `/comfy/api/upload/image`（type=input overwrite=true）再提交工作流；无本地文件时用 `imageName`（来自输出面板「作为输入图」）；结果 `texts.join("\n")` 写入 `comfyui_wd_tags` 并追加到输出画廊（meta 仅 label，`JobResult::title` 对 steps=0 省略步数/seed）；成功 toast「WD1.4 识别完成 / CL 单图识别完成」+ 提示音 | 近似（记录） |
| P2-65 | 批量打标 | 顺序队列（`runCount` 张逐张提交，进度条显示 `CL/WD 批量打标 i/n`）；中断 toast「批量打标完成 成功处理 N 张」，失败 toast「批量打标失败」并停止；批量结果不追加输出画廊（与前端一致） | 近似（记录） |
| P2-66 | 文件夹浏览 | FolderField 浏览按钮 GET `/xyz/fs/folders?path=`，子目录 chips 点选追加 `\name\` 并继续浏览，上一级回填父目录；错误显示在字段下方；未迁移 `<datalist>` 输入联想 | 近似（记录） |
| P2-67 | 手机任务缩略图 | `/api/mobile/tasks/{id}/image` 走 `ensure_image` 纹理缓存（LRU）；截图种子任务（`XYZ_SHOTS_MOBILE_TASKS`）跳过缩略图加载避免 404 toast | 近似（记录） |
| P2-68 | 图片识别页签布局 | 单图/批量表单为 2 列网格（对齐 `.form-grid.two`），批量目录行按子目录 chips 动态增高；输出框为只读文本 + 复制按钮（未迁移 textarea 选中复制，可用复制按钮）；任务卡 tags 折叠时按 40px 裁剪 | 近似（记录） |
| P2-69 | LoRA 视频预览 | 原生界面不播放视频：卡片封面与示例媒体中的视频显示占位（「视频预览」/「视频示例（原生界面不播放）」），不加载视频帧 | 近似（记录） |
| P2-70 | LoRA NSFW 模糊 | 用深色遮罩 + 「R-rated Content / NSFW R / Show」替代 CSS blur（不绘制原图），点击 Show 或卡片 Eye 切换后显示原图；阈值读设置 `blur_mature_content`/`blur_mature_content_level` | 近似（记录） |
| P2-71 | LoRA 插入目标 dataset/wardrobe | 详情弹窗 6 个插入按钮全部接线：默认/多人/高修/Anima/三视图/数据集写入对应 params 并持久化（数据集触发词写入 `trigger`）；「造型台」写入 `wardrobe.generation.params.base.loras` 并持久化（S2.16），触发词追加到造型台 `manual_triggers`（截断 60） | 完成 |
| P2-72 | LoRA 设置 API Base URL | 字段可编辑但保存时忽略并 toast 提示（本地服务固定 `/comfy` 反代），其余字段（示例图目录/LoRA 语法格式/模糊限制色/阈值/翻译 provider 与密钥）保存到 `/comfy/api/lm/settings` | 近似（记录） |
| P2-73 | LoRA 触发词头部按钮 | 触发词面板头部按钮改为 `horizontal_wrapped` 左到右排列（不右对齐），避免窄卡片溢出 | 近似（记录） |
| P2-74 | LoraChips 卡片式选择器 | 未替换现有生成页签的 LoRA 行编辑（默认/多人/高修/Anima/三视图仍用行编辑），LoRA 管理页提供 6 个插入按钮 | 近似（记录） |
| P2-75 | LoraOperationModal 运维操作 | TS 源码中 `LoraOperationModal` 仅以 `notifications` / `settings` 两种类型被打开（`App.tsx` 顶栏「通知」「设置」），其余 move/delete/bulk/duplicates/updates/doctor/download/translator/civitai 类型在 TS UI 中同样无入口（死代码）；Rust 已实现可达的 notifications（`modals::show_notifications`）与 settings（`screens::lora::settings_modal`），以及详情弹窗重命名/Civitai 同步/触发词/配方/示例图 | 对齐（TS 无入口） |
| P2-76 | 外链图片与失败缓存 | `ensure_image` 支持 http(s) 外链（Civitai 预览等）；HTTP 404/400 记入 `failed_images` 不再重试，避免重试风暴 | 近似（记录） |
| P2-77 | Anima 词库数据加载 | 原生端从内嵌 dist 直接解析 `data/anima/*.json`（不经 HTTP）；按视图/分区只保留当前所需子库，离开页签释放全部（manifest 除外），重新进入时重新解析；画廊只为当前页物化卡片，4 万画师用索引过滤/排序 | 近似（记录） |
| P2-78 | Anima 画廊排序 | 名称排序用「小写字典序 + 原串」近似 `Intl.Collator("zh-Hans", {numeric:true})`（中文/数字混排顺序可能与浏览器略有差异）；热度排序与随机排序一致 | 近似（记录） |
| P2-79 | Anima 画廊缩略图 | 远程缩略图（blobs.animadex.net / jsDelivr）走 `ensure_image` 外链加载，失败或超时显示占位图标（不重试）；未迁移前端 8 秒超时转占位逻辑（由 20 秒请求超时 + 失败缓存覆盖） | 近似（记录） |
| P2-80 | Anima 抽卡随机源 | mulberry32 与前端逐位一致（同种子同结果）；`random_seed` 用进程随机源生成 31 位非负整数 | 近似（记录） |
| P2-81 | Danbooru 请求 | 原生端用 reqwest 直连 `danbooru.donmai.us/posts.json`（`Accept: application/json` + `User-Agent: reqwest/0.12.28`，Cloudflare 对其它 UA 回 403）；429/5xx/网络错误重试 3 次（600ms×attempt），422 立即失败；图片经本地 `/xyz/anima/image` 代理加载，失败按候选档位回退 | 近似（记录） |
| P2-82 | Anima 拼接台/抽卡布局 | 宽屏两列（拼接台右栏 340px、抽卡左栏 430px、Danbooru 左栏 380px），<1180px 堆叠；右侧预览不吸顶（随页面滚动）；「送入工作台」写入 `comfyui_workbench` 并切到工作台页签（S2.17 落地界面） | 近似（记录） |
| P2-83 | Anima 词库截图钩子 | 新增 `XYZ_SHOTS_ANIMA_VIEW/SECTION/SEARCH/COMPOSER/GACHA/DANBOORU` 环境变量用于截图种子；`TabId::AnimaLibrary` 截图等待帧上限 600（等待远程缩略图/代理图） | 近似（记录） |
| P2-84 | 工作台「← 造型台上一轮」数据源 | 读 `comfyui_wardrobe_state.lastResult.slots`（S2.16 起由类型化 `WardrobeState::ui.last_result.slots` 提供，字段语义不变）；`slots` 缺失/非对象/空对象时 toast info「造型台还没有结果」 | 完成 |
| P2-85 | 工作台拼接台复用 | 词库拼接台与工作台共用 `composer_sections_for`/`composer_preview_for`（`ComposerTarget::{Library,Workbench}`）；工作台无「送入工作台」按钮，清空/覆盖走工作台自己的确认弹窗；分区卡片「词库」按钮在工作台只切到 Anima 词库页签（与 `openAnimaLibrary` 一致，不改分区/视图） | 近似（记录） |
| P2-86 | 工作台画师快取 | 工作台页签按需加载画师库（`tick_workbench` + `AnimaData` 事件在工作台页签接受 Artists）；离开词库页签释放画师库时重置 `artist_started/artist_loading`，回到工作台/词库时重新解析 | 近似（记录） |
| P2-87 | 数据集「模型与采样」基础表单 | 复用 Rust 各页签的紧凑基础表单（模型栈/大模型 + 宽/高/批量/Seed/随机/Steps/CFG/降噪/输出前缀/采样器/调度器/反向提示词 + LoRA 列表）；未迁移前端的宽高预设下拉/翻转宽高按钮/提示词 lint/通配符选择器 | 近似（记录） |
| P2-88 | 数据集「从 LoRA 管理器添加」 | 原生端无「简易 LoRA 管理器」弹窗：按钮切到 LoRA 管理页签并 toast 提示在 LoRA 详情里选「数据集工作台」插入（`lora_insert` 已支持 dataset 目标） | 近似（记录） |
| P2-89 | 数据集队列与 caption 写盘 | 顺序队列走 `spawn_generation`（每条独立 WS）；单张 12 分钟超时由 `tick_dataset` 计时并 POST `/comfy/api/interrupt`；`> Save Text` 小工作流用独立阻塞任务提交并轮询 `/comfy/api/history/{id}`（120s 超时），不占用生成 WS；`补齐未完成` 从 history 捞回 type≠temp 的图片 | 近似（记录） |
| P2-90 | 数据集导出与图片管理 | `caption 清单`/`manifest` 用 rfd 保存对话框写文件（manifest `exportedAt` 为 RFC3339 秒级，前端为毫秒 ISO 串）；`图片管理` 先 GET `/xyz/images/service` 再系统浏览器打开 `?dir=<encodeURIComponent(filenameRoot)>` | 近似（记录） |
| P2-91 | 数据集变化轴词池编辑 | 词池用草稿字符串编辑（失焦或 Ctrl+Enter 提交归一化结果，与前端 `AxisCard` 一致）；折叠状态存内存（前端 `<details>` 默认折叠）；`恢复内置词池` 直接替换草稿与词池 | 近似（记录） |
| P2-92 | 数据集计划表/结果网格 | 计划表每页 20 条（列宽固定：序号 44 / 变化词 / Seed 100 / Caption / 状态 74 / 操作 58），变化词 chips 超出列宽截断；结果网格默认只显示最近 24 张、可展开全部，缩略图走 `ensure_image` + 纹理缓存（失败显示占位不重试），点击开灯箱 | 近似（记录） |
| P2-93 | 提示词编辑器弹窗形态 | 用标准 `modal()` 弹窗（标题「提示词编辑器」+ 右上 X），副标题与「通配符 / 复制全部 / 完成并应用」放在内容首行；三栏固定宽（左 260 / 中自适应 / 右 420），左栏与右栏各自滚动（保存模板卡在右栏滚动区底部） | 近似（记录） |
| P2-94 | 提示词编辑器导入导出 | 上传文件 / 导出我的词库用 rfd 文件对话框（JSON 解析失败 toast 提示）；批量导入 / 网络导入结果用 toast 替代 alert；「清空所有自定义词条」用内联二次确认（取消 / 确定清空）替代 `confirm()`；导出文件名 `我的词库-YYYY-MM-DD.json`（本地日期） | 近似（记录） |
| P2-95 | 提示词编辑器搜索与排序 | 内置词库加载后丢弃冗余 `search_text`（省约 1.3 MB），搜索 haystack 改为 `text_en + text_zh + source + category + subcategory + scope + search_text`（内置词条与前端 `search_text` 等价；我的词条额外匹配来源 / 分类）；facet 计数按首次出现顺序稳定排序（与 JS Map 插入序一致）；分页页码窗口去重（前端在 totalPages=3 且 page=3 时会渲染重复页码） | 近似（记录） |
| P2-96 | 提示词编辑器 lint 定位 | 点击 lint 条目通过 `TextEditState` 设置选区（字节→字符下标换算）；默认生图页签的 lint 徽标不传 textarea id（只修复不定位） | 近似（记录） |
| P2-97 | 标签块与权重 | 标签块胶囊自绘（+ / − / 🌐 按钮、权重两位小数、动态 / 畸形块只保留翻译并带 tooltip）；翻译结果按标签下标缓存；Ctrl/Cmd+↑/↓ 在编辑器基础 Prompt 聚焦时生效（选区 / 光标语义与 `handlePromptWeightAdjustment` 一致，内部字节下标换算） | 近似（记录） |
| P2-98 | 翻译 provider | MyMemory 直连 GET；百度改为直连 GET（`baidu_url` 用 `form_encode` 对齐 `URLSearchParams`，MD5 签名一致；前端 JSONP 的 10s 超时 / JSONP 网络错误文案改为 reqwest 20s 超时与网络错误串）；阿里云 POST `/proxy/aliyun/` 表单（`form_body` 对齐 `URLSearchParams`，HMAC-SHA1 签名与 node crypto 参考值一致）；翻译设置读 `default_tab.options.translation`（与 LoRA 设置共用，不读独立的 `comfyui_translation_settings`）；翻译失败用 toast 替代 alert | 近似（记录） |
| P2-99 | 提示词侧栏 | 右侧 320px 覆盖层（`egui::Area` Foreground，不挤压主内容）；收藏 / 最近 / 模板 / 我的词条与编辑器共用同一份 `/api/prompts` 状态（每次修改立即 POST，409 对齐 revision）；删除确认用独立小浮层；「收藏当前正向 / 反向」按当前页签取提示词（anima-library / wardrobe / workbench 映射到 Anima，sheet / dataset 取角色描述与当前模型族负向，multi 取 globalPrompt） | 近似（记录） |
| P2-100 | 通配符助手 | 词库列表来自 `state.wildcards`（启动时 `/xyz/wildcards` 解析），编辑 / 保存走 `/xyz/wildcards`（409 冲突 toast「词库已被其它窗口修改」）；保存后刷新文件并重建注册表；「插入多选」/「插入」写入编辑器当前编辑区（正 / 反向）；示例展开用当前毫秒做 seed | 近似（记录） |
| P2-101 | 生成页签标签块与 lint 徽标 | 全部生成页签接入 `PromptTagBlocks` + `PromptLintBadge`（按 TS `TextAreaField` 的 `isPrompt` 规则与 `BaseControls` 落点）：默认生图 正/反向 标签块+lint；高修 正/反向 标签块+lint；Anima 正/反向 标签块+lint；多人 全局 prompt 标签块+lint、反向 标签块+lint（TS 反向默认折叠，展开后同样有标签块）；三视图 角色描述（提示词）标签块、反向 标签块+lint（画风附加词标签不含「提示词」/`prompt`，TS 不渲染标签块，Rust 同）；数据集 角色描述/画风附加词 同样不渲染标签块。lint 上下文 LoRA 名取当前页签已选 LoRA、通配符名取 `state.wildcards` 键；各文本域翻译缓存与 lint 展开状态按 `TagBlockTarget` 独立（`PromptState::tab_tag_blocks` / `lint_open`）；lint 徽标不传 textarea id（只修复不定位，与默认生图一致） | 对齐（记录） |
| P2-102 | 造型台面板布局 | 固定高度两栏：左 400px（<1180px 340px）高级框 + 参数树内部滚动（头部粘顶）；右视图条 + 场景子页签 + 视图区内部滚动 + 结果区粘底（`Panel::bottom`，max 34% 高度）；工具条为 surface-alt 条 + 下边框（TS v6.7.0 起 `.wd-chars-toolbar/.wd-scenes-toolbar` 为 `position: static` 随内容滚动，原生端固定在滚动区外，视觉等价且不遮挡首排卡片）；视图条提示在窄宽隐藏 | 近似（记录） |
| P2-103 | 造型台缩略图 | 独立 32 MB `TextureCache`（`WARDROBE_THUMB_BUDGET`），仅请求与可视区相交（外扩 240px）的卡片缩略图；角色 160×160 cover，场景/服装 247×440 contain 居中（场景按画幅估算竖/横，`both` 按竖图）；缺图/失败显示占位不重试 | 近似（记录） |
| P2-104 | 造型台角色库 | 卡片 `minmax(112px, 1fr)`、收藏/服装按钮 hover 或激活时显示（TS `opacity: 0` → hover）、官方套数角标胶囊；搜索框无内嵌放大镜图标；「加载更多」居中；收藏作品条 / 已选栏 / 计数右对齐 | 近似（记录） |
| P2-105 | 造型台服装库 | `padding 10/12/8`，状态条 + 分类 pills + 微调面板 + 工具条 + `minmax(300px, 1fr)` 双列卡片；预览图 contain 150px 高居中；缺图不展示 | 近似（记录） |
| P2-106 | 造型台场景库 | 工具条条内包含勾选池 / 随机搭配行（虚线底边）；`minmax(250px, 1fr)` 网格；预览图 contain 220px 高居中；画幅三态循环、勾选池随机、特写搭配与还原权重 | 近似（记录） |
| P2-107 | 造型台结果区与干爽过滤 | 结果区粘底（`Panel::bottom`，max 34% 高度，内部滚动）；干爽过滤为全宽条（surface-alt + 下边框，关闭按钮右对齐）；19 条逐条 / 按组 / 全选 / 清空 / 按组（默认） | 近似（记录） |
| P2-108 | 造型台弹窗 | 生图设置（2 列模型栈、画幅 / 宽高预设 / 宽 / 高 / Steps / CFG / 采样器 / 调度器 / Seed / 阶段，滚动区固定高度）；LoRA 管理与触发词（启用 / 强度 / 移除 / 添加 LoRA / 自动加入触发词 / 手动触发词）；简易 LoRA 选择器（读 LoRA 页签已加载列表，未加载时触发 `spawn_lora_list`）；画廊；角色服装预设；确认弹窗（覆盖提示词 / 送入工作台） | 近似（记录） |
| P2-109 | 造型台生图与连抽 | 一键生图 / 连抽走 `spawn_generation` + `handle_wardrobe_gen_event`（连抽每轮 `random_seed()` 重抽、`loop_done/loop_total`、停止 POST `/comfy/api/interrupt`）；「去 Anima 生图」切到 Anima 页签；「工作台」按 `lastResult.slots` 或 `split_wardrobe_to_workbench` 拆桶，占用时确认；「图片管理」GET `/xyz/images/service` 后 `?dir=造型台` 系统浏览器打开 | 近似（记录） |
| P2-110 | 造型台截图钩子 | `XYZ_SHOTS_WARDROBE_RUN=1`（数据加载后自动抽一次）、`XYZ_SHOTS_WARDROBE_MODAL=settings|lora|dryskin|gallery|lora-picker|outfit`；截图等待 `pending_thumbs` 清空（上限 240 帧） | 近似（记录） |
| P2-111 | LoRA 卡片预览懒加载 | LoRA 管理卡片预览图仅对与可视区相交（外扩 240px）的卡片调用 `ensure_image`（此前 100 张卡片一次全载，450×806 预览图使 LoRA 页 Private 达 336 MB；改后 157.9 MB）；截图等待 `lora_tab.loaded_once && !loading` | 近似（记录） |
| P2-112 | 任务队列面板 | 顶栏「队列」打开 `ModalKind::Queue`（`modals::show_queue`，宽 460）：头行 `ListOrdered` + 「运行中 N · 等待 M」+ loading spinner + 右对齐「清空等待队列」ghost 按钮（busy 或 pending 空时禁用）；空队列显示「队列为空」；运行中项 accent_soft 圆角条 + spinner + prompt_id 前 8 位 mono + 右对齐「当前任务 · 运行中」/「运行中」（对比 `state.progress.prompt_id`）；等待中项 surface_alt 圆角条 + 序号 + prompt_id 前 8 位 + 右对齐「移除」ghost 按钮；底部「关闭」。打开期间 4s 轮询 `/comfy/api/queue`（`tick_queue_panel`），解析 `queue_running`/`queue_pending` 的 `[number, prompt_id, ...]`；移除 `DELETE /comfy/api/queue` `{"delete":[id]}`（代理转 POST）；清空 `POST /comfy/api/queue` `{"queue_running":[],"queue_pending":[]}`（代理转 `{"clear":true}`）；成功 toast「已从队列移除」/「队列已清空」并立即刷新，失败 toast「队列操作失败」；截图钩子 `XYZ_SHOTS_MODAL=queue`（种子 1 运行中 + 2 等待中，不轮询真实队列） | 近似（记录） |
| P2-113 | 文字特效页签底部按钮 | 底部 4 个等宽按钮（`button_sized_w` 固定宽度、内容居中，铺满页签宽度）：默认生图（`start_default_generation`，运行中禁用显示「生成中…」）、多人（`start_multi_generation_with_text`：克隆多人参数并注入 `default_tab.params.draw_text` 后 `build_multi_prompt` 提交）、高清（`start_highres_generation_with_text`：克隆高清参数并注入 `default_tab.params.draw_text` 后 `build_highres_prompt` 提交，运行中禁用）、Anima（`start_anima_generation`）；删除原「尚未迁移」toast 与未用 `TextTabState::flash` | 近似（记录） |
| P2-114 | 转盘四目标应用 | `apply_wheel_prompt` 支持四目标：`multi` 写 `multi_tab.params.global_prompt`，`highres`/`anima`/`default` 写各自 `base.positive_prompt`；均用 `xyz_core::wheel::append_prompt_dedup` 去重追加 + 对应 `persist_*_params` + toast「转盘结果已应用」（`已追加 N 个词条到 {label} 正向提示词`） | 近似（记录） |
| P2-115 | 默认生图「送到高修」 | `send_default_to_highres`：复制默认生图的正向/反向提示词与 LoRA 列表到高清修复 `base`，持久化 `comfyui_highres_params` 并切到高清修复页签（对齐 TS `sendDefaultToHighres`）；移除原「送到高修将在 S2.6 迁移」占位提示 | 近似（记录） |
| P2-116 | Anima 生成注入文字特效 | `start_anima_generation` 克隆 Anima 参数并注入 `default_tab.params.draw_text` 后 `build_anima_prompt`（对齐 TS `runAnimaGeneration` 的 `{ ...params.animaParams, drawText: params.defaultParams.drawText }`；Anima 页签按钮与文字特效页签「Anima」按钮共用） | 近似（记录） |
| P2-117 | 全局快捷键 | Ctrl/Cmd+Enter（不带 Shift）按当前页签提交：default/multi/highres/anima/sheet（dataset 不接，对齐 TS `runCurrentTab`）；Ctrl/Cmd+S 在 default/multi/highres/anima 打开保存预设弹窗（清空草稿 + `PresetModal::Save`，对齐 TS `dsh:save-preset`）；数字键 1–9 切页签（输入框内不抢） | 近似（记录） |
| P2-118 | 固定宽度按钮变体 | `xyz_ui::widgets::button_sized_w(ui, cx, kind, size, label, icon, enabled, width)`：`width > 0` 时固定宽度、内容居中，`button_sized` 委托为 `width = 0`（按内容定宽）；文字特效页签四按钮等宽铺满 | 近似（记录） |
| P2-119 | 标签块多目标缓存 | `TagBlockTarget` 扩展为 `Editor/Default/MultiGlobal/MultiNegative/HighresPositive/HighresNegative/AnimaPositive/AnimaNegative/SheetCharacter/SheetNegative`（`Hash`）；`PromptState` 用 `tab_tag_blocks: HashMap<TagBlockTarget, TagBlocksState>` 与 `lint_open: HashMap<TagBlockTarget, bool>` 替代单一 `default_tag_blocks`/`default_lint_expanded`，翻译结果按目标回填；新增 `prompt::lint_context(loras, wildcards)` 与 `prompt::prompt_tag_blocks_pair(...)`（高修/Anima 两列共用）；三视图反向提示词从 `base_rows` 移到 `base_form` 分支内的 `negative_prompt` 辅助函数（带标签块+lint）；单测 `tag_block_translations_are_per_target` | 近似（记录） |
| P2-120 | 窗口尺寸记忆 DPI 换算 | `window-state.json` 存物理外框（与 Go 版一致），eframe `with_inner_size` 用逻辑点：新增 `xyz_platform::window::{dpi_scale, outer_to_inner_logical}`（`GetDpiForSystem` + `AdjustWindowRectExForDpi` 扣 chrome 后除以缩放），`run_native_ui` 用换算后的逻辑客户区尺寸创建窗口；修复 150% DPI 下默认 1600×1000 物理窗口被当成 1600×1000 逻辑点（实际 2400×1500 物理）导致窗口超出屏幕的问题；单测 `outer_to_inner_logical_subtracts_chrome_and_scales` | 近似（记录） |
| P2-121 | 堆叠布局输出面板可见性 | `content()` 堆叠分支（≤1280 逻辑宽）按可用高度收缩工作区卡片（`438.min(avail - 14 - 220)`，下限 260），保证下方 220 高的输出面板完整可见（此前固定 438 高，在 1052×629 逻辑窗口下输出面板被裁掉约 110px） | 近似（记录） |
| P2-122 | 面板头尾固定与滚动区 | 对齐 TS `.panel-header` / `.panel-body` / `.panel-footer`：`screens/mod.rs` 新增 `show_header` / `show_body` / `show_footer` / `has_footer` / `footer_height`（Default 58、Multi/Highres/Anima/Sheet/Text/Wd14 44）；`app.rs::workspace_card` 头部按内容测高固定、底栏固定并画顶部分隔线、正文放 `ScrollArea`；16 个页签 `show` 拆分为 `show_header` / `show_body`（6 个生成页签 + Wd14 另有 `show_footer`）；修复 1052×630 下多人/高修/Anima/三视图/文字特效/图片识别底栏主按钮被滚动区裁掉的问题 | 对齐（记录） |
| P2-123 | 堆叠布局卡片高度 | `app.rs::content` 堆叠分支（≤1280 逻辑宽）：full_width 页签卡片高度改为 `avail_h`（不再 438 封顶）；非 full_width 输出面板空态高 146（有结果/预览 220），卡片取剩余高度 | 近似（记录） |
| P2-124 | 侧栏与顶栏细节 | 侧栏 `nav_rect` 底部改为 `rect.bottom() - 126.0`（不再与 footer 分隔线重叠），滚动条 `VisibleWhenNeeded`；顶栏 `danger_icon_button` 改为危险色实底 + 白字（对齐 TS `.icon-button.danger`），`action_group` 项高 34 圆角 8、底色 surface_alt、hover 文字 text；显存紧张时加粗 + 右侧 `AlertTriangle` 图标；状态/显存宽度按文本动态计算（修复与右侧按钮重叠） | 近似（记录） |
| P2-125 | 分段/多选控件对齐 TS | `xyz-ui::widgets::controls` 新增 `segmented_fill` / `segmented_fill_cols`（TS `.segmented`：等宽网格、激活=强调色实底+白字）、`toggle_grid`（多选网格）、`segmented_inline`（TS `.ds-segmented`）、`segmented_pills`（TS `.al-panel .segmented`）；高修 6 模式开关改 `toggle_grid`；Anima 阶段开关改 `toggle_grid` 并移除档位提示文字；三视图模式改 `segmented_fill_cols(2, 240)`、Anima 阶段/SDXL 修复开关改 `toggle_grid`；数据集模式改 `segmented_inline`；Anima 词库视图/分区改 `segmented_pills`；默认/多人/高修图生图统一为 TS 风格单按钮 `segmented_fill_cols(..., &[(true,"图生图")], 1, 150.0)`（多人/高修开启时显示「图生图参数」子面板） | 对齐（记录） |
| P2-126 | 预设条复用 | 新增 `screens/preset_bar.rs`（`PresetTarget::{Multi,Highres,Anima}`、`preset_bar()` 渲染 下拉+应用+保存+改名+删除+导出+导入，导出复制 JSON 到剪贴板、导入读剪贴板 Paste 事件、flash 3.2s）；多人/高修/Anima 头部改用它（默认生图保留原有 7 按钮实现，功能一致） | 近似（记录） |
| P2-127 | 图片识别表单与底栏 | `tagging.rs` 两处含图片选择器的 `row2` 行高 92→104（修复「设备」标签与拖放区重叠）；4 个识别模式的主按钮从正文末尾移到固定底栏 `tagging::show_footer`（对齐 TS `.panel-footer`），`has_footer`/`footer_height` 增加 `TabId::Wd14` | 对齐（记录） |
| P2-128 | 记事本空态与侧栏按钮 | 空态改为居中圆形 FileText 图标 + 「请在左侧选择或新建笔记」+ 主按钮「新建第一条笔记」（`state.notes.add_note(now); state.save_notes(&ctx, false)`）；侧栏「+」按钮改为 accent-soft 底 + accent 图标（28×26 圆角 5） | 对齐（记录） |
| P2-129 | 幸运大转盘标签与几何 | `sector_color` 改为 TS `--char-1..6` 色相与 surface_solid 按 22%/12%/46% 混合；`wheel_disc` 几何改为 `stage = width.min(320)`、`radius = stage*0.48`、`hub_r = stage*0.17`、分配高度 `stage+20`；标签改为径向排布 + 左半翻转 + 8 向 halo（对齐 TS `.wheel-label` `paint-order: stroke fill` 2px 描边）+ 修正锚点旋转（`pos - R(angle)*anchor`，修复右半标签错位重叠）；hub 边框改 accent 2px、hub 文本 accent 12px 加粗、提示 11px | 对齐（记录） |
| P2-130 | 生成页签底栏与基础表单 | 多人底栏主按钮 + 添加 LoRA 各 flex:1、新增角色按内容定宽（对齐 TS inline style）；高修底栏两按钮各 flex:1；Anima 底栏主按钮 flex:1（词库/造型台/添加 LoRA 按内容定宽）；三视图底栏主按钮 flex:1；文字特效底栏 4 按钮改渐变（新增 `gradient_rounded_rect` + `gradient_button_w`：多人 `#743795→#9b51e0`、高清 `#27ae60→#2ecc71`、Anima `#d17e47→#e17055`）；多人/高修基础表单补齐「宽高预设 / 翻转宽高（整列宽）/ 随机 seed 复选框字段（新增 `checkbox_field`，与输入框同高底对齐）/ 降噪 / 采样器 / 调度器 / 输出路径预设」并调整行序对齐 TS `BaseControls`；默认生图表单「翻转宽高」整列宽、「随机 seed」改复选框字段 | 对齐（记录） |
| P2-131 | 数据集工具栏换行 | 工具栏改 `horizontal_wrapped`：目标张数/重新规划/开始生成/试跑 3 张/重试失败/停止/[补齐未完成] 左排，按剩余宽度把「图片管理」推到行尾（对齐 TS `.ds-spacer`），「caption 清单 / manifest」换到第二行；修复 1052×630 下「停止」被右侧按钮覆盖不可见的问题 | 对齐（记录） |
| P2-132 | Anima 词库视图条与卡片 | 视图切换（画廊/拼接台/抽卡/Danbooru）改为左到右顺序并右对齐（修复在 `right_to_left` 布局里顺序反转）；画廊最小列宽固定 150（对齐 TS `minmax(150px, 1fr)`，1052 宽下 4 列）；卡片正文高度按标题行数动态计算（2 行标题不再与副标题/按钮重叠） | 对齐（记录） |
| P2-133 | XYZ 头部与工作台头部 | XYZ 头部按 TS `.xyz-head` 重排：>1280 逻辑宽为三列（目标模板弹性 + 86px 组合卡 + 预设条右对齐换行），≤1280 单列（目标模板整宽 + 组合卡整宽居中 + 预设条左对齐换行）；组合卡数字改 accent 18px 加粗、卡片高 42；移除 XYZ 标题下分隔线（TS 无 `.panel-header`）；工作台头部按 TS `.wb-header` flex-wrap 语义排布（标题 / 副标题 / 右对齐来源按钮，窄宽自动分行） | 对齐（记录） |
| P2-134 | LoRA 管理响应式折叠 | 视口 ≤1120 逻辑宽时 `.lm-browser` 折叠为单列：文件夹侧栏整宽置顶（高 220，内部滚动）+ 筛选/状态/卡片区在下（对齐 TS `@media (max-width: 1120px)`） | 对齐（记录） |
| P2-135 | 弹窗高度适配窗口 | 主题面板 `body_h = (窗口高 - 230).clamp(220, 470)`（列表/编辑区滚动高度按 `body_h` 计算），配色字段改 2 列网格（对齐 TS `.theme-palette-rows` `minmax(280px, 1fr)`）；提示词编辑器 `body_height = (窗口高 - 210).clamp(300, 720)`；通配符助手词库列表加滚动区 `(窗口高 - 310).clamp(140, 420)`；欢迎弹窗滚动区 `(窗口高 - 240).clamp(160, 420)`；修复 1052×630 下这些弹窗超出窗口、底部按钮被裁掉的问题 | 近似（记录） |
| P2-136 | 图片圆角 | `xyz_ui::widgets::rounded_image(painter, tex_id, rect, radius, uv, tint)`（三角扇 mesh + 每顶点 UV + 每角半径，支持 cover 裁剪 UV 与透明度 tint）；替换 12 处封面/预览绘制：Anima 词库画廊卡片 nw/ne 9、随机结果 6、Danbooru 预览 8；LoRA 卡片 nw/ne 9（inset 1px，`footer` 起点改 `rect.top()+cover_h`）、详情预览 8；造型台角色卡 nw/ne 7（保留 tint）、服装 6、场景 6、最近生成 6、结果网格 8；数据集结果 8；图片识别 6；记事本 8；主题面板壁纸 8；文字特效手写预览 6；输出面板预览 8 | 对齐（记录） |
| P2-137 | Anima 词库画廊卡片等高 | 新增 `gallery_body_h(ui, theme, item, width)` 与 `gallery_card(..., body_h)`；画廊循环先收集 `row_items`，按行取 `row_body_h = max(gallery_body_h)` 传入，使同行卡片等高（对齐 TS `.al-card-body { min-height: 76px }` + `.al-card-actions { margin-top: auto }`） | 对齐（记录） |
| P2-138 | 文本框样式 | `anima_library::search_box` 与 `artist_picker_for` 的 TextEdit 加 `.frame(egui::Frame::NONE)`（修复工作台画师搜索框双边框）；数据集轴词池 textarea 改为 `input_bg + border + radius 8 + margin(10,8)` 的 Frame；三视图只读预览 textarea 改 `surface + border_strong + radius 8 + margin(10,9)`，禁用图片名改 `input_bg + border + radius 8` + `.interactive(false)` + `text_color(theme.text())`；造型台禁用 id 改 `surface_alt + border + radius 8` + `.interactive(false)` + `text_color(theme.muted())` | 对齐（记录） |
| P2-139 | Anima 模型名 basename 回退 | `screens/anima.rs` 新增 `match_option(value, list)`（精确优先，否则按 `\`/`/` 之后 basename 忽略大小写匹配）、`normalize_model_stack(stack, options)`（unet/clip/vae）、`normalize_name(value, list)`；`select_or_input`/`select_list` 开头归一化并在值变化时返回 true；`start_anima_generation`、`start_sheet_generation`、数据集生成前、`wardrobe_submit` 归一化模型栈/checkpoint；修复旧数据只存 basename（`silvermoonmixAnima_v2329BTurbo.safetensors`）而 ComfyUI 选项带子目录前缀（`anima\...`）导致 HTTP 400 的问题（真实 ComfyUI 0.50.0 实测 Anima 1024×1536/8 步生成成功）；单测 `match_option_falls_back_to_basename` | 对齐（记录） |
| P2-140 | LoRA 卡片式选择器 | 新增 `screens/lora_chips.rs`：`lora_chips(ui, cx, state, &mut Vec<LoraSelection>) -> LoraChipsOutcome{changed, detail}`（网格 `minmax(300px, 1fr)` gap 12、卡片 100 高、左 97×97 预览圆角 8 + 右边框、名称 13px 加粗、16px 复选、24×24 移除、强度滑杆 -2..2 step 0.05 同时改 clip、48×22 数值框、悬停 GripVertical 拖拽重排、点击预览打开全局详情、NSFW 遮罩 + Show、视频占位、空态虚线框「未选择 LoRA」、空名回退「（未命名 LoRA）」）；`open_selection_detail`（用 selection 构造伪 LoraItem 打开全局详情）；`simple_lora_modal`（简易 LoRA 管理器弹窗，对齐 TS `LoraManagerPanel isSimple`：90vw 上限 1400 / 85vh，完整浏览器 = 文件夹侧栏 + 筛选行（文件夹/模型类型/标签/密度）+ 摘要行 + 卡片网格 + 加载更多，卡片悬停只显示一个「添加到 X」按钮，点击 `lora_insert` 后关闭；`tick_lora` 在弹窗打开时也触发列表/示例图加载；截图钩子 `XYZ_SHOTS_MODAL=simple-lora` + `XYZ_SHOTS_SIMPLE_LORA_TARGET`）；`lora::detail_modal` 改 `pub(crate)` 并在 `app.rs::modals` 全局渲染；替换 default/multi/highres/anima/sheet/dataset/wardrobe 的 LoRA 行编辑；各页签「添加 LoRA」改为打开 `simple_lora_modal`（`AppState::simple_lora`） | 对齐（记录） |
| P2-141 | 通知自动关闭 | `ToastStack::render` 开头调用 `self.tick(now)`（此前 render 不 tick，toast 永不过期）；保留 250ms 重绘请求直至清空 | 对齐（记录） |
| P2-142 | NoobAI 原生完整页面 | 删除 `screens/noobai.rs`，新建 `screens/noobai/{mod,modals,tabs}.rs`（约 9,200 行）：顶栏 48px（品牌/版本/档位 6 按钮/seed DragValue+Dices/抽一次/词库字典）、页签 42px（角色/画师/场景服装/细节/拼装）、左栏五页签（角色卡网格 minmax(196) + 搜索全量索引 + 作品/性别/只看收藏/随机/清空/最近/已选；画师精选 600 / 全量索引切换 + 风格/排序/随机/自动随机 + 3:4 封面缩略图悬停 p1→p2；服装/场景二级分段 + 分类/分组/档位/只看收藏/停用/清除套用/单件覆盖/最近/启用整套/套用/预览；细节 姿势（细分标签/预设组合）/构图光影/风格与参数/全部字段（段落折叠 + 启用开关 + 步进器 + 字段行 + 锁定 + chip 权重循环 + 权重预设/恢复默认/清空）；拼装（取当前结果/随机正文/手写补充/合并方式/档位上限/合并/复制/用作正文））、右栏结果台（固定 seed/复制/收起、stale 横幅、状态、Prompt 框、meta pills、自检 fold、负向提示词 fold + textarea + 恢复自动 + 复制、中文摘要 fold）+ 生成台（一键生图/连抽 N 次/停止/进度条/stat/结果网格 2:3 卡片 + seed 标签 + 点击灯箱）；字典抽屉（右侧 Foreground Area + 遮罩、搜索/大类/档位、复制/+ 手写/锁定、加载更多）；生图设置弹窗（模型与尺寸/采样/高清修复/输出/LoRA 卡片 + 触发词 + 添加 LoRA）；LoRA 选择器弹窗（搜索/基础模型/文件夹 + 多选 + 最多 8 个）；灯箱（全屏遮罩、seed/filename、上一张/下一张/复制 Prompt/图片管理/关闭、Esc/←/→）；数据走 NoobAI 服务 `/api/*`（新增 `LocalApi::get_json_url`/`post_json_url`）；`AppEvent::Noobai{key,result}` 路由到 `noobai::handle_event`；`workspace_card` 对 `TabId::Noobai` 特判（跳过外层 header/footer/ScrollArea）；`advance_capture` 等待 `noobai.data_loaded` | 对齐（记录） |
| P2-143 | 窗口居中 | 新增 `xyz_platform::window::center_position_logical(inner_w, inner_h)`（`SystemParametersInfoW(SPI_GETWORKAREA)` + `AdjustWindowRectExForDpi` 扣 chrome 后按 DPI 换算），`run_native_ui` 用 `.with_position(...)` 居中窗口（对齐 Go 版 WebView2 窗口 `Center: true`）；修复多次启动后 Windows 级联把窗口推到屏幕下方、底部按钮不可见的问题；单测 `center_position_is_within_work_area` | 对齐（记录） |
| P2-144 | 卡片悬停按钮稳定 | `lora.rs::card` 与 `wardrobe/chars.rs` 角色卡的 `hovered` 改用 `ui.rect_contains_pointer(rect)`（egui 只把最上层交互控件标记为 hovered，悬停到封面快捷按钮 / 收藏按钮时卡片会失去 hover，导致按钮闪烁、点击落到卡片上）；修复简易 LoRA 管理器「添加到 X」按钮点击变成打开详情、造型台角色卡收藏 / 服装按钮闪烁 | 对齐（记录） |
| P2-145 | 输出面板图片溢出（用户反馈「图片输出的位置有 bug」） | 根因：结果标题 `ui.label` 在 `ui.horizontal` 中不截断，长标题把 ScrollArea 内容 `max_rect` 撑宽（298→432），随后 `ui.available_width()` 变大导致图片按更宽尺寸绘制并溢出面板右侧被窗口裁切；修复：标题用 `widgets::ellipsize` 截断到可用宽度，图片宽度 `ui.available_width().min(body.width())`，高度按 TS `.gallery-item img { max-height: 440px; object-fit: contain }` 钳制并居中，改 `rounded_image` 6px 圆角（对齐 TS `border-radius: 6px`）；预览图宽度同样钳制；截图钩子 `XYZ_SHOTS_RESULT=<filename>` + `XYZ_SHOTS_RESULT_SUBFOLDER=<subfolder>` 种子结果用于验证 | 对齐（记录） |
| P2-146 | 造型台生图默认参数继承 Anima | 对齐 TS `defaultWardrobeGeneration(animaParams)`：`default_wardrobe_generation_params(anima)` 克隆当前 Anima 参数后清空提示词/LoRA/水印、强制单张、关图生图、改造型台输出前缀；新增 `default_wardrobe_generation(anima)` 与 `normalize_wardrobe_generation_with(stored, defaults)`，`load_persisted` 在 `comfyui_wardrobe_generation` 缺省时用 Anima 快照、存在时以该快照为默认值归一化（此前默认 `AnimaGenerationParams::default()` 模型栈为空且阶段全开、hires 模型名为空，首次一键生图会 400） | 对齐（记录） |
| P2-147 | 三视图默认参数继承 | 对齐 TS `makeSheetParams(animaParams, defaultParams, highresParams)`：`default_sheet_params(anima, sdxl_base, sdxl_fix)` 增加 `sdxl_fix` 参数（SDXL 修复区以高清修复参数为骨架，开关全关）；`apply_ui_state` 在 `comfyui_sheet_params` 缺省或解析失败时用 `default_sheet_params(&anima_tab.params, &default_tab.params, &highres_tab.params)`（此前保持 `SheetParams::default()`，Anima 模型栈与 checkpoint 为空导致 400） | 对齐（记录） |
| P2-148 | 静默真实提交测试（不拉起 GUI） | 新增 `crates/xyz-app/src/real_submit.rs`（`#[cfg(test)] mod real_submit`，9 个 `#[ignore]` 测试）：进程内起本地服务（随机端口、`in_memory` 不写 ui-state）+ `AppState` 真实 `start_*` / `wardrobe_*` / `dataset_*` / `xyz_*` 路径提交真实 ComfyUI 并泵事件直到完成；覆盖造型台一键生图、造型台连抽 2 张、数据集试跑 3 张、XYZ 顺序执行（默认轴 seed 1,2）、多人、高修、三视图、WD1.4 打标（上传测试图）、LoRA 一键拉取示例图（967 条全量）；运行 `cargo test -p xyz-app --offline real_submit -- --ignored --nocapture --test-threads=1`；结果见 `docs/FUNCTIONAL_TEST_REPORT.md` | 对齐（记录） |
| P2-149 | 截图钩子：输出面板结果种子 | `XYZ_SHOTS_RESULT=<filename>` + `XYZ_SHOTS_RESULT_SUBFOLDER=<subfolder>` 在 `on_start` 往 `state.results` 塞一条 `Anima 生图 · 1024×1536 · 8 步 · seed 60228420309234` 的 `JobResult`（图片走 `/comfy/api/view`），用于截图验证输出面板布局 | 近似（记录） |

| P2-150 | 三视图页签移除（用户要求「将三视图功能去除」） | `TabId::Sheet` 从 `tabs.rs` 移除（15 页签；`DIGIT_TABS` 8 项：Default/Multi/Highres/Anima/Wd14/Text/Xyz/Slots）；删除 `screens/sheet.rs`、`state.sheet_tab` / `persist_sheet_params` / `load_sheet_loras` / `upload_sheet_reference` / `start_sheet_generation`、`AppEvent::SheetLoras` / `SheetReferenceUploaded`、`prompt.rs` 的 `TagBlockTarget::SheetCharacter` / `SheetNegative`、`lora.rs` 的 `"sheet"` 插入/触发词目标、`real_submit_sheet` 测试；`xyz-core::sheet` 保留（数据集复用 `SHEET_DEFAULT_STYLE_*` 等）；默认生图输出路径预设里的「三视图 / 日期 / ComfyUI」保留（TS `presets.ts` 同款） | 对齐（记录） |
| P2-151 | 造型台权重 UI（用户反馈红框：滑杆 + 重复 1.0） | 新增 `xyz_ui::widgets::slider_compact(ui, theme, value, range, width)`（无内嵌数值框，轨道左右各留 7px，84px 宽）；`wardrobe/tree.rs` 三处权重（段头 / 字段行 / 选项抽屉）改用 `slider_compact(84)` + `weight_value`（26px 右对齐 10.5px muted，对齐 TS `.wd-weight` / `.wd-weight-value`），移除重复的 `1.0` 标签；字段概率改 46px 右对齐（`.wd-field-prob`）；锁按钮改自绘 `lock_button`（24×24 圆角 6，锁定 = accent 图标 + accent 描边 + accent-soft 底，对齐 `.wd-lock.is-on`） | 对齐（记录） |
| P2-152 | 图生图开关无法关闭（用户反馈） | 新增 `xyz_ui::widgets::toggle_button(ui, theme, &mut on, label, width)`（单按钮 toggle，激活 accent 实底白字，点击取反）；`default.rs::img2img_panel` 重写为 TS `Img2ImgControls` 布局（toggle 150px + 「图生图参数」子面板：参考图 选择图片 / 清除 X、缩放方式 拉伸填满 / 缩放裁剪、采样方法、重绘强度 DragValue 0..1、参考图状态、局部重绘遮罩状态 / 清除、提示行）；默认生图 / 多人 / 高修共用；`AppEvent::ReferenceUploaded` 增加 `target`（default/multi/highres/anima），修复多人 / 高修 / Anima 选参考图后写进默认生图参数的问题 | 对齐（记录） |
| P2-153 | 手绘水印无法覆盖上一次、关不掉（用户反馈） | ① `text.rs::show_body` 中 `hw_changed` 未设 `changed = true`，勾选 / 清除手写层不落盘（下一帧从旧值读回）→ 修复；② `HandwritingUploaded` 成功后移除 `/comfy/api/view?filename=xyz_handwriting.png&type=input` 纹理缓存与失败记录，缩略图刷新；③ 重画回显：`HandwritingBoard` 增加 `base_png` / `base_image` / `base_tex` / `base_loading`，打开手写板时若已有手写层则 `spawn_load_handwriting_base` 读取 `/comfy/api/view` 作为底层（`AppEvent::HandwritingBase`），`render_handwriting_layers(width, height, strokes, base)` 先把底层按画布尺寸拉伸铺底再叠加笔迹 / 擦除，`render_handwriting_pngs` / `upload_handwriting` / `spawn_upload_handwriting` / `state.upload_handwriting` 带 `base`；`clear()` 同时清底层；`has_content()` 计入底层；手写板预览先画底层纹理；单测 `handwriting_base_layer_is_composited_under_strokes`、`handwriting_board_clear_drops_base_and_has_content_tracks_base` | 对齐（记录） |
| P2-154 | 文字水印字体归一化（用户要求测试文字水印） | `DrawTextAdvanced.font` 是枚举，空串会被 ComfyUI 400 拒绝（`value_not_in_list`）；`state.rs` 新增 `normalized_draw_text()`（字体为空回退 `default_tab.options.fonts[0]`），`start_default_generation` / `start_multi_generation_with_text` / `start_highres_generation_with_text` / `start_anima_generation` 使用；`text.rs::show_body` 启用文字特效且字体为空时自动选第一项并落盘 | 对齐（记录） |
| P2-155 | 文字特效预览画布（用户反馈 UI） | `text.rs::preview_canvas` 重写对齐 TS `DrawTextCanvas`：容器卡片（圆角 12、边框、surface-alt）+ 顶部工具栏（surface 底、底部边框、左「文字位置视觉调整 (点击/拖拽紫色准星)」粗体 13、右「当前画布比例: W x H (x.xx:1)」）；画布区 padding 40、min-height 400，横图宽 ≤800、竖图高 450，20px 棋盘格（surface / surface-alt）、2px border_strong 边框；文字 4×8 内边距 + 0.8 透明度 + 2px 阴影；准星改 24×24 洋红 #ff00ff 圆 + 白 2px 描边 + 白十字 + 洋红辉光（对齐 `.text-anchor`） | 对齐（记录） |
| P2-156 | 通知 UI（用户反馈） | `ToastStack::render` 根因：toast 外层 `top_down(Align::Max)` 让 `ui.horizontal` 变成右到左布局（图标跑到右边、关闭按钮跑到左边）；改为显式 `left_to_right` 布局：图标 20px 在左（上移 2px）、内容区（标题 16px 粗体 + 消息 13px，自动换行）、关闭按钮 24×24 在右（X 14px，悬停 surface_hover 底）；圆角 12、内边距 14×16、按类型着色描边（success / info / error / warning 40% 透明）、阴影；通知记录弹窗条目改 toast 卡片样式（toast_bg + 类型描边 + 标题 16 + 消息 13） | 对齐（记录） |
| P2-157 | 本地壁纸无法使用（用户反馈「主题→壁纸→本地上传」） | 根因：内置 / 预置主题 `editable = false`，壁纸 tab 的「本地上传 / 图片 URL」点击被忽略；新增 `AppState::theme_panel_ensure_editable(ctx)`（不可编辑时复制成可编辑副本并应用），`theme_panel.rs::wallpaper_tab` 所有壁纸改动（类型切换、URL、选择文件、移除、填充方式、压暗、不透明度、毛玻璃）先调用它；非可编辑主题显示提示「当前是内置 / 预置主题：修改壁纸会自动复制成一份可编辑主题并应用」；单测 `theme_panel_ensure_editable_duplicates_builtin_theme` | 对齐（记录） |
| P2-158 | 记事本补全（用户反馈「笔记功能好像不是很全」） | 对齐 TS `RichTextEditor` 工具栏：复制到 ComfyUI、快捷片段（4 条 `COMMON_SNIPPETS`，插入光标处）、时间戳（`[YYYY-MM-DD HH:mm:ss]`）、清理格式（`cleanup_html` 去标签 + `&nbsp;`）、清空内容（确认弹窗 `confirm_clear_modal`）、导出（rfd 保存 `.txt`）、导入（rfd 读 `.txt`）、字号 -/+（12–32，等宽字体 `fonts::mono(zoom)`）、保存按钮（保存中显示「已存」）、全屏模式（`Order::Foreground` 覆盖层）；正文右上角「N 字符 | M 单词」；附件图改 `pick_files` 多选（按剩余槽位截断）；单测 `cleanup_html_strips_tags_and_nbsp`、`datetime_includes_seconds_and_snippets_match_ts` | 对齐（记录） |
| P2-159 | 提示词编辑器分页下拉宽度 | 每页条数下拉 90→116（`select` 内部按 `width - 64` 截断，此前显示「12 / …」） | 对齐（记录） |
| P2-160 | 静默真实提交测试扩展（S3.10） | `real_submit.rs` 新增 9 个 `#[ignore]` 测试：`real_submit_draw_text`（文字水印，空字体走归一化）、`real_submit_handwriting`（上传两张 PNG + 覆盖校验 + 底层合成 + 真实提交）、`real_submit_img2img`（上传参考图 + 开启 / 关闭工作流节点断言 + 真实提交）、`real_submit_cl_single`、`real_submit_batch_cl`（`input/xyz-tag-batch/` 2 张 → `output/xyz-tag-batch-cl/`）、`real_submit_batch_wd`（→ `output/xyz-tag-batch-wd/`）、`real_submit_mobile_sync`（POST `/api/mobile/tasks` → 轮询 → 应用标签 → 删除 → 手机信息）、`real_submit_notes_crud`、`real_submit_wallpaper_local`；本地服务数据根改 `.scratch/real-submit-root`（记事本写盘不碰真实 `data/`）；`pump` 增加 `tick_notes` | 对齐（记录） |
| P2-161 | 截图钩子：toast 种子 | `XYZ_SHOTS_TOAST=1` 在 `on_start` 推两条 toast（success + info）用于验证通知 UI | 近似（记录） |

## 4. 工程备注

- **纹理策略**：每张独立 GL 纹理在部分驱动上约 0.8 MB 私有内存；图标已改单张图集（S0.5）。`xyz-media` 的缩略图/预览纹理需合并到图集或限制数量 + LRU（S2.1 定稿）。
- **默认字体**：关闭 eframe `default_fonts`，只 mmap 系统字体；若目标机器缺少微软雅黑需内置 Noto Sans SC 子集兜底（S2.1）。
- **截图模式**：`--shots` 使用原生 DPI（1.5）渲染，与基线 1578×945 对齐；`--size 1600x1000` 用于三栏布局验收。
