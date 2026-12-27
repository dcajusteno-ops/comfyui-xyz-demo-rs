# UI 迁移方案：React/CSS → egui 原生界面（布局不变、交互不变）

> 2026-12-26 · 配套：[RUST_REWRITE_PLAN.md](./RUST_REWRITE_PLAN.md) · [PORTING_ROADMAP.md](./PORTING_ROADMAP.md) · [RUST_REWRITE_CONTEXT.md](./RUST_REWRITE_CONTEXT.md)
> 目标：把源项目 56k 行 TS/TSX + 12.5k 行 `styles.css` 的 React 界面，逐面板迁移为 **egui + glow 原生界面**；**布局结构、信息层级、交互路径不变**，视觉细节允许近似（毛玻璃、动画、阴影等，记录在 `PORT_DIFF_AND_TODO.md`）。

---

## 1. 原则

1. **布局不变**：三栏外壳（侧栏 220px / 折叠 64px → 顶栏 54px → 工作区 + 输出面板 330px）、16 个页签、全部弹窗与画布编辑器、明暗主题 + 壁纸四层玻璃、DWM 标题栏跟随。
2. **交互不变**：数字键 1–9 切页、侧栏组折叠、Ctrl+↑/↓ 调权重、空格摇奖、Esc 关弹窗、拖拽排序、右键/悬停操作、复制/粘贴、拖放上传、原生文件对话框、中文 IME。
3. **令牌驱动**：颜色/圆角/间距/字号/阴影全部来自 `xyz-ui::tokens`（由 `styles.css` 脚本抽取），不在控件里写死颜色。
4. **按切片验收**：每个 UI 切片对照基线截图（S0.2）+ 内存实测 + 交互走查；近似项显式记录。
5. **可访问性**（ui-ux-pro-max）：焦点可见、键盘可达、对比度 ≥ 4.5:1、点击目标不小于现有 CSS 尺寸、尊重减少动效偏好、图标用 Lucide（不用 emoji）。
6. **内存优先**：纹理 LRU 128 MB；列表虚拟化；只解码可见项；字体 mmap；关闭 `system_font_fallback`；渲染后端固定 glow。

---

