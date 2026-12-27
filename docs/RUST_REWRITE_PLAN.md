# ComfyUI XYZ Demo Rust 重构方案（B 方案）

> 生成日期：2026-12-26
> 源项目：`F:\demo\comfyui-xyz-demo`（基线 **v0.9.1**，commit `e12d358`，工作区干净）
> 目标工作区：`F:\demo\comfyui-xyz-demo-rs`（与 `comfy-manager-rs` 同级同构）
> 参考先例：`F:\demo\comfy-manager-rs`（Go/Wails + Vue → Rust egui 原生 UI，已落地）
> 配套交接记录：[RUST_REWRITE_CONTEXT.md](./RUST_REWRITE_CONTEXT.md) · 切片级执行手册：[PORTING_ROADMAP.md](./PORTING_ROADMAP.md) · **UI 迁移方案**：[UI_MIGRATION_PLAN.md](./UI_MIGRATION_PLAN.md) · 架构决策：[ARCHITECTURE_DECISIONS.md](./ARCHITECTURE_DECISIONS.md) · 路由契约：[ROUTE_CONTRACT.md](./ROUTE_CONTRACT.md) · 数据 schema：[DATA_SCHEMA.md](./DATA_SCHEMA.md) · 文件映射：[FILE_MAP.md](./FILE_MAP.md)

---

## 0. 执行摘要

**结论：可以做，但必须区分两条路线。**

- **只把 Go 后端换成 Rust（A 方案）**：保留 React + WebView2，内存从 734 MB WS 降到约 640–660 MB WS（**-10~13%**），因为 WebView2 6 个进程占了 618 MB（84%）。本地 JSON 接口 Go 已是亚毫秒级，响应速度收益也有限。**不推荐为降内存而做。**
- **纯 Rust 原生 UI（egui + glow）+ Rust 后端（B 方案）**：彻底去掉 WebView2，目标空载 40–80 MB Private、文本页 60–100 MB、图片页 150–250 MB。参考同机 `comfy-manager-rs` 实测：Go/Wails + WebView2 空载 640 MB WS / 456 MB Private → Rust egui 原生版真实 1.4 万张图库 140–200 MB RSS / 64–100 MB PrivateWS。**这是唯一能把内存降到最低的路线，本方案采用。**
- **不重写、只做现有栈优化（C 方案）**：Go 懒加载 NoobAI（可省约 50–70 MB 宿主内存）+ WebView2 调优 + 前端懒加载/虚拟列表，预计 734 → 450–550 MB WS。可作过渡，但天花板明显。

**代价要说清楚**：B 方案不是「换个后端」，而是把 56k 行 TS/TSX + 12.5k 行 CSS 的 React 前端逐面板重写成 egui 原生 UI，工作量远大于 `comfy-manager-rs`（后者前端 22.7k 行 Vue）。按切片推进，Phase 1（Rust 后端 + WebView2 壳替换 Go exe）本身即可交付一个可用的 Rust 版 exe，Phase 2 再逐面板替换成原生 UI。**UI 布局、功能、`data/` 数据格式、端口与 HTTP 契约保持不变；毛玻璃、动画、画布编辑器等为视觉/交互近似，不承诺像素级一致。**

---

## 1. 源项目画像（2026-12-26 实测/统计）

### 1.1 技术栈

| 层 | 现状 |
|---|---|
| 桌面壳 | Go 1.26 单文件 exe（`ComfyUI-XYZ-Web.exe`，97,284,096 B / 92.8 MiB），`go:embed` 内嵌 `dist/`（64 MB）与 NoobAI 资源（31 MB）；`jchv/go-webview2` 创建 WebView2 窗口；`-H windowsgui` 无控制台 |
| 后端 | Go：`main.go` + `internal/{api,launcher,media,mobile,noobai,proxy,storage,winchrome}`，**13,317 行**非测试代码 + **4,012 行**测试（125 个 `Test*`） |
| 开发期中间件 | `server/*.ts`（Vite 插件，**4,056 行**非测试 + 测试），是行为 SSOT；Go 侧逐条对齐 |
| 前端 | React 19 + Vite 7 + TypeScript 5.9：**56,269 行**非测试 TS/TSX（`lib` 22,255 / `components` 26,394 / `hooks` 4,293 / 其它 3,044）+ **12,456 行** `styles.css`（84 个去重 CSS 变量声明、14 个 `@keyframes`、23 处 `backdrop-filter`） |
| 测试 | vitest **1,189 条 / 86 文件**（文档口径）；Playwright E2E **54 条**（7 个 spec）；Go 测试 **125 条** |
| 数据 | `data/`：`ui-state.json`（28 KB）、`prompts_state.json`（1.79 MB）、`notes.json`、`launcher-tools.json`、`wildcards/`、`wildcards_state.json`、`theme/wallpapers/`、`icons/`、`backups/`、`window-state.json`；NoobAI 另有 `noobai-state.json` / `noobai-settings.json` / `noobai-generation.json`（按需生成） |
| 外部依赖 | ComfyUI（默认 `http://127.0.0.1:8188`，REST + WebSocket）、LoRA Manager 插件（`/api/lm/*`）、阿里云翻译反代（`/proxy/aliyun/*`）、Danbooru 图片代理（`/xyz/anima/image`） |

### 1.2 16 个页签（`TabId`）

`default` 默认生图、`multi` 多人工作流、`highres` 高清修复、`anima` Anima 生图、`sheet` 三视图、`dataset` 数据集工作台、`anima-library` Anima 词库、`wardrobe` Anima 造型台、`workbench` Anima 工作台、`noobai` NoobAI 抽取、`wd14` WD1.4、`text` 文字特效、`xyz` XYZ 控制器、`slots` 幸运大转盘、`loras` LoRA 管理、`notes` 记事本。

