# 契约抽取报告（S0.3）

> 2026-12-27 · 源项目 `F:\demo\comfyui-xyz-demo\desktop-source`（只读）· 产出 `assets/{tokens,icons,routes}.json`
> 脚本：`scripts/extract-contracts.mjs`（生成）· `scripts/verify-contracts.mjs`（全量校验 + 20 条抽查）
> 配套：[ROUTE_CONTRACT.md](./ROUTE_CONTRACT.md) · [DATA_SCHEMA.md](./DATA_SCHEMA.md) · [UI_MIGRATION_PLAN.md](./UI_MIGRATION_PLAN.md)

## 1. 产物

| 文件 | 内容 | 规模 |
|---|---|---|
| `assets/tokens.json` | CSS 变量（`:root` 浅色 75 / `.dark` 深色 44 / 作用域块）、字体、`@keyframes`、`backdrop-filter` 计数、`BASE_FALLBACK`、4 套预置主题、9 个调色板分组、壁纸派生常量 | 12 KB |
| `assets/icons.json` | 源码实际 import 的全部 Lucide 图标（canonical 名 + SVG 元素 + 使用文件列表） | 125 个图标 / 99 KB |
| `assets/routes.json` | Go 三处 mux 注册的路径 + handler + 行号 | main 41 / image_service 7 / noobai 27 |

重新生成与校验（均在项目内运行，只读源项目）：

```powershell
cd F:\demo\comfyui-xyz-demo-rs
node scripts\extract-contracts.mjs
node scripts\verify-contracts.mjs
```

## 2. 抽取结果（与源码逐条核对）

### 2.1 CSS 令牌（`src/styles.css`，12,456 行）

| 项 | 数量 | 说明 |
|---|---:|---|
| `:root` 浅色变量 | 75 | 首个 `:root` 70 个 + 按钮系统第二个 `:root` 5 个（`--btn-h` 等） |
| `.dark` 深色变量 | 44 | 深色覆盖项（其余继承 `:root`） |
| 作用域变量块 | 2 | `.lm-plugin-shell`（9 个 `--lm-*`）、`html.has-wallpaper .workspace`（2 个玻璃重指） |
| 全文件去重声明变量 | 84 | 含 `--lm-*`、`--btn-*` 等局部令牌 |
| `@keyframes` | 14 | pulse / toast-in / shimmer / indeterminate-progress / fadeScaleIn / pulse-green / pulse-gray / fadeIn / slideUp / spin / wheelPointerWobble / wheelHubPop / al-select-pop-in / wd-spin |
| `backdrop-filter:` 声明 | 23 | 另有 1 处注释提及（文档旧口径「24 处」含注释） |
| 字体栈 | 1 | `Inter, "Microsoft YaHei", system-ui, sans-serif` |

### 2.2 主题（`src/lib/theme.ts`）

| 项 | 数量 | 说明 |
|---|---:|---|
| `BASE_FALLBACK` | 2 组 | light 27 项 / dark 27 项（与 `:root`/`.dark` 逐字一致，校验通过） |
| 预置主题 `PRESET_THEMES` | 4 | 赛博霓虹（17 项）/ 深空蓝（13）/ 森野绿（13）/ 纸感素雅（13） |
| 调色板分组 | 9 | accent 2 / surface 3 / border 2 / text 2 / semantic 4 / component 4 / neutrals 11 / decor 8 / misc 9 |
| 壁纸常量 | — | `surfaceAlpha=0.72`、`dim=0.35`、`glassFactor=0.5`、表面令牌 5 个（surface / surface-alt / surface-hover / sidebar-bg / topbar-bg）、`--wallpaper-page`、`--wallpaper-base` |

> 注：深色主题在源码里是 `.dark` 类（不是 `[data-theme="dark"]`）；`UI_MIGRATION_PLAN.md` 已同步更正。

### 2.3 Lucide 图标（`lucide-react@0.562.0`，ISC）

- 扫描 `src/**/*.{ts,tsx}` 的 `from "lucide-react"` 具名导入（排除 `type` 导入与 `LucideIcon` 类型），共 **125 个图标、0 个未解析**。
- 别名解析：`ImageIcon` → `image.js`、`Image as ImageIcon` 取原名 `Image`；`AlertTriangle` 等旧名经 re-export 文件跟随到 canonical 文件。
- 每个图标记录 `canonical`、`elements`（tag + 属性，去掉 React `key`）、`used_by`（相对源文件路径）。

