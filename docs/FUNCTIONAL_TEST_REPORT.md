# 全量功能测试报告（2026-12-28）

- 被测版本：`ComfyUI-XYZ-Web.exe`（105.3 MB，commit `7895718`，S3.8）+ S3.9 修复（输出面板溢出、造型台/三视图默认参数继承、静默真实提交测试）
- 环境：Windows 11，150% DPI，1607×944 逻辑窗口；真实 ComfyUI 0.50.0（`127.0.0.1:8188`）；项目根真实 `data/`
- 结论：**通过**（自动化 584 + 54 全绿；16 页签 / 13 弹窗 / 12 扩展钩子截图全部产出且日志无 `error-boundary` / panic；实机交互 20 项全部符合预期；静默真实提交 9/9 通过，不拉起 GUI）

## 1. 自动化测试

| 套件 | 结果 |
|---|---|
| `cargo test --workspace --offline` | 584 passed / 0 failed / 3 ignored（xyz-core 161、xyz-app 236、xyz-server 30、xyz-ui 29、xyz-media 16、xyz-platform 14、xyz-core 集成 11+9+8+6+6+5+4+1+1+1+1+1 等）；S3.9 新增 9 个 `#[ignore]` 真实提交测试（见 §4） |
| Playwright E2E（源项目 54 条，对 Rust exe `--web`） | 54 passed（smoke / theme / wheel / dataset / wardrobe / image-manager） |
| `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` | 通过 |

## 2. 原生界面渲染（`--shots`）

| 范围 | 数量 | 结果 |
|---|---|---|
| 16 页签 × 2 主题，1052×630（`.scratch/ui-audit/shots/`） | 32 张 | 全部产出，日志干净 |
| 16 页签 × 2 主题，1607×944 真实数据（`.scratch/ui-audit/real/`） | 32 张 | 全部产出，日志干净 |
| 13 个弹窗（theme / queue / prompt-editor / prompt-sidebar / translation / wildcards / launcher / welcome / handwriting / xyz-help / mobile-connect / lora-settings / simple-lora） | 26 张 | 全部产出，日志干净 |
| 扩展钩子（wardrobe settings·lora·dryskin·gallery·lora-picker·outfit·run、lora-detail、anima composer·gacha·danbooru、dataset plan） | 24 张 | 全部产出，日志干净 |

## 3. 实机交互（release exe + 真实 ComfyUI）

