# 从零到完全运行：Rust 移植路线图（执行手册）

> 2026-12-26 · 配套：[RUST_REWRITE_PLAN.md](./RUST_REWRITE_PLAN.md)（评估/架构/映射）· [ARCHITECTURE_DECISIONS.md](./ARCHITECTURE_DECISIONS.md)（ADR/依赖/线程/风险）· [UI_MIGRATION_PLAN.md](./UI_MIGRATION_PLAN.md)（UI 布局/令牌/组件/16 页签拆解）· [ROUTE_CONTRACT.md](./ROUTE_CONTRACT.md)（HTTP 路由契约）· [DATA_SCHEMA.md](./DATA_SCHEMA.md)（数据文件 schema）· [FILE_MAP.md](./FILE_MAP.md)（源文件 → Rust 目标全量映射）· [RUST_REWRITE_CONTEXT.md](./RUST_REWRITE_CONTEXT.md)（交接记录）
> 源项目：`F:\demo\comfyui-xyz-demo`（基线 v0.9.1，commit `e12d358`）· 目标：`F:\demo\comfyui-xyz-demo-rs`
> 本文件是**切片级执行清单**：每个切片写明目标、输入（源文件）、产出（Rust 文件）、验收、依赖。新会话按 §8 协议从第一个未勾选切片开始即可。

---

## 0. 完成定义（Definition of Done：什么叫「完全运行」）

全部勾选才算移植完成：

### A. 构建与启动

- [x] `cargo build --release -p xyz-app` 产出单文件 `ComfyUI-XYZ-Web.exe`（GUI 子系统，无控制台黑窗，图标与源项目一致）。
- [x] 双击 exe 打开独立桌面窗口：默认 1600×1000、最小 1100×700、居中、记忆上次尺寸/位置、按主屏 95%/92% 钳制。
- [x] 单实例互斥体：第二次启动弹原生提示框并退出。
- [x] 固定端口 9123（被占则 9124…+20 顺延，0.0.0.0）；`--web` / `DSH_WEB=1` / `DSH_E2E=1` 走浏览器模式（`PORT` 默认 9999）。
- [x] DPI Per-Monitor V2；DWM 标题栏/边框跟随主题（冷启动先施加再显示，尽量零闪烁）。
- [x] 外置图片管理页 9124–9133、NoobAI 服务 9135–9145 正常启动；`/xyz/noobai/service` 返回地址。
- [x] 防火墙规则尝试添加（失败静默）；`openExternal` 仅允许本机地址。
- [x] 最终形态无 WebView2 进程（Phase 2 完成后）；Phase 1 过渡形态允许 WebView2。（S2.24：已删除 WebView2 壳与 `wry`/`tao` 依赖）

### B. 16 个页签功能（逐页验收）

| # | 页签 | 完全运行验收点 |
|---|---|---|
| 1 | `default` 默认生图 | checkpoint/sampler/scheduler/尺寸/步数/CFG/seed/批量/图生图/重绘/LoRA 列表（拖拽排序、权重、触发词）/预设/开始生成/中断/进度/实时预览/输出面板 |
| 2 | `multi` 多人工作流 | 画布拖拽/多区域/羽化/重叠检测/角色标签页联动/每角色提示词/LoRA/分辨率对齐/批量/图生图 |
| 3 | `highres` 高清修复 | 放大/重绘/手/脸/眼/NSFW/SEGS Detailer/参数两列布局/图生图 |
| 4 | `anima` Anima 生图 | UNET/CLIP/VAE 三段式/阶段开关/档位/放大/Detailer/质量词/预设 |
| 5 | `sheet` 三视图 | Anima/SDXL 双模型族/自动挂三视图 LoRA/触发词/正侧背视角/参考图/放大与修复 |
| 6 | `dataset` 数据集工作台 | 8 轴/476 词/分块洗牌/同 seed 复现/覆盖极差 ≤1/Anima+SDXL/角色锚点/顺序队列/停止/重试/单条重跑/试跑 3 张/断点补齐/caption 导出/同名 `.txt`/图片管理入口 |
| 7 | `anima-library` Anima 词库 | 画廊（画师/角色/服装/背景/姿势）/搜索/筛选/排序/收藏/多选/随机抽 1/七分区拼接台/随机抽卡/Danbooru 随机图/分级多选/屏蔽词/写入提示词/设为参考图 |
| 8 | `wardrobe` Anima 造型台 | 15 段/57 字段/1,139 选项/五级档位/三层权重/2,432 角色/782 场景/167 服装库/2,800 角色服装预设/预览图/干爽过滤/勾选池随机/特写搭配/画幅三态/一键生图/连抽/结果区/图片管理/同 seed 201/201 对拍 |
| 9 | `workbench` Anima 工作台 | 词库与造型台合流/画师快取 `@name`/质量词后角色前插入/结果写 Anima 正向提示词 |
| 10 | `noobai` NoobAI 抽取 | 15 段/3,018 选项/三层权重/五级档位/754 精选角色+1.4 万索引/600 画师+4.2 万索引/1,134 缩略图/381 服装/457 场景/独立生图/连抽/进度条/负向词/`lazypos`/输出目录 `output/NoobAI/<日期>/`/LoRA 选择/主题同步 |
| 11 | `wd14` WD1.4 | 单图/CL 单图/CL 批量/WD 批量/模型/设备/阈值/上传/结果复制/手机联动（SSE/任务/应用工作流） |
| 12 | `text` 文字特效 | DrawText 画布/手写板/水印弹窗/九宫格/平铺/旋转/自动水印烙入工作流/四条工作流链尾/Anima 生成按钮 |
| 13 | `xyz` XYZ 控制器 | 轴配置/批量语法（`{1..4}`、`*`、`1..6`、`0.4..1.0`）/快捷预设 11–12 个/组合预览/执行/进度常驻/网格导出/智能复盘/复盘覆盖层/最优回填 |
| 14 | `slots` 幸运大转盘 | 10 默认扇区/词池=内置+我的词条/按扇区允许 R18/转满整套/锁定结果/编辑扇区/手填词/增删（上限 14）/历史 20 条/持久化/恢复默认 |
| 15 | `loras` LoRA 管理 | 卡片/文件夹树折叠/搜索/排序/限制级/详情/触发词提取/重命名/示例图增量/强制拉取/视频预览/Range/配方/插入默认/多人/高修/Anima/三视图/拖拽排序 |
| 16 | `notes` 记事本 | 标签/附件图/自动保存 2s/复制到 ComfyUI/专注模式/快捷片段/字号/时间戳/导入导出/冲突 409 |

### C. 后端路由与行为

- [x] 本地数据：`/api/notes`、`/api/prompts`、`/xyz/wildcards`、`/xyz/fs/folders`、`/api/ui-state`、`/xyz/theme/wallpaper`、`/xyz/window/appearance`、`/xyz/launcher`、`/xyz/lora/extract-metadata`。
- [x] 图片管理器：`/xyz/images/{config,browse,file,delete,service}`（写接口仅回环；删除默认进 Windows 回收站）。
- [x] 示例图：`/xyz/example-images/{status,check,download,force-download,pause,resume,stop,open-folder}`、`/xyz/example-image-files`、`/xyz/example*`（Range）。
- [x] 代理：`/comfy/*`（含 `/api/interrupt` 先清队列再中断、`/api/queue` DELETE/POST 兼容、WebSocket 透传）、`/proxy/aliyun/*`、`/xyz/anima/image`（仅 `*.donmai.us`）。
- [x] 手机：`/api/mobile/*`（SSE/tasks/图片）、`/api/mobile/gen/*`（提交/排队/轮询/取图）。
- [x] NoobAI 服务：`/api/{health,pools,characters,character_search,artists,artist_search,artist_random,artist_thumb,outfits,scenes,state,settings,roll,assemble}`、`/api/gen/*`、`/theme.js`、静态资源。
- [x] 静态：`/assets/*` immutable、`/data/*` no-cache + SHA256 ETag/304、`/wildcards/<name>.txt` 用户版优先、其余 no-cache。
- [x] 行为契约：2 MB 请求体上限（排干 + 413 文案）、原子写 + 备份 30/5min + 写队列、JSON 两空格/不转义 HTML/无尾随换行、`ui-state` key ≤120 + null 删除 + `DSH_E2E=1` 内存态、壁纸 ≤20 MB + SHA256 命名 + MIME 白名单。

### D. 数据兼容

- [x] `data/ui-state.json`、`prompts_state.json`、`notes.json`、`launcher-tools.json`、`wildcards/`、`wildcards_state.json`、`theme/wallpapers/`、`icons/`、`backups/`、`window-state.json`、`noobai-{state,settings,generation}.json` 字段与 Go 版一致，未知字段保留。
- [x] Go 版与 Rust 版交替读写同一份 `data/`，字段/文件字节级对比通过（除时间戳/备份）。（S1.2/S1.3 对拍 + S3.3 回滚演练）
- [x] 旧 localStorage 一次性迁移、主题缓存首帧预绘制、`DSH_E2E=1` 不污染真实数据。

### E. 测试门

- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿。
- [x] 源项目 125 条 Go 测试逐条移植通过（映射见 `docs/TEST_MIGRATION.md`）；78 个 vitest 文件中的核心逻辑夹具（造型台 201 对拍、工作流构造、提示词 lint、数据集、XYZ、转盘、主题等）在 Rust 侧通过。
- [x] 54 条 Playwright E2E 在 Phase 1 对 Rust exe（`DSH_EXE=1`）全绿；Phase 2 用等价截图/交互验收覆盖。
- [x] 16 页签截图与基线对比（布局结构一致；视觉近似项记录在 `PORT_DIFF_AND_TODO.md`）。

### F. 内存

- [x] 空载 ≤ 80 MB Private（目标 40–80）；文本页 ≤ 100 MB；图片页 ≤ 250 MB；4K 灯箱峰值 ≤ 300 MB；关闭重面板 30 s 内回落。（release 实测：空载 70.6 MB；造型台 160.5 MB；Anima 词库 154.5 MB；LoRA 管理 233.6 MB）
- [x] 侧栏底部显示 `RSS / 纹理 MB / 字体数`，每秒刷新。
- [x] Phase 1 宿主 ≤ 35 MB WS（当前 Go 宿主 116.1 MB；Rust 桌面空载 16.9 MB WS / 9.3 MB Private，加载 NoobAI 索引后 61.4 / 49.8 MB）。

### G. 回滚

- [x] Go 版 exe 与 `data/` 原样保留；回滚只需切回旧 exe。
- [x] `PORT_DIFF_AND_TODO.md` 记录全部视觉/行为近似项。

---

## 1. 前置环境

| 项 | 要求 | 说明 |
|---|---|---|
| Rust | ≥ 1.95（本机 1.99.1） | `rustc --version` / `cargo --version` |
| MSVC 构建工具 | Visual Studio Build Tools（C++ 桌面开发） | `windows` crate 链接需要 |
| WebView2 Runtime | 系统已装（Win11 自带） | 仅 Phase 1 过渡形态需要 |
| Node.js ≥ 20 | 仅 Phase 0 基线/截图/E2E 用 | 源项目 `desktop-source/node_modules` 已装 |
| Go ≥ 1.26 | 仅 parity 对拍/移植参考 | 源项目 Go 测试/构建 |
| 磁盘 | 项目内 `target/` 预留 ≥ 5 GB | 所有构建产物在项目内 |
| 网络 | crates.io（或镜像） | 首次拉依赖需要；离线时用 `--offline` 仅骨架可过 |