侧栏分三组（生成 / Anima 工坊 / 工具），组头可折叠；数字键 1–9 顺序与显示分组解耦（`src/constants/index.ts` 是 tab 定义的唯一来源）。

### 1.3 端口与运行形态

| 形态 | 端口 | 说明 |
|---|---|---|
| 桌面窗口（默认） | `9123`（被占则 9124…+20 顺延，0.0.0.0） | WebView2 壳；单实例互斥体；`data/window-state.json` 记忆尺寸；DWM 标题栏跟随主题 |
| 浏览器模式 `--web` / `DSH_WEB=1` / `DSH_E2E=1` | `PORT`（默认 9999） | 本地服务 + 系统浏览器；E2E 用 |
| 外置图片管理页 | `9124–9133`（127.0.0.1） | 独立网页 `standalone.html`，只挂 `/xyz/images/*` 与 `/api/ui-state` |
| NoobAI 独立服务 | `9135–9145`（127.0.0.1） | 内嵌 `internal/noobai/assets`，主应用 `/xyz/noobai/service` 返回其地址 |
| ComfyUI | `8188`（`COMFYUI_URL` 可覆盖） | 经 `/comfy/*` 反代（去前缀、保留 Host、WebSocket 透传） |

### 1.4 后端路由清单（Rust 需逐条对齐）

- **本地数据**：`/api/notes`、`/api/prompts`、`/xyz/wildcards`、`/xyz/fs/folders`、`/api/ui-state`、`/xyz/theme/wallpaper`（GET/POST/DELETE + Range）、`/xyz/window/appearance`、`/xyz/launcher`、`/xyz/lora/extract-metadata`。
- **图片管理器**：`/xyz/images/{config,browse,file,delete,service}`（写接口仅回环；删除默认进 Windows 回收站）。
- **示例图**：`/xyz/example-images/{status,check,download,force-download,pause,resume,stop,open-folder}`、`/xyz/example-image-files`、`/xyz/example*`（本地文件 + Range）。
- **代理**：`/comfy/*`（含 `/api/interrupt` 先清队列再中断、`/api/queue` DELETE/POST 兼容）、`/proxy/aliyun/*`、`/xyz/anima/image`（仅 `*.donmai.us`，SSRF 白名单）。
- **手机联动**：`/api/mobile/*`（SSE events、info、tasks CRUD、图片字节；内存态最多 50 条 / 单张 ≤20 MB）、`/api/mobile/gen/*`（提交 → 排队 → 极简 SD 工作流 → 轮询 history → 取图）。
- **NoobAI 服务**：`/api/{health,pools,characters,character_search,artists,artist_search,artist_random,artist_thumb,outfits,scenes,state,settings,roll,assemble}`、`/api/gen/{options,loras,lora-preview,lora-words,settings,start,job,interrupt,image,open-images}`、`/theme.js`、静态资源。
- **静态**：`/assets/*`（一年 immutable）、`/data/*`（no-cache + SHA256 ETag/304）、`/wildcards/<name>.txt`（优先 `data/wildcards` 用户版，回退内嵌）、其余 no-cache。

### 1.5 关键行为契约（不能改）

- 请求体上限 2 MB：超限先排干（最多 32 倍）再回 413，文案 `Request body exceeds limit of 2048KB`；超过 32 倍才断开。
- 原子写（temp + rename）+ 写前留档 `backups/`（同文件 5 分钟内只留一次、保留 30 份）+ 按文件串行写队列；JSON 两空格缩进、不转义 HTML、无尾随换行。
- `ui-state`：key ≤120 字符、`null` 删除语义、`DSH_E2E=1` 全内存态；窗口外观与 ui-state 共用同一写队列。
- 壁纸：≤20 MB、multipart 字段 `image`、内容 SHA256 命名、MIME 白名单（png/jpg/jpeg/webp/gif/avif）。
- 单实例互斥体 `Local\ComfyUI-XYZ-Web.SingleInstance`；DPI Per-Monitor V2；窗口默认 1600×1000、最小 1100×700、按主屏 95%/92% 钳制。
- 造型台同 seed 与插件逐字一致（201 条对拍夹具）；工作流构造、提示词解析、数据集、XYZ、转盘等纯前端逻辑都有单测夹具。

---

## 2. 内存评估

### 2.1 实测基线（2026-12-26，本机，v0.9.1 exe，启动 15 秒空载）

测量方式：把 exe 复制到 `~/.capy/work/xyz-mem-baseline/` 独立目录运行（不污染源项目 `data/`），用 PowerShell 取进程树 `WorkingSet64` / `PrivateMemorySize64`，测完结束进程树。脚本：`~/.capy/work/xyz-mem-baseline/measure.ps1`、`measure-web.ps1`。

| 进程 | Working Set | Private | 占 WS |
|---|---:|---:|---:|
| `ComfyUI-XYZ-Web.exe`（Go 宿主） | 116.1 MB | 120.8 MB | 15.8% |
| `msedgewebview2.exe` browser | 127.9 MB | 39.0 MB | 17.4% |
| `msedgewebview2.exe` GPU | 221.5 MB | 183.7 MB | 30.2% |
| `msedgewebview2.exe` renderer | 189.5 MB | 138.4 MB | 25.8% |
| `msedgewebview2.exe` network utility | 46.4 MB | 14.3 MB | 6.3% |
| `msedgewebview2.exe` storage utility | 21.8 MB | 7.5 MB | 3.0% |
| `msedgewebview2.exe` crashpad | 10.9 MB | 2.7 MB | 1.5% |
| **WebView2 小计（6 进程）** | **618.0 MB** | **385.6 MB** | **84.2%** |
| **合计（7 进程）** | **734.1 MB** | **506.4 MB** | 100% |

补充测量：