| 功能 | 操作 | 结果 |
|---|---|---|
| 默认生图 | 点「开始生成」 | 进度「正在执行 KSampler 节点 6」→ 完成 100%，输出面板显示 `默认生图 · 832×1216 · 20 步 · seed 6021310237865108…` 与生成图 ✅ |
| Anima 生图 | 点「开始生成」 | UNet 归一化为 `anima\silvermoonmixAnima_v2329BTurbo.safetensors`，真实生成 1024×1536 / 8 步成功 ✅ |
| 造型台 | 点「抽一次」 | toast「造型台已抽取 · 33 个标签 · 0 · 全年龄」，结果区显示 `L0 33 标签 cap 37` ✅ |
| 幸运大转盘 | 点「转动」 | 指针落点与结果一致（画风 → rainbow order 彩虹色序排列）✅ |
| 记事本 | 新建 → 删除（确认弹窗） | 列表出现「未命名笔记」+ toast「笔记已保存」；删除后 `notes.json` 恢复原 2 条 ✅ |
| NoobAI · 抽一次 | 顶栏「抽一次」 | seed 1070207091，42 标签，自检 6/6 通过，负向词 164 字符 ✅ |
| NoobAI · 一键生图 | 生成台「一键生图」 | 进度 50%（14/28 步）→ 完成 1/1，结果网格出图 ✅ |
| NoobAI · 灯箱 | 点结果图 | 全屏灯箱：seed / 文件名 / 上一张 / 下一张 / 复制 Prompt（toast「Prompt 已复制」）/ 图片管理 / 关闭 ✅ |
| NoobAI · 字典抽屉 | 顶栏「词库字典」 | 右侧抽屉：搜索 / 大类 / 档位 / 共 3018 个标签 / 复制·+手写·锁定 ✅ |
| NoobAI · 生图设置 | 生成台齿轮 | 5 组卡片（模型与尺寸 / 采样 / 高清修复 / 输出 / LoRA + 触发词）✅ |
| NoobAI · LoRA 选择器 | 设置内「添加 LoRA」 | 967 个 LoRA 列表 + 搜索 + 基础模型 / 文件夹筛选 + 多选 ✅ |
| 简易 LoRA 管理器 | Anima 生图 →「添加 LoRA」→ 悬停卡片 →「添加到 Anima 生图」 | 完整浏览器（模型类型切换 / 工具栏 / 文件夹树 / 筛选行 / 摘要行 / 卡片网格 / 加载更多）；点击后 toast「LoRA 已插入」、弹窗关闭、Anima 页签出现 LoRA 卡片；点 X 移除恢复空态 ✅ |
| Anima 词库 · 画廊 | 进入页签 | 40,600 条画师，圆角封面卡片，同行等高 ✅ |
| Anima 词库 · 拼接台 | 切换视图 | 质量提示词 / 画师 / 角色 / 服装 / 拼接预览 / 当前 Anima 提示词 ✅ |
| Anima 词库 · 抽卡 | 点「抽一次」 | seed 1935816257：画师 @murasaki nyaa、角色 amanda o'neill、服装 / 背景 / 姿势 + 合并提示词 ✅ |
| Anima 词库 · Danbooru | 输入 `1girl` → 抽一张 | `#5449155 rating g 1191×1684`，图片加载，角色 komiya kaho / 作品 idolmaster ✅ |
| 顶栏 · 提示词编辑器 | 点「提示词」 | 词库 24,224 条，左栏分类 / 中栏搜索与词条卡 / 右栏正反向编辑区 ✅ |
| 顶栏 · 提示词仓库 | 点「仓库」 | 右侧 320px 侧栏：搜索 / 收藏当前正向·反向 / 手动填入 / 收藏·模板·最近·词库 ✅ |
| 顶栏 · 独立翻译工具 | 点翻译图标 | 中文输入 / 切换英翻中 / 开始翻译 / 翻译结果 / 一键复制 ✅ |
| 顶栏 · 任务队列 | 点「队列」 | 运行中 0 · 等待 0，队列为空，清空等待队列禁用 ✅ |
| 顶栏 · 设置 | 点齿轮 | 设置弹窗：基本设置（API Base URL / 示例图目录 / LoRA 语法格式 / 限制级模糊）/ 翻译设置 ✅ |
| 主题面板 | 侧栏「主题」 | 主题库 6 个（浅色 / 深色 / 赛博霓虹 / 深空蓝 / 森野绿 / 纸感素描），配色 / 壁纸 / 基础，完成关闭 ✅ |
| 侧栏折叠 / 展开 | 点「收起」/「>」 | 折叠为图标栏、工作区变宽；展开恢复 ✅ |
| 通知自动关闭 | 触发 toast 后等待 5s | toast 已消失 ✅ |
| 其余页签 | 多人 / 高修 / 三视图 / 数据集 / 工作台 / WD1.4 / 文字特效 / XYZ / LoRA 管理逐一切换 | 渲染正常，日志无异常 ✅ |

## 4. 静默真实提交测试（不拉起 GUI，S3.9）

`crates/xyz-app/src/real_submit.rs`（`#[cfg(test)] mod real_submit`，S3.9 时 9 个 `#[ignore]` 测试；S3.10 移除 `real_submit_sheet` 并新增 9 个，共 17 个，见 §8）。测试在进程内起本地服务（`127.0.0.1` 随机端口、`in_memory` 不写 ui-state），用 `AppState` 的真实 `start_*` / `wardrobe_*` / `dataset_*` / `xyz_*` 路径提交真实 ComfyUI 0.50.0，并泵事件（`handle_event` + `tick_dataset` / `tick_lora` / `tick_wardrobe`）直到完成；不创建窗口、不抢焦点。

