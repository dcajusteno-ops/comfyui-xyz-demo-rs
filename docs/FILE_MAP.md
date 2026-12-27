# 源文件 → Rust 目标映射（全量清单）

> 2026-12-26 · 行数为非测试文件统计（`wc -l`）· 切片 ID 见 [PORTING_ROADMAP.md](./PORTING_ROADMAP.md)
> 用途：每个切片开工前按本表确认「输入文件 → Rust 产出 → 验收切片」；新会话不需要重新通读源项目。

---

## 1. Go 后端（13,317 行）

| 源文件（行数） | Rust 目标 | 切片 |
|---|---|---|
| `main.go`（477） | `xyz-app` 启动流程 + `xyz-platform::{window,webview,dwm,firewall}` + `xyz-server` 路由汇总 | S1.8 |
| `internal/storage/storage.go`（247） | `xyz-server::storage`（原子写/备份/写队列/2MB 上限/JSON 格式） | S1.1 |
| `internal/api/static.go`（83） | `xyz-server::static`（immutable / ETag / 304 / Range） | S1.1 |
| `internal/api/api.go`（487） | `xyz-server::routes::{notes,prompts,wildcards,fs}` | S1.2 |
| `internal/api/uistate.go`（165） | `xyz-server::routes::uistate` | S1.2 |
| `internal/api/theme.go`（277） | `xyz-server::routes::theme`（壁纸 SHA256/MIME/Range） | S1.2 |
| `internal/api/window.go`（170） | `xyz-server::routes::window` + `xyz-platform::dwm` | S1.2 / S1.8 |
| `internal/api/anima_image.go`（104） | `xyz-server::routes::anima_image`（仅 `*.donmai.us`） | S1.2 |
| `internal/api/imagemgr.go`（820） | `xyz-server::imagemgr` + `xyz-core::imagemgr` | S1.3 |
| `internal/api/imagemgr_service.go`（119） | `xyz-server::imagemgr`（9124–9133 独立服务） | S1.3 |
| `internal/api/trash_windows.go`（182） | `xyz-platform::recycle`（Windows 回收站） | S1.3 |
| `internal/api/trash_other.go`（16） | `xyz-platform::recycle`（非 Windows stub） | S1.3 |
| `internal/launcher/launcher.go`（353） | `xyz-core::store::launcher` + `xyz-platform::{shell,icons}` | S1.2 |
| `internal/launcher/launcher_windows.go`（20） | `xyz-platform::shell` | S1.2 |
| `internal/media/exampleimages.go`（1,314） | `xyz-server::media` + `xyz-core::exampleimages` | S1.4 |
| `internal/media/lora.go`（134） | `xyz-core::lora`（safetensors 头解析/路径白名单） | S1.4 |
| `internal/media/ssrf.go`（130） | `xyz-core::exampleimages::ssrf`（私网 fail-closed） | S1.4 |
| `internal/mobile/sync.go`（556） | `xyz-server::mobile` + `xyz-core::mobile`（SSE/tasks/图片） | S1.6 |
| `internal/mobile/gen.go`（486） | `xyz-server::mobile` + `xyz-core::mobile`（生图队列/轮询） | S1.6 |
| `internal/mobile/helpers.go`（334） | `xyz-server::mobile`（请求体/响应辅助） | S1.6 |
| `internal/noobai/data.go`（1,406） | `xyz-core::noobai::dataset`（15 段/3,018 选项/角色/画师/服装/场景） | S1.7 |
| `internal/noobai/engine.go`（2,320） | `xyz-core::noobai::engine`（档位/权重/抽取/组装） | S1.7 |
| `internal/noobai/generation.go`（753） | `xyz-core::noobai::{state,workflow}` + `xyz-server::noobai`（生图设置/工作流/作业循环） | S1.7 |
| `internal/noobai/comfy.go`（476） | `xyz-comfy::client`（`ComfyClient`） | S1.7 |
| `internal/noobai/server.go`（499） | `xyz-server::noobai`（独立服务路由） | S1.7 |
| `internal/noobai/service.go`（72） | `xyz-server::noobai`（9135–9145 端口） | S1.7 |
| `internal/noobai/state.go`（249） | `xyz-core::noobai::state`（state/settings 持久化） | S1.7 |
| `internal/noobai/lora.go`（253） | `xyz-core::noobai::lora` | S1.7 |
| `internal/noobai/lora_words.go`（181） | `xyz-core::noobai::lora_words` | S1.7 |
| `internal/noobai/progress.go`（261） | `xyz-core::noobai::progress` + `xyz-server::noobai`（进度追踪 + ws watcher） | S1.7 |
| `internal/noobai/assets/**`（31 MB） | `assets/noobai/` + `xyz-core::noobai::assets`（`build.rs` 打包内嵌，1,161 文件） | S1.7 |
| `internal/proxy/proxy.go`（156） | `xyz-comfy::proxy`（/comfy + /proxy/aliyun + interrupt/queue 语义） | S1.5 |
| `internal/winchrome/winchrome.go`（217） | `xyz-platform::dwm` | S1.8 |