**约束**：所有产物写项目内；临时文件用 `.scratch/`（gitignore）或 `target/`；不写 C 盘 / 用户目录；不改源项目代码与 `data/`；每次完成重构后生成 release exe 到项目根目录（`scripts/build-exe.ps1 -SkipDistSync`）并 commit + push 到 GitHub（用户 2026-12-30 要求）。

---

## 2. 总路线图（依赖顺序 / 并行 / 预估）

```text
Phase 0 基线与夹具（S0.1 → S0.6）
   └─ Phase 1 Rust 后端 + WebView2 壳
        S1.0 走通骨架（walking skeleton：窗口 + 静态 + ui-state + 代理 + 构建）
          ├─ S1.1 server 基础
          │    ├─ S1.2 本地数据路由
          │    ├─ S1.3 图片管理器 + 外置服务
          │    ├─ S1.4 媒体（示例图/LoRA/SSRF）
          │    ├─ S1.5 代理（/comfy + /proxy/aliyun）
          │    ├─ S1.6 手机联动
          │    └─ S1.7 NoobAI 服务
          ├─ S1.8 桌面壳（WebView2/DWM/单实例/DPI/端口）
          ├─ S1.9 构建与打包
          ├─ S1.10 Go 测试移植（125 条）
          ├─ S1.11 E2E 对拍（54 条）
          └─ S1.12 Phase 1 内存验收        ← 可独立交付的 Rust 版 exe
               └─ Phase 2 egui 原生 UI
                    S2.1 设计系统 → S2.2 外壳 → S2.3 ComfyUI 客户端 + 生成核心
                      ├─ S2.4–S2.11 生成页签（默认/多人/高清/Anima/三视图/文字特效/XYZ/WD14）
                      ├─ S2.12–S2.14 工具页签（LoRA/记事本/转盘）
                      ├─ S2.15–S2.18 Anima 工坊（词库/造型台/工作台/NoobAI）
                      ├─ S2.19 数据集
                      ├─ S2.20–S2.22 主题/提示词/启动器与弹窗
                      └─ S2.23 外置页（保留网页）→ S2.24 切换发布
                           └─ Phase 3 全量回归与发布（S3.1 → S3.3）
```

**并行策略**（单 AI 顺序执行时按编号；多 AI / 多会话可并行）：

- Phase 1：S1.0 完成后，S1.1 先做；S1.2–S1.7 彼此独立可并行（共享 `xyz-server::storage` 约定）；S1.8/S1.9 可与 S1.2–S1.7 并行；S1.10/S1.11 在对应路由完成后即可开始。
- Phase 2：S2.1 → S2.2 → S2.3 是串行前置；S2.4–S2.22 各页签彼此独立（共享 `xyz-ui::widgets` 与 `xyz-app::state` 约定），可按优先级并行；S2.23/S2.24 收尾。

**预估**（AI 辅助、单会话顺序执行口径；仅作排期参考，不是承诺）：

| 阶段 | 切片数 | 预估 | 说明 |
|---|---:|---:|---|
| Phase 0 | 6 | 1–2 天 | 基线/夹具/令牌/视觉 Gate |
| Phase 1 | 13（含 S1.0） | 1–2 周 | 后端 13.3k 行 Go + 4k 行 TS 契约 + 125 Go 测试 + 54 E2E |
| Phase 2 | 24 | 多周（主体） | 前端 56k 行 TS/TSX + 12.5k 行 CSS；按页签切片 |
| Phase 3 | 3 | 2–3 天 | 全量回归/发布/回滚 |

- 每个切片完成后：跑门禁 → 截图/内存/parity → 更新 `RUST_REWRITE_CONTEXT.md` §6 → 勾选本文件对应项。
- **切片 Definition of Ready**：输入文件已列（FILE_MAP）、契约已写（ROUTE_CONTRACT/DATA_SCHEMA/UI_MIGRATION_PLAN）、验收可测（测试/截图/内存）、依赖切片已完成。
- **切片 Definition of Done**：代码 + 门禁全绿 + 切片验收通过 + 文档/进度日志更新 + 无越界写入（项目内、不改源项目）。

---

## 3. Phase 0 — 基线与夹具（1–2 天）

### S0.1 工作区与 CI
- **目标**：骨架可构建、CI 可跑、依赖策略确定。
- **输入**：现有 `Cargo.toml`、`.gitignore`、`AGENTS.md`。
- **产出**：`.github/workflows/rust-ci.yml`（fmt / clippy -D warnings / test / build）、`rust-toolchain.toml`（可选）、依赖清单确认（先不引入业务依赖）。
- **验收**：`cargo check --workspace`、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全过。
- **状态**：✅ 完成（2026-12-27）：`.github/workflows/rust-ci.yml`、`rust-toolchain.toml`、`docs/DEPENDENCIES.md`；`cargo fmt/clippy/test/build` 全过。

### S0.2 基线：逐页内存 + 全页签截图
- **目标**：给后续所有切片提供内存与视觉对照。
- **输入**：源项目 `ComfyUI-XYZ-Web.exe`、`desktop-source/e2e/*`、`scripts/measure-memory*.ps1`。
- **产出**：`docs/BASELINE.md`（16 页签 + 关键弹窗的内存/截图索引）、`docs/baseline/*.png`（截图）、`scripts/capture-baseline.*`（项目内运行）。
- **验收**：16 页签截图齐全；每页内存（WS/Private）记录；脚本不写 C 盘、不污染源项目 `data/`。
- **状态**：✅ 完成（2026-12-27）：`docs/BASELINE.md`、`docs/baseline/*.png`（16 页签 + 主题面板）、`docs/baseline/memory.json`、`scripts/capture-baseline.{ps1,mjs}`、`scripts/measure-tree.ps1`。

### S0.3 契约抽取：CSS 令牌 / 图标 / 路由 / 数据 schema
- **目标**：把源项目的「视觉与行为契约」变成机器可读文件。
- **输入**：`src/styles.css`（12,456 行，约 130 个 CSS 变量）、`lucide-react` 图标使用清单、`main.go` + `internal/**` 路由、`data/*.json` 样例。
- **产出**：`assets/tokens.json`（明/暗/壁纸令牌）、`assets/icons.json`（Lucide path）、`docs/ROUTE_CONTRACT.md`（路由/状态码/错误文案/请求体上限）、`docs/DATA_SCHEMA.md`（数据文件字段）。
- **验收**：脚本可重复生成；与源码逐条对上（抽查 20 条）。
- **状态**：✅ 完成（2026-12-27）：`assets/{tokens,icons,routes}.json`、`scripts/extract-contracts.mjs`、`scripts/verify-contracts.mjs`、`docs/CONTRACT_EXTRACTION.md`；全量校验 PASS + 20 条抽查。

### S0.4 测试夹具移植
- **目标**：把源项目测试夹具变成 Rust 测试向量。
- **输入**：`src/lib/wardrobe/__fixtures__/*.json`（8 个，含 201 对拍）、`src/data/workflows/*.json`（2 个）、`src/data/multiTemplate.ts`、78 个 `*.test.ts(x)`、21 个 Go `*_test.go`、6 个 E2E spec。
- **产出**：`crates/xyz-core/tests/fixtures/`（JSON 夹具）、`docs/FIXTURE_INVENTORY.md`（夹具 → Rust 测试映射表）。
- **验收**：夹具可在 Rust 侧加载；造型台 201 对拍用例可运行（实现前先 `#[ignore]` 占位）。
- **状态**：✅ 完成（2026-12-27）：`crates/xyz-core/tests/fixtures/`（11 文件 2.1 MB）、`crates/xyz-core/tests/fixtures_load.rs`（4 通过 + 1 ignored 占位）、`docs/FIXTURE_INVENTORY.md`。

### S0.5 视觉 Gate 原型
- **目标**：验证 egui + glow 能还原外壳与主题。
- **输入**：`src/styles.css` 令牌、`AppSidebar.tsx`、`AppTopbar.tsx`、`OutputPanel.tsx`、`src/lib/theme.ts`。
- **产出**：`xyz-ui`（tokens/fonts/icons/widgets 初版）+ `xyz-app`（外壳原型）。
- **验收**：与 S0.2 基线截图对比：三栏布局、侧栏三组、顶栏、输出面板、明暗主题、字体、图标一致；空载 ≤ 80 MB Private。
- **状态**：✅ 完成（2026-12-27）：`xyz-ui`（tokens/fonts/icons/widgets）+ `xyz-app` 外壳原型；`docs/visual-gate/*.png`、`docs/VISUAL_GATE.md`；对比 PASS（mean 13.03 / 8.5%）；空载 125.0 MB WS / 69.7 MB Private ≤ 80。

### S0.6 验收脚本
- **目标**：截图对比、内存测量、parity 对拍脚本就绪。
- **产出**：`scripts/compare-screenshots.*`、`scripts/measure-memory*.ps1`（已有）、`scripts/parity.*`（Go vs Rust 响应对比骨架）。
- **验收**：脚本在项目内运行，输出写 `.scratch/` 或 `docs/`。
- **状态**：✅ 完成（2026-12-27）：`scripts/compare-screenshots.py`、`scripts/measure-rust.ps1`、`scripts/parity.mjs`、`scripts/parity-selfcheck.ps1`（Go vs Go 17/17 通过）。

---

## 4. Phase 1 — Rust 后端 + WebView2 壳（约 1–2 周，直接替换 Go exe）

> 目标：同一套 React 前端、同一套 HTTP 契约、同一份 `data/`，用 Rust 重写 Go 后端与桌面壳。完成后可独立交付一个 Rust 版 exe（仍带 WebView2），也是 Phase 2 的后端。
> 契约参考：[ROUTE_CONTRACT.md](./ROUTE_CONTRACT.md)（逐路由）、[DATA_SCHEMA.md](./DATA_SCHEMA.md)（数据文件）、[FILE_MAP.md](./FILE_MAP.md)（源文件 → Rust 目标）、[ARCHITECTURE_DECISIONS.md](./ARCHITECTURE_DECISIONS.md)（ADR-03/04/05/06/11/15）。