### 2.4 路由（`assets/routes.json`）

| 来源 | 条数 | 说明 |
|---|---:|---|
| `main.go` | 41 | 含 `/api/mobile/gen` 先于 `/api/mobile`、`/comfy/`、`/proxy/aliyun/`、`/wildcards/`、`/` 静态兜底 |
| `internal/api/imagemgr_service.go` | 7 | 外置图片服务 9124–9133 的 mux（`/xyz/images/{config,browse,file,delete}` + `/api/ui-state` + `/`） |
| `internal/noobai/server.go` | 27 | NoobAI 服务 9135–9145（`/api/*`、`/api/gen/*`、`/theme.js`、`/__comfy/wallpaper`、`/`） |

- 与 [ROUTE_CONTRACT.md](./ROUTE_CONTRACT.md) 对照：上述路径全部已在契约文档中列出（含方法/错误文案/上限）。
- 与 [DATA_SCHEMA.md](./DATA_SCHEMA.md) 对照：`data/` 文件清单与 `ui-state` key 来自源项目 `data/` 样例与 Go/TS 读写代码，S0.4 夹具移植时再以真实样例复核。

## 3. 抽查 20 条（`verify-contracts.mjs` 输出）

| # | 类别 | 键 | 值 | 结果 |
|---:|---|---|---|---|
| 1 | css:light | `--accent-rgb` | `217, 119, 6` | ✅ |
| 2 | css:light | `--surface-hover` | `#f5f5f4` | ✅ |
| 3 | css:light | `--danger-soft` | `rgba(225, 29, 72, 0.1)` | ✅ |
| 4 | css:light | `--black` | `#000000` | ✅ |
| 5 | css:light | `--slate-600` | `#475569` | ✅ |
| 6 | css:light | `--toast-text` | `#1c1917` | ✅ |
| 7 | css:light | `--overlay-dark` | `rgba(0, 0, 0, 0.5)` | ✅ |
| 8 | css:light | `--anchor-border` | `var(--white)` | ✅ |
| 9 | css:dark | `--accent-rgb` | `245, 158, 11` | ✅ |
| 10 | css:dark | `--border-strong` | `#57534e` | ✅ |
| 11 | css:dark | `--warning-soft` | `rgba(251, 191, 36, 0.15)` | ✅ |
| 12 | css:dark | `--badge-text` | `var(--slate-400)` | ✅ |
| 13 | preset:cyber-neon | `accent` | `#22d3ee` | ✅ |
| 14 | preset:deep-space | `accent` | `#60a5fa` | ✅ |
| 15 | preset:forest | `accent` | `#16a34a` | ✅ |
| 16 | icon | `X` | `x`（2 elements） | ✅ |
| 17 | icon | `RefreshCw` | `refresh-cw`（4 elements） | ✅ |
| 18 | icon | `ImageIcon` | `image`（3 elements） | ✅ |
| 19 | route | `/api/mobile/gen` | `http.HandlerFunc(genMgr.Handle)` @ main.go:345 | ✅ |
| 20 | route | `/` | `api.NewStaticHandler(dist)` @ main.go:426 | ✅ |

**全量校验**：`verify-contracts.mjs` 对 75+44 个 CSS 变量、2×27 个 `BASE_FALLBACK`、4 套预置主题全部键值、125 个图标全部元素属性、三处路由条数逐条比对 → **PASS**。

## 4. 后续切片怎么用

- **S0.5 / S2.1**：`xyz-ui::tokens` 直接读取/内嵌 `assets/tokens.json`（或由构建脚本生成 Rust 常量）；`xyz-ui::icons` 用 `assets/icons.json` 的 `elements` 渲染矢量图标（`resvg`/`tiny-skia` 或 egui 路径）。
- **S1.x**：`assets/routes.json` 作为 axum 路由注册清单与 parity 对拍用例的路径来源。
- **S2.x**：每个页签实现时对照 `icons.json` 的 `used_by` 找该页签用到的图标，对照 `tokens.json` 取颜色/圆角/阴影。