---

## 2. TS 中间件（`server/*.ts`，4,056 行；dev SSOT，行为参考）

| 源文件（行数） | Rust 目标 | 切片 |
|---|---|---|
| `server/utils.ts`（126） | `xyz-server::storage` | S1.1 |
| `server/notes.ts`（94） | `xyz-server::routes::notes` | S1.2 |
| `server/prompts.ts`（107） | `xyz-server::routes::prompts` | S1.2 |
| `server/wildcards.ts`（149） | `xyz-server::routes::wildcards` | S1.2 |
| `server/fsBrowse.ts`（71） | `xyz-server::routes::fs` | S1.2 |
| `server/uiState.ts`（155） | `xyz-server::routes::uistate` | S1.2 |
| `server/theme.ts`（294） | `xyz-server::routes::theme` | S1.2 |
| `server/window.ts`（107） | `xyz-server::routes::window` | S1.2 |
| `server/animaImage.ts`（141） | `xyz-server::routes::anima_image` | S1.2 |
| `server/launcher.ts`（269） | `xyz-core::store::launcher` | S1.2 |
| `server/imageManager.ts`（801） | `xyz-server::imagemgr` | S1.3 |
| `server/exampleImages.ts`（958） | `xyz-server::media` | S1.4 |
| `server/lora.ts`（96） | `xyz-core::lora` | S1.4 |
| `server/mobileSync.ts`（352） | `xyz-server::mobile` | S1.6 |
| `server/mobileGen.ts`（336） | `xyz-server::mobile` | S1.6 |

> dev 模式（Vite + TS 中间件）在 Phase 1 保留不动；Rust exe 是交付物。Phase 2 原生 UI 不再依赖 dev 中间件。

---

## 3. 前端 `src/lib`（22,255 行）

### 3.1 造型台（`src/lib/wardrobe/*`，约 7,000 行）→ `xyz-core::wardrobe` · S2.16

| 源文件（行数） | Rust 模块 |
|---|---|
| `draw.ts`（1,454） | `wardrobe::draw`（主抽取引擎） |
| `characters.ts`（1,234） | `wardrobe::characters` |
| `scenes.ts`（614） | `wardrobe::scenes` |
| `persist.ts`（461） | `wardrobe::persist`（state/favorites/presets/outfits） |
| `outfitLibrary.ts`（340） | `wardrobe::outfit_library` |
| `generation.ts`（294） | `wardrobe::generation` |
| `outfitStyle.ts`（284） | `wardrobe::outfit_style` |
| `rng.ts`（270） | `wardrobe::rng`（CPython MT19937 兼容） |
| `posePack.ts`（263） | `wardrobe::pose_pack` |
| `sanitize.ts`（255） | `wardrobe::sanitize` |
| `levels.ts`（247） | `wardrobe::levels` |
| `weights.ts`（247） | `wardrobe::weights` |
| `repair.ts`（241） | `wardrobe::repair` |
| `store.ts`（203） | `wardrobe::store`（数据加载/缓存） |
| `near.ts`（199） | `wardrobe::near` |
| `nsfw.ts`（193） | `wardrobe::nsfw` |
| `skinMoisture.ts`（141） | `wardrobe::skin_moisture` |
| `workbench.ts`（135） | `wardrobe::workbench` |
| `sceneClothing.ts`（117） | `wardrobe::scene_clothing` |
| `presets.ts`（111） | `wardrobe::presets` |
| `slots.ts`（111） | `wardrobe::slots` |
| `link.ts`（108） | `wardrobe::link` |
| `state.ts`（101） | `wardrobe::state` |
| `outfitTriplet.ts`（98） | `wardrobe::outfit_triplet` |
| `outfits.ts`（97） | `wardrobe::outfits` |
| `collect.ts`（92） | `wardrobe::collect` |
| `duo.ts`（85） | `wardrobe::duo` |
| `thumbs.ts`（69） | `wardrobe::thumbs` |
| `overrides.ts`（56） | `wardrobe::overrides` |
| `mutex.ts`（52） | `wardrobe::mutex` |
| `text.ts`（20） | `wardrobe::text` |
| `types.ts`（663） | `wardrobe::types` |
| `testData.ts`（70） | 测试夹具（不移植到生产） |