运行命令：`cargo test -p xyz-app --offline real_submit -- --ignored --nocapture --test-threads=1`

| 测试 | 真实提交结果 | 耗时 |
|---|---|---|
| `real_submit_wardrobe_one_click` 造型台一键生图 | 抽词 25 标签 → `造型台\2026-12-28\ComfyUI_00006_.png` 1024×1536 | 15.3s |
| `real_submit_wardrobe_continuous` 造型台连抽 2 张 | `ComfyUI_00004_.png` / `ComfyUI_00005_.png` 1024×1536，`loop_done=2` | 29.5s |
| `real_submit_dataset_preview` 数据集试跑 3 张 | `Datasets/dataset/001_00002_.png` / `002_00002_.png` / `003_00002_.png` 1024×1024，`success=3 failed=0` | 38.5s |
| `real_submit_xyz_sequential` XYZ 顺序执行 | 默认轴 seed 1,2 → 2 组合顺序提交：`默认生图\2026-12-28\ComfyUI_00004_.png` / `00005_.png` 832×1216，`Seed=1` / `Seed=2` 均 Success | 32.5s |
| `real_submit_multi` 多人 | `多人\2026-12-28\ComfyUI_00002_.png` 1024×1536（2 个启用角色 + 全局提示词） | 39.2s |
| `real_submit_highres` 高修 | `高清修复\2026-12-28\ComfyUI_00002_.png` 1248×1824（832×1216 × 1.5 放大 + 二次采样） | 62.8s |
| `real_submit_sheet` 三视图 | `三视图\2026-12-28\ComfyUI_00002_.png` 1344×1024（Anima 模式 + 三视图 LoRA） | 19.2s |
| `real_submit_wd14` WD1.4 打标 | 上传测试图 `xyz-wd14-test.png` → 返回 47 个标签（`1girl, solo, long hair, …`），toast「WD1.4 识别完成」 | 5.2s |
| `real_submit_lora_pull_all` LoRA 一键拉取示例图 | 967/967 全部处理完成（`status=completed`，`pending_count=0`），toast「示例图拉取完成」 | 18.5s |

- 全套串行一次跑完：**9 passed / 0 failed，235.5s**（`.scratch/real-submit-run.log`）。
- 测试用真实 `data/ui-state.json` 参数；空提示词时注入 `1girl, solo`；用户保存的多人 / 高修 checkpoint `JANKUTrainedChenkinNoobai_v777.safetensors` 已不在 ComfyUI 列表，测试回退到 `TINIllustrious_4steps_v1.1(CLIP_VAE).safetensors`（日志有 `[checkpoint]` 提示）。
- 测试顺带修复的两处默认参数缺口（见 PORT_DIFF P2-146 / P2-147）：造型台生图默认参数继承 Anima（此前模型栈为空、阶段全开且 hires 模型名为空 → 400）；三视图默认参数继承 Anima / 默认生图 / 高清修复（此前模型栈与 checkpoint 为空 → 400）。

## 5. 用户反馈「图片输出的位置有 bug」排查与修复（S3.9）

- 用户截图（`file_01MAY4V9753J4HNTZ8TZ1J0Z7P`）中的白边经像素测量在 PNG 文件本身（`output/Anima/2026-12-28/ComfyUI_00002_.png` 内容 x 85..938、y 65..1514，其余为白色），来自模型生成结果，非 app 渲染或输出路径问题；`build_anima_prompt` 无 padding 节点，`filenamePrefix` 与 TS 一致。
- 但截图同时暴露真实布局 bug：结果标题 `ui.label` 在 `ui.horizontal` 中不截断，长标题把 ScrollArea 内容 `max_rect` 从 298 撑到 432，随后 `ui.available_width()` 变大，图片按 349 逻辑宽绘制、溢出面板右侧 18px 并被窗口裁切（标题也被裁切）。
- 修复：标题 `widgets::ellipsize` 截断；图片宽度 `ui.available_width().min(body.width())`；高度按 TS `.gallery-item img { max-height: 440px; object-fit: contain }` 钳制并居中；改 `rounded_image` 6px 圆角；预览图宽度同样钳制。
- 验证：`XYZ_SHOTS_RESULT=ComfyUI_00002_.png` + `XYZ_SHOTS_RESULT_SUBFOLDER=Anima\2026-12-28` 截图（`.scratch/ui-audit/hook/result-fix/out/shell-dark.png`）——标题显示「Anima 生图 · 1024×1536 · 8 步 · seed 6022842…」，图片 293×440 居中完整落在面板内（左右各 16px 内边距）。

