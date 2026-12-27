# HTTP 路由与行为契约（Rust 后端必须逐条对齐）

> 2026-12-26 · 来源：`desktop-source/main.go`、`internal/**`、`server/*.ts`（SSOT）、`vite.config.ts`
> 配套：[ARCHITECTURE_DECISIONS.md](./ARCHITECTURE_DECISIONS.md) · [DATA_SCHEMA.md](./DATA_SCHEMA.md) · [PORTING_ROADMAP.md](./PORTING_ROADMAP.md)
> 说明：本文件是「契约清单」，用于 Rust 实现与 parity 对拍；字段细节以源文件为准，实现时逐条核对。

---

## 1. 通用约定

| 项 | 约定 |
|---|---|
| JSON 响应 | `Content-Type: application/json; charset=utf-8`；成功 `{success:true,...}`（部分接口直接返回数据对象）；失败 `{success:false,error:"..."}` |
| JSON 格式 | 两空格缩进、不转义 HTML、无尾随换行（对齐 `JSON.stringify(data, null, 2)`） |
| 请求体上限 | 2 MB（`DEFAULT_BODY_LIMIT`）；超限先排干（最多 32 倍）再回 413，文案 `Request body exceeds limit of 2048KB`；超过 32 倍置 `Connection: close` |
| 空请求体 | 视为 `{}` |
| 数字保真 | 解析用 `UseNumber` 语义（大整数不丢精度） |
| 原子写 | 同目录临时文件 + rename；写前备份到 `data/backups/`（同文件 5 分钟内只留一次、保留 30 份）；按文件串行写队列 |
| 未知端点 | 404 + `Unknown <x> endpoint`（notes/prompts/wildcards/mobile/mobile gen/example images 等，文案逐条对齐） |
| 方法不允许 | 405 + `Method Not Allowed` |
| 冲突 | 409 + `{success:false,error,revision,data?}`（notes/prompts/wildcards） |
| 回环限制 | 图片管理器写接口（config POST / delete POST）仅回环地址；delete 还要求同源 + `Content-Type: application/json` |
| 跨源 | 图片管理器 delete：`403 跨源请求被拒绝`；`415 需要 application/json` |
| `DSH_E2E=1` | ui-state / theme / window 走内存态，不读写真实 `data/` |
| 端口 | 桌面 9123（+20 顺延，0.0.0.0）；`--web` `PORT`（默认 9999）；图片服务 9124–9133（127.0.0.1）；NoobAI 9135–9145（127.0.0.1）；ComfyUI 8188（`COMFYUI_URL` 可覆盖） |

---

## 2. 主应用路由（`main.go` 的 mux）

### 2.1 本地数据