### 3.2 Anima 词库（`src/lib/anima/*`，约 1,900 行）→ `xyz-core::anima` · S2.15

`compose.ts`（147）、`danbooru.ts`（436）、`gacha.ts`（359）、`galleryIndex.ts`（204）、`imageProxy.ts`（11）、`labels.ts`（12）、`persist.ts`（313）、`preview.ts`（28）、`prng.ts`（86）、`store.ts`（94）、`tags.ts`（207）、`types.ts`（254）。

### 3.3 数据集（`src/lib/dataset/*`，约 1,360 行）→ `xyz-core::dataset` · S2.19

`build.ts`（91）、`caption.ts`（78）、`captionNode.ts`（63）、`compose.ts`（127）、`index.ts`（7）、`plan.ts`（221）、`pools.ts`（702）、`signature.ts`（69）。

### 3.4 生成/工作流/ComfyUI → `xyz-core::workflow` + `xyz-comfy` · S2.3

| 源文件（行数） | Rust 模块 |
|---|---|
| `comfyClient.ts`（1,105） | `xyz-comfy::client`（REST/WS/队列/历史/LoRA Manager） |
| `comfyResult.ts`（120） | `xyz-comfy::result` |
| `workflowBuilders.ts`（1,572） | `xyz-core::workflow::builders` |
| `paramBuilders.ts`（598） | `xyz-core::workflow::params` |
| `detailerChain.ts`（273） | `xyz-core::workflow::detailer` |
| `wd14Workflow.ts`（53） | `xyz-core::workflow::wd14` |
| `characterSheet.ts`（390） | `xyz-core::sheet` · S2.8 |
| `multiCanvas.ts`（145） | `xyz-core::canvas::multi` · S2.5 |
| `multiCharacters.ts`（86） | `xyz-core::canvas::characters` · S2.5 |
| `watermark.ts`（274） | `xyz-core::canvas::watermark` · S2.9 |
| `xyz.ts`（466） | `xyz-core::xyz` · S2.10 |
| `xyzReview.ts`（168） | `xyz-core::xyz::review` · S2.10 |
| `luckyWheel.ts`（176） | `xyz-core::wheel` · S2.14 |
| `spinWheel.ts`（154） | `xyz-core::wheel::spin` · S2.14 |

### 3.5 提示词/词库/主题/工具 → 各模块

| 源文件（行数） | Rust 目标 | 切片 |
|---|---|---|
| `promptLibrary.ts`（177） | `xyz-core::prompt::library` | S2.21 |
| `promptUtils.ts`（318） | `xyz-core::prompt::utils` | S2.21 |
| `promptLint.ts`（287） | `xyz-core::prompt::lint` | S2.21 |
| `dynamicPrompt.ts`（113） | `xyz-core::prompt::dynamic` | S2.21 |
| `wildcards.ts`（86） | `xyz-core::prompt::wildcards` | S2.21 |
| `promptAppend.ts`（27） | `xyz-core::prompt::append` | S2.21 |
| `translation.ts`（220） | `xyz-core::prompt::translation` + `xyz-comfy` 代理 | S2.21 |
| `theme.ts`（1,356） | `xyz-core::theme` + `xyz-ui::tokens` | S2.1 / S2.20 |
| `color-helper.ts`（10） | `xyz-ui::tokens::color` | S2.1 |
| `imageManager.ts`（182） | `xyz-core::imagemgr` | S1.3 / S2.19 |
| `imageMetrics.ts`（137） | `xyz-core::imagemgr::metrics` | S2.19 |
| `imageService.ts`（31） | `xyz-core::imagemgr::service` | S1.3 |
| `mobileSync.ts`（129） | `xyz-core::mobile` | S2.11 |
| `lanAddress.ts`（11） | `xyz-core::mobile::lan` | S2.11 |
| `qrCode.ts`（9） | `xyz-ui::qr`（或 `qrcode` crate） | S2.11 |
| `lora-helper.ts`（257） | `xyz-core::lora::helper` | S2.12 |
| `lora-media.ts`（199） | `xyz-core::lora::media` | S2.12 |
| `folderTree.ts`（?） | `xyz-core::lora::folder_tree` | S2.12 |
| `notifier.ts`（67） | `xyz-core::notifier` | S2.22 |
| `presets.ts`（43） | `xyz-core::presets` | S2.4 |
| `generationPresets.ts`（177） | `xyz-core::presets::generation` | S2.4 |
| `seed.ts`（15） | `xyz-core::seed` | S2.3 |
| `nsfw.ts`（60） | `xyz-core::nsfw` | S2.12 |
| `app-utils.ts`（76） | `xyz-app::util` | S2.2 |
| `file-helper.ts`（22） | `xyz-platform::shell` | S2.2 |
| `launcherClient.ts`（60） | `xyz-core::store::launcher` | S2.22 |
| `uiStateStore.ts`（172） | `xyz-app::state::ui_state` | S2.2 |
| `types.ts`（1,126） | `xyz-core::types`（按域拆分） | 各切片 |