## 6. 内存（release exe，本机实测）

| 场景 | WS | Private |
|---|---|---|
| 空数据目录启动（单文件 exe） | 15.0 MB | 81.2 MB |
| 真实 `data/` 启动（含 9.3 MB 壁纸） | 24.2 MB | 151.8 MB |
| 访问全部 16 页签并加载缓存后 | 292–311 MB | 292–311 MB |

- 真实数据启动比空数据多约 70 MB：壁纸解码 + 模糊纹理（9.3 MB 原图 → 4K 纹理 + 模糊副本）。
- 访问全部页签后常驻缓存：纹理 49 MB（全局 128 MB 预算内）、提示词词库 24k 条、Anima 词库 50k 条、NoobAI 数据、输出图 / 生成图纹理。
- 对比 Go + WebView2 基线（进程树 400–600 MB）仍显著更低。

## 7. 未覆盖 / 已知限制

- 百度 / 阿里云翻译真实密钥未验证（源项目无密钥）；MyMemory 当日配额耗尽——翻译工具仅验证 UI 与错误路径。
- 微软拼音候选窗组合输入未自动化验证（仅验证 Unicode 文本注入）。
- 造型台一键生图 / 连抽、数据集试跑、XYZ 顺序执行、多人 / 高修真实提交、WD1.4、LoRA 一键拉取已由 §4 静默真实提交测试覆盖；S3.10 新增 9 个测试后共 17/17 通过（见 §8）。三视图页签已按用户要求移除（`real_submit_sheet` 已删除）。
- 灯箱「图片管理」会打开系统浏览器（测试中触发一次，行为正常）。
- 本轮真实 ComfyUI 输出（可自行删除）：
  - `output/默认生图/2026-12-28/ComfyUI_00001_.png`（S3.8 实机）、`ComfyUI_00002_.png`..`00005_.png`（XYZ 测试）
  - `output/NoobAI/2026-12-28/ComfyUI_00001_.png`
  - `output/Anima/2026-12-28/ComfyUI_00001_.png`（Anima 400 修复验证）、`ComfyUI_00002_.png`（用户生成）
  - `output/造型台/2026-12-28/ComfyUI_00001_.png`..`00006_.png`（造型台一键 / 连抽测试）
  - `output/Datasets/dataset/001_00001_.png`..`003_00002_.png` + 同名 `.txt`（数据集试跑测试）
  - `output/多人/2026-12-28/ComfyUI_00001_.png`..`00002_.png`、`output/高清修复/2026-12-28/ComfyUI_00001_.png`..`00002_.png`、`output/三视图/2026-12-28/ComfyUI_00001_.png`..`00002_.png`
  - ComfyUI `input/xyz-wd14-test.png`（WD1.4 测试上传图，可删除）

## 8. 用户 12 项反馈修复 + 静默测试扩展（S3.10）

### 8.1 修复清单（对应用户 12 项）