- 单独 `--web` 模式（无 WebView2）：Go 宿主 **83.2 MB WS / 107.4 MB Private**。
- Go 宿主为什么这么大：exe 内嵌 97 MB 资源（dist 64 MB + NoobAI 31 MB），且启动时 `noobai.New()` → `loadDataset()` 把全量索引解析常驻（42,197 画师索引 + 14,000+ 角色索引 + 3,018 选项 + 754 精选角色 + 600 画师 + 381 服装 + 457 场景 + 1,134 缩略图存在表），Go map/string + GC 放大。
- WebView2 renderer 空载 189.5 MB；打开重面板（提示词编辑器 5.3 MB JSON、造型台 3.6 MB JSON + 2,432 张缩略图、Anima 词库 6.7 MB、NoobAI 31 MB 资源）还会继续上涨——逐页数据在 Phase 0 补测。
- 同机 `comfy-manager-rs` 参考：Go/Wails + WebView2 空载 640 MB WS / 456 MB Private → Rust egui 原型空载 127–166 MB WS / 62–82 MB Private；真实 14,020 张图库稳态 156–167 MB RSS / 80–91 MB PrivateWS；灯箱峰值 268 MB RSS。

### 2.2 结论

1. **内存大头是 WebView2（84% WS / 76% Private），不是 Go。** 只换后端最多省 80–100 MB，用户体感仍是 600 MB+。
2. **Go 宿主本身也有 50–70 MB 可省**（懒加载 NoobAI、紧凑索引、按需读内嵌资源），Rust 后端可以做到 15–35 MB WS。
3. **只有去掉 WebView2 的原生 UI 才能把总内存压到 100–250 MB 量级**；参考先例，大约是现在的 1/3–1/2（不是 1/10）。
4. 响应速度：Go 后端本地接口已足够快；Rust 的收益主要在启动速度、JSON 解析、无 GC 抖动、原生 UI 帧率与交互延迟。

---

## 3. 路线与语言对比

### 3.1 三条路线

| 路线 | 内存效果（估算/实测） | 工作量 | 风险 | 结论 |
|---|---|---|---|---|
| **A. Rust 后端 + 保留 React/WebView2** | 734 → 约 640–660 MB WS（-10~13%） | 小：Go 13.3k 行 + TS 契约 4k 行 | 低 | 不解决大头；除非只想换掉 Go |
| **B. 纯 Rust 原生 UI（egui + glow）+ Rust 后端** | 空载 40–80 MB Private；文本页 60–100 MB；图片页 150–250 MB | 大：前端 56k 行 TS/TSX + 12.5k 行 CSS 是主体 | 中高（视觉近似、工期长） | **推荐；唯一能把内存降到最低** |
| C. 不重写，只做现有栈优化 | 预计 734 → 450–550 MB WS | 小 | 低 | 可作过渡；天花板明显 |

### 3.2 语言/框架对比

| 选项 | 内存 | 速度 | 还原这套 UI 的能力 | 结论 |
|---|---|---|---|---|
| **Rust + egui/eframe（glow/OpenGL）** | 无 GC；空载 40–80 MB Private；纹理 LRU 可控 | 原生 | 自绘控件可还原圆角/阴影/渐变/毛玻璃近似/画布；同机已有 50 切片成功先例 | **主选** |
| Rust + Slint | 更低（声明式） | 原生 | DSL + 控件生态弱，复杂毛玻璃/画布/动画难还原 | 备选 |
| Rust + iced | 中 | 原生 | Elm 架构对密集桌面 UI、画布、多窗口弱 | 否决 |
| Rust + Dioxus native / Blitz | 中 | 中 | HTML/CSS 渲染器仍实验，CSS 不完整，无法保证布局不变 | 否决 |
| Rust + gpui | 中 | 原生 | Windows 支持不成熟 | 否决 |
| C++ / Qt | 相近或更高（Qt 100 MB+） | 原生 | 强，但非纯 Rust、内存不更低、构建链复杂 | 否决 |
| Zig | 低 | 原生 | GUI 生态不成熟 | 否决 |
| Go + 原生 GUI（Gio/Fyne） | 中（GC） | 原生 | 生态弱、控件少、还原成本高 | 否决 |
| C# / Avalonia | 80–150 MB 基线 + GC | 较快 | 强 | 内存不更低 |
| Flutter Desktop | 100–200 MB 基线 | 较快 | 强 | 内存不更低 |
| Tauri（Rust 后端 + WebView2） | 与现在同量级（仍 WebView2） | 快 | 保持 React | 只等于 A 方案 |
| Electron | 更差 | 中 | 保持 React | 否决 |

**渲染后端必须用 glow（OpenGL）**：`comfy-manager-rs` 实测 wgpu 的 DX12/Vulkan 后端在初始化阶段枚举适配器就占 400–600 MB，已放弃；egui 关闭 `system_font_fallback`（默认开启会枚举全部系统字体，多占约 50 MB），系统字体用 `memmap2` 映射。

---

## 4. 目标与约束

### 4.1 硬约束

- **UI 布局不变**：三栏外壳（侧栏三组 / 顶栏 / 工作区 / 输出面板）、16 个页签、全部弹窗与画布编辑器、明暗主题 + 壁纸毛玻璃 + DWM 标题栏、侧栏折叠与数字键 1–9、窗口尺寸记忆、连接遮罩、通知队列。
- **功能不变**：16 个页签的全部功能；ComfyUI 工作流构造与提交、WebSocket 进度/预览、历史与队列、中断语义；LoRA 管理（卡片/文件夹树/详情/配方/示例图/视频预览/触发词）；Anima 词库/造型台/工作台/NoobAI；数据集工作台；幸运大转盘；记事本；WD14/CL 打标与手机联动；文字特效/手写板/水印；XYZ 控制器与复盘；主题系统；外部工具启动器；外置图片管理器；手机远程生图；翻译代理；Danbooru 代理。
- **数据格式不变**：直接复用 `data/` 下全部 JSON / 目录结构；未知字段原样保留；Go 旧版与 Rust 新版过渡期内可读写同一份数据。
- **行为不变**：HTTP 路由、状态码、错误文案、请求体上限、原子写/备份/写队列、端口与单实例、SSRF 白名单、回收站删除、`DSH_E2E=1` 内存态。
- **发布不变**：单文件 exe + `run-exe.bat` 双击即用；`--web` 兼容模式保留。