---

## 4. 前端 `src/hooks`（4,293 行）→ `xyz-app::state` / `workers`

| 源文件（行数） | Rust 目标 | 切片 |
|---|---|---|
| `useGeneration.ts`（776） | `xyz-app::workers::generation` | S2.3 |
| `useOptions.ts`（281） | `xyz-app::state::options` | S2.3 |
| `useParams.ts`（106） | `xyz-app::state::params` | S2.3 |
| `usePresets.ts`（70） | `xyz-app::state::presets` | S2.4 |
| `useLoras.ts`（771） | `xyz-app::state::loras` | S2.12 |
| `useWardrobe.ts`（540） | `xyz-app::screens::wardrobe::state` | S2.16 |
| `useWardrobeData.ts`（34） | `xyz-core::wardrobe::store` | S2.16 |
| `useAnimaData.ts`（60） | `xyz-core::anima::store` | S2.15 |
| `useAnimaComposer.ts`（40） | `xyz-app::screens::anima::composer` | S2.15 / S2.17 |
| `useDatasetRun.ts`（339） | `xyz-app::screens::dataset::run` | S2.19 |
| `useImageManager.ts`（329） | `xyz-app::screens::imagemgr` | S2.19 / S2.23 |
| `useNotes.ts`（185） | `xyz-app::screens::notes::state` | S2.13 |
| `useTagging.ts`（103） | `xyz-app::screens::tagging::state` | S2.11 |
| `useMobileTasks.ts`（73） | `xyz-app::screens::tagging::mobile` | S2.11 |
| `useXyz.ts`（64） | `xyz-app::screens::xyz::state` | S2.10 |
| `useXyzReview.ts`（74） | `xyz-app::screens::xyz::review` | S2.10 |
| `useSheetLora.ts`（81） | `xyz-app::screens::generation::sheet` | S2.8 |
| `useThemeLibrary.ts`（15） | `xyz-app::state::theme` | S2.20 |
| `useWatermarkSettings.ts`（38） | `xyz-app::state::watermark` | S2.9 |
| `useNotifier.ts`（45） | `xyz-app::state::notifier` | S2.22 |
| `useToast.ts`（21） | `xyz-app::state::toast` | S2.2 |
| `useUiState.ts`（143） | `xyz-app::state::ui_state` | S2.2 |
| `usePersistentState.ts`（105） | `xyz-app::state::persist` | S2.2 |

---

## 5. 前端 `src/components`（26,394 行）→ `xyz-ui` / `xyz-app::screens`

### 5.1 布局与通用 UI