| # | 用户反馈 | 根因 / 修复 | 验证 |
|---|---|---|---|
| ① | UI 还是有很大问题（截图：造型台权重、文字特效、通知、图生图等） | 逐项见 ②③⑤⑥⑦⑩⑪；另核对 NoobAI 页签条与顶栏截图与 TS 一致（#4/#10 中顶栏被 toast 压住的问题随通知 UI 修复） | 截图对照 + 单测 |
| ② | 将三视图功能去除 | 删除 `TabId::Sheet`、`screens/sheet.rs`、`state.sheet_tab` 等状态/事件/持久化、`prompt.rs` Sheet 标签块目标、`lora.rs` `"sheet"` 目标、`real_submit_sheet`；15 页签；`xyz-core::sheet` 保留（数据集复用） | 单测断言 `!ALL_TABS.contains("sheet")`；fmt/clippy/test |
| ③ | Anima 造型台权重 UI 不好看 | `slider_compact(84)`（无内嵌数值框）+ `weight_value`（26px 右对齐）+ 自绘 `lock_button`（24×24，accent 锁定态），移除重复 `1.0`；字段概率 46px 右对齐 | 截图 `.scratch/ui-audit/hook/wardrobe/out/shell-dark.png` |
| ④ | 测试文字水印功能 | `normalized_draw_text()` 空字体回退 `options.fonts[0]`（`DrawTextAdvanced.font` 枚举，空串 400）；文字特效页启用且字体为空自动选第一项 | `real_submit_draw_text` 通过（`ComfyUI_00009_.png` 832×1216） |
| ⑤ | 手绘水印无法覆盖上一次、关不掉 | `hw_changed` 落盘修复；上传后清 `/comfy/api/view` 纹理缓存；手写板打开时读取已上传手写层为底层（`HandwritingBase` + `render_handwriting_layers(..., base)`），`clear()`/`has_content()` 计入底层 | 单测 2 条 + `real_submit_handwriting`（A/B 覆盖校验 + 底层合成差异 + `ImageCompositeMasked` 断言 + 真实提交 `ComfyUI_00010_.png`） |
| ⑥ | 图生图功能无法关闭 | `toggle_button`（单按钮 toggle，点击取反）+ 共用 `img2img_panel`（默认/多人/高修）；`ReferenceUploaded` 带 `target` 修复参考图写错页签 | `real_submit_img2img`（开启含 `i2i_load`/`i2i_encode`、关闭后无 `i2i_load` 且含 `"5"`；真实提交 `ComfyUI_00011_.png`） |
| ⑦ | 测 WD1.4 页面全部功能（含 CL 单图「另外一个」、批量） | 新增 CL 单图 / CL 批量 / WD 批量真实提交测试（`input/xyz-tag-batch/` 2 张 → `output/xyz-tag-batch-cl/`、`output/xyz-tag-batch-wd/`，校验 `.txt` 含 `cs` 与 `.png` 可读） | `real_submit_cl_single`（47 标签）、`real_submit_batch_cl`、`real_submit_batch_wd`、`real_submit_wd14` 均通过 |
| ⑧ | 图生图功能也要测试 | 同 ⑥ | `real_submit_img2img` 通过 |
| ⑨ | 笔记功能好像不是很全 | 记事本工具栏补齐：复制到 ComfyUI、快捷片段（4 条）、时间戳、清理格式、清空确认、导出/导入 `.txt`、字号 -/+、保存（已存）、全屏；右上角「N 字符 \| M 单词」；附件多选 | 单测 2 条 + `real_submit_notes_crud`（open → add → save → 校验 → 重载 → delete → 校验恢复，远端 2 条） |
| ⑩ | 本地背景（主题→壁纸→本地上传）无法使用 | 根因内置/预置主题 `editable=false` 点击被忽略；`theme_panel_ensure_editable` 自动复制可编辑主题并应用；壁纸 tab 所有改动先调用 + 提示行 | 单测 `theme_panel_ensure_editable_duplicates_builtin_theme` + `real_submit_wallpaper_local`（上传 → 断言复制 → 应用 → 移除） |
| ⑪ | 通知 UI 要修改 | `ToastStack::render` 改显式 `left_to_right`（根因 `top_down(Align::Max)` 下 `ui.horizontal` 右到左），图标左 / 关闭右 / 标题 16 / 消息 13 / 类型描边 / 圆角 12；通知记录条目改 toast 卡片 | 截图 `.scratch/ui-audit/hook/toast/out/shell-dark.png`（`XYZ_SHOTS_TOAST=1`） |
| ⑫ | 其他未找到的 UI 问题 | 文字特效预览画布按 TS `DrawTextCanvas` 重写；提示词编辑器分页下拉 90→116；记事本/主题/提示词编辑器截图复核 | 截图 `text-on` / `notes` / `prompt-editor` / `theme` |