### S1.0 走通骨架（walking skeleton）
- **目标**：最早验证「Rust exe 能起窗口 + 能发 React 前端 + 能读写 data + 能反代 ComfyUI + 能构建单文件 exe」，把 Phase 1 的技术风险一次压掉。
- **输入**：`main.go`（启动/端口/窗口部分）、`internal/api/static.go`、`internal/api/uistate.go`、`internal/proxy/proxy.go`、`scripts/build-exe.ps1`、`run-exe.bat`。
- **产出**：`xyz-server`（`include_dir` 内嵌 dist + 静态缓存头 + `/api/ui-state` GET/PUT + `/comfy/*` 反代 + `/wildcards/`）、`xyz-platform`（WebView2 窗口 + 单实例 + DPI + 窗口尺寸 + DWM 标题栏 + `--web`）、`xyz-app` 启动流程、`scripts/build-exe.ps1`（cargo 版）。
- **验收**：双击 Rust exe 打开窗口并加载 React 前端；`/api/ui-state` 读写 `data/ui-state.json` 正常；`/comfy/system_stats` 反代通（ComfyUI 未启动时返回连接错误而非崩溃）；`--web` 可用；`e2e/smoke.spec.ts` 对 Rust exe 通过；`cargo fmt/clippy/test` 全绿。
- **备注**：S1.0 的 WebView2 绑定选型（`webview2-com` vs `wry`）在此切片定稿并记录到 ADR-03。
- **状态**：✅ 完成（2026-12-27）。
  - 产出：`xyz-server`（`storage`/`uistate`/`static_files`/`wildcards`/`proxy`/`app`，`include_dir!` 内嵌 `assets/dist` 64 MB）；`xyz-platform`（`dpi`/`single_instance`/`window`/`dwm`/`firewall`/`shell`/`webview`，`wry` 0.57 + `tao` 0.37，ADR-03 定稿）；`xyz-app` 启动流程（`--web`/`DSH_WEB`/`DSH_E2E` 浏览器模式 + 桌面模式：DPI → 单实例 → 窗口尺寸/外观 → 9123+20 端口 → axum → 防火墙 → WebView2 → DWM → 窗口尺寸采样）；`scripts/build-exe.ps1`（cargo 版，同步 dist → `cargo build --release -p xyz-app` → `ComfyUI-XYZ-Web.exe` 58.2 MB）。
  - 提前实现：`/comfy/ws` WebSocket 透传（原属 S1.5；前端连接状态依赖它，否则桌面窗口显示「ComfyUI 连接已断开」遮罩）——`xyz-server::proxy::handle_ws` + `bridge_ws`，上游不可达握手返回 502。
  - 验证：`cargo fmt --all -- --check` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo test --workspace` 全绿（xyz-core 4+1 ignored、xyz-platform 2、xyz-server 3 单测 + 6 集成、xyz-ui 5）；`--web` 模式 GET `/` 200、ui-state GET/PUT、`/wildcards/styles.txt` 200、`/comfy/system_stats` 200（真实 ComfyUI 8188）；桌面模式（debug + release exe）窗口打开、标题 `ComfyUI XYZ Web`、页面 `ComfyUI XYZ 控制台`、16 个 `.nav-item`、WS 已连接（无断连遮罩，显示真实显存 6.9/7.9 GB 与模型列表）、`data/{ui-state.json,wildcards/,backups/}` 正常写入、窗口外框 1600×1000（客户区 1052×630 CSS @dpr 1.5）且 resize→`window-state.json` 1800×1200 后重启恢复；`e2e/smoke.spec.ts` 对 release `ComfyUI-XYZ-Web.exe`（`DSH_E2E=1 PORT=5199`）10/10 通过；release 桌面空载（ComfyUI 已连接，10 s）宿主 38.2 MB WS / 5.2 MB Private，7 进程合计 567.9 MB WS / 311.9 MB Private（Go 基线 734.1 / 506.4）。

### S1.1 `xyz-server` 基础
- **输入**：`internal/storage/storage.go`（247）、`internal/api/static.go`、`server/utils.ts`。
- **产出**：`xyz-server::{storage,static}`：原子写（temp+rename）、备份 30/5min、按文件写队列、2 MB 请求体上限（排干 + 413 文案）、JSON 两空格/不转义 HTML/无尾随换行、静态内嵌 + immutable/ETag/304 + Range。
- **验收**：契约测试对齐 Go `storage`/`static` 测试；`cargo test` 通过。
- **状态**：✅ 完成（2026-12-27）。
  - `storage.rs`：`parse_json_object`（空/`null` → 空对象、非对象返回 Go 风格错误、大整数保真）、`read_json_file` 返回 `Option<Map>`、`read_json_body` 改为流式（最多缓存 `limit+1` 字节，超限只计数排干，排干达 32 倍上限才 `close: true`，不再把 64 MB 读进内存）、`StatusError` + `send_error_for`（尊重 `BodyError` 413 / `StatusError`，`close` 时附 `Connection: close`）、备份防抖对未来 mtime 按 Go `time.Since` 语义跳过。
  - `static_files.rs`：对齐 Go `http.FileServerFS` + `staticHandler`：`/index.html` → 301 `./`、目录无斜杠 → 301 `<base>/`、目录无 `index.html` → Go 风格目录列表、未知尾斜杠路径 → 404（S1.4 对拍修正，原误实现为 301 `../<base>`）、`..` 折叠、`If-None-Match` 弱比较/逗号列表/`*`、HEAD 带 `Content-Length`、单段 206 / 多段 206 `multipart/byteranges`（对齐 Go 边界与 CRLF 格式）/ 越界 416、错误响应按 Go `serveError` 去掉 `Cache-Control`/`ETag`、`.js` 内容类型对齐 Go 在本机（Windows 注册表）的 `application/javascript`。
  - 测试：`xyz-server` 单测 9 条（storage 7 + static 2，对齐 Go `storage_test.go` 全部 6 条 + `static_test.go` 场景）+ 集成 6 条；`cargo fmt/clippy/test` 全绿。
  - 对拍：Go vs Rust 静态 22/22 一致（状态码/关键头/body，含 304、HEAD、单/多段 Range、416、目录列表、301、404、POST）；`/api/ui-state` 13/13 一致（含 413 超限、非对象、非法 key、405）；Rust 写出的 `ui-state.json` 与 Go 版格式一致（无尾换行、两空格、键排序）；smoke E2E 10/10 对 release exe 通过。

### S1.2 本地数据路由
- **输入**：`internal/api/{api.go,uistate.go,theme.go,window.go,anima_image.go}`、`internal/launcher/launcher.go`、`server/{notes,prompts,wildcards,fsBrowse,uiState,theme,window,launcher,animaImage}.ts`。
- **产出**：`xyz-server::routes::{notes,prompts,wildcards,fs,uistate,theme,window,anima_image,launcher}` + `xyz-core::store::*`。
- **验收**：逐路由 parity（状态码/JSON/错误文案/文件副作用）；移植 `api_test`、`uistate_test`、`theme_test`、`window_test`、`anima_image_test`、`launcher_test`。
- **状态**：✅ 完成（2026-12-27）。
  - 新增模块：`notes`（`/api/notes` GET/POST/404，baseRevision 乐观并发 + 409 附最新 data + 备份）、`prompts`（`/api/prompts` 四字段合并 + 409）、`wildcards::handle_api`（`/xyz/wildcards` GET/POST + 409 + dev/exe 目录选择）、`fs_browse`（`/xyz/fs/folders` 子目录列表 + 错误 200 + Go 英文 errno 文案）、`theme`（`/xyz/theme/wallpaper` 列表/multipart 上传/按 ref 服务/删除，sha256 命名、MIME 白名单、20 MB 上限、内存态）、`window`（`/xyz/window/appearance` GET/POST/405，`WindowChrome` trait + 落盘 ui-state）、`anima_image`（`/xyz/anima/image` donmai.us 白名单 + 20 s 超时 + 20 MB 上限 + 重定向终址校验）、`launcher`（`/xyz/launcher` CRUD + `/run` 启动 + `/icon` PowerShell 提取 + md5 缓存）。
  - 共享类型：`xyz-core::window_appearance`（`Appearance`/`Caps`/`load_persisted_appearance`）；`xyz-platform::dwm::Applier`（对齐 `winchrome.Applier`：attach/desktop/caps/last_applied/apply 幂等 + 能力位累计）；`xyz-app` 用 `ChromeAdapter` 适配 `xyz-server::WindowChrome`。
  - 对齐细节：结构体字段顺序（`Appearance`/`Caps`/`Tool` 直接序列化，不经过排序的 `Value`）、`launcher-tools.json` 用结构体序列化（`args`/`icon` 空省略）、`fsBrowse` 错误文案按 Go `zerrors_windows.go` 映射（2/3/5/267）、`/wildcards/<name>.txt` 白名单外 404 不带 `Cache-Control`（白名单内缺失保留）。
  - 测试：`xyz-server` 单测 15（storage 7 + static 2 + query 1 + launcher 4 + anima 1）+ 集成 14（`tests/routes.rs`，移植 Go 六个测试文件用例）+ skeleton 6；`xyz-core` 2 + 4 + 1 ignored；`xyz-platform` 2；`xyz-ui` 5；`cargo fmt/clippy/test` 全绿。
  - 对拍：Go vs Rust 路由 60/60 一致（notes/prompts/wildcards/fs/window/theme/anima/launcher/静态词库，含 409/400/404/405/413/415、multipart、Range/HEAD、UUID 归一化）；桌面模式实机验证 `/xyz/window/appearance` 返回 `desktop:true`、caps 全 true（Win11），POST 后落盘 `ui-state.json` 且 GET 返回最近施加外观；release exe smoke E2E 10/10。

### S1.3 图片管理器 + 外置服务
- **输入**：`internal/api/imagemgr.go`（820）、`imagemgr_service.go`、`trash_windows.go`、`server/imageManager.ts`。
- **产出**：`xyz-server::imagemgr`（`/xyz/images/*` + 9124–9133 独立服务 + `standalone.html`）、`xyz-platform::recycle`、ComfyUI 输出目录探测。
- **验收**：移植 `imagemgr_test`、`trash_windows_test`；`e2e/image-manager.spec.ts` 通过。
- **状态**：✅ 完成（2026-12-27）。
  - 新增模块：`xyz-server::imagemgr`（`/xyz/images/{config,browse,file,delete,service}`：配置读写 + 盘符列表、ComfyUI `/api/system_stats` argv 探测输出目录（60 s 缓存、3 s 超时、1 MiB 上限）、目录浏览（5000 扫描 / 2000 返回上限、`nearest` 最近存在祖先）、`ServeContent` 子集（ETag/Last-Modified/If-None-Match/If-Modified-Since/If-Range/If-Match/单段与多段 Range/416/HEAD，流式读盘）、删除计划（绝对路径/根内/扩展名/常规文件/去重/500 上限）+ 回收站或永久删除、回环 + 同源 + JSON 校验；`ImageService` 独立服务 127.0.0.1:9124–9133（`/`、`/standalone`、`/standalone.html` 发内嵌 `standalone.html`，挂同一套 `/xyz/images/*` + `/api/ui-state` + 内嵌静态兜底））；`xyz-server::gopath`（Go Windows `Clean`/`Abs`/`Dir`/`Base`/`Join`/`VolumeName`/`IsAbs` + 英文 errno 文案）；`xyz-platform::recycle`（`SHFileOperationW` 回收站：`SHFILEOPSTRUCTW` 56 字节布局断言、双 NUL 列表、30 KB 分块、`untrashableReason`、STA 线程 + `CoInitializeEx`/`CoUninitialize`、逐条复验）。
  - 接入：`AppConfig` 新增 `recycle_bin: Option<Arc<dyn RecycleBin>>` 与 `image_service: bool`；`AppState` 新增 `image`/`image_service`；`serve()` 改用 `into_make_service_with_connect_info::<SocketAddr>()` 供回环校验；`xyz-app` 用 `PlatformRecycle` 注入 `xyz-platform::recycle`；`send_error_for` 改为对齐 Go `SendError`（仅 413/StatusError 覆盖，其余用 fallback）。
  - 对齐细节：`ImageEntry`（name/size/mtime）与 `FailedFile`（path/error）保留结构体字段顺序（手拼外层排序 JSON）；416 清掉 Cache-Control/ETag/Last-Modified（Go 1.26 `serveError`）；`image-settings.json` 两空格/键排序/无尾换行；`/api/ui-state/{*rest}` 与 `/xyz/images/*/{*rest}` 子树匹配。
  - 测试：`xyz-server` 单测 20（storage 7 + static 2 + query 1 + launcher 4 + anima 1 + imagemgr 3 + gopath 2）+ 集成 16（`tests/imagemgr.rs`，移植 `imagemgr_test.go` 全部用例）+ 14 路由 + 6 skeleton；`xyz-platform` 7（dwm 2 + recycle 5，含 `SHFILEOPSTRUCTW` 布局断言与 `XYZ_TRASH_TEST=1` 真机回收站用例）；`cargo fmt/clippy/test` 全绿。
  - 对拍：Go vs Rust 图片管理器 47/47 一致（config/browse/file/delete/service + 独立服务 `standalone.html`/静态资源/`/api/ui-state`/404 + 永久删除与真实回收站删除 + Range/304/416/多段 Range）；`image-settings.json` 字节级一致（除路径）；`e2e/image-manager.spec.ts` 对 release exe 10/10、`smoke.spec.ts` 10/10；桌面实机：`/xyz/images/service` → `http://127.0.0.1:9124/`，外置页渲染真实 ComfyUI 输出目录（自动探测、61 子目录、子目录 48 缩略图加载成功、`/api/ui-state` 与主应用共用）。

