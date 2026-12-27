# 测试夹具清单与 Rust 测试映射（S0.4）

> 2026-12-27 · 源项目 `F:\demo\comfyui-xyz-demo\desktop-source`（只读）· 目标 `crates/xyz-core/tests/fixtures/`
> 复制脚本：`scripts/copy-fixtures.mjs`（可重复执行）· 加载测试：`crates/xyz-core/tests/fixtures_load.rs`
> 配套：[PORTING_ROADMAP.md](./PORTING_ROADMAP.md) §7 · [FILE_MAP.md](./FILE_MAP.md) §6

## 1. 已移植的 JSON 夹具（11 个文件，2.1 MB）

| 夹具（`crates/xyz-core/tests/fixtures/`） | 大小 | 规模 | 源文件 | Rust 测试 / 目标切片 |
|---|---:|---|---|---|
| `wardrobe/parity.json` | 245 KB | 121 条 draw 对拍 | `src/lib/wardrobe/__fixtures__/parity.json` | `xyz-core::wardrobe::draw` 对拍（S2.16；`fixtures_load.rs` 已校验结构，`#[ignore]` 占位） |
| `wardrobe/parity-random.json` | 156 KB | 80 条随机对拍 | 同上 | 同上（合计 **201 条**） |
| `wardrobe/option-levels.json` | 31 KB | 1,139 个选项档位 | 同上 | `xyz-core::wardrobe::levels`（S2.16） |
| `wardrobe/role-levels.json` | 79 KB | 2,462 个角色档位 | 同上 | `xyz-core::wardrobe::levels`（S2.16） |
| `wardrobe/tag-levels.json` | 19 KB | 1,177 个标签档位 | 同上 | `xyz-core::wardrobe::levels`（S2.16） |
| `wardrobe/scene-cases.json` | 1.47 MB | 782 场景 + trim 3 + split 3 | 同上 | `xyz-core::wardrobe::scenes`（S2.16） |
| `wardrobe/core-cases.json` | 7.9 KB | sanitize 12 / repair 8 / collect 3 | 同上 | `xyz-core::wardrobe::core`（S2.16） |
| `wardrobe/char-style-cases.json` | 16.6 KB | 10 组（角色池/发型/风格/配色） | 同上 | `xyz-core::wardrobe::characters`（S2.16） |
| `workflows/highres_fix_v1.json` | 42 KB | 53 节点 / 49 连线 | `src/data/workflows/highres_fix_v1.json` | `xyz-core::workflow` 高清修复链（S2.6） |
| `workflows/noob_fix.json` | 14.5 KB | 节点映射（>10 项） | `src/data/workflows/noob_fix.json` | `xyz-core::workflow` NoobAI 修复链（S2.6/S2.18） |
| `multi/multiTemplate.json` | 5.2 KB | version 1.1.0 / 8 角色 / 1024×1024 | `src/data/multiTemplate.ts`（对象字面量转 JSON） | `xyz-core::canvas` 多人模板（S2.5） |

加载测试（`cargo test -p xyz-core`）：

- `wardrobe_parity_fixtures_total_201_cases`：校验 121 + 80 = 201 条及 `expect` 五字段。
- `wardrobe_data_fixtures_load`：校验 1,139 / 2,462 / 1,177 / 782 / 12 / 8 / 3 与 10 组键。
- `workflow_fixtures_load`：校验 53 节点 / 49 连线与节点映射。
- `multi_template_fixture_loads`：校验版本、画布、8 角色。
- `wardrobe_parity_201_placeholder`（`#[ignore]`）：S2.16 实现 `draw()` 后启用逐条对拍。

重新生成：`node scripts\copy-fixtures.mjs`（只读源项目，覆盖写入 `crates/xyz-core/tests/fixtures/`）。

## 2. 前端 vitest（78 文件，1,189 条）→ Rust 测试映射

| 域 | 文件数 | 源文件（`src/`） | Rust 目标测试 / 切片 |
|---|---:|---|---|
| 造型台 | 24 | `lib/wardrobe/{aspectOverride,characters,core,customRole,duo,generation,levels,near,outfitLibrary,outfitStyle,parity,persist,pickPool,pinnedPlace,poolPick,rng,roleTag,sceneClothing,scenes,skinMoisture,thumbs,v5,workbench}.test.ts` + `components/features/Wardrobe/{WardrobeLoraSection,WardrobeResultPanel}.test.tsx` | `xyz-core::wardrobe::*` 单测 + `tests/fixtures_load.rs`（S2.16） |
| Anima | 8 | `lib/anima/{compose,danbooru,gacha,galleryIndex,persist,prng,store,tags}.test.ts` | `xyz-core::anima::*`（S2.15） |
| 生成/工作流 | 8 | `lib/{animaWorkflow,characterSheet,comfyResult,img2img,multiCanvas,multiCharacters,wd14Workflow,workflowBuilders}.test.ts` | `xyz-core::{workflow,canvas,sheet}`（S2.3–S2.8） |
| 提示词/词库 | 7 | `lib/{dynamicPrompt,promptLibrary,promptLint,promptUtils,wildcards}.test.ts` + `components/PromptEditorData.test.ts` + `components/PromptTagBlocks.test.tsx` | `xyz-core::prompt::*`（S2.21） |
| 数据集/图片 | 4 | `lib/{dataset,imageManager,imageMetrics,handwriting}.test.ts` | `xyz-core::dataset` / `xyz-media`（S2.19/S2.9） |
| 主题/转盘/其它 | 13 | `lib/{theme,luckyWheel,spinWheel,watermark,watermark-bake,notifier,presets,generationPresets,lora-helper,lora-media,folderTree,lanAddress,mobileSync}.test.ts` | `xyz-core::{theme,wheel,lora,mobile}`（S2.14/S2.20/S2.12） |
| Hooks | 6 | `hooks/{useDatasetRun,useGeneration,useLoras,useOptions,usePersistentState,useXyz}.test.ts` | 状态机测试 → `xyz-app::state`（S2.2+） |
| 组件/常量 | 8 | `components/ErrorBoundary.test.tsx`、`components/features/Lora/{FolderSidebar,LoraCard,LoraChips}.test.tsx`、`constants/tabs.test.ts`、`lib/xyz.test.ts`、`lib/xyzAnima.test.ts` | `xyz-core::xyz`（S2.10）+ `xyz-ui` 组件测试（S2.1+） |

