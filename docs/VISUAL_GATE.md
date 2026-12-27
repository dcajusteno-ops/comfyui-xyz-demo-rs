# 视觉 Gate 原型报告（S0.5）

> 2026-12-27 · 原型：`xyz-ui`（tokens / fonts / icons / widgets）+ `xyz-app`（egui + glow 外壳）
> 对照基线：[BASELINE.md](./BASELINE.md)（`docs/baseline/default.png`，1578×945，1052×630 CSS @1.5 DPR）
> 截图产物：`docs/visual-gate/` · 近似项记录：[PORT_DIFF_AND_TODO.md](./PORT_DIFF_AND_TODO.md)

## 1. 实现内容

| 模块 | 文件 | 说明 |
|---|---|---|
| 令牌 | `crates/xyz-ui/src/tokens_data.rs`（生成）、`tokens.rs` | 由 `assets/tokens.json` 生成：浅色 75 项 / 深色 75 项（`:root` + `.dark` 级联合并、`var()` 已解析）、4 套预置主题、14 个 keyframes 名；`Theme::{light,dark,preset}` + `apply(ctx)` |
| 字体 | `crates/xyz-ui/src/fonts.rs` | `memmap2` 映射系统微软雅黑 Regular/Bold、Segoe UI、Consolas；`system_font_fallback: false`；关闭 `default_fonts`（不打包 egui 内置字体） |
| 图标 | `crates/xyz-ui/src/icons_data.rs`（生成）、`icons.rs` | 125 个 Lucide 图标 SVG（`assets/icons.json`）→ resvg 栅格化 → **单张 1024×1024 图集**（48px 单元，按需 `set_partial`） |
| 控件辅助 | `crates/xyz-ui/src/widgets.rs` | 圆角矩形、卡片 Frame（surface + border + 12px 圆角 + 轻阴影）、输入框外观、文本 |
| 外壳原型 | `crates/xyz-app/src/main.rs` | 侧栏 220px（品牌 + 三组 16 页签 + 主题/收起）、顶栏 54px（状态点 + 显存徽标 + 两组动作 + 中断）、工作区卡片（默认生图：标题/预设条/图生图/3 列表单/底部操作栏）、输出面板 330px；≤1280px 单栏堆叠（与基线 1052×630 一致）；`--shots <dir>` 截图模式、`--size WxH` |

## 2. 截图（`docs/visual-gate/`）

| 文件 | 视口 | 说明 |
|---|---|---|
| `shell-light.png` | 1052×630（1578×945 @1.5） | 浅色，单栏堆叠，直接对照 `docs/baseline/default.png` |
| `shell-dark.png` | 1052×630 | 深色（`.dark` 令牌） |
| `shell-light-wide.png` | 1600×1000（2400×1500 @1.5） | 浅色，三栏布局（侧栏 220 / 工作区 / 输出 330） |
| `shell-dark-wide.png` | 1600×1000 | 深色，三栏布局 |

重新生成：

```powershell
cd F:\demo\comfyui-xyz-demo-rs
cargo run -p xyz-app --offline -- --shots .scratch\shots
cargo run -p xyz-app --offline -- --shots .scratch\shots-wide --size 1600x1000
```

## 3. 与基线对比（`scripts/compare-screenshots.py`）

`docs/baseline/default.png` vs `docs/visual-gate/shell-light.png`（同尺寸 1578×945）：

| 区域 | 平均绝对差 | 差异像素占比（>30） |
|---|---:|---:|
| 整体 | **13.03** | **8.5%** |
| 侧栏 | 9.66 | 8.4% |
| 顶栏 | 21.70 | 8.8% |
| 工作区 | 19.23 | 13.5% |
| 输出面板 | 6.52 | 1.8% |

- 结果：`PASS`（阈值：平均差 ≤ 25 且差异像素 ≤ 20%）。
- 差异来源：egui 字体光栅化与浏览器子像素渲染不同、按钮/输入框圆角与内边距 1–3px 级偏差、基线有「图生图」等真实数据文本截断差异；布局结构、三栏/堆叠断点、侧栏三组、顶栏动作组、输出面板、明暗令牌一致。
- 差异热图与并排图：`.scratch/compare/diff-heat.png`、`.scratch/compare/side-by-side.png`（可用 `python scripts/compare-screenshots.py --base ... --cand ...` 重新生成）。

## 4. 内存实测（release，空载 10 秒，`scripts/measure-rust.ps1`）

| 版本 | 进程数 | Working Set | Private |
|---|---:|---:|---:|
| 基线 Go + WebView2（v0.9.1，空载） | 7 | 734.1 MB | 506.4 MB |
| **Rust 原型（egui + glow，1600×1000）** | **1** | **125.0 MB** | **69.7 MB** |
| 对照：最小 eframe+glow 空窗口 | 1 | 117.2 MB | 58.4 MB |
| 对照：`comfy-manager-rs` 完整版 | 2 | 179.1 MB | 150.9 MB |

- **验收：空载 Private 69.7 MB ≤ 80 MB 目标 ✅**（其中 eframe+glow 空窗口基线 58.4 MB，本原型 UI 增量约 11 MB）。
- 关键发现：**每个独立 GL 纹理在部分 OpenGL 驱动上约 0.8 MB 私有内存**——最初 43 个图标各自一张纹理导致 +34 MB（103.5 MB）；改为单张 1024×1024 图集后降到 69.7 MB。后续 `xyz-media` 纹理缓存必须沿用「图集/合并纹理」策略（S2.1 记录）。
- 其它：关闭 `default_fonts` 与 `windows_subsystem = "windows"`（去掉 conhost 子进程）；字体 mmap 不占私有内存；`system_font_fallback: false`。

## 5. 结论与后续

- 视觉 Gate 通过：egui + glow 能还原外壳、三组侧栏、顶栏、输出面板、明暗主题、微软雅黑字体与 Lucide 图标，空载 Private 达标。
- 近似项（毛玻璃/阴影/动画/字体渲染）已记入 [PORT_DIFF_AND_TODO.md](./PORT_DIFF_AND_TODO.md)。
- 下一步：S0.6 验收脚本已就绪（截图对比 / 内存 / parity 自检），进入 **S1.0 walking skeleton**（Rust 后端 `--web` 模式：静态 + `/api/ui-state` + `/comfy/*` 反代 + `/wildcards/`，再接 WebView2 窗口）。