### S1.4 媒体：示例图 + LoRA 元数据 + SSRF
- **输入**：`internal/media/{exampleimages.go,lora.go,ssrf.go}`、`server/{exampleImages,lora}.ts`。
- **产出**：`xyz-server::media`、`xyz-core::{exampleimages,lora}`。
- **验收**：移植 `media_test`、`exampleimages_serve_test`；SSRF 白名单/私网判定 fail-closed。
- **状态**：✅ 完成（2026-12-27）。
  - 新增模块：`xyz-core::exampleimages`（SSRF `is_private_ip`/`is_allowed_media_url`/`parse_http_url`/`percent_decode_path`/`path_escape`/`query_escape`、`ExampleProgress`/`LocalExampleFile`/`DownloadMedia`/`DownloadResult`/`LoraItem` 结构体、`make_progress`、模型类型/哈希归一化、`normalize_download_item`/`dedupe_download_items`/`parse_remote_media`/`media_from_source`/`extract_remote_media`/`dedupe_remote_media`、`media_stem_candidates`/`safe_name_part`/`media_sort_value`/`safe_resolve`）；`xyz-core::lora`（`is_allowed_safetensors_path`/`allowed_roots`/`extract_safetensors_metadata`，`io.ReadFull` 的 `EOF`/`unexpected EOF` 语义）；`xyz-core::gopath` 从 `xyz-server` 迁入（新增 `ext`/`is_inside`/`system_time_millis`）；`xyz-server::file_serve`（从 `imagemgr` 抽出的通用 `serve_content`，`/xyz/images/file` 与 `/xyz/example-images/file/*` 共用）；`xyz-server::media`（`MediaManager`：120 s ComfyUI client + 60 s 媒体 client、`Mutex<ManagerState{active,last_prog,last_results,cached_root}>`、`JobState`；`/xyz/example*` 全部端点 + `POST /xyz/lora/extract-metadata`；`example_images_root` 缓存、`comfy_get_json`、`list_all_models` 分页、`resolve_download_items`、`check_example_images_needed`、`get_model_metadata`、`download_examples_for_item`、`download_media_file`（含 `assert_public_media_host` DNS 复查 + 临时文件 + rename 重试）、`list_local_example_files`（目录不存在 → `[]`，存在但空 → `null` 对齐 Go nil 切片）、`serve_example_file`、`open_folder`）。
  - 接入：`AppState.media: Arc<MediaManager>`；路由 `/xyz/lora/extract-metadata`（精确）、`/xyz/example`、`/xyz/example/` + `{*rest}`、`/xyz/example-images`、`/xyz/example-images/` + `{*rest}`、`/xyz/example-image-files`（精确，与 Go 注册一致）。
  - 依赖：根 `Cargo.toml` 的 `reqwest` 启用 `native-tls`（Windows 走 `schannel`），修复 HTTPS（`/xyz/anima/image` 的 donmai.us 与示例图 civitai 下载）；未引入 `regex`（手写 hash/排序解析）。
  - 对齐细节：含 Go 结构体的响应（`status`/`download`/`force-download`/`pause|resume|stop`/`example-image-files`/`lora extract-metadata`）手拼外层排序 JSON，结构体字段保持 Go 声明顺序；`DownloadResult.files`/`errors` 用 `Option` 匹配 Go nil → `null`；`os.Stat` 错误 op 对齐 Go Windows 的 `GetFileAttributesEx`；`force-download` 保留 `last_results` 确定性返回每个模型结果（Go `waitActive` 竞态见 PORT_DIFF P1-28）；顺带修正 S1.1 静态兜底：未知尾斜杠路径返回 404（原误实现为 301 `../<base>`）。
  - 测试：`xyz-core` 9 单测（含 exampleimages 3 + lora 2 + gopath 4）；`xyz-server` 25 单测（含 media 6 + file_serve 1）+ 集成 6（`tests/media.rs`：mock ComfyUI LoRA Manager 上游，覆盖 check/files/serve/Range/HEAD/force-download/409/pause/resume/stop/413/500/DNS 复查/LoRA 元数据）+ 16 imagemgr + 14 路由 + 6 skeleton；`cargo fmt/clippy/test` 全绿。
  - 对拍：Go vs Rust 媒体 49/49 一致（status/check/files/file 200/206/304/416/多段 Range/HEAD/415/400/404/500、force-download 无媒体/skip/model_hashes、pause/resume/stop、异步 download 轮询、非法 JSON/413、lora 提取 400/403/200/500/EOF/unexpected EOF、尾斜杠路由；`force-download.result` 归一化，见 P1-28）；release exe 重建（59 MB）后 `smoke.spec.ts` 10/10 + `image-manager.spec.ts` 10/10；HTTPS 实测 `/xyz/anima/image?url=https://cdn.donmai.us/` 返回上游 403（TLS 握手成功）。

### S1.5 代理
- **输入**：`internal/proxy/proxy.go`（156）、`vite.config.ts`。
- **产出**：`xyz-comfy::proxy`：`/comfy/*`（去前缀、保留 Host、WebSocket 透传、`/api/interrupt` 先清队列再中断、`/api/queue` DELETE/POST 兼容）、`/proxy/aliyun/*`（改 Host）。
- **验收**：移植 `proxy_test`；真实 ComfyUI 冒烟（如可用）。
- **状态**：✅ 完成（2026-12-27）。
  - 迁移：`xyz-server::proxy` 整体迁入 `xyz-comfy::proxy`（`xyz-server` 以 `pub use xyz_comfy::proxy` 兼容旧路径；`xyz-comfy` 新增 axum/tokio/reqwest/tokio-tungstenite/futures-util/serde_json 依赖，`xyz-server` 新增 `xyz-comfy` 路径依赖）。
  - 新增：`AliyunProxy`（`ALIYUN_TARGET = https://mt.cn-hangzhou.aliyuncs.com`，去 `/proxy/aliyun` 前缀、改写 Host（changeOrigin=true）、流式转发、不跟随上游 3xx、上游不可达 502）；`ComfyProxy::call` 改用 8 s 超时 client（对齐 Go `http.Client{Timeout: 8s}`）；`delete_queue` 对齐 Go：非对象 JSON → 400 `队列请求不是合法 JSON`，对象重新序列化（键排序），`null` 转发 `null`；`post_queue` 非法 JSON 原样转发。
  - 接入：`AppConfig` 新增 `aliyun_url: String`（默认 `ALIYUN_TARGET`，测试可指向 mock）；`AppState.aliyun: Arc<AliyunProxy>`；路由 `/proxy/aliyun`（307 尾斜杠重定向）、`/proxy/aliyun/` + `{*rest}`；`/comfy` 补 307 尾斜杠重定向（对齐 Go `ServeMux` + `http.Redirect`：GET/HEAD 带 `text/html; charset=utf-8`，GET 带 `<a href="...">Temporary Redirect</a>.

`）。
  - 测试：`xyz-comfy` 集成 11（`tests/proxy.rs`：移植 Go `proxy_test.go` 三条 + 非法 JSON + Host 保留/改写 + 不跟随 3xx + 502 + 默认目标）；`xyz-server` 新增 `tests/proxy_routes.rs`（307 重定向 GET/HEAD/POST + `/proxy/aliyun/*` 与 `/comfy/*` 转发到 mock）；`cargo fmt/clippy/test` 全绿。
  - 对拍：Go vs Rust 反代 17/17 一致（`/comfy`、`/proxy/aliyun` 307 重定向含查询串、`/comfy/` 与 `/comfy/*` 转发、queue 旧清空写法/clear/delete（含空格 JSON、null、数组）/非法 JSON、interrupt、`/comfyfoo` 与 `/proxy/aliyunfoo` 静态 404）；`/proxy/aliyun/*` 真实目标（HTTPS）由 Rust 侧 mock 单测 + release exe 实测覆盖（Go 目标硬编码无法指向 mock）。

### S1.6 手机联动
- **输入**：`internal/mobile/{sync.go,gen.go,helpers.go}`、`server/{mobileSync,mobileGen}.ts`。
- **产出**：`xyz-server::mobile`（`/api/mobile/*` SSE/tasks/图片、`/api/mobile/gen/*` 提交/排队/轮询/取图）。
- **状态**：✅ 完成（2026-12-27）。
  - 新增模块：`xyz-core::mobile`（常量 `MAX_TASKS=50`/`MAX_IMAGE_BYTES=20MB`/`MAX_QUEUE=10`/`HEARTBEAT_MS=20000`/`PAGE_HASH`/`GEN_MAX_QUEUE=5`/`GEN_MAX_TASKS=40`/`GEN_MAX_PROMPT_CHARS=4000`/`GEN_POLL_SECONDS=300`；`pick_lan_ip`、`parse_multipart`（对齐 Go 字节扫描与 `name="`/`filename="` 正则语义、`%XX` 解码）、`extract_texts_from_history`（单字符数组拼接、按内容去重、`None` 对齐 nil）、`build_wd14_workflow`、`wd14_defaults`、`GenParams`/`GenImage`/`GenTask` 结构体（Go 风格数字序列化：整数不带 `.0`）、`clamp_dim`、`sanitize_gen_params`（提示词校验/数值 clamp/默认值/seed 取整取模随机）、`build_text2img_workflow`、`format_iso_utc`/`now_iso`）；`xyz-platform::net::lan_ip`（`GetAdaptersAddresses` 枚举已启用非回环网卡 IPv4 → `pick_lan_ip`）；`xyz-server::mobile`（`SyncManager`：SSE 事件流 + 20 s 心跳线程、`/api/mobile/info`、tasks CRUD、multipart 上传（20 MB + 64 KB 上限）、WD14 工作流执行（system_stats 5 s → 上传 60 s → prompt 15 s → history 轮询 180 s）、图片字节；`GenManager`：`/api/mobile/gen` 提交/列表/详情/删除/成图代理（`/api/view` 60 s）、checkpoint 解析（`/api/object_info/CheckpointLoaderSimple` 精确/模糊/首项）、文生图工作流执行与 300 s 轮询）。
  - 接入：`AppConfig` 新增 `lan_ip: Option<Arc<dyn Fn() -> String + Send + Sync>>`（`xyz-app` 注入 `xyz-platform::net::lan_ip`，测试/未注入用 UDP 兜底）；`AppState` 新增 `mobile_sync`/`mobile_gen`；路由 `/api/mobile/gen`、`/api/mobile/gen/`、`/api/mobile/gen/{*rest}`（先于 `/api/mobile`）与 `/api/mobile`、`/api/mobile/`、`/api/mobile/{*rest}`。
  - 对齐细节：`MobileTask`/`GenTask`/`GenParams`/`GenImage` 结构体字段顺序与 `omitempty` 对齐 Go；`tasks`/`task` 响应手拼外层排序 JSON；`params` 用 `serde_json::Deserializer` 只读首个 JSON 值（对齐 Go `json.Decoder`）；`DELETE /api/mobile/tasks` 清空队列/任务/顺序；`/api/mobile/gen/tasks/<id>` 按 Go 语义（`segments[3]` 为 id）返回 404 `任务不存在`（见 PORT_DIFF P1-38）。
  - 测试：`xyz-core` 15 单测（新增 mobile 6：multipart/history 提取/LAN IP/WD14 工作流/参数清洗/文生图与 ISO 时间）；`xyz-server` 27 单测（新增 mobile 2）+ 集成 6（`tests/mobile.rs`：mock ComfyUI 上游，覆盖 info/SSE/tasks 全流程/图片/错误路径/gen 全流程/成图代理/参数校验/413）；`xyz-platform` 8（新增 net 1）；`cargo fmt/clippy/test` 全绿。
  - 对拍：Go vs Rust 手机联动 31/31 一致（info、tasks 空/非法 body、gen 空列表/未知方法/空提示词/非法 JSON/413、sync 创建→轮询→图片→列表→删除→404、gen 创建→轮询→成图 0/缺省 index/越界/`tasks` 别名 404/列表/删除、seed 取模与负数、SSE 首帧）；release exe 重建后 `smoke.spec.ts` 10/10。