### 8.2 静默真实提交测试（17/17 通过，265.58s）

命令：`cargo test -p xyz-app --offline real_submit -- --ignored --nocapture --test-threads=1`（日志 `.scratch/real-submit-run2.log`）。本地服务数据根改为 `.scratch/real-submit-root`（复制真实 `data/notes.json`），测试不再写真实 `data/`。

| 测试 | 结果 |
|---|---|
| `real_submit_wardrobe_one_click` | 造型台一键生图 → `造型台\2026-12-28\ComfyUI_00010_.png` 1024×1536 |
| `real_submit_wardrobe_continuous` | 连抽 2 张 → `ComfyUI_00008_.png` / `00009_.png` 1024×1536 |
| `real_submit_dataset_preview` | 数据集试跑 3 张 → `Datasets/dataset/001_00003_.png`..`003_00003_.png` 1024×1024 |
| `real_submit_xyz_sequential` | XYZ 顺序执行 → `默认生图\2026-12-28\ComfyUI_00012_.png` / `00013_.png` 832×1216 |
| `real_submit_multi` | 多人 → `多人\2026-12-28\ComfyUI_00003_.png` 1024×1536 |
| `real_submit_highres` | 高修 → `高清修复\2026-12-28\ComfyUI_00003_.png` 1248×1824 |
| `real_submit_wd14` | WD1.4 单图打标 → 47 标签 |
| `real_submit_lora_pull_all` | LoRA 一键拉取示例图 → 967/967（`pending_count=0`） |
| `real_submit_draw_text` | 文字水印（空字体归一化）→ `默认生图\2026-12-28\ComfyUI_00009_.png` 832×1216 |
| `real_submit_handwriting` | 手写水印（A/B 覆盖 + 底层合成 + `ImageCompositeMasked`）→ `ComfyUI_00010_.png` 832×1216 |
| `real_submit_img2img` | 图生图（开启/关闭节点断言）→ `ComfyUI_00011_.png` 832×1216 |
| `real_submit_cl_single` | CL 单图打标 → 47 标签（`xyz-cl-test.png`） |
| `real_submit_batch_cl` | CL 批量 2 张 → `output/xyz-tag-batch-cl/batch_0|1.txt|.png`（文本含 `cs`，171×256） |
| `real_submit_batch_wd` | WD 批量 2 张 → `output/xyz-tag-batch-wd/batch_0|1.txt|.png`（文本含 `cs`，171×256） |
| `real_submit_mobile_sync` | POST `/api/mobile/tasks` → 轮询 done → 应用标签 → 删除 → `mobileUrl` 含 `/#/mobile-tag` |
| `real_submit_notes_crud` | 记事本 open → add → save → 校验 → 重载 → delete → 校验恢复（远端 2 条） |
| `real_submit_wallpaper_local` | 上传壁纸 → 断言复制可编辑主题 → 应用 → 移除 |

### 8.3 本轮真实 ComfyUI 新产生的输出（可自行删除）

- `output/默认生图/2026-12-28/ComfyUI_00009_.png`（文字水印）、`ComfyUI_00010_.png`（手写水印）、`ComfyUI_00011_.png`（图生图）、`ComfyUI_00012_.png` / `00013_.png`（XYZ）
- `output/造型台/2026-12-28/ComfyUI_00008_.png`..`00010_.png`、`output/多人/2026-12-28/ComfyUI_00003_.png`、`output/高清修复/2026-12-28/ComfyUI_00003_.png`
- `output/Datasets/dataset/001_00003_.png`..`003_00003_.png` + 同名 `.txt`
- `output/xyz-tag-batch-cl/batch_0.txt|.png`、`batch_1.txt|.png`；`output/xyz-tag-batch-wd/batch_0.txt|.png`、`batch_1.txt|.png`
- ComfyUI `input/xyz-tag-batch/batch_0.png`、`batch_1.png`；`input/xyz-i2i-test.png`、`input/xyz-cl-test.png`、`input/xyz-mobile-test.png`；`input/xyz_handwriting.png` 与 `xyz_handwriting_mask.png`（被手写测试覆盖为红色笔迹）

