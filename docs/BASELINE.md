# 基线：逐页内存 + 全页签截图（S0.2）

> 采集时间：2026-12-26T15:23:52.054Z · 源项目 v0.9.1 exe（`ComfyUI-XYZ-Web.exe`，97,284,096 B）· 桌面窗口模式（WebView2）
> 运行位置：项目内 `.scratch/baseline-app/`（独立 data/，不污染源项目）· 视口 1052×630
> 采集方式：`scripts/capture-baseline.ps1`（WebView2 远程调试 CDP 9222 + Playwright 驱动 + `scripts/measure-tree.ps1` 进程树内存）
> 说明：首次运行空数据（无 ComfyUI 连接、无 LoRA 列表、无自定义词库），主题为默认浅色；用于后续切片的布局/内存对照。
> 采集时未启动 ComfyUI，页面会弹「ComfyUI 连接已断开」全屏遮罩；脚本已注入 CSS 隐藏该遮罩以便点击页签（仅影响截图，不改数据）。

## 逐页签内存（进程树合计：Go 宿主 + WebView2）

| 页签 id | 名称 | Working Set | Private | 进程数 | 截图 |
|---|---|---:|---:|---:|---|
| default | 默认生图 | 632.9 MB | 409.3 MB | 7 | [default.png](baseline/default.png) |
| multi | 多人工作流 | 669.7 MB | 445.2 MB | 7 | [multi.png](baseline/multi.png) |
| highres | 高清修复 | 694.5 MB | 470.5 MB | 7 | [highres.png](baseline/highres.png) |
| anima | Anima 生图 | 713.6 MB | 486 MB | 7 | [anima.png](baseline/anima.png) |
| sheet | 三视图 | 720.8 MB | 492.6 MB | 7 | [sheet.png](baseline/sheet.png) |
| dataset | 数据集工作台 | 727.2 MB | 497.1 MB | 7 | [dataset.png](baseline/dataset.png) |
| anima-library | Anima 词库 | 792.3 MB | 548.6 MB | 7 | [anima-library.png](baseline/anima-library.png) |
| wardrobe | Anima 造型台 | 880.2 MB | 627.9 MB | 7 | [wardrobe.png](baseline/wardrobe.png) |
| workbench | Anima 工作台 | 907.8 MB | 646.7 MB | 7 | [workbench.png](baseline/workbench.png) |
| noobai | NoobAI 抽取 | 904 MB | 641.8 MB | 7 | [noobai.png](baseline/noobai.png) |
| wd14 | WD1.4 | 905.4 MB | 643 MB | 7 | [wd14.png](baseline/wd14.png) |
| text | 文字特效 | 793.4 MB | 528.9 MB | 7 | [text.png](baseline/text.png) |
| xyz | XYZ 控制器 | 798 MB | 533 MB | 7 | [xyz.png](baseline/xyz.png) |
| slots | 幸运大转盘 | 844.9 MB | 573.8 MB | 7 | [slots.png](baseline/slots.png) |
| loras | LoRA 管理 | 1044.9 MB | 732 MB | 8 | [loras.png](baseline/loras.png) |
| notes | 记事本 | 1015 MB | 703.7 MB | 8 | [notes.png](baseline/notes.png) |
| theme-panel | 主题面板（弹窗） | 1021.4 MB | 709.9 MB | 8 | [theme-panel.png](baseline/theme-panel.png) |

## 空载基线（2026-12-26，启动 15 秒）

| 进程 | Working Set | Private |
|---|---:|---:|
| ComfyUI-XYZ-Web.exe（Go 宿主） | 116.1 MB | 120.8 MB |
| WebView2 × 6 | 618.0 MB | 385.6 MB |
| **合计（7 进程）** | **734.1 MB** | **506.4 MB** |

- 单独 `--web` 模式（无 WebView2）：Go 宿主 83.2 MB WS / 107.4 MB Private（复测 88.3 / 112.3）。
- 逐页内存明细（各进程）见 [baseline/memory.json](baseline/memory.json)。

## Rust Phase 1（WebView2 壳 + Rust 后端）内存实测（2026-12-27）

> release exe `ComfyUI-XYZ-Web.exe`（89.6 MB，内嵌 dist 64 MB + NoobAI 资源 31 MB + 图标）· 桌面窗口模式（WebView2）· 项目内 `.scratch/phase1-rust/` 运行 · 启动 15 秒空载（未连接 ComfyUI）· `scripts/measure-tree.ps1` 进程树统计。
> 启动 4 秒后调用一次 `SetProcessWorkingSetSize(-1,-1)` 修剪工作集（把已不再访问的文件映射页交还系统；私有内存不变，后续访问按需缺页载入）。

| 状态 | 宿主 WS | 宿主 Private | 进程树 WS（7 进程） | 进程树 Private |
|---|---:|---:|---:|---:|
| 空载 15 s（未加载 NoobAI 索引） | **16.9 MB** | **9.3 MB** | **599.9 MB** | **338.4 MB** |
| 访问 `/api/health` 触发 NoobAI 索引懒加载后 | 61.4 MB | 49.8 MB | 654.3 MB | 388.4 MB |
| Go 基线（空载 15 s，启动即加载索引） | 116.1 MB | 120.8 MB | 734.1 MB | 506.4 MB |

- 对比 Go 基线：空载宿主 WS **-85%**、Private **-92%**；进程树 WS **-18%**、Private **-33%**（WebView2 6 进程仍占 583.0 MB WS / 329.1 MB Private，Phase 2 去掉 WebView2 后由 egui + glow 接管）。
- `--web` 模式（`DSH_E2E=1`，无 WebView2）宿主：启动后（未触发索引）**29.5 MB WS / 5.9 MB Private**；`/api/health` 触发索引懒加载后 **72.0 MB WS / 46.4 MB Private**；同机 Go exe 宿主 **87.7 MB WS / 111.9 MB Private**。
- 说明：宿主 WS 中大部分是 exe 镜像 / 系统 DLL 的文件映射页（共享、可回收）；私有内存空载仅 9.3 MB，加载 NoobAI 全量索引（14,937 角色 + 42,232 画师）后 49.8 MB。
- 复测：`powershell -NoProfile -ExecutionPolicy Bypass -File .scratch/measure-rust-phase1.ps1`（项目内 `.scratch/` 脚本）。

## Rust Phase 2（egui 原生 UI，S2.1/S2.2）内存实测（2026-12-27）

- 复测：`powershell -NoProfile -ExecutionPolicy Bypass -File .scratch/measure-rust-s2.ps1`（release `target/release/comfyui-xyz.exe`，单进程，无 WebView2）。
- 空载 15 s：**15.9 MB WS / 70.8 MB Private**（1 进程；目标 ≤ 80 MB Private）。
- 访问 `/api/health` 触发 NoobAI 索引懒加载后：63.4 MB WS / 110.1 MB Private。

## 截图清单

- 16 页签：`docs/baseline/<id>.png`（见上表）
- 主题面板弹窗：`docs/baseline/theme-panel.png`

## 后续切片怎么用

- **Phase 1**：Rust 后端 + WebView2 壳替换 Go 后，用同一脚本对比总内存（目标宿主 ≤ 35 MB WS）。
- **Phase 2**：每个 UI 切片对照对应页签截图（布局结构、关键元素位置/尺寸、颜色令牌）；近似项记入 `PORT_DIFF_AND_TODO.md`。
- 重新采集：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts\capture-baseline.ps1`（会覆盖本目录截图与 memory.json）。