| 方法 | 路径 | 请求 | 成功响应 | 错误/备注 | 源 |
|---|---|---|---|---|---|
| GET | `/api/notes` | — | `{success:true,data:{revision,notes:[...]}}`；文件不存在返回 `{revision:0,notes:[]}` | — | `internal/api/api.go` |
| POST | `/api/notes` | `{notes:[...], baseRevision?}` | `{success:true,revision}` | 400 `payload.notes must be an array`；409 `Notes were modified in another window` + `revision` + `data`；404 `Unknown notes endpoint` | 同上 |
| GET | `/api/prompts` | — | `{success:true,data:{revision,favorites,recents,customEntries,templates}}` | 缺文件返回默认空结构 | 同上 |
| POST | `/api/prompts` | `{favorites?,recents?,customEntries?,templates?,baseRevision?}` | `{success:true,revision}` | 409 `Prompts state was modified in another window` + `revision` + `data`；404 `Unknown prompts endpoint` | 同上 |
| GET | `/xyz/wildcards` | — | `{success:true,files:[{name,content,missing,revision}]}`（顺序 styles/lighting/camera/quality） | — | 同上 |
| POST | `/xyz/wildcards` | `{name,content,baseRevision?}` | `{success:true,revision}` | 400 `未知词库「name」` / `缺少 content 字段`；409 `词库已在其它窗口被修改，请刷新后重试` + `revision`；404 `Unknown wildcards endpoint` | 同上 |
| GET | `/xyz/fs/folders?path=` | — | `{success:true,path,parent,folders:[...]}` | 目录读失败仍 200 + `{success:false,path,error,folders:[]}`；405 `Method Not Allowed` | 同上 |
| GET | `/api/ui-state` | — | `{success:true,data:{...},revision}` | — | `internal/api/uistate.go` |
| PUT | `/api/ui-state` | `{entries:{key:value|null}}` | `{success:true,revision}`（null 删除 key） | 400 `payload.entries must be an object` / `invalid ui-state key: <preview>`（key 非空且 ≤120）；405 | 同上 |
| DELETE | `/api/ui-state` | — | `{success:true,revision}`（清空 data） | 405 | 同上 |
| GET | `/xyz/theme/wallpaper` | — | `{success:true,files:[ref...]}`（排序） | — | `internal/api/theme.go` |
| POST | `/xyz/theme/wallpaper` | multipart（字段 `image` 或首个 `image/*` 段） | `{success:true,ref:"<sha256>.<ext>"}` | 400 `请求必须为 multipart/form-data` / `multipart 解析失败` / `缺少图片字段（image）`；415 `不支持的图片类型：<mime>`；413 `图片大小需在 1B ~ 20MB 之间`；405 | 同上 |
| GET/HEAD | `/xyz/theme/wallpaper/<ref>` | — | 图片本体（Range/HEAD；`Cache-Control: private, max-age=31536000, immutable`） | 400 `invalid wallpaper ref`；404 `wallpaper not found` | 同上 |
| DELETE | `/xyz/theme/wallpaper/<ref>` | — | `{success:true}` | 400 `invalid wallpaper ref`；405 | 同上 |
| GET | `/xyz/window/appearance` | — | `{success:true,desktop,appearance:{dark,captionColor,textColor,borderColor},caps}` | — | `internal/api/window.go` |
| POST | `/xyz/window/appearance` | `{dark,captionColor,textColor,borderColor}` | `{success:true,desktop,caps}`；桌面形态施加 DWM 并落盘 ui-state 的 `comfyui_xyz_window_appearance` | 405 | 同上 |
| GET | `/xyz/launcher` | — | `{success:true,tools:[...]}` | 500 | `internal/launcher/launcher.go` |
| POST | `/xyz/launcher` | `{name,path,icon?,args?}` | `{success:true,tool}`（生成 uuid） | 400 `缺少 name 或 path 字段`；500 | 同上 |
| PUT | `/xyz/launcher` | `{id,name,path,icon?,args?}` | `{success:true}` | 400 `缺少 id 或 name/path 字段`；404 `tool not found`；500 | 同上 |
| DELETE | `/xyz/launcher?id=` 或 body `{id}` | — | `{success:true}` | 400 `缺少 id 参数`；404 `tool not found`；500 | 同上 |
| POST | `/xyz/launcher/extract-icon` | `{path}` | 图标 data URL（见源实现） | 405/400/500 | 同上 |
| POST | `/xyz/lora/extract-metadata` | `{file_path}` | `{success:true,metadata:{...}}` | 400 `Missing file_path`；403 `file_path is not an allowed .safetensors path`；500 `Failed to extract metadata: ...` | `internal/media/lora.go` |
| GET | `/xyz/anima/image?url=` | — | 图片字节（仅 `https://*.donmai.us`，20 MB 上限，UA 伪装，sample→720→original→preview 回退） | 仅 GET；非白名单拒绝 | `internal/api/anima_image.go` |

### 2.2 图片管理器（`/xyz/images/*`）