### S1.7 NoobAI 服务
- **输入**：`internal/noobai/*.go`（6,470 行 + 31 MB 资源）、`internal/noobai/assets/`。
- **产出**：`xyz-core::noobai`（数据懒加载/紧凑索引、引擎、生图、LoRA 词、进度、状态）+ `xyz-server::noobai`（9135–9145 独立服务 + 静态资源）。
- **验收**：移植 `engine_test`、`generation_test`、`lora_test`、`progress_test`；内存对比（懒加载后宿主明显下降）。
- **状态**：✅ 完成（2026-12-27）。
  - 资源：`assets/noobai/`（31 MB，1161 文件）；`crates/xyz-core/build.rs` 打包为 `OUT_DIR/noobai_assets.bin` + `OUT_DIR/noobai_assets.rs`（`FILES: &[(&str,u32,u32)]` 按名排序）。
  - `xyz-core::noobai`：`assets`、`rng`（完整复刻 Go `math/rand` rngSource + `rng_cooked.rs` 607 项表）、`pinyin`（`encoding_rs::GBK` + 61 项 pinyinExtra + 96 项别名表，全量 0..0x10000 与 Go 0 差异）、`dataset`（类型/加载/懒加载 `character_index`/`artist_index`/搜索/响应结构体）、`state`（State/Settings/GenerationSettings/LoraRef/GenImage/GenJob/load/save/coerce/normalize/patch 解析）、`engine`（Roll/Assemble/UpdateState/apply_core/apply_mutex/apply_cap/trim_core_to_cap/summary）、`regexes`（`regex` crate + `(?-u:\b)` 对齐 Go ASCII 词边界）、`util`、`lora`、`lora_words`、`progress`、`workflow`（build_noobai_workflow/apply_lora_triggers/extract_enum/ComfyHistoryEntry/extract_gen_images/gen_image_url/pick_negative/now_rfc3339/gen_filename_prefix，`time` crate `local-offset`+`formatting`）；`gojson`（`go_float` 整数不带 `.0`、`go_number_value`、`escape_html_json` 对齐 Go `json.Encoder` 的 `<>&` 转义）。
  - `xyz-comfy::client`：`ComfyClient`（get/get_json/post_json/object_info/queue_prompt/history/interrupt/view_image/lora_list_page/status_text）；`xyz-comfy` 新增 `xyz-core` 路径依赖。
  - `xyz-server::noobai`：`NoobaiServer`（全部 `/api/*` 处理器、静态资源、artist_thumb 三级回退、gen job 运行/轮询/中断、进度 ws watcher、`clean_path_middleware` 307 对齐 ServeMux 路径清理）+ `NoobaiService`（9135–9145 独立线程 + current_thread runtime）+ `service_payload`；`noobai_theme.js`；`AppConfig` 新增 `noobai_service: bool`、`open_url: Option<OpenUrl>`；`AppState.noobai`；路由 `/xyz/noobai/service`。
  - 对齐细节：响应结构体（`HealthResponse`/`PoolsResponse`/`CharactersResponse`/`ArtistsResponse`/`OutfitsResponse`/`ScenesResponse`/`CharacterSearchResponse`/`ArtistSearchResponse`/`GenJobPayload` 等）直接 `Serialize` 保留 Go 结构体字段顺序（`json!` 会把结构体转成排序 `Value`）；`artist_search` 无命中时 `artists: null` 对齐 Go nil 切片；`settings`/`gen settings` POST `null` 按 Go 零值 normalize；`LoraRef` 全字段 `#[serde(default)]`；`/api//health` 等路径清理重定向 307 + `Temporary Redirect`（Go 1.26 exe 实测）。
  - 测试：`xyz-core` 新增 `tests/noobai_dataset.rs` 9 条 + `tests/noobai_engine.rs` 29 条（移植 engine_test/generation_test/lora_test）；`xyz-server` 新增 `tests/noobai.rs` 4 条（mock ComfyUI：health/pools/search/state/settings/roll/assemble/gen 全流程/慢生成与中断/open-images 注入/静态资源/artist_thumb/路径清理 307）；`cargo fmt/clippy/test` 全绿。
  - 对拍：Go vs Rust NoobAI 177/177 一致（health/pools/characters/artists/outfits/scenes/搜索/random/thumb/state/settings/roll 70+ 用例/assemble/gen options/loras/lora-preview/lora-words/gen settings/gen start-job-image/open-images 错误路径/theme/static/路径清理；`roll artist pick all` 因 Go `ArtistIndexRows` 同 post_count 排序不确定只比结构，见 PORT_DIFF P1-44）。
  - 内存：release exe（89.5 MB，内嵌 31 MB NoobAI 资源）`--web` 模式宿主：启动后（未触发索引）**29.5 MB WS / 5.9 MB Private**；`/api/health` 触发懒加载索引后 **72.0 MB WS / 46.4 MB Private**；同机 Go exe 宿主 **87.7 MB WS / 111.9 MB Private**（启动即加载全量索引）。
  - release exe 重建（89.5 MB）后 `smoke.spec.ts` 10/10；无残留进程。

### S1.8 桌面壳（WebView2）
- **输入**：`main.go`（477）、`internal/winchrome/winchrome.go`（217）、`winstate_test.go`。
- **产出**：`xyz-platform::{webview,window,dwm,shell,icons,firewall}` + `xyz-app` 启动流程：WebView2 窗口、9123 固定端口 + 顺延、单实例、DPI、窗口尺寸记忆、DWM 标题栏、`--web`、`openExternal`、防火墙、图标。
- **验收**：桌面窗口实机验证（尺寸/位置/单实例/标题栏/DPI/`--web`）；移植 `winchrome`/`winstate` 测试。
- **状态**：✅ 完成（2026-12-27）。
  - `xyz-platform::net::lan_addresses(port)`：枚举全部非回环、非链路本地 IPv4（`GetAdaptersAddresses`），`--web` banner 逐条打印 `局域网访问: http://<ip>:<port>/#/mobile-tag （手机同 Wi-Fi 可用）`（与 Go `lanAddresses` 同机实测 4 条一致）。
  - `xyz-app`：`run_web_mode(..., open_browser)`；桌面模式 WebView2 创建失败降级浏览器模式时 `open_browser=false`（对齐 Go `runWebMode(..., false)`，不自动开浏览器）；`openExternal` 注入保持（图片服务始终启动，P1-3 已复核）。
  - 测试移植：`xyz-platform::window::load_window_size`（移植 Go `winstate_test.go`：默认钳制/合法恢复/超大钳制/损坏回落/过小回落）、`dwm::attach_and_detach_detection`（移植 Go `TestAttachAndDetachDetection`）、`net::lan_addresses_are_local_ipv4_urls`；`xyz-platform` 11 单测全过。
  - 实机：release exe 桌面模式窗口标题 `ComfyUI XYZ Web`，宿主 45.6 MB WS / 9.2 MB Private（未加载 NoobAI 索引）；`/xyz/noobai/service` 与 `/api/mobile/info` 正常。

### S1.9 构建与打包
- **输入**：`desktop-source/scripts/build-exe.ps1`、`run-exe.bat`、`scripts/appicon.ico`。
- **产出**：`scripts/build-exe.ps1`（`cargo build --release` + 图标资源）、`run-exe.bat`、exe 命名 `ComfyUI-XYZ-Web.exe`。
- **验收**：单文件 exe 可双击运行；`--web` 可用；图标正确。
- **状态**：✅ 完成（2026-12-27）。
  - `crates/xyz-app/appicon.ico`（从源项目 `desktop-source/scripts/appicon.ico` 复制，7 帧 16–256px）+ `crates/xyz-app/build.rs`（`tauri-winres` 0.3.7 → `embed-resource` 3.0.12 编译 `.rc` 链接图标资源）；release exe 内 7/7 帧图标字节校验通过。
  - `run-exe.bat`（项目根，UTF-8 + `chcp 65001` + CRLF）：检查 exe 存在、可选 `[端口]` 参数（仅 `--web` 生效）、透传 `%*`；`scripts/build-exe.ps1` 文案更新（图标 + NoobAI 资源 + `run-exe.bat`）。
  - release exe 重建 **89.6 MB**；`smoke.spec.ts` 10/10；无残留进程。

### S1.10 Go 测试移植（125 条）
- **输入**：21 个 `*_test.go`（4,012 行）。
- **产出**：`crates/*/tests/` 对应 Rust 测试。
- **验收**：125 条等价用例全过（允许按 Rust 习惯拆分，但覆盖点一一对应）。
- **状态**：✅ 完成（2026-12-27）。
  - 新增 `docs/TEST_MIGRATION.md`：21 个 `*_test.go` / 125 条 `Test*` 逐条映射到 Rust 测试（`xyz-core` 单测 + 集成、`xyz-server` 单测 + 集成、`xyz-comfy` 集成、`xyz-platform` 单测）。
  - 补齐缺口：`xyz-platform::dwm` 新增 `COLOR_NONE` + `special_color_constants` + `#[ignore]` 的 `dwm_round_trip_probe`（移植 Go `TestDwmRoundTrip`，本机实测 caps 四项全 true、immersive dark 读回 1）；`xyz-server/tests/skeleton.rs` 新增 `ui_state_validation_cases`（`TestUiState_Validation`）与 `ui_state_corrupt_file_falls_back_to_empty`（`TestUiState_CorruptFile_FallsBackToEmpty`）；`xyz-server/tests/noobai.rs` 新增 `gen_options_and_degraded`（`TestLoadGenOptions`/`TestLoadGenOptionsDegraded`）。
  - 其余 119 条已在 S1.0–S1.9 覆盖（见映射表）；`cargo fmt/clippy/test` 全绿。

### S1.11 E2E 对拍（54 条）
- **输入**：`e2e/*.spec.ts`（6 个 spec）、`playwright.config.ts`（`DSH_EXE=1`）。
- **产出**：`scripts/run-e2e-rust.ps1`（启动 Rust exe + Playwright）。
- **验收**：54 条 E2E 对 Rust exe 全绿。
- **状态**：✅ 完成（2026-12-27）。
  - 新增 `scripts/run-e2e-rust.ps1`（启动 release exe 于 `.scratch/e2e-rust` `DSH_E2E=1 PORT=5199`，在源项目 `desktop-source` 跑 Playwright，结束清理进程）。
  - 6 个 spec / 54 条对 Rust release exe 全绿：`smoke` 10、`image-manager` 10、`theme` 10、`dataset` 8、`wardrobe` 11、`wheel` 5（39–40 s）。