| 源文件（行数） | Rust 目标 | 切片 |
|---|---|---|
| `layout/AppSidebar.tsx`（172） | `xyz-app::screens::shell::sidebar` | S2.2 |
| `layout/AppTopbar.tsx`（113） | `xyz-app::screens::shell::topbar` | S2.2 |
| `layout/OutputPanel.tsx`（152） | `xyz-app::screens::shell::output` | S2.2 |
| `layout/WorkspacePanels.tsx`（454） | `xyz-app::screens::shell::workspace` | S2.2 |
| `layout/AppModals.tsx`（172） | `xyz-app::screens::shell::modals` | S2.2 |
| `layout/ConnectionOverlay.tsx`（51） | `xyz-app::screens::shell::overlay` | S2.2 |
| `ui/BaseControls.tsx`（338） | `xyz-ui::widgets::base_controls` | S2.1 |
| `ui/FormFields.tsx`（218） | `xyz-ui::widgets::form` | S2.1 |
| `ui/Select.tsx`（194） | `xyz-ui::widgets::select` | S2.1 |
| `ui/Modal.tsx`（42） | `xyz-ui::widgets::modal` | S2.1 |
| `ui/Feedback.tsx`（89） | `xyz-ui::widgets::feedback` | S2.1 |
| `ui/Misc.tsx`（47） | `xyz-ui::widgets::misc` | S2.1 |
| `ui/ColorAlphaField.tsx`（23） | `xyz-ui::widgets::color` | S2.1 |
| `ui/RichTextEditor.tsx`（346） | `xyz-ui::widgets::rich_text` | S2.1 |
| `ui/PromptLintBadge.tsx`（163） | `xyz-ui::widgets::lint_badge` | S2.21 |
| `ui/VramBadge.tsx`（78） | `xyz-ui::widgets::vram` | S2.2 |
| `ErrorBoundary.tsx`（121） | `xyz-app::error_boundary` | S2.2 |
| `GlobalModals.tsx`（296） | `xyz-app::screens::modals` | S2.2 |
| `ImageLightbox.tsx`（231） | `xyz-ui::widgets::lightbox` | S2.2 |
| `ImageCompare.tsx`（81） | `xyz-ui::widgets::compare` | S2.2 |
| `ImageComparerModal.tsx`（116） | `xyz-ui::widgets::compare` | S2.2 |
| `QueuePanel.tsx`（140） | `xyz-app::screens::modals::queue` | S2.2 |
| `PromptTagBlocks.tsx`（102） | `xyz-ui::widgets::prompt_tags` | S2.21 |
| `PromptEditorData.ts`（112） | `xyz-core::prompt::editor_data` | S2.21 |
| `PromptEditorDialog.tsx`（915） | `xyz-app::screens::prompt::editor` | S2.21 |
| `PromptSidebar.tsx`（593） | `xyz-app::screens::prompt::sidebar` | S2.21 |
| `TranslationToolDialog.tsx`（182） | `xyz-app::screens::prompt::translation` | S2.21 |
| `LauncherDialog.tsx`（439） | `xyz-app::screens::modals::launcher` | S2.22 |
| `NotifierSettingsPanel.tsx`（65） | `xyz-app::screens::modals::notifier` | S2.22 |
| `WelcomeModal.tsx`（325） | `xyz-app::screens::modals::welcome` | S2.22 |

### 5.2 生成页签（`features/Generation/*`）

| 源文件（行数） | Rust 目标 | 切片 |
|---|---|---|
| `DefaultGenerationPanel.tsx`（109） | `screens::generation::default` | S2.4 |
| `PresetBar.tsx`（270） | `screens::generation::preset_bar` | S2.4 |
| `Img2ImgControls.tsx`（225） | `screens::generation::img2img` | S2.4 |
| `MultiGenerationPanel.tsx`（207） | `screens::generation::multi` | S2.5 |
| `MultiWorkspace.tsx`（458） | `screens::generation::multi_canvas` | S2.5 |
| `HighresGenerationPanel.tsx`（292） | `screens::generation::highres` | S2.6 |
| `DetailerControls.tsx`（137） | `screens::generation::detailer` | S2.6 |
| `AnimaGenerationPanel.tsx`（470） | `screens::generation::anima` | S2.7 |
| `SheetGenerationPanel.tsx`（745） | `screens::generation::sheet` | S2.8 |
| `TextGenerationPanel.tsx`（98） | `screens::generation::text` | S2.9 |
| `DrawTextControls.tsx`（719） | `screens::generation::draw_text` | S2.9 |
| `DrawTextCanvas.tsx`（389） | `xyz-ui::widgets::draw_canvas` | S2.9 |
| `HandwritingBoardModal.tsx`（417） | `xyz-ui::widgets::handwriting` | S2.9 |
| `WatermarkModal.tsx`（360） | `xyz-ui::widgets::watermark` | S2.9 |
| `MaskEditorModal.tsx`（215） | `xyz-ui::widgets::mask_editor` | S2.5 |
| `WildcardHelper.tsx`（206） | `screens::generation::wildcard_helper` | S2.9 / S2.21 |
| `XyzController.tsx`（435） | `screens::xyz::controller` | S2.10 |
| `XyzPreview.tsx`（73） | `screens::xyz::preview` | S2.10 |
| `XyzReviewOverlay.tsx`（74） | `screens::xyz::review` | S2.10 |
| `XyzHelpModal.tsx`（28） | `screens::xyz::help` | S2.10 |

