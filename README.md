# comfyui-xyz-demo-rs

ComfyUI XYZ Demo 的 Rust 重构工程（**B 方案**：纯 Rust 原生 UI + Rust 后端，去掉 WebView2 / Go / React 运行时）。
目标：**UI 布局不变、功能不变、数据格式不变**，把内存占用压到最低。

- 源项目：`F:\demo\comfyui-xyz-demo`（基线 v0.9.1，commit `e12d358`）
- 参考先例：`F:\demo\comfy-manager-rs`（同机已落地的 Rust egui 重构）

## 文档

- 完整评估与重构方案：[docs/RUST_REWRITE_PLAN.md](docs/RUST_REWRITE_PLAN.md)
- **从零到完全运行的切片级执行手册**：[docs/PORTING_ROADMAP.md](docs/PORTING_ROADMAP.md)（完成定义 DoD、S0.1–S0.6 / S1.1–S1.12 / S2.1–S2.24 / S3.1–S3.3、夹具清单、新会话执行协议）
- **UI 迁移方案（React/CSS → egui）**：[docs/UI_MIGRATION_PLAN.md](docs/UI_MIGRATION_PLAN.md)（布局骨架、设计令牌、组件映射、16 页签 UI 拆解、视觉近似项、UI 切片验收）
- **架构决策记录（ADR）**：[docs/ARCHITECTURE_DECISIONS.md](docs/ARCHITECTURE_DECISIONS.md)（15 条决策、依赖清单、线程/状态/事件、风险登记、未决问题）
- **HTTP 路由契约**：[docs/ROUTE_CONTRACT.md](docs/ROUTE_CONTRACT.md)（主应用/外置图片服务/NoobAI 服务/代理/ComfyUI 客户端/静态缓存/端口）
- **数据文件 schema**：[docs/DATA_SCHEMA.md](docs/DATA_SCHEMA.md)（ui-state 全部 key、prompts/notes/launcher/wildcards/wallpapers/window/noobai、兼容清单）
- **源文件 → Rust 全量映射**：[docs/FILE_MAP.md](docs/FILE_MAP.md)（Go / TS 中间件 / lib / hooks / components / 测试夹具 / 内置数据）
- **交接记录（新会话 / 其他 AI 先读）**：[docs/RUST_REWRITE_CONTEXT.md](docs/RUST_REWRITE_CONTEXT.md)
- 硬约束：[AGENTS.md](AGENTS.md)

## 当前状态（2026-12-27）