### S1.12 Phase 1 内存测量与验收
- **产出**：`docs/BASELINE.md` 增加 Rust Phase 1 行；`RUST_REWRITE_CONTEXT.md` 更新。
- **验收**：宿主 ≤ 35 MB WS；总内存约 640–660 MB WS；Phase 1 可交付。
- **状态**：✅ 完成（2026-12-27）。
  - `xyz-platform::window::trim_working_set()`（`SetProcessWorkingSetSize(-1,-1)`）+ `xyz-app` 桌面模式启动 4 s 后调用一次（修剪文件映射页，私有内存不变）。
  - 桌面模式（15 s 空载，7 进程）：宿主 **16.9 MB WS / 9.3 MB Private**（≤ 35 MB WS 目标）；进程树 **599.9 MB WS / 338.4 MB Private**（Go 基线 734.1 / 506.4，WS -18% / Private -33%）；访问 `/api/health` 触发 NoobAI 索引懒加载后宿主 61.4 / 49.8 MB、进程树 654.3 / 388.4 MB。
  - `--web` 模式宿主：启动 29.5 MB WS / 5.9 MB Private；索引加载后 72.0 / 46.4 MB（Go 87.7 / 111.9 MB）。
  - `docs/BASELINE.md` 已增加 Rust Phase 1 行；release exe 89.6 MB；无残留进程。

---

## 5. Phase 2 — egui 原生 UI（主体，多周，按切片推进）

> 目标：逐面板替换为 egui 原生 UI，最终去掉 WebView2。每个切片：实现 → 门禁 → 截图对比 → 内存实测 → 更新记录。
> **UI 布局骨架、设计令牌、组件映射、16 页签 UI 拆解、视觉近似项见 [UI_MIGRATION_PLAN.md](./UI_MIGRATION_PLAN.md)。**

### S2.1 设计系统
- **输入**：`src/styles.css`（12,456 行）、`src/lib/theme.ts`（1,356）、`src/lib/color-helper.ts`、`lucide-react` 图标。
- **产出**：`xyz-ui::{tokens,fonts,icons,widgets,glass}`：明/暗/壁纸令牌、系统字体 mmap + Noto Sans SC 子集、Lucide 图标、四级按钮/输入框/下拉/弹窗/toast/tab/滑块/取色器/树/虚拟网格/画布/标签胶囊、毛玻璃近似。
- **验收**：视觉 Gate 对比通过；空载 ≤ 80 MB Private；`system_font_fallback` 关闭。
- **状态**：✅ 完成（2026-12-27）：`xyz-ui::{theme,glass,widgets}` + `xyz-media`；release 空载 17.8 MB WS / 67.9 MB Private；`system_font_fallback: false`。

### S2.2 外壳
- **输入**：`App.tsx`（1,240）、`AppSidebar.tsx`、`AppTopbar.tsx`、`OutputPanel.tsx`、`WorkspacePanels.tsx`、`ConnectionOverlay.tsx`、`AppModals.tsx`、`GlobalModals.tsx`、`ErrorBoundary.tsx`。
- **产出**：`xyz-app::screens::shell`：侧栏三组 + 折叠 + 数字键 1–9、顶栏（连接状态/主题/工具/通知）、工作区、输出面板（画廊/灯箱/对比/水印/作为输入图）、toast、连接遮罩、全局弹窗、错误边界。
- **验收**：布局与基线一致；交互可用；空载内存达标。
- **状态**：✅ 完成（2026-12-27）：`xyz-app::{tabs,api,state,app,screens}`；桌面默认 egui（`DSH_UI=webview` 回退）；截图对照基线布局一致；ui-state 读写与前端同格式。

### S2.3 ComfyUI 客户端 + 生成核心
- **输入**：`src/lib/comfyClient.ts`（1,105）、`comfyResult.ts`、`paramBuilders.ts`（598）、`workflowBuilders.ts`（1,572）、`useGeneration.ts`（776）、`useOptions.ts`、`useParams.ts`。
- **产出**：`xyz-comfy::{client,ws,lora_manager}` + `xyz-core::workflow` + `xyz-app::workers::generation`：options/object_info、提交、WS 进度/预览、history、queue、interrupt、错误处理。
- **验收**：工作流构造夹具全过；真实 ComfyUI 冒烟（如可用）。
- **状态**：✅ 完成（2026-12-27）：`xyz-core::workflow`（默认生图工作流 + 动态提示词 + 种子 + LoRA 语法 + 输出前缀）+ `xyz-app::generation`（object_info 选项、提交、WS 进度/预览、history 解析）；mock ComfyUI 集成测试通过。

### S2.4 默认生图
- **输入**：`components/features/Generation/DefaultGenerationPanel.tsx`、`PresetBar.tsx`、`Img2ImgControls.tsx`、`LoraChips.tsx`、`PromptTagBlocks.tsx`、`PromptSidebar.tsx`。
- **产出**：`xyz-app::screens::generation::default`。
- **验收**：页签 1 验收点全过；截图对比。
- **状态**：✅ 完成（2026-12-27）：`xyz-app::screens::default`（预设条/图生图/3 列表单/提示词/LoRA/开始生成/Ctrl+Enter/输出画廊+预览+灯箱）；截图对照基线布局一致。

### S2.5 多人工作流
- **输入**：`MultiGenerationPanel.tsx`、`MultiWorkspace.tsx`、`lib/multiCanvas.ts`、`multiCharacters.ts`、`useGeneration` 多人分支。
- **产出**：`xyz-app::screens::multi` + `xyz-core::multi`（+ `xyz-core::workflow::build_multi_prompt`）。
- **验收**：页签 2 验收点全过；画布交互可用。
- **状态**：✅ 完成（2026-12-27）：`xyz-core::multi`（模板 8 角色/角色增删复制/画布 mask 移动缩放/重叠检测/权重平衡）+ `build_multi_prompt`（MultiCharacterEditorNode 链）+ `screens/multi.rs`（预设条/图生图/基础表单/多人设置/角色画布/角色控制/底部按钮）；未迁移 feather 内阴影预览与缩放控制（见 PORT_DIFF P2-41）。

### S2.6 高清修复
- **输入**：`HighresGenerationPanel.tsx`、`DetailerControls.tsx`、`lib/detailerChain.ts`。
- **产出**：`xyz-app::screens::generation::highres`。
- **验收**：页签 3 验收点全过。
- **状态**：✅ 完成（2026-12-27）：`xyz-core::workflow::{DetailerParams,HighresParams,append_detailer_chain,build_highres_prompt}` + `screens/highres.rs`；预设条仅应用/保存/删除，图生图无遮罩编辑器（见 PORT_DIFF P2-31/32）。

### S2.7 Anima 生图
- **输入**：`AnimaGenerationPanel.tsx`、`lib/animaWorkflow.ts`、`useOptions` Anima 分支。
- **产出**：`xyz-app::screens::anima` + `xyz-core::anima`（+ `xyz-core::workflow::build_anima_prompt`）。
- **验收**：页签 4 验收点全过。
- **状态**：✅ 完成（2026-12-27）：`xyz-core::anima`（参数/阶段预设/预览估算）+ `build_anima_prompt`（模型栈/CFGZeroStar/精修/两级放大（easy hiresFix 与核心节点降级）/修复链/文字手写水印/保存预览）+ `Options` Anima 字段与缺失节点探测 + `screens/anima.rs`；词库/造型台按钮待 S2.15/S2.16（见 PORT_DIFF P2-48）。

### S2.8 三视图
- **输入**：`SheetGenerationPanel.tsx`、`lib/characterSheet.ts`、`useSheetLora.ts`。
- **产出**：`xyz-app::screens::generation::sheet` + `xyz-core::sheet`。
- **验收**：页签 5 验收点全过。
- **状态**：✅ 完成（2026-12-27）：`xyz-core::sheet`（`SheetParams`/`SheetLoraConfig`/`SheetReference` 与前端同 JSON（`override` 键）、`default_sheet_params` 复刻 `makeSheetParams`、`sheet_lora_spec`/`sheet_anima_stages`、`compose_sheet_prompt` 去重拼装、`resolve_sheet_lora`/`sheet_lora_candidates`/`upsert_sheet_lora`、`to_sheet_anima_params`/`to_sheet_sdxl_params`、`build_sheet_prompt` 按模式分发既有 builder）+ `screens/sheet.rs`（模式 segmented、模型未就绪警告、三视图 LoRA 卡（自动挂载/权重/补触发词/补背景词/重新检索/改用其它 LoRA/状态行）、主体 + 固定视角 chips、角色描述/画风附加词、最终正向提示词预览与复制、参考图卡（上传/清除/提示/自动下调重绘）、Anima 模型栈 + 基础表单 + LoRA 列表、Anima 高级卡（档位预设/放大模型/百分比/阶段 pills）、SDXL 修复卡（6 开关 + 高修参数 + 5 个修复面板）、底部 开始生成/添加 LoRA）+ `AppState::{persist_sheet_params,start_sheet_generation,load_sheet_loras,upload_sheet_reference}` 与 `AppEvent::{SheetLoras,SheetReferenceUploaded}`；`comfyui_sheet_params` 持久化。

### S2.9 文字特效
- **输入**：`TextGenerationPanel.tsx`、`DrawTextControls.tsx`、`DrawTextCanvas.tsx`、`HandwritingBoardModal.tsx`、`WatermarkModal.tsx`、`lib/handwriting.ts`、`watermark.ts`、`watermark-bake.test.ts`。
- **产出**：`xyz-app::screens::text`（+ `xyz-core::workflow::{DrawTextParams,HandwritingParams}` 已有；`Options.fonts` 来自 `DrawTextAdvanced`）。
- **验收**：页签 12 验收点全过；手写板/水印/自动水印烙入工作流。
- **状态**：✅ 完成（2026-12-27）：文字特效页签（启用/同步尺寸/手写图层/自绘预览与拖拽定位/排版/特效/渐变/底部 4 按钮）+ 手写板弹窗（画笔/橡皮/撤销/清空，导出彩图+mask 双 PNG 上传）；自动水印弹窗随输出灯箱切片迁移（`drawText.watermark` 字段原样往返，见 PORT_DIFF P2-38）。

### S2.10 XYZ 控制器
- **输入**：`XyzController.tsx`、`XyzPreview.tsx`、`XyzReviewOverlay.tsx`、`XyzHelpModal.tsx`、`lib/xyz.ts`、`xyzReview.ts`、`useXyz.ts`、`useXyzReview.ts`。
- **产出**：`xyz-app::screens::xyz` + `xyz-core::xyz`。
- **验收**：页签 13 验收点全过；轴展开/网格导出/复盘夹具通过。
- **状态**：✅ 完成（2026-12-27）：`xyz-core::xyz`（`XyzAxis`/`XyzCombination`/`XyzLoraRef`、`parse_axis_values`（枚举/数值范围/花括号展开/LoRA 库序号与通配符）、`build_xyz_combinations`（笛卡尔积 + 排除索引保留 originalIndex）、`apply_xyz_patch`/`apply_special_xyz_patch`（嵌套层按层合并 + LoRA 占位回填 + 追加 LoRA）、`field_label`/`axis_value_placeholder`/`xyz_fields`/`xyz_presets`、`build_xyz_prompt`（四目标分发 + 借用 drawText））+ `xyz-core::xyz_review`（`compute_metrics`/`normalize_batch`/`aggregate_insights`）+ `screens/xyz.rs`（目标模板 select/组合数/怎么用/预设条；X/Y/Z 轴行；组合预览（活跃计数/预计分钟/前 100 条点击排除）；顺序执行/中断队列/智能复盘/重试失败/导出结果/导出网格；复盘控制条（热度层/最优/回填到面板/insights chips）；结果网格（缩略图/灯箱/评分角标/错误/重跑）；帮助弹窗）+ `xyz_grid.rs`（SVG + resvg + 系统字体导出网格 PNG）+ `AppState` 队列状态机（`start_xyz_queue`/`advance_xyz_queue`/`stop_xyz_queue`/`rerun_xyz_item`/`retry_failed_xyz`/`start_xyz_review`/`export_xyz_results`/`export_xyz_grid`/`apply_xyz_combo`）与 `AppEvent::{XyzLibrary,XyzReviewProgress,XyzReviewDone}`；`comfyui_xyz_target`/`comfyui_xyz_axes` 持久化。