---

## 9. S3.11 验证（用户 9 张截图反馈修复 + 自动水印）

### 9.1 自动化检查

| 检查 | 命令 | 结果 |
|---|---|---|
| 格式 | `cargo fmt --all -- --check` | 通过 |
| Lint | `cargo clippy --workspace --all-targets --offline -- -D warnings` | 通过（0 警告） |
| 单测 | `cargo test --workspace --offline` | 全绿（xyz-app 169 passed / 18 ignored；xyz-core 241 passed；其余 crate 全过） |
| E2E | `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/run-e2e-rust.ps1` | 54/54 passed（31.9s） |
| 静默真实提交 | `cargo test -p xyz-app --offline --bin comfyui-xyz real_submit -- --ignored --nocapture --test-threads=1` | 18/18 passed（294.17s，含新增 `real_submit_auto_watermark`；首跑时 `real_submit_lora_pull_all` 因真实 `ui-state.json` 的 `comfyui_active_tab=loras` 触发 `LoraExampleInfo` 用 idle 覆盖运行中状态，修复 `Harness::new` 重置 `active_tab = TabId::Default` 后全套复跑通过，968/968） |

### 9.2 截图对照（debug exe，`--shots`，数据副本 `.scratch/ui-audit/real/data`）

| 场景 | 钩子 | 截图 | 结论 |
|---|---|---|---|
| NoobAI 页 | `shot-hook.sh fix-noobai noobai` | `.scratch/ui-audit/hook/fix-noobai/out/shell-dark.png` | 左栏 14px 内边距、卡片不贴右栏、折叠箭头为图标 |
| 造型台 | `shot-hook.sh fix-wardrobe wardrobe` | `.scratch/ui-audit/hook/fix-wardrobe/out/shell-dark.png` | 「① 数量与质量」标题完整、滑块实心橙点 |
| 记事本 | `shot-hook.sh fix-notes notes` | `.scratch/ui-audit/hook/fix-notes/out/shell-dark.png` | 工具栏右侧组（T 16 T / 保存 / 全屏）整体右对齐，左组换行 |
| Anima 长标签 | `shot-hook.sh fix-anima anima` / `fix-anima2` | `.scratch/ui-audit/hook/fix-anima*/out/shell-dark.png` | 长标签块在列内换行、放大设置 3 列正常、LoRA 卡片数值框完整 |
| 文字水印弹窗 | `shot-modal.sh watermark default 1280x800` | `.scratch/ui-audit/modal/watermark/out/shell-dark.png` | 左预览（源图 + 叠加「千 玖」白 80% 右下）、右参数栏（文字/字号/颜色/不透明度/九宫格/平铺/边距/旋转/自动开关/说明/下载+关闭）正常 |
| 图片灯箱 | `shot-modal.sh lightbox default 1280x800` | `.scratch/ui-audit/modal/lightbox/out/shell-dark.png` | 黑 200 遮罩 + 96vw×92vh 面板 + 20px 棋盘格 + 图片 fit + 右上浮动工具栏（ZoomIn/ZoomOut/RefreshCw \| Stamp/Copy/Download \| X）正常 |
| 顶栏图标居中 | `shot-hook.sh verify-topbar default 1280x800` | `.scratch/ui-audit/hook/verify-topbar/out/shell-dark.png` | 通知（ListFilter）、设置（Settings）、翻译、外部工具图标在各自按钮内居中（修复前偏右 3 逻辑 px） |

### 9.3 自动水印真实提交（`real_submit_auto_watermark`）

