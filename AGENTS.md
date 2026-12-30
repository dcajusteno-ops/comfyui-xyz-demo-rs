# AGENTS.md — comfyui-xyz-demo-rs

本文件是给后续会话 / 其他 AI 的硬约束，优先级高于默认习惯。

## 工作区约束（用户 2026-12-26 明确要求）

- **所有产物写在项目内**：文档、脚本、临时文件、测量数据、截图、构建产物一律放 `F:\demo\comfyui-xyz-demo-rs`。
- **禁止写 C 盘 / 用户目录**：包括 `~/.capy/work`、`%TEMP%`、`~/.capy/files` 等；需要临时目录时用项目内 `.scratch/`（已 gitignore）或 `target/`。
- 源项目 `F:\demo\comfyui-xyz-demo` 只允许改 `docs\` 下的文档；**不改代码、不改 `data\`**。
- 每次完成重构 / 切片后都要重新生成 exe 并复制到项目根目录，并 commit + push 到 GitHub（用户 2026-12-30 明确要求，见下方「交付与提交流程」）。
- 真实 ComfyUI output / 用户数据只读；测量、演示、测试用项目内 `.scratch\` 副本。

## 交付与提交流程（用户 2026-12-30 明确要求）

- **每次完成重构 / 切片后，必须重新生成 release exe 并复制到项目根目录**：运行 `powershell -ExecutionPolicy Bypass -File scripts\build-exe.ps1 -SkipDistSync`，确认 `F:\demo\comfyui-xyz-demo-rs\ComfyUI-XYZ-Web.exe` 为最新构建（脚本会把 `target\release\comfyui-xyz.exe` 复制到根目录，约 105 MB）。
- **每次做完后必须提交并推送到 GitHub**：`git add -A` → `git commit`（提交信息沿用 `S3.x: ...` 风格）→ `git push origin main`（仓库 `https://github.com/dcajusteno-ops/comfyui-xyz-demo-rs.git`，分支 `main`）。**每一轮修改完成并验证没有问题后立即 commit + push 是默认动作，不需要用户提醒**；只有用户明确要求先不提交时才例外，未推送视为这一轮未完成。
- 交付顺序：实现 → `cargo fmt --all -- --check` / `cargo clippy --workspace --all-targets -- -D warnings` / `cargo test --workspace` → 截图 / 真实提交验证 → 更新 `docs/RUST_REWRITE_CONTEXT.md` §6 与 `docs/PORT_DIFF_AND_TODO.md` 等文档 → 生成 exe 到根目录 → commit + push。

## 项目约束

- 路线：B 方案（纯 Rust 原生 UI：egui + glow/OpenGL + Rust 后端，去掉 WebView2）；Phase 1 过渡期允许 WebView2 壳。
- 硬约束：UI 布局不变、功能不变、`data/` 数据格式不变、端口与 HTTP 契约不变。
- 渲染后端固定 **glow**（wgpu 初始化实测 400–600 MB，禁止改回）；关闭 `system_font_fallback`；字体 mmap。
- 每完成一个切片：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`，并更新 `docs/RUST_REWRITE_CONTEXT.md` 的切片进度日志、勾选 `docs/PORTING_ROADMAP.md` 对应项。
- 新会话先读 `docs/RUST_REWRITE_CONTEXT.md` §0，再读 `docs/PORTING_ROADMAP.md`（切片级执行手册）、`docs/UI_MIGRATION_PLAN.md`（UI 布局/令牌/组件/16 页签拆解）、`docs/ARCHITECTURE_DECISIONS.md`（ADR/依赖/线程/风险）、`docs/ROUTE_CONTRACT.md`（路由契约）、`docs/DATA_SCHEMA.md`（数据 schema）、`docs/FILE_MAP.md`（源文件 → Rust 映射）与 `docs/RUST_REWRITE_PLAN.md`（评估/架构）。