| 方法 | 路径 | 说明 | 错误/备注 |
|---|---|---|---|
| GET | `/xyz/images/service` | `{success:true,url}` 或 `{success:false,error:"图片管理服务未启动"}` | 405 |
| GET | `/xyz/images/config` | 配置 + 盘符列表（`imageConfigPayload`） | — |
| POST | `/xyz/images/config` | `{rootDir?,trashEnabled?}` 保存配置 | 仅回环；400 `rootDir 必须是绝对路径` / `目录不存在` / `rootDir 或 trashEnabled 至少提供一个`；403 `仅允许本机操作`；405 |
| GET | `/xyz/images/browse?dir=` | 列子目录 + 图片（48 张/页、自然序/时间排序、truncated 标记） | 200 + `success:false` + error（如 `未设置根目录` / `dir 必须是绝对路径`）；405 |
| GET/HEAD | `/xyz/images/file?path=` | 图片字节（Range/HEAD、ETag、`private, max-age=60`、nosniff） | 400 `path 必须是绝对路径` / `不是支持的图片格式`；403 `未设置根目录` / `path 不在默认根目录内`；404 `文件不存在`；413 `图片超过 30MB`；405 |
| POST | `/xyz/images/delete` | `{paths:[...]}` 删除（默认 Windows 回收站，可关） | 仅回环 + 同源 + JSON；403 `仅允许本机操作` / `跨源请求被拒绝`；415 `需要 application/json`；400 `paths 必须是数组` / `未设置根目录`；405 |

> 外置图片管理服务（9124–9133）挂同一套 `/xyz/images/{config,browse,file,delete}` + `/api/ui-state` + `/`（`standalone.html`）+ 静态资源。