- 开启 `watermark_auto` + 参数「测试水印」72px `#FF0000` 100% 右下 margin 24 → 0.6s 防抖后后台 `bake_layers` 上传 `xyz_watermark.png` / `xyz_watermark_mask.png`（两张内容不同）→ 写 default/multi/highres `draw_text.watermark`（enabled、imageName、maskName、text 断言）→ 工作流含 `wm_load` / `wm_mix` → 真实提交 → `默认生图\2026-12-28\ComfyUI_00014_.png` 832×1216（图内右下角可见红色「测试水印」）→ 关闭 auto 后配置写回 disabled 且工作流不再含 `wm_load`。
- 本轮真实 ComfyUI 新产生的文件（可自行删除）：
  - 2026-12-28：`output/默认生图/2026-12-28/ComfyUI_00014_.png`、`ComfyUI_00015_.png`（自动水印）、`00016_.png`（文字水印）、`00017_.png`（手写水印）、`00018_.png`（图生图）、`00019_.png` / `00020_.png`（XYZ）；`output/造型台/2026-12-28/ComfyUI_00011_.png`..`00013_.png`、`output/多人/2026-12-28/ComfyUI_00004_.png`、`output/高清修复/2026-12-28/ComfyUI_00004_.png`、`output/Datasets/dataset/001_00004_.png`..`003_00004_.png`。
  - 2026-12-29（全套复跑）：`output/默认生图/2026-12-29/ComfyUI_00001_.png`（自动水印）、`00002_.png`（文字水印）、`00003_.png`（手写水印）、`00004_.png`（图生图）、`00005_.png` / `00006_.png`（XYZ）；`output/造型台/2026-12-29/ComfyUI_00001_.png`..`00003_.png`、`output/多人/2026-12-29/ComfyUI_00001_.png`、`output/高清修复/2026-12-29/ComfyUI_00001_.png`、`output/Datasets/dataset/001_00005_.png`..`003_00005_.png`、`output/xyz-tag-batch-cl|wd/`。
  - ComfyUI `input/xyz_watermark.png`、`input/xyz_watermark_mask.png`、`input/xyz-tag-batch/`、`input/xyz-i2i-test.png`、`input/xyz-cl-test.png`、`input/xyz-mobile-test.png`、`input/xyz-wd14-test.png`、`input/xyz_handwriting*.png`。

### 9.4 S3.12 提示词折叠 / 展开（用户反馈「原项目的这个折叠功能也要在本项目上有啊」）

- 单测：`cargo test -p xyz-app --offline` 全绿（xyz-app 172 passed / 18 ignored；新增 `prompt_field_keys_match_ts_collapse_keys`、`collapsed_preview_collapses_whitespace_and_truncates`、`apply_ui_state_reads_prompt_collapsed_and_translation_writeback`）。
- 截图对照（debug exe，`shot-hook.sh` + `XYZ_SHOTS_SCROLL`）：
  - `fold-default-scroll`（默认生图）：正向 [折叠][翻译为英文] + 文本框；反向 [展开][翻译为英文] + 虚线预览「（空）」。
  - `fold-anima-scroll`（Anima）：正向 [折叠] + 文本框；反向 [展开] + 虚线预览显示真实反向词（来自用户 data 副本）。
  - `fold-highres`（高修）：真实 `ui-state.json` 已有 `comfyui_prompt_collapsed:highres:反向提示词=true` → 反向默认折叠，与 TS / Go 共享折叠状态。
  - `fold-multi` / `fold-multi-char`（多人）：反向提示词折叠、全局 prompt 与角色 prompt 的折叠 / 翻译按钮正常。
- 侧边栏贴边修复（用户反馈「侧边栏贴边了」）：`shot-hook.sh sidebar-fix default 1280x800` → 高亮 x=18..311（侧栏 0..329，左右各 18px = 12 逻辑 px）；`sidebar-collapsed`（`comfyui_xyz_sidebar_collapsed=true`）→ 64px 图标栏图标居中。
- 侧边栏收起 / 展开动画（用户反馈「侧边栏收起、展开要有动画」）：实机点击「收起」逐帧量测侧栏宽度 221.3 → 212.0 → 88.0 → 65.3（逻辑 px，0.3s 内）；点击折叠态「展开」逐帧 65.3 → 140.7 → 190.0 → 210.7 → 219.3 → 221.3；单测 `cubic_bezier_ease_matches_ts_curve`（t=0.1/0.5/0.9 → 0.0259/0.7756/0.9944）、`sidebar_anim_animates_over_300ms_and_snaps_first_frame`（首帧落位、0.3s 过渡、中途反向不跳变）。