## 2. 布局骨架（源项目实测尺寸）

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ app-shell (flex row, 100vh, overflow hidden, bg --surface-alt)               │
│ ┌──────────────┐ ┌─────────────────────────────────────────────────────────┐ │
│ │ app-sidebar  │ │ app-main (flex column, min-width 0)                     │ │
│ │ 220px        │ │ ┌─────────────────────────────────────────────────────┐ │ │
│ │ 折叠 64px    │ │ │ topbar (min-height 54px, padding 8/18, sticky)      │ │ │
│ │ 品牌 32×32   │ │ │  左：连接状态点 + 版本 + VRAM 徽标                  │ │ │
│ │ 三组导航     │ │ │  右：提示词/仓库/翻译/工具 | 队列/通知/设置 | 中断  │ │ │
│ │ 组头可折叠   │ │ ├─────────────────────────────────────────────────────┤ │ │
│ │ 底部：主题   │ │ │ RunProgressStrip（常驻进度条，运行/预览时显示）     │ │ │
│ │      收起    │ │ ├─────────────────────────────────────────────────────┤ │ │
│ │              │ │ │ layout-with-sidebar (flex, height calc(100vh-54px)) │ │ │
│ │              │ │ │ ┌─────────────────────────────────────────────────┐ │ │ │
│ │              │ │ │ │ layout (grid: minmax(0,1fr) 330px, gap 14,      │ │ │ │
│ │              │ │ │ │         padding 14 18 22)                       │ │ │ │
│ │              │ │ │ │ ┌──────────────────────┐ ┌────────────────────┐ │ │ │ │
│ │              │ │ │ │ │ workspace (滚动容器) │ │ output-panel 330px │ │ │ │ │
│ │              │ │ │ │ │ 当前页签面板         │ │ 输出画廊/预览/     │ │ │ │ │
│ │              │ │ │ │ │                      │ │ 作为输入图         │ │ │ │ │
│ │              │ │ │ │ └──────────────────────┘ └────────────────────┘ │ │ │ │
│ │              │ │ │ └─────────────────────────────────────────────────┘ │ │ │
│ │              │ │ └─────────────────────────────────────────────────────┘ │ │
│ └──────────────┘ └─────────────────────────────────────────────────────────┘ │
└──────────────────────────────────────────────────────────────────────────────┘
```

关键规则（来自 `styles.css`）：

| 项 | 值 |
|---|---|
| 侧栏 | 220px；折叠 64px；`transition width .3s cubic-bezier(.4,0,.2,1)`；右 1px 边框；底部「主题 / 收起」 |
| 顶栏 | `min-height: 54px`；`padding: 8px 18px`；sticky；`backdrop-filter: blur(14px)`；左品牌区 `min-width: 180px` |
| 主布局 | `grid-template-columns: minmax(0,1fr) 330px`；`gap: 14px`；`padding: 14px 18px 22px`；`overflow: hidden` |
| 输出面板 | 330px；空态 `sticky top: 78px; max-height: calc(100vh - 96px)`；`no-output` 时仍保留占位（`minmax(260px, 318px)`，`width: min(100%, 1920px)`） |
| 全宽页 | `layout.lora-full`：`loras` / `anima-library` / `wardrobe` / `workbench` / `dataset` 隐藏输出栏，工作区占满 |
| 断点 | 1560（隐藏品牌文字）、1280、1200（隐藏 tab 文字）、1180、1120、1100、980、900、760、700（高度）；窗口最小 1100×700 |
| 壁纸模式 | `html.has-wallpaper`：`.workspace` `margin: 12px; padding: 12px; border-radius: 14px`；四层玻璃（见 §3.5） |
| 弹窗 | `ModalFrame` portal 到 body；`modal-backdrop` 全屏遮罩（blur 4–20px）；z-index：弹窗 11000 / 灯箱 11050 / toast 12000 |
| 滚动 | 工作区 `overflow-y: auto`；自定义细滚动条（4–8px） |

**egui 对应**：`SidePanel::left`（可折叠 220↔64，动画宽度）+ `TopBottomPanel::top`（54px）+ `CentralPanel`（`ScrollArea`）+ 右侧 `SidePanel::right`（330px，可隐藏）；弹窗用 `egui::Area`/`Window` + 全屏 `interaction blocker`；toast 用顶层 `Area`。

---

## 3. 设计系统映射（`xyz-ui`）

### 3.1 颜色令牌

- 源：`styles.css` 84 个去重 `--*` 变量（`:root` 浅色 75 + `.dark` 深色 44 + 作用域块 2 个 + 壁纸派生变量；机器可读版见 `assets/tokens.json`），`src/lib/theme.ts` 的 `derivePaletteVars` 负责壁纸模式派生。
- Rust：`xyz-ui::tokens` 用脚本从 `styles.css` 生成 `assets/tokens.json`（S0.3），再编译为常量/结构体；`Theme` 结构支持内置浅色/深色 + 4 套预置 + 用户自定义调色板（`ThemePalette: BTreeMap<String, String>`）。
- 关键令牌：`--accent`（#d97706）/`--accent-rgb`/`--accent-hover`/`--accent-soft`、`--surface`/`--surface-alt`/`--surface-hover`、`--border`/`--border-strong`、`--text`/`--muted`、`--danger`/`--success`/`--warning`/`--info`（含 `-soft`）、`--slate-50…950`、`--toast-*`、`--preview-bg`、`--badge-*`、`--shadow`、`--sidebar-bg`/`--sidebar-border`。
- 壁纸派生：`--wallpaper-page`（不透明兜底）、`--wallpaper-base`（页面级半透明）、`--surface-glass`/`--surface-alt-glass`/`--surface-solid`、`--wallpaper-image`/`--wallpaper-fit`/`--wallpaper-blur`。
- 对比度：沿用现有主题令牌（WCAG 4.5:1 基线）；壁纸模式逐元素校验（浅色壁纸亮部 p90 曾导致 1.14 对比度，现有四层玻璃已修）。

### 3.2 字体与排版

- 源：`font-family: Inter, "Microsoft YaHei", system-ui, sans-serif`；等宽 `ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, ...`；字号 10–28px（226 处），正文 13–14px，标题 16–18px，小字 11–12px。
- Rust：`xyz-ui::fonts` 用 `memmap2` 映射系统「微软雅黑」（Regular/Medium/SemiBold/Bold 按需）+ 内置 Noto Sans SC 子集兜底；等宽用 Consolas/Cascadia Mono；**关闭 `system_font_fallback`**（默认开启会枚举全部系统字体，多占约 50 MB）；字形图集按需增长并设上限（约 16 MB）。
- 文本换行/省略：egui `LayoutJob` + `TextWrapMode`；单行省略用 `galley` 宽度截断 + `…`；`title` 提示用 `on_hover_text`。

### 3.3 圆角 / 阴影 / 间距

- 圆角实测分布：8px（55 处）、6px（51）、999px 胶囊（36）、4px（27）、10px（22）、7px（17）、5px（16）、9px（12）、12px（4）、16px（2）→ `xyz-ui::tokens::RADIUS_*`。
- 阴影：`--shadow` 等 → egui `Shadow`（模糊半径近似）或分层圆角矩形；卡片/弹窗/悬浮按钮分别定义。
- 间距：4/6/8/10/12/14/16/18/20/22/24px 常用；面板内边距 14–18px；卡片 gap 10–14px。

### 3.4 图标

- 源：`lucide-react`（约 100+ 图标，尺寸 11–24，stroke 2）。
- Rust：S0.3 脚本把使用到的 Lucide SVG path 抽成 `assets/icons.json`；`xyz-ui::icons` 用 `resvg` 按 DPI 栅格化为纹理并缓存（按 `(name, size, color)` 去重）；图标按钮带 `aria-label` 等价 tooltip。

### 3.5 壁纸与毛玻璃（四层）

源项目壁纸模式（`html.has-wallpaper`）：

1. **壁纸层**：`body` 背景图（cover/contain/auto）+ 压暗（默认 0.35）。
2. **磨砂底**：`.workspace` 半透明底（α = 面板不透明度）+ `blur(用户毛玻璃 + 8px) saturate(1.12)` + 12px 外边距/内边距 + 14px 圆角。
3. **玻璃面板**：内部面板用 `--surface-glass` / `--surface-alt-glass` 半透明令牌。
4. **实底文字区**：卡片信息面板/输入框/弹窗/顶栏/侧栏保持实底。

Rust 实现：壁纸图加载后**只模糊一次**生成模糊纹理（`xyz-media::wallpaper`，按屏幕对齐 UV）；面板用半透明圆角 mesh 覆盖（`xyz-ui::glass::fill_glass_rounded`）；弹窗遮罩用压暗 + 可选模糊纹理；`saturate(1.12)` 用着色器/颜色矩阵近似；关闭毛玻璃时仍有 8px 保底磨砂。DWM 标题栏取壁纸顶部条带主色合成（`xyz-platform::dwm`）。

### 3.6 动效

- 源：14 个 `@keyframes`（spin、pulse、toast、wheelHubPop、theme 圆形扩散等）；过渡 0.15–0.3s；`prefers-reduced-motion` 降级。
- Rust：`ctx.animate_bool_with_time` / `animate_value_with_time` + 自绘插值；主题切换用圆形 clip 扩散近似 View Transition；转盘旋转用时间驱动 `painter`；`prefers-reduced-motion` 等价开关（系统设置或应用设置）时缩短到 1ms。

---

## 4. 组件映射（React/HTML → egui）

| 源组件（`src/components/ui/*` 等） | egui 实现（`xyz-ui::widgets`） | 说明 |
|---|---|---|
| 四级按钮 `.btn` / `.ghost-btn` / `.icon-button` / `.danger` | `ButtonKind::{Primary, Secondary, Ghost, Danger, Icon}` | 悬停/按下/禁用/焦点环；图标按钮带 tooltip |
| `TextField` / `NumberField` / `TextAreaField` / `CopyableTextarea` | `TextInput` / `NumberInput` / `TextArea` / `CopyableText` | 标签在上/左；错误就近显示；数字步进 |
| `Select`（自绘下拉） | `Select`（`ComboBox` 自绘弹层） | 深色主题弹层实底；键盘上下/回车/Esc；搜索可选 |
| `MultiSelectField` | `MultiSelect`（chips + 弹层） | 多选、全选、清空 |
| `ColorAlphaField` | `ColorAlphaPicker`（色块 + 弹层：色相/饱和度/透明度/hex） | 主题调色板/水印/文字颜色 |
| checkbox / toggle / slider / segmented | `Checkbox` / `Toggle` / `Slider` / `Segmented` | 沿用现有尺寸与强调色 |
| `ModalFrame` / `FeatureModal` | `Modal`（全屏 backdrop + 居中卡片 + 标题栏 + 关闭） | portal 等价：顶层 `Area`；Esc 关闭；焦点不逃逸 |
| `ToastViewport` | `ToastStack`（右上/底部，自动消失，可关闭） | z-index 高于弹窗 |
| `RunProgressStrip` / `ExampleImagesProgressBar` | `ProgressStrip` / `ProgressBar` | 节点中文名、批次进度、暂停/继续 |
| `VramBadge` | `VramBadge`（/system_stats 轮询） | 显存占用与预警 |
| `PromptLintBadge` | `PromptLintBadge` | 提示词 lint 提示 |
| `PromptTagBlocks` | `PromptTagBlocks`（胶囊 + 权重 +/- + 单条翻译） | 解析/权重/嵌套括号/负号 |
| `RichTextEditor` | `RichTextEditor`（多行 + 工具栏 + 自动保存） | 记事本/提示词 |
| `FolderSidebar`（LoRA 文件夹树） | `FolderTree`（展开/折叠/选中/滚动到可见） | 折叠状态持久化 |
| 灯箱 / 对比 / 水印弹窗 | `Lightbox` / `CompareSlider` / `WatermarkModal` | 缩放/平移/←→/印章/下载 |
| `WheelDisc`（SVG 转盘） | `WheelDisc`（painter 扇区/指针/旋转动画） | 10–14 扇区、锁定、连转 |
| `MultiWorkspace` 画布 | `MultiCanvas`（painter 拖拽/缩放/羽化/重叠检测） | 鼠标 + 触摸 |
| `DrawTextCanvas` / `HandwritingBoardModal` / `MaskEditorModal` | `DrawCanvas` / `HandwritingBoard` / `MaskEditor` | 画笔/橡皮/撤销/导出 PNG |
| `RichText`/Markdown 说明 | `LayoutJob` 富文本 | 帮助弹窗/内置文档 |
| 虚拟列表（画廊/词库/画师索引） | `ScrollArea::show_rows` + 懒加载纹理 | 17k 词条 / 2,432 缩略图 / 42k 画师索引 |
| 原生 `<input type=file>` / 拖放 | `rfd` 文件对话框 + egui 拖放 | 壁纸/参考图/附件/导入词库 |
| 剪贴板 / 打开外部 | `arboard` / `ShellExecute` | 复制提示词/打开图片管理页 |

---

## 5. 16 个页签的 UI 拆解

| 页签 | 布局结构 | 关键 UI 与 egui 实现要点 |
|---|---|---|
| `default` 默认生图 | 左：参数面板（模型/采样/尺寸/步数/CFG/seed/批量/图生图/重绘）+ 提示词区（正/反 + 折叠 + 胶囊）+ LoRA 列表 + 底部操作栏（开始生成 / + 添加 LoRA / 预设） | 表单网格；`PromptTagBlocks`；LoRA 拖拽排序；预设下拉；进度条 |
| `multi` 多人工作流 | 左：画布（区域拖拽/缩放/羽化/重叠检测）；右：角色标签页（圆点状态）+ 每角色提示词/LoRA/坐标栏 | 自绘画布（painter + 命中测试）；标签页联动；紧凑坐标栏 |
| `highres` 高清修复 | 参数面板（放大/重绘/手/脸/眼/NSFW/SEGS Detailer 两列）+ 提示词 + LoRA + 操作栏 | 两列网格（窄屏不塌）；Detailer 折叠组 |
| `anima` Anima 生图 | UNET/CLIP/VAE 三段式 + 阶段开关 + 档位/放大/Detailer + 质量词 + 提示词 + LoRA | 分段控件；阶段开关；预设 |
| `sheet` 三视图 | 模型族切换（Anima/SDXL）+ 三视图 LoRA + 正/侧/背视角 + 参考图 + 放大/修复 + 提示词 | 双模型族参数隔离；参考图预览 |
| `dataset` 数据集工作台 | 顶部配置（8 轴/角色锚点/模型族/数量/seed）+ 计划表 + 队列控制 + 结果网格 + caption/manifest 导出 + 图片管理入口 | 表格虚拟化；轴编辑器；进度/停止/重试；结果网格 |
| `anima-library` Anima 词库 | 左侧画廊（搜索/筛选/排序/收藏/多选/随机）+ 右侧拼接台/抽卡/Danbooru 四视图 | 虚拟网格 + 懒加载缩略图；多选上限 8；Danbooru 图片代理 |
| `wardrobe` Anima 造型台 | 左：15 段/57 字段表单（档位/权重/角色/场景/服装/预览图/开关）；右：结果区（提示词/复制/一键生图/连抽/结果网格/LoRA） | 两级页签；2,432 缩略图虚拟网格 + LRU；场景/服装预览；结果区 `useSyncExternalStore` 等价 |
| `workbench` Anima 工作台 | 词库 + 造型台合流面板 + 画师快取 + 结果写 Anima 正向提示词 | 与词库/造型台共享数据；`@name` 插入位置 |
| `noobai` NoobAI 抽取 | 独立控制台（占满工作区）：15 段选项 + 角色/画师/服装/场景 + 抽取/组装 + 生图设置 + 进度条 + 结果 | 3,018 选项折叠组；42k 画师索引虚拟列表；1,134 缩略图；独立服务 9135–9145 |
| `wd14` WD1.4 | 子标签（单图/CL 单图/CL 批量/WD 批量/手机联动）+ 上传/目录 + 参数 + 结果复制 | 图片预览；批量目录选择（rfd）；手机二维码/SSE 任务 |
| `text` 文字特效 | 文字内容/字体/字号/颜色/描边/阴影/位置 + DrawText 画布 + 手写板 + 水印弹窗 + Anima 生成按钮 | 画布拖拽/缩放；手写板（画笔/橡皮/撤销 20 步）；水印九宫格/平铺/旋转 |
| `xyz` XYZ 控制器 | 轴配置（多轴 + 批量语法 + 快捷预设）+ 组合预览 + 执行 + 进度常驻 + 结果网格 + 复盘覆盖层 | 轴编辑器；组合数；网格导出；复盘 overlay |
| `slots` 幸运大转盘 | 大转盘（扇区/指针/圆心 hub）+ 结果行 + 历史 20 条 + 编辑扇区弹窗 + 恢复默认 | painter 转盘 + 旋转动画；扇区编辑表单；持久化 |
| `loras` LoRA 管理 | 左：文件夹树；右：工具栏（搜索/排序/限制级/刷新）+ 卡片网格 + 详情弹窗 + 配方/示例图/视频预览 | 虚拟网格；卡片封面/信息面板；灯箱；Range 视频；拖拽插入 |
| `notes` 记事本 | 左：笔记列表（标签/搜索/新建）；右：编辑器（工具栏/字号/时间戳/快捷片段/专注模式/附件） | 自动保存 2s；冲突提示；附件图预览；全宽专注模式 |

> 每个页签的详细验收点见 `PORTING_ROADMAP.md` §0.B；每个组件文件 → Rust 目标 → 切片的逐文件映射见 `FILE_MAP.md` §5。

### 5.1 组件清单与切片归属（按目录）

| 目录 | 文件数 | 行数（约） | Rust 目标 | 切片 |
|---|---:|---:|---|---|
| `components/layout/*` | 6 | 1,114 | `xyz-app::screens::shell::*` | S2.2 |
| `components/ui/*` | 10 | 1,482 | `xyz-ui::widgets::*` | S2.1 |
| `components/features/Generation/*` | 17 | 4,962 | `screens::generation::*` + `xyz-ui::widgets::{draw_canvas,handwriting,watermark,mask_editor}` | S2.4–S2.11 |
| `components/features/Lora/*` | 9 | 2,282 | `screens::lora::*` | S2.12 |
| `components/features/Notes/*` | 2 | 778 | `screens::notes::*` | S2.13 |
| `components/features/LuckyWheel/*` | 2 | 889 | `screens::wheel::*` + `xyz-ui::widgets::wheel_disc` | S2.14 |
| `components/features/AnimaLibrary/*` | 10 | 2,000 | `screens::anima::*` | S2.15 |
| `components/features/Wardrobe/*` | 18 | 3,700 | `screens::wardrobe::*` | S2.16 |
| `components/features/Workbench/*` | 1 | 134 | `screens::workbench` | S2.17 |
| `components/features/Noobai/*` | 1 | 86 | `screens::noobai` | S2.18 |
| `components/features/Dataset/*` | 6 | 1,020 | `screens::dataset::*` | S2.19 |
| `components/features/ImageManager/*` | 3 | 657 | `screens::imagemgr`（Standalone 保留网页） | S2.19 / S2.23 |
| `components/features/Tagging/*` | 5 | 1,048 | `screens::tagging::*` | S2.11 |
| `components/features/Xyz/*` | 4 | 610 | `screens::xyz::*` | S2.10 |
| `components/theme/*` | 4 | 860 | `screens::theme::*` | S2.20 |
| `components/mobile/*` | 2 | 710 | 保留网页 | S2.23 |
| 根组件（PromptEditor/PromptSidebar/PromptTagBlocks/Translation/Launcher/Notifier/Welcome/ErrorBoundary/GlobalModals/Lightbox/Compare/Queue） | 14 | 3,900 | `screens::prompt::*` / `screens::modals::*` / `xyz-ui::widgets::*` | S2.2 / S2.21 / S2.22 |

> 合计约 105 个组件文件 / 26,394 行；逐文件映射见 `FILE_MAP.md` §5。

---

## 6. 视觉还原策略与近似项

| CSS 能力 | egui 方案 | 近似程度 |
|---|---|---|
| `border-radius` / `border` | `CornerRadius` / `Stroke` | 精确 |
| `box-shadow` | `Shadow` 或分层圆角矩形 | 近似（模糊半径/扩散） |
| `linear-gradient` / `radial-gradient` | `Mesh` 顶点色 / 渐变纹理 | 精确到近似 |
| `backdrop-filter: blur()` | 壁纸预模糊纹理 + 半透明填充（单次模糊） | 近似（无实时背景模糊） |
| `transition` / `@keyframes` | `animate_*` + 时间驱动插值 | 近似（时长/缓动可调） |
| `View Transition` 圆形扩散 | 圆形 clip 扩散动画 | 近似 |
| SVG 图标 | `resvg` 栅格化 + 纹理缓存 | 精确 |
| CSS 字体回退 | 微软雅黑 mmap + Noto Sans SC 子集 | 近似（字形度量略有差异） |
| 文本省略/换行 | `LayoutJob` + 手动截断 | 近似 |
| 自定义滚动条 | egui 样式定制 | 近似 |
| 原生 `<select>` 弹层 | 自绘 `Select` 弹层 | 精确（沿用自绘设计） |
| 毛玻璃弹窗遮罩 | 压暗 + 可选模糊纹理 | 近似 |
| 复杂富文本/Markdown | `LayoutJob` 分段样式 | 近似 |

**不做像素级对齐**：以「布局结构、信息层级、交互路径一致」为验收标准；近似项逐条记录在 `PORT_DIFF_AND_TODO.md`。

---

## 7. UI 切片计划（与 `PORTING_ROADMAP.md` §5 对齐）

| 切片 | UI 交付 | 截图/交互验收 |
|---|---|---|
| S2.1 设计系统 | tokens / fonts / icons / widgets / glass / 明暗主题 / 壁纸四层 | 视觉 Gate 对比；空载 ≤ 80 MB Private |
| S2.2 外壳 | 侧栏三组 + 折叠 + 数字键 1–9；顶栏；工作区；输出面板；toast；连接遮罩；全局弹窗；错误边界 | 与基线三栏布局一致；侧栏折叠/切页/输出面板可用 |
| S2.3 生成核心 | ComfyUI 客户端 + 进度/预览/队列/中断 | 进度条/预览/队列弹窗可用 |
| S2.4–S2.11 生成页签 | 默认 / 多人 / 高清 / Anima / 三视图 / 文字特效 / XYZ / WD14 | 每页签对照基线截图 + 交互走查 |
| S2.12–S2.14 工具页签 | LoRA 管理 / 记事本 / 幸运大转盘 | 卡片/树/灯箱/转盘动画/自动保存 |
| S2.15–S2.18 Anima 工坊 | 词库 / 造型台 / 工作台 / NoobAI | 虚拟网格/缩略图 LRU/201 对拍/独立控制台 |
| S2.19 数据集 | 数据集工作台 | 计划表/队列/结果网格/caption |
| S2.20–S2.22 弹窗与面板 | 主题面板 / 提示词编辑器 + 侧栏 + 翻译 / 启动器 + 通知 + 欢迎 + 错误边界 | 主题切换/壁纸/调色板；17k 词库；启动器 |
| S2.23 外置页 | 外置图片管理页 + 手机页（保留网页） | 9124–9133 / `#/mobile-tag` 可用 |
| S2.24 切换 | 替换 exe + 文档 + Release | 完全运行 DoD 全勾选 |

---

## 8. 验证

- **截图基线**：S0.2 采集 16 页签 + 关键弹窗（明/暗/壁纸）截图；每切片对照（布局结构、关键元素位置/尺寸、颜色令牌）。
- **交互走查**：每页签按 `PORTING_ROADMAP.md` §0.B 验收点逐项点击；键盘（数字键 1–9、Esc、Ctrl+↑/↓、空格）；拖拽（LoRA 排序、画布、上传）；右键/悬停。
- **中文 IME**：微软拼音输入/候选/提交（提示词编辑器、记事本、搜索框）。
- **可访问性**：焦点环可见；Tab 顺序；弹窗焦点不逃逸；对比度抽查（明/暗/壁纸）。
- **内存**：每页签 `RSS / PrivateWS / 纹理 MB / 字体数`；空载 ≤ 80 MB；文本页 ≤ 100 MB；图片页 ≤ 250 MB；4K 灯箱峰值 ≤ 300 MB。
- **性能**：滚动 60 fps（虚拟列表）；切页无明显卡顿；大列表（17k 词条 / 2,432 缩略图 / 42k 画师）首屏 ≤ 200 ms。

---

## 9. 风险与对策

| 风险 | 对策 |
|---|---|
| egui 无 CSS，复杂布局需手写 | 用 `egui::Layout`/`Grid`/`StripBuilder` 封装布局助手；令牌驱动尺寸；先做 Gate 原型验证 |
| 毛玻璃/阴影/渐变还原度 | 预模糊纹理 + 半透明 mesh + 分层阴影；近似项记录；优先保证可读性/对比度 |
| 画布编辑器（多人/文字/手写/遮罩）交互复杂 | 独立 `xyz-ui::canvas` 模块；painter + 命中测试 + 撤销栈；逐工具验收 |
| 中文 IME / 文本编辑 | egui IME 实机验证；必要时对提示词编辑器做原生输入层兜底 |
| 大列表/大图内存 | 虚拟化 + 纹理 LRU 128 MB + 只解码可见项 + 缩略图 640/预览 1600 |
| 视觉回归 | 基线截图 + 每切片对比；差异记录 `PORT_DIFF_AND_TODO.md` |
| 工期 | 按切片推进；Phase 1 可独立交付；高频页签优先 |