### 4.2 非目标

- 不在重构期新增功能或重做视觉设计。
- 不交付 macOS/Linux（架构保持可移植，只交付 Windows）。
- 最终形态不引入 WebView / 浏览器内核（Phase 1 过渡期除外）。
- 不承诺像素级一致：毛玻璃用单次模糊纹理近似、动画时长/缓动近似、画布编辑器交互按 egui 输入模型重做。

### 4.3 工作区约束（用户 2026-12-26 明确要求）

- **所有产物写在项目内**：文档、脚本、临时文件、测量数据、截图、构建产物一律放 `F:\demo\comfyui-xyz-demo-rs`（源项目只允许改 `F:\demo\comfyui-xyz-demo\docs\` 下的文档）。
- **禁止写 C 盘 / 用户目录**：包括 `~/.capy/work`、`%TEMP%`、`~/.capy/files` 等；需要临时目录时用项目内 `.scratch/`（已 gitignore）或 `target/`。
- 不修改源项目代码与 `data/`；不 commit / push，除非用户明确要求。

### 4.4 UI/UX 规则（按 ui-ux-pro-max 约束）

- 焦点可见：所有可交互控件（含弹窗内）保留可见焦点环，不裸 `outline: none`。
- 键盘可达：Tab 顺序与视觉顺序一致；弹窗 Esc 关闭、焦点不逃逸；保留现有数字键 1–9、Ctrl+↑/↓、空格摇奖等快捷键。
- 对比度：沿用现有主题令牌（WCAG 4.5:1 基线），明暗两套 + 壁纸模式逐元素校验。
- 触控/点击目标：按钮、图标按钮、下拉项保持 ≥ 32–44 px 的可点区域（桌面鼠标可略小，但不得低于现有 CSS 尺寸）。
- 动效：保留现有过渡语义（主题圆形扩散、toast、弹窗），尊重减少动效偏好（如实现）。

---

## 5. 目标架构

### 5.1 Cargo workspace

```text
comfyui-xyz-demo-rs/                 Cargo workspace
├─ Cargo.toml                        workspace members / 共享依赖 / release profile
├─ crates/
│  ├─ xyz-core/                      领域层（纯逻辑，不依赖 UI/网络/磁盘，可单测）
│  │   ├─ workflow/                  default / multi / highres / anima / sheet / xyz / text 工作流构造（← workflowBuilders.ts 1,572 行、paramBuilders.ts 598 行）
│  │   ├─ prompt/                    提示词解析/权重/胶囊/lint/动态提示词/通配符（← promptUtils、promptLint、dynamicPrompt、wildcards、promptAppend）
│  │   ├─ wardrobe/                  造型台引擎（← lib/wardrobe/*：draw 1,454、characters 1,234、scenes 614、persist 461、levels/weights/outfits/outfitLibrary/outfitStyle/posePack/pickPool/repair/sanitize/skinMoisture/thumbs）
│  │   ├─ anima/                     词库/拼接/抽卡/Danbooru/画廊索引/持久化（← lib/anima/*）
│  │   ├─ dataset/                   8 轴规划/发牌/caption/签名（← lib/dataset/*）
│  │   ├─ noobai/                    词库/档位/抽取/组装/生图参数/LoRA 词（← internal/noobai/engine.go 2,320 行等）
│  │   ├─ xyz/                       XYZ 轴展开/组合/复盘（← lib/xyz.ts、xyzReview.ts）
│  │   ├─ wheel/                     幸运大转盘（← lib/luckyWheel.ts、spinWheel.ts）
│  │   ├─ sheet/                     三视图（← lib/characterSheet.ts）
│  │   ├─ canvas/                    多人画布/遮罩/手写板/文字绘制几何（← multiCanvas、multiCharacters、handwriting、watermark）
│  │   ├─ theme/                     主题模型/令牌/壁纸/对比度（← lib/theme.ts 1,356 行、color-helper）
│  │   ├─ store/                     notes/prompts/launcher/ui-state/theme 数据模型与合并语义
│  │   ├─ imagemgr/                  图片管理器逻辑（根目录探测/浏览/排序/回收站）
│  │   ├─ mobile/                    手机任务/生图模型
│  │   ├─ exampleimages/             示例图队列/SSRF 判定
│  │   └─ lora/                      safetensors 元数据/触发词
│  ├─ xyz-comfy/                     ComfyUI 客户端与反代逻辑
│  │   ├─ client.rs                  REST：/object_info、/system_stats、/prompt、/history、/view、/queue、/interrupt、/api/lm/*
│  │   ├─ ws.rs                      WebSocket：进度、实时预览二进制、execution_* 事件
│  │   ├─ proxy.rs                   /comfy/* 与 /proxy/aliyun/* 语义（interrupt 先清队列、queue DELETE/POST 兼容）
│  │   └─ lora_manager.rs            LoRA Manager 插件 API 封装
│  ├─ xyz-media/                     图片与媒体
│  │   ├─ decode.rs                  受限并发解码、目标尺寸缩放（image + fast_image_resize）
│  │   ├─ thumbs.rs                  缩略图/预览缓存（复用现有命名/尺寸）
│  │   ├─ texture_cache.rs           LRU 纹理缓存（字节预算 128 MB）
│  │   ├─ wallpaper.rs               壁纸模糊纹理（单次模糊近似 backdrop-filter）
│  │   └─ icons.rs                   Lucide SVG → resvg 栅格化 + 缓存
│  ├─ xyz-platform/                  Windows 平台能力
│  │   ├─ webview.rs                 Phase 1：WebView2 壳（wry 或 webview2-com）
│  │   ├─ window.rs                  Phase 2：winit/eframe 窗口、DPI、尺寸记忆、单实例
│  │   ├─ dwm.rs                     DWM 标题栏/边框着色（CAPTION/TEXT/BORDER/IMMERSIVE_DARK）
│  │   ├─ shell.rs                   ShellExecute 打开外部/浏览器、资源管理器定位
│  │   ├─ recycle.rs                 Windows 回收站删除（IFileOperation/SHFileOperation）
│  │   ├─ icons.rs                   .exe 图标提取（PowerShell/ExtractIconExW）
│  │   ├─ firewall.rs                netsh 防火墙规则（失败静默）
│  │   └─ process.rs                 进程内存读数（RSS/Private）
│  ├─ xyz-server/                    HTTP 服务（axum + tokio）
│  │   ├─ static.rs                  内嵌 dist（include_dir/rust-embed）+ ETag/immutable/no-cache + Range
│  │   ├─ storage.rs                 原子写/备份/写队列/JSON 格式/请求体上限
│  │   ├─ routes/                    notes/prompts/wildcards/fs/ui-state/theme/window/launcher/lora/anima-image
│  │   ├─ imagemgr.rs                /xyz/images/* + 外置服务 9124–9133
│  │   ├─ media.rs                   example-images + 本地文件 Range
│  │   ├─ mobile.rs                  /api/mobile/* + /api/mobile/gen/*（SSE）
│  │   ├─ noobai.rs                  NoobAI 独立服务 9135–9145
│  │   └─ embed.rs                   资源内嵌策略（图片原样、JSON 可压缩、按需读取）
│  ├─ xyz-ui/                        egui 设计系统
│  │   ├─ tokens.rs                  由 styles.css 生成的令牌（明/暗/壁纸）
│  │   ├─ fonts.rs                   系统微软雅黑 mmap + 内置 Noto Sans SC 子集
│  │   ├─ icons.rs                   Lucide 图标路径 + 纹理缓存
│  │   ├─ widgets/                   按钮四级/输入框/下拉/弹窗/toast/tab/滑块/取色器/树/虚拟网格/画布/标签胶囊
│  │   └─ glass.rs                   毛玻璃/壁纸/分层玻璃
│  └─ xyz-app/                       eframe 入口与运行时
│      ├─ main.rs                    窗口、视口、主题、壁纸、单实例、DPI、DWM
│      ├─ state.rs                   AppState（单一状态源）
│      ├─ events.rs                  Command / AppEvent
│      ├─ workers.rs                 生成/解码/扫描/持久化后台任务
│      └─ screens/                   shell + 16 页签 + 弹窗
├─ assets/                           图标、内置文档、测试夹具（从源项目复制）
└─ docs/                             RUST_REWRITE_PLAN.md / RUST_REWRITE_CONTEXT.md / 后续 BASELINE.md
```

### 5.2 数据流

```text
UI 线程（egui update）
  ├─ 只读 AppState 渲染
  ├─ 用户操作 → Command 枚举 → 后台 worker / xyz-core / xyz-server
  └─ 每帧开头 drain AppEvent → 更新 AppState → 局部 request_repaint

后台 worker（ComfyUI WS / 生成轮询 / 图片解码 / 文件写队列 / 手机任务 / NoobAI 进度）
  ├─ 只做 I/O 与 CPU 计算，不碰 UI
  ├─ 完成/进度 → AppEvent（Progress / ImageReady / Toast / ConnectionChanged / JobDone …）
  └─ egui::Context::request_repaint() 唤醒重绘
```

- UI 线程禁止磁盘扫描、图片解码、大 JSON 解析、同步网络请求。
- 搜索结果/异步请求用代际号（generation）丢弃过期结果；输入防抖 200 ms；写盘防抖沿用现有 800 ms（ui-state）/ 2 s（记事本自动保存）。
- Phase 1 保留 HTTP 契约（React 前端通过 `fetch` 访问 Rust 服务）；Phase 2 原生 UI 直接调用 `xyz-core` / `xyz-comfy`，HTTP 仅保留给手机页、外置图片管理页、NoobAI 独立服务与外部工具。

### 5.3 内存规则（目标）

| 场景 | 目标（PrivateWS / RSS） | 手段 |
|---|---:|---|
| 空载主窗口 | 40–80 MB Private | 无 WebView2；glow；字体 mmap；关闭 `system_font_fallback` |
| 纯文本页（记事本/主题/设置/启动器） | 60–100 MB | 不加载图片数据；按需分页 |
| 提示词编辑器（17,222 条） | +4–8 MB | 紧凑结构（`Box<str>`/intern）、不整表克隆、分页 |
| Anima 词库 / 造型台 / NoobAI | 120–220 MB | 数据按需加载；缩略图 LRU；NoobAI 索引紧凑/懒加载 |
| 图片页（输出面板/XYZ 网格/造型台画廊） | 150–250 MB | 纹理 LRU 128 MB 预算；只解码可见项；缩略图 640 / 预览 1600 |
| 4K 灯箱峰值 | ≤ 300 MB | 单张解码 + 预览 + 邻图预载 1 张；关闭后 30 s 内回落 |

- 纹理预算按 `w × h × 4` 计；超过预算淘汰最久未使用且当前不可见的纹理。
- 同一原图同时需要 thumb + preview 时只解码一次。
- 内嵌资源：图片（webp/png）原样内嵌、按需切片读取（不整包读入堆）；JSON 可压缩存储、按需解压；NoobAI 索引懒加载或紧凑结构。
- Release：`lto = "thin"`、`codegen-units = 1`、`strip = true`、`panic = "abort"`；先测系统分配器，碎片明显再评估 mimalloc。

### 5.4 关键依赖（实施时以最新稳定版为准）

`eframe`/`egui`（glow 后端）、`winit`、`image`、`fast_image_resize`、`resvg`/`tiny-skia`、`memmap2`、`serde`/`serde_json`、`axum`/`tokio`、`reqwest`、`tokio-tungstenite`、`include_dir` 或 `rust-embed`、`windows`（DWM/ShellExecute/回收站/单实例/DPI/图标）、`wry` 或 `webview2-com`（仅 Phase 1）、`rfd`、`arboard`、`notify`、`regex`、`md-5`、`sha2`、`chrono`/`time`、`tracing`、`thiserror`/`anyhow`、`parking_lot`、`crossbeam-channel`、`zstd`（可选）。

---

## 6. 模块映射

### 6.1 后端（Go / TS → Rust）

| 源文件（行数） | Rust 目标 | 备注 |
|---|---|---|
| `main.go`（477） | `xyz-app` + `xyz-platform` + `xyz-server` | 启动、窗口、端口、单实例、DPI、防火墙、窗口尺寸 |
| `internal/storage/storage.go`（247） | `xyz-server::storage` | 原子写、备份 30/5min、写队列、2MB 上限、JSON 格式 |
| `internal/api/api.go`（487） | `xyz-server::routes::{notes,prompts,wildcards,fs}` | 响应/错误文案逐字段对齐 |
| `internal/api/static.go`（~100） | `xyz-server::static` | immutable / ETag / 304 |
| `internal/api/uistate.go`（165） | `xyz-server::routes::uistate` | key ≤120、null 删除、内存态 |
| `internal/api/theme.go`（277） | `xyz-server::routes::theme` | 壁纸 SHA256、MIME 白名单、Range |
| `internal/api/window.go`（170） | `xyz-server::routes::window` + `xyz-platform::dwm` | 桌面/非桌面形态 |
| `internal/api/imagemgr.go`（820） | `xyz-server::imagemgr` + `xyz-core::imagemgr` | 根目录探测、回收站、回环限制 |
| `internal/api/imagemgr_service.go`（~120） | `xyz-server::imagemgr` | 9124–9133 独立服务 |
| `internal/api/anima_image.go`（~100） | `xyz-server::routes::anima_image` | 仅 `*.donmai.us` |
| `internal/api/trash_windows.go`（182） | `xyz-platform::recycle` | Windows 回收站 |
| `internal/proxy/proxy.go`（156） | `xyz-comfy::proxy` | 反代 + interrupt/queue 语义 |
| `internal/launcher/launcher.go`（373） | `xyz-core::store::launcher` + `xyz-platform::shell/icons` | CRUD、启动、图标提取 |
| `internal/media/exampleimages.go`（1,314） | `xyz-server::media` + `xyz-core::exampleimages` | 下载队列、SSRF、Range |
| `internal/media/lora.go`（134） | `xyz-core::lora` | safetensors 头解析、路径白名单 |
| `internal/media/ssrf.go`（130） | `xyz-core::exampleimages::ssrf` | 私网判定 fail-closed |
| `internal/mobile/sync.go`（556） | `xyz-server::mobile` + `xyz-core::mobile` | SSE、任务、图片字节 |
| `internal/mobile/gen.go`（486） | `xyz-server::mobile` + `xyz-core::mobile` | 极简 SD 工作流、轮询 |
| `internal/mobile/helpers.go`（334） | `xyz-server::mobile` | 请求体/响应辅助 |
| `internal/noobai/data.go`（1,406） | `xyz-core::noobai::dataset` | 15 段/3,018 选项/角色/画师/服装/场景 |
| `internal/noobai/engine.go`（2,320） | `xyz-core::noobai::engine` | 档位/权重/抽取/组装 |
| `internal/noobai/generation.go`（753） | `xyz-core::noobai::generation` + `xyz-comfy` | 生图参数、提交、轮询 |
| `internal/noobai/comfy.go`（476） | `xyz-comfy` | ComfyUI 客户端 |
| `internal/noobai/server.go`（499） | `xyz-server::noobai` | 独立服务路由 |
| `internal/noobai/{lora,lora_words,progress,state,service}.go` | `xyz-core::noobai` + `xyz-server::noobai` | LoRA 词、进度、状态、端口 |
| `internal/winchrome/winchrome.go`（217） | `xyz-platform::dwm` | DWM 属性 |
| `server/*.ts`（4,056） | 行为契约参考 | dev 模式可保留 Vite + TS 中间件，或改为代理到 Rust 服务 |

### 6.2 前端（TS/TSX → Rust）

| 源模块（行数） | Rust 目标 |
|---|---|
| `lib/comfyClient.ts`（1,105） | `xyz-comfy` |
| `lib/workflowBuilders.ts`（1,572）+ `paramBuilders.ts`（598） | `xyz-core::workflow` |
| `lib/wardrobe/*`（约 6,000+） | `xyz-core::wardrobe` + `xyz-ui` 造型台 screen |
| `lib/anima/*`（约 2,500） | `xyz-core::anima` + `xyz-ui` 词库 screen |
| `lib/dataset/*`（约 2,000） | `xyz-core::dataset` + `xyz-ui` 数据集 screen |
| `lib/theme.ts`（1,356）+ `color-helper.ts` | `xyz-core::theme` + `xyz-ui::tokens` |
| `lib/xyz.ts`（466）+ `xyzReview.ts` | `xyz-core::xyz` |
| `lib/promptLibrary.ts`、`promptUtils.ts`、`promptLint.ts`、`dynamicPrompt.ts`、`wildcards.ts`、`promptAppend.ts` | `xyz-core::prompt` |
| `lib/characterSheet.ts`、`multiCanvas.ts`、`multiCharacters.ts`、`handwriting.ts`、`watermark.ts` | `xyz-core::sheet` / `canvas` |
| `lib/luckyWheel.ts`、`spinWheel.ts` | `xyz-core::wheel` |
| `lib/imageManager.ts`、`imageService.ts`、`imageMetrics.ts` | `xyz-core::imagemgr` + `xyz-media` |
| `lib/mobileSync.ts`、`lanAddress.ts`、`qrCode.ts` | `xyz-core::mobile` + `xyz-ui` |
| `lib/notifier.ts`、`translation.ts`、`seed.ts`、`presets.ts`、`generationPresets.ts`、`lora-helper.ts`、`lora-media.ts`、`folderTree.ts`、`file-helper.ts`、`app-utils.ts`、`uiStateStore.ts`、`nsfw.ts` | 对应 `xyz-core` / `xyz-ui` 模块 |
| `hooks/*`（4,293） | `xyz-app::state` + `Command/AppEvent` |
| `components/layout/*`（侧栏/顶栏/输出面板/工作区/连接遮罩/弹窗） | `xyz-ui` + `xyz-app::screens::shell` |
| `components/features/Generation/*` | `xyz-app::screens::generation` |
| `components/features/Lora/*` | `xyz-app::screens::lora` |
| `components/features/AnimaLibrary/*`、`Wardrobe/*`、`Workbench/*`、`Noobai/*` | `xyz-app::screens::{anima,wardrobe,workbench,noobai}` |
| `components/features/Dataset/*`、`ImageManager/*` | `xyz-app::screens::{dataset,imagemgr}` |
| `components/features/{Notes,LuckyWheel,Tagging,Xyz}/` | `xyz-app::screens::{notes,wheel,tagging,xyz}` |
| `components/theme/*`、`LauncherDialog`、`PromptEditorDialog`、`PromptSidebar`、`GlobalModals`、`WelcomeModal`、`NotifierSettingsPanel`、`TranslationToolDialog` | `xyz-app::screens::modals` / `xyz-ui` |
| `components/mobile/*` | 保留为 Rust 服务端发的网页（手机浏览器访问，不占桌面内存） |
| `standalone.html`（外置图片管理页） | 保留为 Rust 服务端发的网页（系统浏览器打开，不占桌面内存） |
| `styles.css`（12,456） | `xyz-ui::tokens` + 控件样式（脚本抽取令牌/尺寸/圆角/阴影） |

### 6.3 数据文件兼容

| 文件 | 读写方 | 兼容要求 |
|---|---|---|
| `data/ui-state.json` | 前端/Rust | `{revision, data:{key:value}}`，key ≤120，null 删除，2 MB 上限，备份 30 |
| `data/prompts_state.json` | 前端/Rust | 现有结构原样保留，未知字段不丢 |
| `data/notes.json` | 前端/Rust | `{revision, notes:[...]}`，`baseRevision` 乐观并发 409 |
| `data/launcher-tools.json` | 前端/Rust | `{tools:[{id,name,path,icon,args}]}` |
| `data/wildcards/*.txt` + `wildcards_state.json` | 前端/Rust | 首次运行从内嵌播种；用户版优先 |
| `data/theme/wallpapers/<sha256>.<ext>` | 前端/Rust | 内容寻址，Range 支持 |
| `data/window-state.json` | Rust | `{width,height}` |
| `data/noobai-{state,settings,generation}.json` | Rust | 字段与 Go 版一致 |
| `data/backups/`、`data/icons/` | Rust | 备份轮转与图标缓存 |

---

## 7. 分阶段计划（切片级执行手册见 [PORTING_ROADMAP.md](./PORTING_ROADMAP.md)）

> 估算按「AI 辅助、按切片推进」口径；每个切片独立可验收、可回滚，完成后更新 `RUST_REWRITE_CONTEXT.md` 的切片进度日志。**切片 ID、输入/产出/验收、完全运行 Definition of Done、新会话执行协议以 `PORTING_ROADMAP.md` 为准**（本表只做阶段摘要）。

| 阶段 | 切片 | 内容 | 阶段验收 |
|---|---|---|---|
| **Phase 0** 基线与夹具（1–2 天） | S0.1–S0.6 | 工作区/CI；逐页内存 + 全页签截图基线；CSS 令牌/图标/路由/数据 schema 抽取；测试夹具移植；视觉 Gate 原型；验收脚本 | 基线/夹具/原型就绪；空载 ≤ 80 MB Private |
| **Phase 1** Rust 后端 + WebView2 壳（约 1–2 周） | S1.1–S1.12 | `xyz-server` 基础；本地数据路由；图片管理器 + 外置服务；媒体/示例图/LoRA 元数据；`/comfy` + `/proxy/aliyun` 反代；手机联动；NoobAI 服务；WebView2 桌面壳；构建打包；125 条 Go 测试移植；54 条 E2E 对拍；内存验收 | **可独立交付的 Rust 版 exe**：E2E 全绿；宿主 ≤ 35 MB WS；总内存约 640–660 MB WS；同一份 `data/` |
| **Phase 2** egui 原生 UI（主体，多周） | S2.1–S2.24 | 设计系统；外壳；ComfyUI 客户端 + 生成核心；16 页签逐面板（默认/多人/高清/Anima/三视图/文字特效/XYZ/WD14/LoRA/记事本/转盘/Anima 词库/造型台/工作台/NoobAI/数据集）；主题面板；提示词编辑器/侧栏/翻译；启动器/通知/欢迎/错误边界；外置图片管理页 + 手机页（保留网页）；切换发布 | 完全运行 Definition of Done（ROADMAP §0）全部勾选；空载 ≤ 80 MB Private；图片页 ≤ 250 MB；无 WebView2 |
| **Phase 3** 全量回归与收尾（2–3 天） | S3.1–S3.3 | 16 页签截图对比 + 核心链路冒烟 + 逐页内存 + IME/窗口/单实例/`--web`/外置页/手机页；文档与 Release；回滚演练 | 全量回归通过；Go exe 回滚路径可用 |

**Phase 1 交付物**：`ComfyUI-XYZ-Web.exe`（Rust 版，仍带 WebView2）+ 同一套 React 前端 + 同一份 `data/`。内存预期：734 → 约 640–660 MB WS（宿主从 116 MB 降到 ≤35 MB）。

**Phase 2 交付物**：`ComfyUI-XYZ-Web.exe`（Rust 原生 egui，无 WebView2）+ 同一份 `data/`。内存预期：空载 40–80 MB Private；文本页 60–100 MB；图片页 150–250 MB。

---

## 8. 验证与回滚

### 8.1 测试门

- Rust：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`。
- Phase 1：Playwright E2E（`DSH_EXE=1` 指向 Rust exe，54 条）；Go 测试逐条移植；API parity 脚本（同一请求分别打 Go/Rust，比较状态码/JSON/文件副作用）。
- Phase 2：每切片截图对比基线；核心逻辑夹具（造型台 201、工作流构造、提示词 lint、数据集、XYZ、转盘、主题）；真实 ComfyUI 冒烟（如本机可用）；内存逐页实测。
- 数据兼容：同一份 `data/` 在 Go 版与 Rust 版之间交替读写，字段与文件字节级对比（除时间戳/备份）。

### 8.2 内存验收

- Phase 1：宿主 ≤ 35 MB WS（当前 116 MB）；总内存约 640–660 MB WS。
- Phase 2：空载 ≤ 80 MB Private；文本页 ≤ 100 MB；图片页 ≤ 250 MB；4K 灯箱峰值 ≤ 300 MB；关闭重面板后 30 s 内回落。
- 每切片记录 `RSS / PrivateWS / 纹理 MB / 字体数`（侧栏底部显示，沿用 `comfy-manager-rs` 做法）。

### 8.3 回滚

- 源项目 `F:\demo\comfyui-xyz-demo` 在重构期间不改代码；Go exe 与 `data/` 原样保留。
- Rust 版先独立 exe 并行运行，共用 `data/`；稳定后再替换 `ComfyUI-XYZ-Web.exe`。回滚只需切回旧 exe。

---

## 9. 风险与对策

| 风险 | 等级 | 对策 |
|---|---|---|
| 前端 56k 行逻辑 + 12.5k 行 CSS 是工作量主体，工期长 | 高 | 按切片推进；Phase 1 先交付可用 Rust 后端；每切片独立验收；不一次性大爆炸重写 |
| 视觉还原：毛玻璃、动画、画布编辑器只能近似 | 中高 | 令牌/尺寸脚本抽取；截图对比；在 `PORT_DIFF_AND_TODO.md` 记录近似项；布局与交互优先于像素 |
| ComfyUI 工作流/WebSocket 行为复杂 | 中高 | 先移植 `comfyClient.ts` + `workflowBuilders.ts` 并用现有夹具做测试向量；真实 ComfyUI 冒烟 |
| 造型台/Anima/NoobAI 同 seed 对拍漂移 | 高 | 201 条对拍夹具逐条移植为 Rust 测试；CI 守门 |
| 中文 IME / 文本编辑体验 | 中 | egui IME 实机验证（微软拼音）；必要时对提示词编辑器做输入层兜底 |
| 字体/内存：`system_font_fallback`、wgpu 初始化 | 中 | 固定 glow；关闭 `system_font_fallback`；字体 mmap；纹理 LRU |
| 数据兼容/并发写 | 中 | 复用现有原子写/备份/写队列语义；parity 测试；未知字段保留 |
| Phase 1 WebView2 壳细节（DPI、DWM、单实例、端口） | 中 | 逐项对照 `main.go`/`winchrome.go` 实机验证；保留 `--web` 回退 |
| 工期不确定 | 高 | 明确「Phase 1 可独立交付」；Phase 2 按优先级排序（高频页签先做）；随时可停在 Phase 1 |

---

## 10. 附录

### 10.1 内存测量方法（全部在项目内，不写 C 盘）

脚本在 `F:\demo\comfyui-xyz-demo-rs\scripts\`，运行时把源项目 exe 复制到项目内 `.scratch\mem-baseline\`（已 gitignore），不污染源项目 `data/`，也不写用户目录。

```powershell
# 桌面窗口模式（Go 宿主 + WebView2 进程树）
powershell -NoProfile -ExecutionPolicy Bypass -File F:\demo\comfyui-xyz-demo-rs\scripts\measure-memory.ps1
# 仅 Go 宿主（--web + DSH_E2E=1）
powershell -NoProfile -ExecutionPolicy Bypass -File F:\demo\comfyui-xyz-demo-rs\scripts\measure-memory-web.ps1
```

### 10.2 关键文件

- 源项目：`F:\demo\comfyui-xyz-demo\desktop-source\{main.go,internal,server,src,scripts,e2e}`、`docs\`、`data\`。
- 目标工作区：`F:\demo\comfyui-xyz-demo-rs\{Cargo.toml,crates,docs}`。
- 参考先例：`F:\demo\comfy-manager-rs\docs\{RUST_REWRITE_PLAN.md,RUST_REWRITE_CONTEXT.md,PROJECT_SUMMARY.md,PORT_DIFF_AND_TODO.md,ORIGINAL_VS_RUST_AUDIT.md}`。

### 10.3 术语

- **WS**：Working Set（进程工作集，含共享页）。
- **Private**：Private Bytes / PrivateWS（进程私有提交内存）。
- **B 方案**：纯 Rust 原生 UI + Rust 后端，去掉 WebView2（与 `comfy-manager-rs` 同一路线）。
- **Phase 1**：Rust 后端 + WebView2 壳，直接替换 Go exe（过渡形态）。
- **Phase 2**：egui 原生 UI 逐面板迁移（最终形态）。