### S2.11 WD14 打标
- **输入**：`TaggingPanel.tsx`、`FolderField.tsx`、`MobileConnectDialog.tsx`、`MobileQrBox.tsx`、`MobileSyncFeed.tsx`、`lib/wd14Workflow.ts`、`mobileSync.ts`、`lanAddress.ts`、`qrCode.ts`、`useTagging.ts`、`useMobileTasks.ts`。
- **产出**：`xyz-app::screens::tagging` + `xyz-core::mobile`。
- **验收**：页签 11 验收点全过；手机联动可用。
- **状态**：✅ 完成（2026-12-27）：`xyz-core::tagging`（4 组参数与 `useTagging` 默认值同 JSON；WD14/CL 单图/CL 批量/WD 批量工作流逐节点对齐；`append_prompt_text` 去重追加；`time_ago`）+ `screens/tagging.rs`（5 tab：WD 单图/CL 单图/CL 批量/WD 批量/手机同步；虚线图片框 rfd+拖放；FolderField 浏览 `/xyz/fs/folders` 子目录 chips + 上一级；手机同步任务卡/复制/删除/清空确认/应用目标/展开全文；二维码（`qrcode` 0.15 自绘）+ 手机连接弹窗）+ `AppState` 单图上传→提交、批量顺序队列、`apply_mobile_tags`、手机任务 1s 轮询（替代 SSE，见 PORT_DIFF P2-61）、`Options` 新增 `wd_models/wd_devices/cl_models`；6 个持久化键。


### S2.12 LoRA 管理
- **输入**：`LoraManagerPanel.tsx`、`LoraCard.tsx`、`LoraChips.tsx`、`FolderSidebar.tsx`、`LoraModals.tsx`、`LoraModalsPanes.tsx`、`LoraExampleParts.tsx`、`LoraMedia.tsx`、`LoraRecipesPanel.tsx`、`lib/lora-helper.ts`、`lora-media.ts`、`folderTree.ts`、`useLoras.ts`（771）。
- **产出**：`xyz-app::screens::lora` + `xyz-core::lora`。
- **验收**：页签 15 验收点全过；卡片/文件夹树/详情/示例图/视频预览/插入目标。
- **状态**：✅ 完成（2026-12-27）：`xyz-core::lora_manager` + `xyz-core::translation` + `screens/lora.rs`；列表/文件夹树/筛选/无限滚动/卡片/详情/触发词/配方/示例图/设置弹窗；视频显示占位、NSFW 用深色遮罩、`dataset`/`wardrobe` 插入目标暂 toast（见 PORT_DIFF P2-69–P2-76）。

### S2.13 记事本
- **输入**：`NotesPanel.tsx`、`NotesManagerPanel.tsx`、`useNotes.ts`、`server/notes.ts`。
- **产出**：`xyz-app::screens::notes`。
- **验收**：页签 16 验收点全过；自动保存/冲突 409/附件/标签。
- **状态**：✅ 完成（2026-12-27）：`screens/notes.rs` + `xyz-media::data_url`；列表/搜索/标签筛选/标签 chips/附件图（400px JPEG data URL ≤6）/删除确认/宽屏切换；2s 防抖保存、409 冲突对齐 revision 并重试、离开页签落盘；正文为纯文本编辑（HTML 原样显示，见 PORT_DIFF P2-15）。

### S2.14 幸运大转盘
- **输入**：`LuckyWheelPanel.tsx`、`WheelDisc.tsx`、`lib/luckyWheel.ts`、`spinWheel.ts`、`promptLibrary.ts`。
- **产出**：`xyz-app::screens::wheel` + `xyz-core::wheel`。
- **验收**：页签 14 验收点全过；持久化/恢复默认/允许 R18。
- **状态**：✅ 完成（2026-12-27）：`xyz-core::wheel` + `screens/wheel.rs`；盘面自绘/转动与连转/锁定/历史/扇区编辑/`comfyui_xyz_wheel` 持久化；应用仅支持默认生图（其余模板待迁移，见 PORT_DIFF P2-19）。

### S2.15 Anima 词库
- **输入**：`components/features/AnimaLibrary/*`、`lib/anima/*`、`useAnimaData.ts`、`useAnimaComposer.ts`、`public/data/anima/`（6.7 MB）。
- **产出**：`xyz-app::screens::anima` + `xyz-core::anima`。
- **验收**：页签 7 验收点全过；数据按需加载；内存达标。
- **状态**：✅ 完成（2026-12-27）：`xyz-core::anima_library` + `screens/anima_library.rs`；画廊/拼接台/抽卡/Danbooru 四视图；数据按需从内嵌 dist 读取、离开页签释放、画廊索引式过滤（不物化 4 万卡片）；见 PORT_DIFF P2-77–P2-83。

### S2.16 Anima 造型台
- **输入**：`components/features/Wardrobe/*`（18 个组件）、`lib/wardrobe/*`（约 6,000+ 行）、`useWardrobe.ts`（540）、`useWardrobeData.ts`、`public/data/wardrobe/`（50 MB）。
- **产出**：`xyz-app::screens::wardrobe` + `xyz-core::wardrobe`。
- **验收**：页签 8 验收点全过；201/201 对拍；缩略图 LRU；内存达标。
- **状态**：✅ 完成（2026-12-27）：`xyz-core::wardrobe` 数据层 + 引擎全量移植（rng/slots/weights/nsfw/link/outfit_triplet/overrides/mutex/levels/characters/scenes/draw/sanitize/pose_pack/outfit_style/collect/duo/near/repair/skin_moisture/scene_clothing/outfit_library/text），201/201 对拍全等；`xyz-app::screens::wardrobe`（状态与动作 / 五件套持久化 / 参数树 15 段 57 字段选项抽屉 / 角色库 2,432 / 服装库 167 / 场景库 782 五子页签 + 画幅三态 + 勾选池 / 命名预设 / 结果区 + 干爽过滤 19 条 / 画廊 / LoRA 管理与简易选择器 / 生图设置 / 服装预设弹窗 / 确认弹窗）；缩略图独立 32 MB LRU + 仅可视卡片懒加载；LoRA 页签「造型台」插入目标接线；截图 `.scratch/wardrobe-shots/`；fmt/clippy/test 全绿；差异见 PORT_DIFF P2-102..P2-110。

### S2.17 Anima 工作台
- **输入**：`WorkbenchPanel.tsx`、`lib/wardrobe/workbench.ts`、`useAnimaComposer.ts`。
- **产出**：`xyz-app::screens::workbench`。
- **验收**：页签 9 验收点全过。
- **状态**：✅ 完成（2026-12-27）：`xyz-core::wardrobe_workbench` + `screens/workbench.rs`；复用拼接台 UI（`ComposerTarget::Workbench`）；「← 词库拼接台」整份追加去重、「← 造型台上一轮」读 `comfyui_wardrobe_state.lastResult.slots`（内容五区 replace、extra 追加、画师保留）；追加/覆盖/清空/复制/词库跳转；见 PORT_DIFF P2-84–P2-86。

### S2.18 NoobAI 抽取
- **输入**：`NoobaiPanel.tsx`、`internal/noobai/assets/*`（31 MB）、`internal/noobai/*.go` 引擎。
- **产出**：`xyz-app::screens::noobai` + `xyz-core::noobai`。
- **验收**：页签 10 验收点全过；独立生图/连抽/进度/输出目录。
- **状态**：✅ 完成（2026-12-27）：`screens/noobai.rs`（服务状态 + 系统浏览器打开 + 复制地址 + 重新检测）；NoobAI 服务页面本身由 Rust 服务端 9135–9145 提供（Phase 1 已对拍 177/177）；原生端不内嵌 iframe（见 PORT_DIFF P2-35）。

### S2.19 数据集工作台
- **输入**：`components/features/Dataset/*`、`lib/dataset/*`、`useDatasetRun.ts`（339）。
- **产出**：`xyz-app::screens::dataset` + `xyz-core::dataset`。
- **验收**：页签 6 验收点全过；caption/manifest/同名 `.txt`。
- **状态**：✅ 完成（2026-12-27）：`xyz-core::dataset`（476 词内置池 + 旧池迁移、`build_dataset_plan` 与 TS 12 条逐字段对拍、`build_dataset_signature` 对拍一致、caption/manifest/`> Save Text` 节点）+ `screens/dataset.rs`（角色与画风/角色锚点/模型与采样/落盘与 caption、变化轴编辑器、计划表、结果网格、顺序队列含超时/停止/补齐/caption 写盘）；见 PORT_DIFF P2-87–P2-92。

### S2.20 主题面板
- **输入**：`components/theme/*`（ThemePanel/PaletteEditor/ThemeLibraryList/WallpaperEditor）、`lib/theme.ts`、`useThemeLibrary.ts`、`useWatermarkSettings.ts`。
- **产出**：`xyz-app::screens::theme` + `xyz-ui::tokens`。
- **验收**：主题库/调色板/壁纸/明暗切换/首帧预绘制/窗口标题栏跟随。
- **状态**：✅ 完成（2026-12-27）：`xyz-app::theme_panel` + `xyz-ui::theme` 辅助函数；主题库/调色板（基础+高级）/壁纸上传与 URL/明暗基底/标题栏取色/实时生效与回滚；壁纸拖放未迁移（见 PORT_DIFF P2-23）。

### S2.21 提示词编辑器 + 提示词侧栏 + 翻译工具
- **输入**：`PromptEditorDialog.tsx`（915）、`PromptEditorData.ts`、`PromptSidebar.tsx`（593）、`PromptTagBlocks.tsx`、`TranslationToolDialog.tsx`、`lib/promptLibrary.ts`、`translation.ts`、`promptLint.ts`、`promptUtils.ts`、`dynamicPrompt.ts`、`wildcards.ts`。
- **产出**：`xyz-app::screens::prompt` + `xyz-core::prompt`。
- **验收**：17,222 条词库加载 +4–8 MB；导入导出/胶囊/权重/翻译/通配符。
- **状态**：✅ 完成（2026-12-27）：`xyz-core::prompt`（词条/导入导出/标签解析与权重/lint/动态提示词与通配符/翻译索引/预设词包）+ `xyz-core::translation`（本地词典 + MyMemory/百度/阿里云 请求构造与签名，HMAC-SHA1 与 node crypto 参考值一致）+ `xyz-app::screens::prompt`（编辑器弹窗三栏、侧栏覆盖层、翻译工具弹窗、通配符助手、标签块胶囊、lint 徽标；默认生图页签接入标签块 + lint）；词库 17,222 条实测 7.47 MB（丢弃冗余 `search_text`）；截图 `.scratch/prompt-*-shots/out/`；fmt/clippy/test 全绿（xyz-core 200、xyz-app 149）；差异见 PORT_DIFF P2-93..P2-101。