- **Phase 0（基线/夹具/令牌/视觉 Gate）**：✅ 完成。
- **Phase 1（Rust 后端 + WebView2 壳，S1.0–S1.12）**：✅ 完成。Go 后端全部路由/反代/NoobAI 服务/手机联动/图片管理器已用 Rust 重写并对拍（NoobAI 177/177、路由/媒体/手机等对拍全过）；Go 测试 125 条映射；54 条 Playwright E2E 全绿；release exe 约 98 MB；桌面空载宿主 16.9 MB WS / 9.3 MB Private。
- **Phase 2（egui 原生 UI，S2.1–S2.24）**：✅ 完成（S2.1–S2.24）：
  - S2.1 设计系统（`xyz-ui::{theme,glass,widgets}` + `xyz-media` 纹理 LRU/解码）；
  - S2.2 外壳（侧栏三组/折叠/数字键、顶栏、进度条、工作区 + 输出面板、连接遮罩、主题面板、toast、ui-state、壁纸与 DWM 跟随）；
  - S2.3 生成核心（`xyz-core::workflow` + `xyz-app::generation`：提交/WS 进度/预览/history 解析）；
  - S2.4 默认生图页签（预设条、图生图、表单、提示词、LoRA、开始生成/Ctrl+Enter、输出画廊/预览/灯箱）。
  - S2.13 记事本页签（列表/搜索/标签筛选、标签 chips、附件图压缩上传、2s 防抖自动保存与 409 冲突重试、宽屏编辑）。
  - S2.14 幸运大转盘页签（自绘盘面与径向标签、单转/连转/停止、锁定/移除、历史回填、扇区编辑、空格快捷转动、`comfyui_xyz_wheel` 持久化）。
  - S2.20 主题面板完整版（主题库复制/重命名/删除、调色板基础+高级令牌取色与还原、壁纸上传/URL/填充/压暗/不透明度/毛玻璃、明暗基底与标题栏取色、实时生效与放弃修改）。
  - S2.22 启动器 / 通知设置 / 欢迎弹窗 / 错误边界（外部工具 CRUD+图标提取+启动、`comfyui_notifier` 设置与通知记录、首次启动欢迎弹窗、渲染 panic 兜底卡片、完成提示音）。
  - S2.5 多人工作流页签（`build_multi_prompt` + MultiCharacterEditorNode 链、角色画布拖拽/缩放与重叠提示、角色控制卡、多人设置、预设条）。
  - S2.6 高清修复页签（`build_highres_prompt` + detailer 链、放大/修复开关、高修参数、5 个修复面板、预设条、Ctrl+Enter）。
  - S2.7 Anima 生图页签（`build_anima_prompt` 模型栈/CFGZeroStar/精修/两级放大/修复链、阶段 pills 与档位预设、输出预览估算、图生图与 5 个修复面板）。
  - S2.8 三视图页签（`xyz-core::sheet` 提示词拼装与 LoRA 定位、Anima/SDXL 双模式、三视图 LoRA 卡、参考图上传、Anima 高级与 SDXL 修复卡、最终提示词预览与复制）。
  - S2.9 文字特效页签（启用/同步尺寸、手写图层与手写板弹窗、自绘预览拖拽定位、排版/特效/渐变表单、底部 4 个生图按钮）。
  - S2.10 XYZ 控制器页签（`xyz-core::xyz` 轴解析/笛卡尔组合/patch 合并/四目标分发、组合预览与排除、顺序队列/中断/重试/重跑、智能复盘评分与回填、JSON 与网格 PNG 导出、帮助弹窗）。
  - S2.11 图片识别页签（`xyz-core::tagging` WD14/CL 单图与批量工作流、`append_prompt_text` 去重追加；WD 单图/CL 单图/CL 批量/WD 批量/手机同步 5 tab、FolderField 目录浏览、手机任务卡与二维码连接弹窗、批量顺序队列、应用到工作流）。
  - S2.12 LoRA 管理页签（`xyz-core::lora_manager` + `xyz-core::translation`；LoRA/Embedding 切换、文件夹树、筛选、无限滚动卡片网格、详情弹窗（使用语法/触发词/配方/示例媒体）、设置弹窗（基本设置/翻译设置））。
  - S2.15 Anima 词库页签（`xyz-core::anima_library`；画廊/拼接台/抽卡/Danbooru 四视图，40,600 画师 + 8,000 角色 + 服装/背景/姿势按需加载，画师快取、随机抽卡、Danbooru 随机图与参考图）。
  - S2.17 Anima 工作台页签（`xyz-core::wardrobe_workbench`；复用拼接台 UI，右上「← 词库拼接台」「← 造型台上一轮」两个来源按钮，追加/覆盖/清空/复制/词库跳转）。
  - S2.19 数据集工作台页签（`xyz-core::dataset`；角色与画风/角色锚点/模型与采样/落盘与 caption、变化轴编辑器、计划表、结果网格、顺序队列与 caption 写盘）。
  - S2.21 提示词编辑器 + 提示词侧栏 + 翻译工具（`xyz-core::prompt` + `xyz-core::translation`；三栏编辑器、标签块胶囊与权重、lint 徽标与修复、导入导出、通配符助手、右侧提示词仓库、独立翻译工具；默认生图页签接入标签块 + lint）。
  - S2.18 NoobAI 抽取页签（服务状态卡、系统浏览器打开带主题参数、复制地址、重新检测）。
  - S2.16 Anima 造型台页签（`xyz-core::wardrobe` 全量引擎 + 201/201 对拍；参数树 15 段 57 字段选项抽屉、角色库 2,432、服装库 167、场景库 782 五子页签与画幅三态/勾选池、命名预设、结果区与干爽过滤 19 条、一键生图/连抽、LoRA 管理与简易选择器、生图设置、服装预设弹窗；缩略图 32 MB LRU + 可视懒加载）。
  - S2.23 外置图片管理页（9124）与手机页（`#/mobile-tag`）验证通过（Rust 服务端继续发这两套网页）。
  - S2.24 切换与发布（移除 WebView2 壳与 `wry`/`tao` 依赖；release exe 替换 `ComfyUI-XYZ-Web.exe`；`run-exe.bat`/README/CHANGELOG/`docs/RELEASE_NOTES.md`；Go 版回滚路径保留）。
  - 桌面模式只走 egui 原生界面（无 WebView2）；`--web` 模式保留 React 前端（Rust 服务端提供）。
  - release exe 实测内存：空载 **20.7 MB WS / 70.6 MB Private**（≤ 80 MB 目标）；造型台 29.1 / 160.5 MB；Anima 词库 28.8 / 154.5 MB；LoRA 管理 22.5 / 157.9 MB。