### 5.3 其它页签

| 源文件（行数） | Rust 目标 | 切片 |
|---|---|---|
| `Lora/LoraManagerPanel.tsx`（276） | `screens::lora::panel` | S2.12 |
| `Lora/LoraCard.tsx`（110） | `screens::lora::card` | S2.12 |
| `Lora/LoraChips.tsx`（331） | `screens::lora::chips` | S2.12 |
| `Lora/FolderSidebar.tsx`（111） | `screens::lora::folder_tree` | S2.12 |
| `Lora/LoraModals.tsx`（866） | `screens::lora::modals` | S2.12 |
| `Lora/LoraModalsPanes.tsx`（117） | `screens::lora::modals` | S2.12 |
| `Lora/LoraExampleParts.tsx`（280） | `screens::lora::examples` | S2.12 |
| `Lora/LoraMedia.tsx`（137） | `screens::lora::media` | S2.12 |
| `Lora/LoraRecipesPanel.tsx`（169） | `screens::lora::recipes` | S2.12 |
| `Notes/NotesPanel.tsx`（190） | `screens::notes::panel` | S2.13 |
| `Notes/NotesManagerPanel.tsx`（588） | `screens::notes::manager` | S2.13 |
| `LuckyWheel/LuckyWheelPanel.tsx`（728） | `screens::wheel::panel` | S2.14 |
| `LuckyWheel/WheelDisc.tsx`（161） | `xyz-ui::widgets::wheel_disc` | S2.14 |
| `AnimaLibrary/*`（10 文件，约 2,000 行） | `screens::anima::*` | S2.15 |
| `Wardrobe/*`（18 文件，约 3,700 行） | `screens::wardrobe::*` | S2.16 |
| `Workbench/WorkbenchPanel.tsx`（134） | `screens::workbench` | S2.17 |
| `Noobai/NoobaiPanel.tsx`（86） | `screens::noobai` | S2.18 |
| `Dataset/*`（6 文件，约 1,020 行） | `screens::dataset::*` | S2.19 |
| `ImageManager/ImageManagerPanel.tsx`（419） | `screens::imagemgr` | S2.19 |
| `ImageManager/RootDirDialog.tsx`（173） | `screens::imagemgr::root_dir` | S2.19 |
| `ImageManager/StandaloneImageManager.tsx`（65） | 保留网页（`standalone.html`） | S2.23 |
| `Tagging/TaggingPanel.tsx`（631） | `screens::tagging::panel` | S2.11 |
| `Tagging/FolderField.tsx`（119） | `xyz-ui::widgets::folder_field` | S2.11 |
| `Tagging/MobileConnectDialog.tsx`（26） | `screens::tagging::mobile` | S2.11 |
| `Tagging/MobileQrBox.tsx`（90） | `screens::tagging::mobile` | S2.11 |
| `Tagging/MobileSyncFeed.tsx`（182） | `screens::tagging::mobile` | S2.11 |
| `theme/ThemePanel.tsx`（299） | `screens::theme::panel` | S2.20 |
| `theme/PaletteEditor.tsx`（192） | `screens::theme::palette` | S2.20 |
| `theme/ThemeLibraryList.tsx`（143） | `screens::theme::library` | S2.20 |
| `theme/WallpaperEditor.tsx`（226） | `screens::theme::wallpaper` | S2.20 |
| `mobile/MobileGenPanel.tsx`（354） | 保留网页 | S2.23 |
| `mobile/MobileTagPage.tsx`（356） | 保留网页 | S2.23 |

### 5.4 根文件