### S2.22 启动器 + 通知设置 + 欢迎弹窗 + 错误边界
- **输入**：`LauncherDialog.tsx`、`NotifierSettingsPanel.tsx`、`WelcomeModal.tsx`、`ErrorBoundary.tsx`、`lib/notifier.ts`、`launcherClient.ts`。
- **产出**：`xyz-app::screens::modals`。
- **验收**：启动器 CRUD/图标提取/启动；通知设置；欢迎弹窗；错误边界。
- **状态**：✅ 完成（2026-12-27）：`xyz-app::modals` + `XyzApp::ui` catch_unwind 兜底 + `shell::beep`；桌面系统通知（Notification API）未迁移，仅应用内 toast + 提示音（见 PORT_DIFF P2-27）。

### S2.23 外置图片管理页 + 手机页
- **输入**：`standalone.html`、`src/standalone.tsx`、`components/mobile/*`、`components/features/ImageManager/StandaloneImageManager.tsx`。
- **产出**：Rust 服务端继续发这两套网页（不占桌面内存）；验证从 Rust 服务访问正常。
- **验收**：外置图片管理页 9124–9133 可用；手机页 `#/mobile-tag` 可用。
- **状态**：✅ 完成（2026-12-27）：`--web` 实测主页面/`mobile-tag` 路由/`/api/mobile/tasks` 200；外置图片管理服务 9124 返回 200（标题「图片管理 · ComfyUI XYZ」）、`standalone-*.js` 200、`/xyz/images/service` 返回 9124 地址；无残留进程。

### S2.24 切换与发布
- **输入**：`run-exe.bat`、`README.md`、`CHANGELOG.md`、`scripts/build-exe.ps1`。
- **产出**：替换 `ComfyUI-XYZ-Web.exe`、更新 `run-exe.bat`、README/CHANGELOG、Release 说明、`PORT_DIFF_AND_TODO.md`。
- **验收**：完全运行清单 §0 全部勾选；Go exe 回滚路径保留。
- **状态**：✅ 完成（2026-12-28）：移除 WebView2 壳（删除 `xyz-platform::webview`、`wry`/`tao` 依赖、`DSH_UI=webview` 分支；`Cargo.lock` 减 1,317 行）；`scripts/build-exe.ps1 -SkipDistSync` 产出 release exe 104.4 MB 并替换 `ComfyUI-XYZ-Web.exe`；`run-exe.bat` 更新为原生窗口启动 + 回滚说明；新增 `CHANGELOG.md`、`docs/RELEASE_NOTES.md`；README 更新状态/运行/回滚/内存；Go 版 exe 与 `data/` 原样保留在源项目（回滚直接运行 Go exe）。

---

## 6. Phase 3 — 全量回归与收尾（2–3 天）

### S3.1 全量回归
- 16 页签逐页截图对比基线；核心链路实机冒烟（真实 ComfyUI 如可用）；逐页内存实测；中文 IME；窗口尺寸记忆；单实例；`--web`；外置图片管理页；手机页。
- **状态**：✅ 完成（2026-12-28）：16 页签 release exe 截图（`.scratch/p3-shots/<tab>/out/{shell-light,shell-dark}.png`，montage 检查通过）；逐页内存实测（WS/Private MB：default 22.3/77.6、multi 15.3/78.8、highres 15.6/77.5、anima 16.1/79.9、sheet 15.3/79.1、dataset 15.7/79.2、anima-library 25.5/174.4、wardrobe 29.7/171.6、workbench 15.7/78、noobai 12.6/77、wd14 18.8/77.4、text 12.8/75.9、xyz 16.1/79.3、slots 13.2/78.7、loras 22.5/157.9、notes 11.9/75.8）；`--web` 主页面/`#/mobile-tag`/`/api/mobile/tasks` 200、`/xyz/images/service` 返回 9124；外置图片管理页 9124 返回 200（标题「图片管理 · ComfyUI XYZ」）、`/xyz/images/config` 200；窗口尺寸记忆（`window-state.json` 1200×800 → 客户区 1200×800）；单实例（第二实例弹原生提示框、不启第二个服务）；无残留监听端口；**54/54 Playwright E2E 对 Rust exe 全绿**（`scripts/run-e2e-rust.ps1`，32.6s）；中文 IME 为人工项（egui/eframe 默认启用系统 IME，未自动化输入法测试）。

### S3.2 文档与发布
- 更新 `README.md`、`CHANGELOG.md`、Release 说明；`PORT_DIFF_AND_TODO.md` 记录视觉/行为近似项。
- **状态**：✅ 完成（2026-12-28）：`README.md`、`CHANGELOG.md`、`docs/RELEASE_NOTES.md`、`docs/PORT_DIFF_AND_TODO.md`（P2-1..P2-110）、DoD §0 勾选。

### S3.3 回滚演练与收尾
- 切回 Go exe 验证 `data/` 兼容；确认无残留进程/端口；清理 `.scratch/`。
- **状态**：✅ 完成（2026-12-28）：Rust `--web` 写入 ui-state（含自定义键）/notes/prompts/wildcards → Go exe `--web` 读取一致（自定义键保留）→ Go 追加写入 → Rust 再读一致；文件顶层键一致；无残留进程/端口；`.scratch/` 已清理大体积临时目录（go-cache / baseline-app / phase1-rust / *-mem / parity-go / s1-desktop* / noobai-probe / p3-rollback / p3-web，保留截图证据 123 MB）。
- **状态**：⏳ 待开始。

---

## 7. 测试夹具清单（S0.4 输入）

### 7.1 前端 vitest（78 文件，按域分组）

| 域 | 文件 |
|---|---|
| 造型台（24） | `lib/wardrobe/{aspectOverride,characters,core,customRole,duo,generation,levels,near,outfitLibrary,outfitStyle,parity,persist,pickPool,pinnedPlace,poolPick,rng,roleTag,sceneClothing,scenes,skinMoisture,thumbs,v5,workbench}.test.ts` + `components/features/Wardrobe/{WardrobeLoraSection,WardrobeResultPanel}.test.tsx` |
| Anima（8） | `lib/anima/{compose,danbooru,gacha,galleryIndex,persist,prng,store,tags}.test.ts` |
| 生成/工作流（8） | `lib/{animaWorkflow,characterSheet,comfyResult,img2img,multiCanvas,multiCharacters,wd14Workflow,workflowBuilders}.test.ts` |
| 提示词/词库（5） | `lib/{dynamicPrompt,promptLibrary,promptLint,promptUtils,wildcards}.test.ts` + `components/PromptEditorData.test.ts` + `components/PromptTagBlocks.test.tsx` |
| 数据集/图片（4） | `lib/{dataset,imageManager,imageMetrics,handwriting}.test.ts` |
| 主题/转盘/其它（12） | `lib/{theme,luckyWheel,spinWheel,watermark,watermark-bake,notifier,presets,generationPresets,lora-helper,lora-media,folderTree,lanAddress,mobileSync}.test.ts` |
| Hooks（7） | `hooks/{useDatasetRun,useGeneration,useLoras,useOptions,usePersistentState,useXyz}.test.ts` |
| 组件/常量（6） | `components/ErrorBoundary.test.tsx`、`components/features/Lora/{FolderSidebar,LoraCard,LoraChips}.test.tsx`、`constants/tabs.test.ts` |

### 7.2 夹具文件

- `src/lib/wardrobe/__fixtures__/`：`parity.json`（201 对拍）、`parity-random.json`、`core-cases.json`、`char-style-cases.json`、`option-levels.json`、`role-levels.json`、`scene-cases.json`、`tag-levels.json`。
- `src/data/workflows/`：`highres_fix_v1.json`、`noob_fix.json`；`src/data/multiTemplate.ts`。
- 内置数据：`public/data/prompt-library/`（5.3 MB）、`public/data/anima/`（6.7 MB）、`public/data/wardrobe/`（50 MB，含 2,432 缩略图 + 562 场景预览 + 120 服装预览）。

### 7.3 Go 测试（21 文件，125 条）

`internal/api/{anima_image,api,imagemgr,static,theme,trash_windows,uistate,window}_test.go`、`internal/launcher/launcher_test.go`、`internal/media/{exampleimages_serve,media}_test.go`、`internal/mobile/mobile_test.go`、`internal/noobai/{engine,generation,lora,progress}_test.go`、`internal/proxy/proxy_test.go`、`internal/storage/storage_test.go`、`internal/winchrome/{dwm_probe,winchrome}_test.go`、`winstate_test.go`。

### 7.4 E2E（6 spec，54 条）

`e2e/{dataset,image-manager,smoke,theme,wardrobe,wheel}.spec.ts` + `e2e/mocks.ts`。

---

## 8. 新会话执行协议（每次开工照做）

1. **读**：`docs/RUST_REWRITE_CONTEXT.md` §0 → 本文件 §0/§2 → 当前切片条目 → 对应契约文档（`ROUTE_CONTRACT.md` / `DATA_SCHEMA.md` / `UI_MIGRATION_PLAN.md` / `FILE_MAP.md`）。
2. **选**：从第一个未勾选且依赖已完成的切片开始（当前：S0.1）。
3. **看**：读该切片「输入」列出的源文件（只读；不改源项目）。
4. **做**：在「产出」列出的 crate/文件里实现；改动范围不超出切片。
5. **验**：
   - `cargo fmt --all -- --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
   - 切片专属验收（截图对比 / 内存测量 / parity / E2E / 夹具）。
6. **记**：
   - 勾选本文件对应切片 `[x]`（或状态改 ✅）。
   - 在 `RUST_REWRITE_CONTEXT.md` §6 追加一行（切片、日期、内容、验证、状态）。
   - 更新 `RUST_REWRITE_CONTEXT.md` §0.1 / §0.7（当前状态与下一步）。
7. **约束**：所有产物写项目内（不写 C 盘 / 用户目录）；不改源项目代码与 `data/`；不 commit/push 除非用户明确要求；真实 ComfyUI output 只读。
8. **卡住**：把阻塞点写进 `RUST_REWRITE_CONTEXT.md` §0.7 并向用户说明；不要猜测或伪造结果。

### 8.1 前三个会话怎么开工（建议）

- **会话 1（S0.1 + S0.2）**：建 CI；用源项目 Go exe 采集 16 页签 + 关键弹窗的截图与逐页内存，产出 `docs/BASELINE.md` 与 `docs/baseline/`。所有脚本/输出在项目内（`.scratch/` 或 `docs/baseline/`），不写 C 盘、不污染源项目 `data/`。
- **会话 2（S0.3 + S0.4）**：跑令牌/图标/路由/数据 schema 抽取脚本（产出 `assets/tokens.json`、`assets/icons.json`，并与 `ROUTE_CONTRACT.md`/`DATA_SCHEMA.md` 对照）；把造型台 201 对拍等夹具复制到 `crates/xyz-core/tests/fixtures/`，建 `docs/FIXTURE_INVENTORY.md`。
- **会话 3（S0.5 + S0.6 + S1.0）**：做视觉 Gate 原型（外壳 + 主题 + 字体 + 图标）并与基线对比；补齐截图对比/parity 脚本；开始 S1.0 walking skeleton（先 `--web` 模式跑通静态 + ui-state + 代理，再接 WebView2 窗口）。

---

## 9. 风险与回滚（摘要，详见 PLAN §9）

- 工作量主体是前端 56k 行 TS/TSX + 12.5k 行 CSS；按切片推进，Phase 1 可独立交付。
- 视觉近似（毛玻璃/动画/画布）记录在 `PORT_DIFF_AND_TODO.md`，不阻塞功能验收。
- 造型台 201 对拍、工作流构造、提示词 lint、数据集、XYZ、转盘夹具是回归红线。
- 回滚：Go exe 与 `data/` 原样保留；Rust 版先独立 exe 并行，稳定后替换。