> 说明：上表按域归并（78 个文件全部覆盖）；逐文件对应关系以 `docs/FILE_MAP.md` §3–§5 为准。Rust 侧不要求逐文件照搬，但每个域的断言点必须等价覆盖。

## 3. Go 测试（21 文件，125 条）→ Rust 测试映射（S1.10）

| Go 测试文件 | 目标 Rust 测试 | 切片 |
|---|---|---|
| `internal/api/api_test.go` | `xyz-server::routes::{notes,prompts,wildcards,fs}` | S1.2 |
| `internal/api/uistate_test.go` | `xyz-server::routes::uistate` | S1.2 |
| `internal/api/theme_test.go` | `xyz-server::routes::theme` | S1.2 |
| `internal/api/window_test.go` | `xyz-server::routes::window` | S1.2 |
| `internal/api/anima_image_test.go` | `xyz-server::routes::anima_image` | S1.2 |
| `internal/launcher/launcher_test.go` | `xyz-server::routes::launcher` | S1.2 |
| `internal/api/imagemgr_test.go` | `xyz-server::imagemgr` | S1.3 |
| `internal/api/trash_windows_test.go` | `xyz-platform::recycle` | S1.3 |
| `internal/media/media_test.go` | `xyz-server::media` / `xyz-core::lora` | S1.4 |
| `internal/media/exampleimages_serve_test.go` | `xyz-server::media` | S1.4 |
| `internal/proxy/proxy_test.go` | `xyz-comfy::proxy` | S1.5 |
| `internal/mobile/mobile_test.go` | `xyz-server::mobile` | S1.6 |
| `internal/noobai/{engine,generation,lora,progress}_test.go` | `xyz-core::noobai` / `xyz-server::noobai` | S1.7 |
| `internal/storage/storage_test.go` | `xyz-server::storage` | S1.1 |
| `internal/api/static_test.go` | `xyz-server::static` | S1.1 |
| `internal/winchrome/{dwm_probe,winchrome}_test.go` | `xyz-platform::{dwm,winchrome}` | S1.8 |
| `winstate_test.go` | `xyz-platform::window` | S1.8 |

## 4. Playwright E2E（6 spec，54 条）→ S1.11

| spec | 覆盖 | 对 Rust exe 的验收 |
|---|---|---|
| `e2e/smoke.spec.ts` | 启动/页签/基础交互 | S1.0 先跑通 smoke；S1.11 全量 |
| `e2e/theme.spec.ts` | 主题面板/明暗/壁纸 | S1.11 |
| `e2e/image-manager.spec.ts` | 图片管理器 | S1.3 / S1.11 |
| `e2e/dataset.spec.ts` | 数据集工作台 | S1.11（Phase 2 用等价交互验收） |
| `e2e/wardrobe.spec.ts` | 造型台 | S1.11 |
| `e2e/wheel.spec.ts` | 幸运大转盘 | S1.11 |

## 5. 内置数据（未复制，按需引用）

| 目录 | 大小 | 用途 | 切片 |
|---|---:|---|---|
| `public/data/prompt-library/` | 5.3 MB | 17,222 条提示词库 | S2.21 |
| `public/data/anima/` | 6.7 MB | Anima 词库（画师/角色/服装/背景/姿势） | S2.15 |
| `public/data/wardrobe/` | 50 MB | 造型台数据 + 2,432 缩略图 + 562 场景预览 + 120 服装预览 | S2.16 |
| `internal/noobai/assets/` | 31 MB | NoobAI 索引/缩略图/静态资源 | S1.7 / S2.18 |

> 这些目录体积大且属于「内置资源」而非测试夹具，S0.4 不复制；对应切片实现时再从源项目只读引用或复制到 `assets/`/`crates/*/resources/`（届时在切片日志记录体积与内存影响）。

## 6. 约束

- 夹具复制只读源项目；不修改源项目任何文件。
- 所有夹具在项目内 `crates/xyz-core/tests/fixtures/`（随仓库提交；`.gitignore` 未忽略）。
- 真实 `data/` 与 ComfyUI output 只读，不进入夹具。