| 源文件（行数） | Rust 目标 | 切片 |
|---|---|---|
| `App.tsx`（1,240） | `xyz-app::app`（外壳/路由/快捷键/弹窗编排） | S2.2 |
| `AppContext.tsx`（213） | `xyz-app::state::context` | S2.2 |
| `app-context.ts`（47） | `xyz-app::state::context` | S2.2 |
| `config.ts`（37） | `xyz-app::config` | S2.2 |
| `constants/index.ts`（326） | `xyz-app::constants`（tabs/navGroups/fallbackOptions） | S2.2 |
| `data/multiTemplate.ts`（221） | `xyz-core::workflow::multi_template` | S2.5 |
| `data/workflows/*.json`（2 文件） | `xyz-core::workflow` 夹具/模板 | S2.3 |
| `main.tsx`（32） | `xyz-app::main` | S2.2 |
| `standalone.tsx`（23） | 保留网页 | S2.23 |
| `types.ts`（1,126） | `xyz-core::types` | 各切片 |
| `styles.css`（12,456） | `xyz-ui::tokens` + 控件样式（脚本抽取） | S2.1 |

---

## 6. 测试与夹具 → Rust 测试

| 源 | Rust 目标 | 切片 |
|---|---|---|
| `src/lib/wardrobe/__fixtures__/*.json`（8 个，含 201 对拍） | `xyz-core/tests/fixtures/wardrobe/` + `wardrobe_parity.rs` | S0.4 / S2.16 |
| `src/lib/wardrobe/*.test.ts`（23 个） | `xyz-core::wardrobe` 单测 | S2.16 |
| `src/lib/anima/*.test.ts`（8 个） | `xyz-core::anima` 单测 | S2.15 |
| `src/lib/{workflowBuilders,animaWorkflow,characterSheet,comfyResult,img2img,multiCanvas,multiCharacters,wd14Workflow}.test.ts` | `xyz-core::workflow` / `sheet` / `canvas` 单测 | S2.3–S2.10 |
| `src/lib/{promptLibrary,promptLint,promptUtils,dynamicPrompt,wildcards}.test.ts` | `xyz-core::prompt` 单测 | S2.21 |
| `src/lib/{dataset,imageManager,imageMetrics,handwriting}.test.ts` | `xyz-core::{dataset,imagemgr,canvas}` 单测 | S2.19 / S2.9 |
| `src/lib/{theme,luckyWheel,spinWheel,watermark,watermark-bake,notifier,presets,generationPresets,lora-helper,lora-media,folderTree,lanAddress,mobileSync}.test.ts` | 对应模块单测 | 各切片 |
| `src/hooks/*.test.ts`（6 个） | `xyz-app` 状态/worker 单测 | 各切片 |
| `src/components/**/*.test.tsx`（6 个） | `xyz-ui`/`xyz-app` 组件测试 | 各切片 |
| `src/constants/tabs.test.ts` | `xyz-app::constants` 测试（tab 顺序/数字键） | S2.2 |
| `internal/**/*_test.go`（21 文件，125 条） | `xyz-server` / `xyz-core` / `xyz-platform` 测试 | S1.10 |
| `e2e/*.spec.ts`（6 个，54 条） | Phase 1 Playwright 对 Rust exe；Phase 2 截图/交互验收 | S1.11 / S3.1 |

---

## 7. 内置数据与资源

| 源 | 大小 | Rust 目标 | 切片 |
|---|---|---|---|
| `public/data/prompt-library/` | 5.3 MB | 内嵌 dist（`/data/prompt-library/*`）；Phase 2 按需解析 | S1.1 / S2.21 |
| `public/data/anima/` | 6.7 MB | 内嵌 dist；Phase 2 按需解析 | S1.1 / S2.15 |
| `public/data/wardrobe/`（JSON + 2,432 缩略图 + 562 场景预览 + 120 服装预览） | 50 MB | 内嵌 dist；Phase 2 缩略图 LRU | S1.1 / S2.16 |
| `public/wildcards/*.txt` | 小 | 内嵌 dist + 播种到 `data/wildcards/` | S1.2 |
| `internal/noobai/assets/`（1,134 缩略图 + 8 MB JSON） | 31 MB | 内嵌 NoobAI 服务资源 | S1.7 / S2.18 |
| `scripts/appicon.ico` | — | `xyz-app` exe 图标资源 | S1.9 |
| `workflows/*.json`（2 个） | 57 KB | `xyz-core::workflow` 模板/夹具 | S2.3 |