### 2.3 示例图（`/xyz/example*`）

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/xyz/example-images/status` | 当前下载状态 |
| POST | `/xyz/example-images/check` | `{model_types?}` 检查待下载 |
| POST | `/xyz/example-images/download` | 开始增量下载；运行中 409 `Example image download is already running` + `status` |
| POST | `/xyz/example-images/force-download` | `{model_hashes?,...}` 强制下载 |
| POST | `/xyz/example-images/pause` / `resume` / `stop` | 控制队列 |
| POST | `/xyz/example-images/open-folder` | `{model_hash}` 打开目录；缺参 400 `Missing model_hash parameter` |
| GET | `/xyz/example-image-files?model_hash=` | 本地示例文件列表；缺参 400 `Missing model_hash parameter` + `files:[]` |
| GET/HEAD | `/xyz/example-images/file/<...>` | 本地文件（Range/HEAD）；404 `Example image file not found`；400 `Invalid example image path`；415 `Unsupported example media type` |
| GET | `/xyz/example*` | 兼容旧路径（`/xyz/example`、`/xyz/example/`、`/xyz/example-images`、`/xyz/example-image-files`） |
| — | 未知 | 404 `Unknown xyz example images endpoint` |

> SSRF：仅公网地址（私网/非法 IP fail-closed）；下载队列状态机与去重见 `internal/media/exampleimages.go`（1,314 行）。

### 2.4 手机联动（`/api/mobile/*` 与 `/api/mobile/gen/*`）

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/mobile/events` | SSE 事件流（任务更新） |
| GET | `/api/mobile/info` | 服务信息（局域网地址等） |
| GET/POST | `/api/mobile/tasks` | 列表 / 新建（202 `{success:true,id}`） |
| GET/DELETE | `/api/mobile/tasks/<id>` | 详情 / 删除（404 `任务不存在`） |
| GET | `/api/mobile/tasks/<id>/image` | 任务图片字节（404 `任务不存在`） |
| POST | `/api/mobile/gen` | 提交生图任务（202 `{success:true,id}`） |
| GET | `/api/mobile/gen` | 任务列表 |
| GET/DELETE | `/api/mobile/gen/<id>` | 详情 / 删除（404 `任务不存在`） |
| GET | `/api/mobile/gen/<id>/image` | 成图（404 `成图不存在（任务可能尚未完成）`） |
| — | 未知 | 404 `Unknown mobile endpoint` / `Unknown mobile gen endpoint` |

> 路由顺序：`/api/mobile/gen` 必须先于 `/api/mobile` 命中（Go mux 最长前缀；axum 用显式路由）。任务内存态最多 50 条、单张 ≤20 MB，重启清空。

### 2.5 代理与静态

| 方法 | 路径 | 说明 |
|---|---|---|
| * | `/comfy/*` | 反代到 `COMFYUI_URL`（默认 `http://127.0.0.1:8188`）：去 `/comfy` 前缀、保留客户端 Host（changeOrigin=false）、WebSocket 透传 |
| POST | `/comfy/api/interrupt` | **先** `POST /queue {"clear":true}` 清空等待队列，**再** `POST /interrupt {}`；返回 `{"ok":true}` |
| DELETE | `/comfy/api/queue` | 读 JSON body → 改 `POST /queue` 转发（旧前端兼容） |
| POST | `/comfy/api/queue` | 无 `clear` 且同时有 `queue_running`/`queue_pending` → 改写为 `{"clear":true}` 转发 |
| * | `/proxy/aliyun/*` | 反代到 `https://mt.cn-hangzhou.aliyuncs.com`：去前缀、改写 Host（changeOrigin=true） |
| GET/HEAD | `/wildcards/<name>.txt` | 优先 `data/wildcards/<name>.txt`（或 dev 的 `public/wildcards`），缺失回退内嵌 dist 的 `wildcards/<name>.txt`；`text/plain; charset=utf-8`、`no-cache`；非法名 404 |
| GET | `/assets/*` | 内嵌 dist；`Cache-Control: public, max-age=31536000, immutable` |
| GET | `/data/*` | 内嵌 dist；`no-cache` + 内容 SHA256 前 16 位强 ETag（命中 304） |
| GET | 其余 | 内嵌 dist 静态（`index.html` / `standalone.html` / `favicon.svg` 等）；`no-cache` |

---

## 3. NoobAI 独立服务（9135–9145，127.0.0.1）

| 方法 | 路径 | 说明 |
|---|---|---|
| GET | `/api/health` | 健康检查 |
| GET | `/api/pools` | 15 段 / 3,018 选项词库 |
| GET | `/api/characters` | 754 精选角色 |
| GET | `/api/character_search?q=&work=&limit=&offset=` | 角色搜索（默认 limit 80） |
| GET | `/api/artists` | 600 精选画师 |
| GET | `/api/artist_search?q=&style=&sort=&scope=&limit=&offset=` | 画师搜索（含 42,197 全量索引） |
| GET | `/api/artist_random?scope=&style=` | 随机画师 |
| GET | `/api/artist_thumb?id=&v=` | 画师缩略图（1,134 张 webp） |
| GET | `/api/outfits` | 381 套服装 |
| GET | `/api/scenes` | 457 条场景 |
| GET/POST | `/api/state` | 用户状态（favorites/recents/overrides/ui） |
| GET/POST | `/api/settings` | 面板设置 |
| POST | `/api/roll` | 抽取 |
| POST | `/api/assemble` | 组装 |
| GET | `/api/gen/options` | 生图选项（checkpoint/sampler/scheduler…） |
| GET | `/api/gen/loras` | LoRA 列表 |
| GET | `/api/gen/lora-preview` | LoRA 预览 |
| GET | `/api/gen/lora-words` | LoRA 触发词 |
| GET/POST | `/api/gen/settings` | 生图设置 |
| POST | `/api/gen/start` | 开始生图（连抽 N 次） |
| GET | `/api/gen/job` | 任务状态/进度/结果 |
| POST | `/api/gen/interrupt` | 中断 |
| GET | `/api/gen/image` | 成图代理 |
| POST | `/api/gen/open-images` | 打开输出目录 |
| GET | `/theme.js` | 主题同步脚本（`application/javascript; charset=utf-8`、`no-store`） |
| GET | `/__comfy/wallpaper` | 404 |
| GET | 其余 | 内嵌 NoobAI 前端静态资源（`internal/noobai/assets`） |

> 主应用 `/xyz/noobai/service` 返回 `{success:true,url}`（NoobAI 服务地址）。数据加载在 Rust 侧应懒加载/紧凑索引（当前 Go 启动即全量解析，是宿主内存大头之一）。

---

## 4. ComfyUI 客户端端点（`src/lib/comfyClient.ts`，经 `/comfy` 反代）

| 类别 | 端点 |
|---|---|
| 连接/系统 | `GET /system_stats`（回退 `/api/system_stats`）、`GET /api/object_info`、`GET /api/object_info/<node>` |
| 提交/队列 | `POST /prompt`、`POST /api/interrupt`、`GET /queue`、`POST /queue`（delete/clear）、`GET /history/<promptId>`、`GET /view?filename=&subfolder=&type=` |
| 上传 | `POST /api/upload/image` |
| WebSocket | `/comfy/ws?clientId=...`（进度、`executing`、`progress`、`executed`、`execution_start/error/interrupted`、二进制预览帧） |
| LoRA Manager 插件 | `GET /api/lm/{modelType}/list|folders|base-models|top-tags|metadata|scan`、`POST /api/lm/{modelType}/fetch-civitai|save-metadata|rename|delete|bulk-delete|move_model|move_models_bulk|updates/refresh|updates/ignore`、`GET /api/lm/{modelType}/find-duplicates|find-filename-conflicts`、`GET /api/lm/loras/metadata`、`GET /api/lm/recipes`、`GET /api/lm/recipe/<id>`、`GET /api/lm/recipes/for-lora`、`POST /api/lm/recipes/scan`、`GET /api/lm/download-progress/<id>`、`POST /api/lm/download-model`、`GET /api/lm/pause-download|resume-download|cancel-download-get`、`GET /api/lm/doctor/diagnostics`、`POST /api/lm/doctor/repair-cache|resolve-filename-conflicts`、`POST /api/lm/cleanup-example-image-folders`、`GET /api/lm/health-check`、`GET /api/lm/settings` |
| 本地示例图 | `GET /xyz/example-images/status`、`POST /xyz/example-images/{check,download,force-download,pause,resume,stop,open-folder}`、`GET /xyz/example-image-files`、`POST /xyz/lora/extract-metadata`、`GET /xyz/fs/folders` |

> 完整方法签名见 `src/lib/comfyClient.ts`（1,105 行）；Rust 侧 `xyz-comfy` 逐方法移植，错误语义（超时/离线/非 JSON）对齐。

---

## 5. 启动与端口行为

- 桌面模式：单实例互斥体 `Local\ComfyUI-XYZ-Web.SingleInstance`（已有实例 → 原生提示框并退出）；DPI Per-Monitor V2；窗口默认 1600×1000、最小 1100×700、居中、按主屏 95%/92% 钳制；`data/window-state.json` 记忆尺寸（每 2 秒采样，最小化跳过）。
- 端口：从 `DSH_APP_PORT` 或 `9123` 起逐个 +1 尝试绑定 `0.0.0.0`（最多 20 个），全占则退 `127.0.0.1:0` 随机端口。
- 防火墙：`netsh advfirewall firewall add rule name="ComfyUI XYZ Web <port>" dir=in action=allow protocol=TCP localport=<port>`（10 秒超时，失败静默）。
- WebView2 数据目录：`<root>/.webview2`；`openExternal` 仅允许 `http://127.0.0.1:` / `http://localhost:`。
- `--web` / `DSH_WEB=1` / `DSH_E2E=1`：浏览器模式；`DSH_E2E=1` 禁用自动开浏览器并启用内存态。
- 外置图片服务：9124–9133 第一个可用端口；NoobAI 服务：9135–9145 第一个可用端口。
- 启动时 `SeedWildcards`：若 `public/wildcards` 不存在（exe 布局），把内嵌 `wildcards/*.txt` 播种到 `data/wildcards/`（已存在不覆盖）。