- **Phase 3（全量回归/发布/回滚）**：✅ 完成（S3.1 全量回归：16 页签截图、逐页内存、`--web`/外置图片管理页/手机页、窗口尺寸记忆、单实例、54/54 Playwright E2E 全绿；S3.2 文档与发布；S3.3 回滚演练：Rust ↔ Go 双向读写 `data/` 一致、无残留进程/端口、`.scratch/` 清理）。
- 详细进度见 [docs/RUST_REWRITE_CONTEXT.md](docs/RUST_REWRITE_CONTEXT.md) §6 与 [docs/PORTING_ROADMAP.md](docs/PORTING_ROADMAP.md)。

## 目录

```text
comfyui-xyz-demo-rs/
├─ Cargo.toml                 workspace（7 个 crate）
├─ crates/
│  ├─ xyz-core/               领域逻辑（工作流/提示词/造型台/Anima/数据集/NoobAI/转盘/主题模型）
│  ├─ xyz-comfy/              ComfyUI REST + WebSocket 客户端与反代
│  ├─ xyz-media/              解码/缩略图/纹理 LRU/壁纸模糊/图标
│  ├─ xyz-platform/           Windows：DWM、单实例、DPI、回收站、ShellExecute、防火墙
│  ├─ xyz-server/             axum HTTP 服务：静态内嵌 + 全部本地路由 + 反代 + 独立服务
│  ├─ xyz-ui/                 egui 设计系统：令牌/字体/图标/控件/毛玻璃
│  └─ xyz-app/                eframe 入口 + 16 页签 + 状态/命令/事件/worker
├─ scripts/                   内存基线测量脚本（项目内运行，不写 C 盘）
├─ docs/                      方案 + 切片路线图 + 交接记录
└─ .scratch/                  临时目录（gitignore）
```

## 运行与回滚

```powershell
# 构建 release exe（产出仓库根 ComfyUI-XYZ-Web.exe）
powershell -ExecutionPolicy Bypass -File scripts\build-exe.ps1 -SkipDistSync
# 桌面原生窗口（固定 9123 端口，+20 顺延）
.\ComfyUI-XYZ-Web.exe
# 浏览器模式（React 前端，由 Rust 服务端提供；PORT 默认 9999）
.\ComfyUI-XYZ-Web.exe --web
```

- 回滚：源项目 `F:\demo\comfyui-xyz-demo\ComfyUI-XYZ-Web.exe`（Go 版）与 `data/` 原样保留，直接运行即可切回；两版 `data/` 字段兼容、可交替读写。
- 发布说明：[docs/RELEASE_NOTES.md](docs/RELEASE_NOTES.md) · 变更日志：[CHANGELOG.md](CHANGELOG.md)。

## 常用命令（在项目根执行）

```powershell
cargo check --workspace
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# 内存基线（源项目 Go exe，复制到项目内 .scratch 运行）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\measure-memory.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\measure-memory-web.ps1
```
