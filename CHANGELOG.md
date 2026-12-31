# Changelog

本文件记录 `comfyui-xyz-demo-rs`（Rust 原生重构版）的变更。功能基线对齐源项目 `comfyui-xyz-demo` v0.9.1（commit `e12d358`）。

## [v1.0.1-rs] - 2026-12-30

### 新增：Moss 生图页签（S3.13）

- **新页签「Moss 生图」**（第 16 个页签，id `moss`、图标 Zap、生成组 Anima 之后；数字快捷键 1–8 不变），复刻 `moss-image.json` 工作流：UNETLoader（`moss\MOSSquid_v06_int8_convrot.safetensors`）/ CLIPLoader（`qwen3.5_9b_w4a8_gptq.safetensors`，类型 `moss_image`）/ VAELoader（`flux2-vae_small.safetensors`）/ Lora Loader (LoraManager) / CLIPTextEncode 正反 / TIPO / 可选 ShowText|pysssss 预览 / SkipLayerGuidanceDiTSimple（默认 `single_layers "22"`）/ EmptyLatentImage / KSampler（6 步、CFG 1、euler_ancestral / simple）/ VAEDecode / SaveImage（前缀 `moss-image`）；默认 1024×1360、负向 `worst quality, bad anatomy, watermark, jpeg artifact`。
- 页签内容：预设条（`moss` 目标，支持保存 / 改名 / 删除 / 导出 / 导入）、缺节点警告卡、模型栈卡、基础表单与宽高预设、反向提示词、LoRA 卡片、正向分块、TIPO 面板、SkipLayer 卡、固定底栏「开始生成 / 添加 LoRA」；参数存 `comfyui_moss_params`（`MossGenerationParams`，读盘 `normalize()` 补齐 / 夹取）；LoRA 管理新增 `moss` 插入 / 触发词目标；Ctrl+Enter 生成、Ctrl+S 保存预设。
- 默认不预置流萤 LoRA；v1 不做图生图 / 文字特效 / 手绘 / 水印；原图未连线备用节点忽略。

### 新增：正向提示词 5 分块

- 5 个可复用块：提示词 / 要求词 / 质量词 / LoRA 触发词 / 画师串；拼接顺序「画师串 → LoRA 触发词 → 提示词 → 要求词 → 质量词」，`, ` 分隔、空块跳过（`xyz-core::prompt_blocks`）。
- 默认生图 / 高清修复 / Anima 生图 / Moss 生图正向提示词区新增「分块输入」开关：开启后替换为 5 块编辑器（每块可折叠 / 翻译为英文，提示词块带标签块 + lint 徽标）+ 合成预览（字符数 / 拼接顺序 / 复制）；外部功能改动正向提示词时显示提示条 + [同步到分块] / [用分块覆盖]。
- `positivePrompt` 仍是唯一出图依据；转盘 / Anima 词库 / 工作台 / 造型台 / 翻译回填 / LoRA 触发词 / 送到高修 均写入对应分块并重拼；多人工作流不接分块；`dataset` / `sheet` / `wardrobe` 保存时清空 `promptBlocks` / `tipo`。

### 新增：TIPO 提示词优化参数面板

- 默认生图 / 高清修复 / Anima 生图 / Moss 生图正向提示词区新增「TIPO 提示词优化」开关 + 摘要；每个工作流各自保存 `tipo` 参数（默认与 `moss-image.json` 一致：模型 `KBlueLeaf/TIPO-v2.1-1B-A200M | TIPO-v2.1-1B-A200M-f16.gguf`、温度 0.5、Top-P 0.95、Min-P 0.05、Top-K 80、标签 / 自然语言长度 `short`、seed 1044、设备 `cpu`、输出口 `prompt`、尺寸跟随出图）。
- 面板字段全部带中文标签 + 字段下中文说明 + tooltip：TIPO 模型、输出口（6 个输出口中文标签）、设备（cpu 不占显存 / cuda 更快占显存）、标签长度 / 自然语言长度（很短 / 短 / 长 / 很长）、温度 / Top-P / Min-P / Top-K、跟随出图尺寸或自定义宽高、种子 + 随机 seed、自然语言提示、禁用标签、输出格式 + 恢复默认格式、恢复默认参数、复制设置到其他工作流。
- 工作流：TIPO 启用时插入 `TIPO` 节点，正向 `CLIPTextEncode.text` 接 TIPO 输出口（Anima 开 wildcard 节点时 `TIPO.tags` 接 wildcard 输出）；Moss 另接 SkipLayerGuidanceDiTSimple；本机有 ShowText|pysssss 时挂预览节点，输出文本进入结果面板。缺 TIPO / SkipLayer / ShowText 节点时按开关提示。

### 修复：断开连接遮罩 UI（S3.14，用户反馈）

- 根因：连接断开遮罩只在半透明黑底上直接绘制文字和图标，没有卡片背景，文字透出下方表单、对比度低，图标压住表单内容。
- 重构对齐原项目 `.connection-overlay` / `.overlay-content`：全屏遮罩 `rgba(7, 10, 16, 0.85)` 并拦截底层交互；居中 500px 深色卡片（`#101722`、描边、圆角 16、40px 内边距、大阴影）；48px 强调色图标、24px 白色标题、14px 副标题、左对齐 3 条说明（API 地址强调色加粗）、42px 高居中按钮行（重新连接 / 外部工具 / 修改 API 地址）、错误详情深色圆角框 + 红色等宽文案；卡片位于模态弹窗之下，离线时「外部工具」弹窗仍可正常显示。
- 新增截图钩子 `XYZ_SHOTS_OFFLINE=1`；截图对照 1600×1000 与 1100×700 深/浅色 6 张（`.scratch/moss-shots/offline`）；fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。

### 修复：LoRA 权重数值框溢出 + 隐藏滚动条 + 交付流程（S3.15）

- **LoRA 权重数值框**：根因是 egui `DragValue` 默认按钮尺寸（`interact_size 32×32` + `button_padding 12×6`）与自带 `weak_bg_fill` 背景，撑出 48×22 数值框并盖住卡片边框；现收紧子 Ui 尺寸为 44×20、去掉自带背景，数值框完整落在卡片内。
- **隐藏滚动条**：全局设置 `ScrollStyle` 宽度与透明度为 0，滚动条不再显示也不占宽度；滚轮 / 触屏拖拽滚动保留。
- **交付流程文档化**：`AGENTS.md` 新增「交付与提交流程」——每次完成重构后生成 release exe 到项目根目录并 commit + push 到 GitHub；`docs/RUST_REWRITE_CONTEXT.md` §0.6/§8 与 `docs/PORTING_ROADMAP.md` 同步。
- 验证：截图对照（LoRA 卡片、Moss 滚动页、主题弹窗）；fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。

### 修复：TIPO 与提示词分块联动 + nl_prompt 上移（S3.16，用户反馈）

- **开启 TIPO 自动启用 5 分块**：新增 `BaseGenerationParams::ensure_prompt_blocks`；默认生图 / 高清修复 / Anima 打开「TIPO 提示词优化」时自动开启「分块输入」（用当前正向提示词初始化「提示词」块；若关闭期间正向提示词被外部改过则同步合并，不覆盖修改），TIPO 的 `tags` 按 5 块拼接（画师串 → LoRA 触发词 → 提示词 → 要求词 → 质量词），与 `moss-image.json` 一致；`apply_ui_state` 加载旧数据时自动迁移，Moss `normalize` 同步保证。
- **自然语言提示（nl_prompt）上移**：从面板底部移到「TIPO 模型」下方，展开 TIPO 面板即可看到，标签/说明明确「与正向提示词（tags）分开写的自然语言描述，可留空」。
- 单测：`ensure_prompt_blocks_seeds_from_prompt_and_keeps_external_edits`、`apply_ui_state_enables_prompt_blocks_when_tipo_enabled`；截图 `.scratch/moss-shots/default-tipo-auto`。
- 验证：fmt / clippy / test 全绿（xyz-app 182 passed / 20 ignored）；release exe 重建 105.7 MB；E2E 54/54 全绿。

### 修复：本地壁纸上传失败（S3.17，用户反馈）

- **根因**：axum 0.8 `Multipart` 提取器默认套用 2MB `DefaultBodyLimit`，而 `/xyz/theme/wallpaper` 业务上限是 20MB；超过 2MB 的壁纸在读取时被截断返回 400「multipart 解析失败」并提前断连，客户端 reqwest 因此报 `request or response body error for url (http://127.0.0.1:9123/xyz/theme/wallpaper)`。
- **修复**：仅对壁纸三条路由关闭 axum 默认 body 限制（`DefaultBodyLimit::disable()`），由 `ThemeStore::read_field_limited` 按字段继续限制 20MB（超限仍回 413）；文件选择器移除服务端白名单不支持的 `bmp`。
- **回归测试**：`theme_upload_accepts_images_larger_than_default_body_limit`、`theme_upload_over_real_http_accepts_large_wallpaper`（真实 TCP + reqwest multipart 3MB）；`real_submit_wallpaper_local` 改为 1.2k×1.2k 噪点 PNG（5.76MB），上传 / 应用 / 移除通过。
- 验证：fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。

### 修复：壁纸设置 UI 重叠 + 主面板毛玻璃不生效（S3.18，用户反馈）

- **标签与滑块重叠**：壁纸 tab 的「压暗 % / 面板不透明度 %」标签预留宽度由 84 调到 116，数值文字不再被滑块轨道 / 圆点盖住；主题弹窗内容高度上限 470→580，壁纸页全部控件（包括底部「主面板毛玻璃」勾选框）完整显示，不再被滚动裁切。
- **毛玻璃不生效**：根因是 `load_wallpaper` 只按壁纸 URL 去重，`wallpaper.blur` 改变后不会重建纹理；现新增 `wallpaper_blur` 状态参与去重与加载事件校验，勾选 / 取消「主面板毛玻璃」会按新 blur 重新生成壁纸纹理（同源切换时保留旧纹理直到新纹理就绪，不闪屏）。
- 新增单测 `toggling_blur_reloads_wallpaper_texture`；截图钩子 `XYZ_SHOTS_THEME_TAB=wallpaper`；截图 `.scratch/moss-shots/theme-wp-blur-on|off` 对照确认毛玻璃生效。
- 验证：fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。

### 修复：LoRA 详情示例图闪烁（S3.19，用户反馈）

- **根因**：LoRA 详情右侧列表一次布局全部 16 张示例图，每帧对所有示例调用 `ensure_image`；其中包含 4577×5460 超大图（解码约 100MB），总量约 300MB，远超 128MB 纹理 LRU 预算，导致纹理「加载 → 淘汰 → 重载」循环，图片一闪一闪（用户截图状态栏纹理 120.4MB）。
- **修复**：示例图仅在进入滚动视口（`clip_rect` 外扩 240px）时才加载；新增 `xyz_media::cap_texture_size`（最长边超过 2560 按面积均值等比缩小），所有经 `AppEvent::Image` 进入纹理缓存的图片统一限尺寸。
- 单测 `cap_texture_size_scales_longest_edge_and_keeps_small_images`；截图 `.scratch/moss-shots/lora-detail-fix` 纹理占用降到 48.6MB。
- 验证：fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。

### 优化：响应速度（S3.20，用户反馈「响应有点慢」）

- **大图加载不再卡 UI**：纹理限尺寸 `cap_texture_size` 从 UI 事件线程移到后台解码线程；纹理最长边上限 2560→2048。
- **Civitai 示例图改请求 CDN 的 `width=2048` 变体**：实测 4577×5460 原图 30 MB → 1.75 MB，1536×2048 4.57 MB → 1.54 MB，下载与解码快一个数量级（`xyz_core::lora_manager::example_display_url`，单测覆盖）。
- **LoRA 详情**：示例图预加载边距 240→600（滚动前预取下一张），占位显示「加载中… / 加载失败」；`LoraDetailState` 的 metadata / local_files / examples 改 `Arc` 并在加载事件时缓存示例列表，去掉每帧 JSON 克隆与 `build_lora_examples`。
- 新增 `XYZ_FRAME_LOG=1` 帧耗时日志钩子（每 30 帧输出 avg/max）；debug 详情阶段帧耗时 189.7→89.1 ms，release 帧耗时 3–5 ms。
- 验证：fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。

### 优化：主题面板布局（S3.21，用户反馈「UI布局优化」）

- **弹窗加宽加高**：主题弹窗 880→1080 宽（对齐原版 1080px），左侧主题库 236→264，内容高度上限 580→700；1600×1000 下配色页全部字段（包括「高级」按钮）完整显示，不再被裁切。
- **配色页排版收紧**：行距 8→4、行高 36→32、分组间距收紧、标签宽 92→104、分组标题改为正文色加粗，双列对齐更清晰。
- **修复滚动位置串用**：切页签 / 重新打开面板时滚动位置沿用上一页导致顶部被裁掉一截（如截图中的首行截断）；`ScrollArea` id 按页签区分，并在打开面板 / 切换页签时回到顶部。
- 验证：截图对照 `.scratch/moss-shots/theme-palette-layout`（1600×1000、1366×768）；fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。

### 优化：主题面板响应式布局 + 配色列宽修复（S3.22，用户反馈截图）

- **右侧大片空白根因**：配色行实际控件宽度（标签 104 + 间距 14 + 色块 32 + 间距 14 + 输入框 + 间距 14 + 还原按钮 36）超出 `col_w` 约 12px；egui 把溢出同时写回父 Ui 的 `max_rect`，导致每组 `available_width()` +24px、输入框逐组变宽、ScrollArea 内容宽 895 > 视口 751，最终把 1080 宽弹窗背景撑到约 1225，右侧留白、标题栏与内容错位。新增 `palette_layout` 按精确宽度分配（列宽预留 1px 取整余量），配色行显式 8px 间距，色块 32 / 还原按钮 36 / 输入框精确填满列宽。
- **窄窗口自适应**：弹窗宽度改为 `(视口宽 - 32).clamp(280, 1080)`；内容宽 < 760 时主题库移到上方、编辑器在下单列配色（单列标签 104→88，十六进制值完整显示）；编辑器头部 / 配色说明 / 页脚 / 壁纸 URL、填充方式、滑块 / 基础页取色等固定宽度控件全部随可用宽度收缩或换行。
- **文字可读性**：主题库左栏 264→280（内宽 256）、行高 46→48、次要文字 10→11px；主题名 / 元信息 / 编辑器标题 / 配色标签 / 输入值被省略时悬停显示完整文本 tooltip。
- 单测 `palette_layout_fits_without_overflow`、`theme_modal_width_clamps_to_viewport`；截图 `.scratch/moss-shots/theme-palette-layout`（1600×1000）、`theme-min-1100`、`theme-narrow-800`、`theme-narrow-361`、`theme-palette-wp-wide|narrow`、`theme-palette-base-wide|narrow`。
- 验证：fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。

### 修复：白昼模式 + 壁纸文字看不清（S3.23，用户反馈）

- **根因**：壁纸模式把表面令牌按 `surfaceAlpha` 半透明化（用户主题 0.46、压暗 0.05），而浅色主题正文 / 次要文字仍是深色 `#44403c` / `#78716c`，白 46% 叠在深色壁纸上合成深灰底，深色文字对比度不足 2:1；`#78716c` 即使在默认 72% 白底上也只有约 3.7:1，`surface-glass` 再乘 0.5 更透明。
- **浅色壁纸模式可读性**：表面透明度取 `max(surfaceAlpha, 0.80)`、玻璃面板系数改为 1.0（与面板同底）；未自定义的正文 / 次要文字加深为 `#1c1917` / `#44403c`（深色基底次要文字提亮为 `#d6d3d1`），任意壁纸下各半透明表面文字对比度 ≥ 4.5:1；用户 palette 显式覆盖保持不变。
- **自适应柔化层**：新增 `xyz_ui::glass::wallpaper_tone`（壁纸亮度 p10 / p90 分位）与 `wallpaper_scrim`（按实际表面透明度、前景色与 4.5:1 目标计算白 / 黑柔化层，已达标时不叠加）；`paint_wallpaper` 在压暗层后叠加，`derive_appearance` 复用同一合成结果计算 DWM 标题栏取色，避免标题栏文字与真实底色不一致。
- **壁纸面板**：浅色基底「面板不透明度」按可读下限 80% 显示与滑动，并补充白昼下限 / 深色自动压暗提示。
- 单测 `derive_vars_wallpaper_raises_text_contrast_without_overriding_custom_palette`、`wallpaper_tone_reports_dark_and_bright_percentiles`、`light_wallpaper_floor_keeps_text_readable_over_dark_wallpaper`、`scrim_skips_when_wallpaper_already_matches_base`、`scrim_darkens_bright_wallpaper_for_dark_base`；截图 `.scratch/moss-shots/light-wallpaper`、`light-wallpaper-bright`、`theme-wallpaper-contrast`。
- 验证：fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。

### 新增：ResolutionSelector 统一生图宽高（S3.24）

- **全部主生成页签改用 ResolutionSelector**：默认生图 / 高清修复 / 多人工作流 / Anima 生图 / Moss 生图不再直接填写宽高，改为「宽高比 + 百万像素 + 倍数」三字段，由 ComfyUI 内置 `ResolutionSelector` 节点计算输出尺寸（公式与 Python `round` 一致，8 档比例：1:1 / 2:3 / 3:2 / 3:4 / 4:3 / 9:16 / 16:9 / 21:9；百万像素 0.10–16.00 步进 0.01；倍数 8–128 步进 4，默认 16）。
- **各比例对应宽高可见**：宽高比下拉选项显示「中文短标签 · 输出宽×高」，下方提示行显示当前输出尺寸，悬停展开当前百万像素下 8 档比例完整尺寸表；保留「翻转宽高」按钮（1:1 / 21:9 无竖版保持原样）。
- **工作流连线**：新增 `resolution` 节点（`ResolutionSelector`）输出宽/高连线到 EmptyLatentImage、img2img 的 `ImageScale` / `ImageResizeKJv2`、多人 `ResolutionMasterSimplify` 与 `MultiCharacterEditorNode` 画布、TIPO 跟随尺寸、文字/手写/水印层尺寸；旧参数没有 `resolution` 时保持字面量宽高兼容。
- **旧数据迁移**：读入旧 `width`/`height` 时按最近组合迁移（例如 832×1216→2:3 / 0.95 MP / 16→816×1216；1024×1344→3:4 / 1.32→1024×1360；1024×1360、1024×1536、768×1024、960×1280、1024×1024、720×1280、864×1152 保持不变）；参数 JSON 新增可选 `resolution` 字段，`width`/`height` 继续同步写回兼容旧接口与预设；多人画布宽高改为派生只读显示。
- **节点探测**：新增 `resolutionSelectorAvailable`（`ResolutionSelector` 缺失时提示行显示警告）。
- **验证**：真实 ComfyUI 0.50.0 静默提交 `real_submit_resolution_selector_sizes` 六项输出尺寸与派生值一致（默认 512×512、高修 448×592、多人 512×512、Anima 文生图 512×512、Anima 图生图 448×592、Moss 512×512）；截图对照 5 页签 × 1600×1000 / 1100×700 深/浅色；fmt / clippy / test 全绿；release exe 重建；E2E 54/54 全绿。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-188。

### 新增：ResolutionSelector 覆盖数据集 / 造型台 / NoobAI / XYZ（S3.25）

- **数据集**：Anima / SDXL 默认宽高比 1:1、1.0 MP、倍数 16；表单行 1 改为 ResolutionSelector（宽高比 / 百万像素 / 倍数 + 输出尺寸提示），批量移到采样器行；旧宽高数据自动迁移（如 832×1216→816×1216），提交时缺节点回退旧宽高路径。
- **造型台**：移除 14 项固定尺寸预设，画幅快捷 pills 改为 5 档比例（9:16 / 3:4 / 1:1 / 16:9 / 4:3，悬停显示对应宽高）；弹窗新增两行 ResolutionSelector 字段（宽高比 / 百万像素 / 倍数 / 翻转宽高），窄窗口 2/3 列自适应修复裁切；默认参数与旧数据迁移、4096 边长钳制。
- **NoobAI**：生图设置新增可选 `resolution`，默认尺寸改为 816×1216（2:3 / 0.95 MP / 16）；工作流在 `resolution` 存在时插入 `ResolutionSelector` 节点，缺节点自动回退旧字面量；生图设置弹窗改用共享 ResolutionSelector 字段。
- **XYZ**：新增「宽高比」「百万像素」两条尺寸轴（写入 `resolution` 并同步宽高），旧「宽度 / 高度」轴继续兼容（清空 `resolution` 回退字面量）；多人画布随分辨率同步并钳制最长边 2048。
- **统一回退与窄屏标签**：所有主生成入口在 ComfyUI 缺 `ResolutionSelector` 节点时自动回退旧宽高路径；共享分辨率控件在窄列显示精简标签（`1:1` / 中文短标签），宽列显示「短标签 · W×H」。
- **验证**：真实 ComfyUI 0.50.0 静默提交数据集（Anima/SDXL 各 3 张 448×592）、造型台 448×592、XYZ 新轴 3:4@0.25→448×592 与 1:1@0.25→512×512、旧宽高轴 512×768 全部通过；既有 12 项真实提交与 NoobAI 真实测试（3:4@0.25MP→448×592）全通过；截图对照 dataset / wardrobe / noobai / xyz × 1600×1000 / 1100×700 深/浅色；fmt / clippy / test 全绿；release exe 重建；E2E 54/54 全绿。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-189。

### 新增：MOSS 场景换装核心 + 动作控制 + 文字特效（S3.26）

- **场景换装参数与数据层**：`comfyui_moss_params` 新增可选 `editorial`（默认关闭，保持原 MOSS 行为）：角色 / 母题 / 服装 / 单品 / 覆盖提示词 / 角色随机池 / 角色随机作品 / 场景随机池 / LORA 服装触发词 / 输出模式（MOSS画框JSON / 中文自然语言）/ 画框布局数据 / 画面风格 / 触发词输入 / 姿势参考 / 姿势模式（精准深度 / 宽松深度 / 仅转画框）/ 对齐人物框 / 姿势控制强度 / 结束步占比；默认初音未来 `miku`、母题 `moss_cyborg_neon_eye`、画幅跟随 ResolutionSelector（21:9 映射 16:9）、强度 0.85、结束步 0.65。
- **复用本机插件**：仅运行时通过 ComfyUI `Comfyui-MOSS-Editorial` 插件 `/mossed/*` 接口读写数据（manifest / 角色 / 服装 / 姿势 / build 预览 / layout 融合 / pose preview / 收藏 / 随机池 / 服装锁定 / 画幅覆盖），不复制插件代码、词库、深度图或缩略图；未安装插件时提示并保持原 MOSS 可用。插件作者：灵冻不冻、辞雪沐春、Gia；许可 PolyForm Strict 1.0.0（禁止商业使用、二次包装与再分发）。
- **工作流接线**：editorial 启用时插入 `MOSSEditorialBuilder`（22 个中文输入），正向提示词由节点输出（跳过 TIPO 与分块），画布宽高接 ResolutionSelector；仅在选择了姿势且模式不是「仅转画框」时插入 `MOSSImageControl`（正负提示词 / VAE / 深度图来自 editorial，强度与结束步占比跟随面板）；VAEDecode 之后接文字特效 `DrawTextAdvanced` → 手写层 → 水印层 → SaveImage。
- **动作控制**：Moss 页签新增「动作控制（MOSSImageControl）」卡片：当前姿势、选择/清除姿势、三档模式、对齐人物框、强度 0–2 步进 0.05、结束步占比 0–1（宽松深度一键 0.30）、深度 LoRA 状态与自动查找（经 LoRA Manager 搜索 `moss_image_color_depth_control` 并加 1.0，找不到 toast 并阻止生成）、合成深度预览（`/mossed/pose/preview`）。
- **场景换装基础面板**：入口卡片（启用 / 刷新数据 / 摘要 / 场景换装面板 / 选择姿势 / 清除姿势）与模态面板（画面风格 / 输出模式 / 派生画幅只读 / 角色 ID 校验 / 母题 / 服装 / 单品 / 覆盖提示词 / 触发词 / 画框布局 JSON / 重新融合 / 清空 / 提示词实时预览与问题提示 / 保存并生成）；姿势选择器（搜索 / 系列下拉 / 6 列 × 48 缩略图网格 / 翻页 / 清除）。
- **文字特效支持**：文字特效页脚新增「Moss 渐变」生成按钮（第 5 个按钮），把当前文字特效参数注入 Moss 工作流，自动水印同样生效。
- **验证**：真实 ComfyUI 0.50.0 静默提交 `real_submit_moss_editorial` 4 用例（无姿势 / 仅转画框 / 精准深度 + 自动深度 LoRA / 文字特效 + 自动水印）全部通过，输出 448×592；截图对照 page / action / scene / pose × 1600×1000 / 1100×700 深/浅色（修复场景面板底部动作栏被裁切）；fmt / clippy / test 全绿；release exe 重建；E2E 54/54 全绿。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-190。

### 新增：MOSS 完整五页面板 + 可视化画框编辑 + 收藏/随机池/锁定/画幅覆盖（S3.27）

- **五页面板**：MOSS 场景换装面板扩展为角色 / 服装 / 场景 / 画框布局 / 姿势参考五页（宽 1180 上限、按视口自适应，1100×700 与 1600×1000 均完整显示）；顶部保留画面风格、输出模式与派生画幅只读显示。
- **角色页**：作品列表（收藏作品置顶、可收藏作品）、角色搜索、72 条分页懒加载、官方服装锁定徽标、角色随机池（关闭 / 收藏角色 / 指定作品）；点选角色自动带出锁定官方服装。
- **服装页**：8 套版型 + 自动（跟随母题）/保持母题原样、角色专属官方服装（可锁定 / 解锁）、320 套服装库搜索 + 分类/季节/tags_zh 筛选、只看收藏、LORA 服装触发词开关。
- **场景页**：按系列分组 / 全部平铺、收藏、分类（3D 场景/平面海报/短提示词）、参考图、画幅、景别、系列、题材、标签多选筛选与搜索；母题卡片画幅徽标循环（同步当前宽高比）、收藏、勾选随机池（全选当前 / 反选 / 清空）；点选母题按规则清覆盖提示词、切回场景母题、推荐画幅、带出推荐角色并保持母题原样。
- **画框布局页**：`/mossed/layout` 自动融合、母题/姿势底图、舞台 bbox 拖拽移动 / 右下角拉角缩放、新增人物 / 物体 / 文字框、删除选中框、类型 / 画面文字 / 中文描述 / 四边坐标（%）/ 全局 summary 编辑；修改实时写回 `layoutData`（带 `_ctx` / `_ctx_key`），上下文变化自动失效并重新融合，支持重新融合、写回画框、保存并出图。
- **姿势参考页**：搜索 + 系列 / 视角 / 分类筛选、48 条分页、点选姿势并暂停场景随机池、切回场景母题记住上次姿势 / 恢复上次姿势、姿势模式 / 对齐人物框 / 强度 / 结束步占比、合成深度预览。
- **右侧常驻预览栏**：角色 + 作品 + 收藏、官方服装锁定、当前版型 / 单品、母题或姿势摘要与图片、场景母题↔深度图切换、随机、复制提示词、触发词输入、覆盖提示词、`/mossed/build` 实时提示词预览（词数 / 段数 / 问题）与立即生成。
- **验证**：真实 ComfyUI 0.50.0 静默提交 `real_submit_moss_editorial` 5 用例（新增自定义画框 `MOSS 自定义标题`）全部通过，输出 `moss-image_00069_.png`~`00073_.png` 均 448×592；截图对照 chars / outfits / motifs / layout / pose × 1600×1000 / 1100×700 深/浅色；fmt / clippy / test 全绿；release exe 重建；E2E 54/54 全绿。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-191。

### 验证（S3.13）

- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings`、`cargo test --workspace --offline` 全绿（xyz-app 181 passed / 20 ignored，其余 crate 0 failed）。
- 真实 ComfyUI 0.50.0 静默提交：`real_submit_moss`（1024×1360 出图，ShowText 返回 TIPO 优化后提示词）、`real_submit_default_tipo`（默认生图 + 分块 + TIPO，832×1216 出图）通过。
- 截图对照（`.scratch/moss-shots`，1600×1000 深 / 浅色）：Moss 首屏 / 分块 / TIPO / SkipLayer，默认生图 / 高修 / Anima 开启分块 + TIPO，stale 提示条；修复 3 处布局问题（分块预览 / 提示条 Frame 宽度、高修 / Anima 分块编辑器列布局、TIPO 面板宽度钳制）。
- release exe 重建（105.7 MB）；E2E 54/54 全绿；Moss 页签内存实测（Moss 页签 22.8 MB WS / 79.0 MB Private（带分块 + TIPO 数据 16.2 / 77.1；对照默认生图 26.7 / 77.5））。

## [v1.0.0-rs] - 2026-12-28

Rust 原生重构版正式切换发布：纯 Rust 原生 UI（egui + glow/OpenGL）+ Rust 后端，去掉 WebView2 / Go / React 运行时；UI 布局、功能、`data/` 数据格式、端口与 HTTP 契约与 Go 版一致。

### 切换与发布（S2.24）

- **移除 WebView2 壳**：删除 `xyz-platform::webview`（`wry` + `tao` 依赖），桌面模式只走 egui 原生界面；`--web` / `DSH_WEB=1` / `DSH_E2E=1` 仍走浏览器模式（React 前端由 Rust 服务端提供）。
- **替换 `ComfyUI-XYZ-Web.exe`**：`scripts/build-exe.ps1` 产出单文件 release exe（约 104 MB，内嵌 `assets/dist` + NoobAI 资源 + 图标，GUI 子系统无控制台黑窗）。
- **`run-exe.bat`**：更新为原生桌面窗口启动说明，并注明 Go 版回滚路径。
- **回滚路径**：源项目 `F:\demo\comfyui-xyz-demo\ComfyUI-XYZ-Web.exe`（Go 版）与 `data/` 原样保留，直接运行即可切回；两版 `data/` 字段兼容、可交替读写。
- **文档**：`README.md`、`docs/RELEASE_NOTES.md`、`docs/PORT_DIFF_AND_TODO.md`（P2-1..P2-110 视觉/行为近似项）。

### 功能面（Phase 1 + Phase 2 全量）

- **后端（Phase 1，S1.0–S1.12）**：axum 本地服务（固定端口 9123，+20 顺延）、全部本地数据路由、图片管理器与外置图片管理页（9124–9133）、示例图/媒体/SSRF、`/comfy/*` 与 `/proxy/aliyun/*` 反代、手机联动、NoobAI 服务（9135–9145）、静态资源缓存与 ETag、原子写 + 备份 + 写队列、单实例/DPI/DWM/防火墙/回收站。
- **原生 UI（Phase 2，S2.1–S2.23）**：设计系统（令牌/字体 mmap/图标图集/控件/毛玻璃）、外壳（侧栏/顶栏/进度/工作区/输出面板/连接遮罩/主题面板/toast/ui-state/壁纸与 DWM 跟随）、生成核心（工作流构造 + 提交/WS 进度/预览/history 解析）、15 个页签（三视图已按用户要求移除）：
  - 默认生图、多人工作流、高清修复、Anima 生图、三视图、数据集工作台、Anima 词库、Anima 造型台、Anima 工作台、NoobAI 抽取、WD1.4 图片识别、文字特效、XYZ 控制器、幸运大转盘、LoRA 管理、记事本；
  - 主题面板、提示词编辑器 + 提示词侧栏 + 翻译工具、通配符助手、启动器 / 通知设置 / 欢迎弹窗 / 错误边界；
  - 外置图片管理页与手机页保留为 Rust 服务端提供的网页。
- **造型台（S2.16）**：`xyz-core::wardrobe` 全量引擎（draw/sanitize/posePack/outfitStyle/collect/duo/near/repair/skinMoisture/sceneClothing/outfitLibrary/text），同 seed 201/201 对拍全等；参数树 15 段 57 字段 1,139 选项、五级档位、三层权重、2,432 角色、782 场景、167 服装库、2,800 角色服装预设、预览图、干爽过滤 19 条、勾选池随机、特写搭配、画幅三态、一键生图/连抽、结果区、图片管理；缩略图独立 32 MB LRU + 仅可视卡片懒加载。

### 内存（release exe，本机实测）

| 页签 | WS | Private |
|---|---|---|
| 空载（默认生图） | 20.7 MB | 70.6 MB |
| Anima 造型台 | 29.1 MB | 160.5 MB |
| Anima 词库 | 28.8 MB | 154.5 MB |
| LoRA 管理 | 22.5 MB | 157.9 MB |

（Go + WebView2 基线：宿主 116.1 MB WS，进程树合计约 400–600 MB。逐页实测：16 页签 Private 75.8–174.4 MB，空载 77.6 MB；54/54 Playwright E2E 对 Rust exe 全绿；Rust ↔ Go 双向读写 `data/` 回滚演练通过。）

### 移植缺口补齐（S3.4）

- **任务队列面板**：顶栏「队列」打开原生弹窗（`ModalKind::Queue`），4s 轮询 `/comfy/api/queue`，显示运行中 / 等待中任务，支持移除等待项（`DELETE /comfy/api/queue`）与清空等待队列（`POST /comfy/api/queue`），操作结果 toast 并立即刷新。
- **文字特效页签底部按钮**：默认生图 / 多人 / 高清 / Anima 四个等宽按钮（新增 `xyz_ui::widgets::button_sized_w`）；「多人」「高清」注入文字特效配置（`drawText`）后提交，「Anima」走 Anima 生成。
- **转盘四目标应用**：幸运大转盘「应用」支持默认生图 / 多人（`globalPrompt`）/ 高清 / Anima 四个目标，去重追加并持久化。
- **默认生图「送到高修」**：复制正向/反向提示词与 LoRA 列表到高清修复并切到高清修复页签（移除原占位提示）。
- **Anima 生成注入文字特效**：`start_anima_generation` 注入文字特效页的 `drawText`（对齐 TS `runAnimaGeneration`）。
- **全局快捷键补齐**：Ctrl/Cmd+Enter 覆盖默认生图 / 多人 / 高清 / Anima / 三视图；Ctrl/Cmd+S 在默认生图 / 多人 / 高清 / Anima 打开保存预设弹窗。
- **核实 P2-75**：TS 中 `LoraOperationModal` 的 move/delete/bulk/duplicates/updates/doctor/download/translator/civitai 类型在 UI 中同样无入口（仅 notifications/settings 可达，Rust 均已实现）。
- **生成页签标签块与 lint 徽标（P2-101）**：高修 / Anima 正反向、多人全局 prompt 与反向、三视图角色描述与反向全部接入标签块胶囊（+/- 权重、逐词翻译）与 lint 徽标（提示数、修复可修复项、展开列表）；各文本域翻译缓存与展开状态独立；三视图画风附加词与数据集字段按 TS `isPrompt` 规则不渲染标签块。

### 实机验证与修复（S3.6）

- **真实 ComfyUI 生成链路**：原生界面提交 → WS 进度（「正在执行 KSampler 节点 6」）→ 完成 toast + 进度 100% + 输出图；顶栏「中断」清空队列并恢复空闲；数据集「试跑 3 张」顺序队列 3 张成功（成功 3/4）。
- **中文输入**：正向提示词输入「中文测试 少女 微笑」正常显示并生成标签块。
- **翻译探测**：源项目无百度/阿里云密钥；MyMemory 当日配额耗尽（返回配额提示，与 TS 同行为）；百度返回 `UNAUTHORIZED USER`、阿里云经 `/proxy/aliyun/` 返回 `Specified access key is not found.`，错误均正确解析。
- **修复**：150% DPI 下窗口尺寸记忆按物理外框 → 逻辑客户区换算（`dpi_scale` / `outer_to_inner_logical`），默认窗口不再超出屏幕；堆叠布局按可用高度收缩工作区卡片，输出面板完整可见。

### UI 审计与修复（S3.7）

按 ui-ux-pro-max 技能对照 TS 基线逐页审计 16 页签 + 12 个弹窗并修复：

- **面板头尾固定**：`workspace_card` 头部按内容测高固定、底栏固定并画分隔线、正文独立滚动（`screens::show_header/show_body/show_footer/has_footer/footer_height`）；修复 1052×630 下多人 / 高修 / Anima / 三视图 / 文字特效 / 图片识别底栏主按钮被滚动区裁掉的问题。
- **堆叠布局**：≤1280 逻辑宽时 full_width 页签卡片用满可用高度，输出面板空态 146 / 有结果 220，卡片取剩余高度。
- **侧栏 / 顶栏**：侧栏导航区不再压 footer 分隔线；顶栏危险按钮改危险色实底白字、动作组 34 高圆角 8、显存紧张加粗 + AlertTriangle、状态/显存宽度动态计算不再重叠。
- **控件对齐 TS**：新增 `segmented_fill` / `segmented_fill_cols` / `toggle_grid` / `segmented_inline` / `segmented_pills` / `gradient_button_w` / `checkbox_field`；高修 6 模式、Anima 阶段、三视图模式、数据集模型族、词库视图/分区、图生图单按钮全部按 TS 样式重做。
- **预设条**：新增 `screens/preset_bar.rs`（下拉 + 应用 / 保存 / 改名 / 删除 / 导出 / 导入），多人 / 高修 / Anima 头部复用。
- **图片识别**：表单行高 92→104 修复「设备」标签与拖放区重叠；4 个模式主按钮移到固定底栏。
- **记事本**：空态改为居中 FileText 图标 + 文案 + 「新建第一条笔记」主按钮；侧栏「+」按钮改 accent-soft 底。
- **幸运大转盘**：标签径向排布 + 左半翻转 + 8 向 halo（对齐 TS 2px 描边）+ 锚点旋转修正（修复右半标签错位重叠）；几何按 stage 320 / radius 0.48 / hub 0.17；hub 边框 accent 2px。
- **生成页签底栏与表单**：多人 / 高修 / Anima / 三视图主按钮 flex:1；文字特效 4 按钮改渐变（紫 / 绿 / 珊瑚）；多人 / 高修 / 默认基础表单对齐 TS `BaseControls`（宽高预设 / 翻转宽高整列宽 / 随机 seed 复选框字段 / 降噪 / 采样器 / 调度器 / 输出路径预设）。
- **数据集工具栏**：改为换行布局 + 右对齐「图片管理」，修复「停止」被右侧按钮覆盖不可见。
- **Anima 词库**：视图条顺序修正并右对齐；画廊最小列宽 150（1052 宽下 4 列）；卡片 2 行标题不再与副标题 / 按钮重叠。
- **XYZ / 工作台头部**：XYZ 头部宽屏三列（目标模板 + 86px 组合卡 + 预设条右对齐换行）/ 窄屏单列；工作台头部按 flex-wrap 语义排布（窄宽自动分行）。
- **LoRA 管理**：视口 ≤1120 逻辑宽折叠为单列（文件夹侧栏整宽置顶 220 高 + 筛选 / 卡片区在下）。
- **弹窗高度**：主题面板 / 提示词编辑器 / 通配符助手 / 欢迎弹窗按窗口高度钳制滚动区，底部按钮不再被裁掉；主题配色字段改 2 列网格。

### 用户反馈修复 + NoobAI 原生页面（S3.8）

- **图片圆角**：新增 `xyz_ui::widgets::rounded_image`（三角扇 mesh + 每顶点 UV + 每角半径），替换 12 处卡片 / 预览封面（Anima 词库画廊 / 随机结果 / Danbooru 预览、LoRA 卡片与详情、造型台角色 / 服装 / 场景 / 最近生成 / 结果网格、数据集结果、图片识别、记事本、主题壁纸、文字特效手写预览、输出面板预览）。
- **画廊卡片等高**：Anima 词库画廊按行取最大正文高度（`gallery_body_h`），同行卡片不再高低不齐。
- **文本框样式**：工作台画师搜索框与词库搜索框的 TextEdit 加 `Frame::NONE`（修复双边框）；数据集轴词池、三视图只读预览 / 禁用图片名、造型台禁用 id 改为标准 input frame。
- **Anima 生图 400 修复**：模型名按 basename 回退匹配（`match_option` / `normalize_model_stack` / `normalize_name`），旧数据只存 `silvermoonmixAnima_v2329BTurbo.safetensors` 时自动归一化为 ComfyUI 选项 `anima\silvermoonmixAnima_v2329BTurbo.safetensors`；Anima / 三视图 / 数据集 / 造型台生成入口统一归一化。真实 ComfyUI 0.50.0 实测 Anima 1024×1536 / 8 步生成成功。
- **LoRA 卡片式选择器**：新增 `screens/lora_chips.rs`（对齐 TS `LoraChips`）：网格 `minmax(300px, 1fr)`、100 高卡片、97×97 预览圆角 8、名称 / 复选 / 移除 / 强度滑杆（-2..2 step 0.05，同步 clip）/ 数值框、悬停拖拽重排、点击预览打开全局详情、NSFW 遮罩 + Show、视频占位、空态虚线框；「添加 LoRA」改为打开简易 LoRA 管理器弹窗（对齐 TS `LoraManagerPanel isSimple`：90vw/85vh 完整浏览器 = 文件夹侧栏 + 筛选行 + 摘要 + 卡片网格 + 加载更多，卡片悬停显示「添加到 X」按钮，点击插入后关闭）；替换默认 / 多人 / 高修 / Anima / 三视图 / 数据集 / 造型台的 LoRA 行编辑。
- **通知自动关闭**：`ToastStack::render` 开头调用 `tick(now)`，toast 到期自动消失。
- **NoobAI 原生完整页面**：删除原「打开浏览器」占位页，新建 `screens/noobai/{mod,modals,tabs}.rs`（约 9,200 行）原生移植 `assets/noobai` 完整页面：顶栏（品牌 / 档位 6 按钮 / seed / 抽一次 / 词库字典）、五页签（角色 / 画师 / 场景服装 / 细节 / 拼装）、右栏结果台（固定 seed / 复制 / 自检 / 负向提示词 / 中文摘要）+ 生成台（一键生图 / 连抽 / 停止 / 进度 / 结果网格 / 灯箱）、字典抽屉、生图设置弹窗、LoRA 选择器弹窗；数据走 NoobAI 服务 `/api/*`，与网页版共用同一份 `data/noobai-*.json`。
- **窗口居中**：启动时按主屏工作区居中窗口（对齐 Go 版 `Center: true`），修复多次启动后窗口被 Windows 级联推到屏幕下方、底部按钮不可见的问题。
- **卡片悬停按钮稳定**：LoRA 卡片与造型台角色卡的 `hovered` 改用 `rect_contains_pointer`，修复悬停到封面快捷按钮（「添加到 X」/ 收藏 / 服装）时按钮闪烁、点击落到卡片上的问题。

### 输出面板溢出修复 + 静默真实提交测试（S3.9）

- **输出面板图片溢出（用户反馈「图片输出的位置有 bug」）**：结果标题改用 `ellipsize` 截断（此前长标题把 ScrollArea 内容 `max_rect` 从 298 撑到 432，图片按 `available_width()` 绘制溢出面板右侧被窗口裁切）；图片宽度钳制到 `body.width()`、高度按 TS `max-height: 440px; object-fit: contain` 居中、改 `rounded_image` 6px 圆角；预览图宽度同样钳制。截图验证标题「Anima 生图 · 1024×1536 · 8 步 · seed 6022842…」、图片完整落在面板内。
- **造型台生图默认参数继承 Anima**：`default_wardrobe_generation(anima)` + `normalize_wardrobe_generation_with`（对齐 TS `defaultWardrobeGeneration(animaParams)`），修复首次一键生图模型栈为空 / 阶段全开且 hires 模型名为空导致 ComfyUI 400。
- **三视图默认参数继承**：`default_sheet_params(anima, sdxl_base, sdxl_fix)` + `apply_ui_state` 缺省时使用（对齐 TS `makeSheetParams(animaParams, defaultParams, highresParams)`），修复模型栈与 checkpoint 为空导致 400。
- **静默真实提交测试**：新增 `crates/xyz-app/src/real_submit.rs`（9 个 `#[ignore]` 测试，不拉起 GUI）：进程内起本地服务 + `AppState` 真实路径提交真实 ComfyUI，覆盖造型台一键生图 / 连抽、数据集试跑 3 张、XYZ 顺序执行、多人 / 高修 / 三视图、WD1.4 打标、LoRA 一键拉取示例图；全套 9/9 通过（235.5s）。运行：`cargo test -p xyz-app --offline real_submit -- --ignored --nocapture --test-threads=1`。
- **截图钩子**：`XYZ_SHOTS_RESULT` / `XYZ_SHOTS_RESULT_SUBFOLDER` 种子输出面板结果用于布局验证。

### 用户 12 项反馈修复 + 静默测试扩展（S3.10）

- **三视图功能移除（用户要求）**：删除 `TabId::Sheet` 与 `screens/sheet.rs`，清理 `state.sheet_tab` / `persist_sheet_params` / `load_sheet_loras` / `upload_sheet_reference` / `start_sheet_generation`、`AppEvent::SheetLoras` / `SheetReferenceUploaded`、`prompt.rs` 的 Sheet 标签块目标、`lora.rs` 的 `"sheet"` 目标与 `real_submit_sheet`；页签数 16→15（`DIGIT_TABS` 8 项）；`xyz-core::sheet` 保留（数据集复用）；默认生图输出路径预设里的「三视图 / 日期 / ComfyUI」保留（TS `presets.ts` 同款）。
- **造型台权重 UI**：新增 `slider_compact(84)`（无内嵌数值框）+ `weight_value`（26px 右对齐 10.5px muted）+ 自绘 `lock_button`（24×24 圆角 6，锁定 = accent 图标 + accent 描边 + accent-soft 底）；段头 / 字段行 / 选项抽屉三处权重统一，移除重复的 `1.0` 标签；字段概率 46px 右对齐。
- **图生图开关无法关闭**：新增 `toggle_button`（单按钮 toggle，激活 accent 实底白字，点击取反）；`img2img_panel` 重写为 TS `Img2ImgControls` 布局（toggle 150px + 「图生图参数」子面板：参考图选择 / 清除、缩放方式、采样方法、重绘强度、参考图状态、遮罩状态 / 清除、提示行），默认生图 / 多人 / 高修共用；`ReferenceUploaded` 带 `target`（default / multi / highres / anima），修复多人 / 高修 / Anima 选参考图写错页签。
- **手绘水印无法覆盖上一次 / 关不掉**：`hw_changed` 未落盘修复；上传成功后清 `/comfy/api/view` 纹理缓存与失败记录；手写板打开时读取已上传手写层作为底层（`spawn_load_handwriting_base` + `AppEvent::HandwritingBase`），`render_handwriting_layers(..., base)` 先铺底再叠笔迹 / 擦除，`clear()` 与 `has_content()` 计入底层。
- **文字水印字体归一化**：`normalized_draw_text()` 字体为空回退 `default_tab.options.fonts[0]`（`DrawTextAdvanced.font` 是枚举，空串会被 ComfyUI 400 拒绝），默认 / 多人 / 高修 / Anima 生成入口统一使用；文字特效页启用且字体为空时自动选第一项并落盘。
- **文字特效预览画布**：`preview_canvas` 重写对齐 TS `DrawTextCanvas`（卡片 + 工具栏「文字位置视觉调整 (点击/拖拽紫色准星)」/「当前画布比例: W x H (x.xx:1)」+ 40px 内边距 + 20px 棋盘格 + 2px 边框 + 24×24 洋红准星带白描边 / 白十字 / 辉光）。
- **通知 UI**：`ToastStack::render` 改显式 `left_to_right` 布局（根因：外层 `top_down(Align::Max)` 让 `ui.horizontal` 变成右到左，图标与关闭按钮位置颠倒），图标 20px 在左、标题 16px 粗体 + 消息 13px 自动换行、关闭 24×24 在右，圆角 12、内边距 14×16、按类型着色描边与阴影；通知记录弹窗条目改 toast 卡片样式。
- **本地壁纸无法使用**：根因是内置 / 预置主题 `editable = false` 导致壁纸 tab 点击被忽略；新增 `theme_panel_ensure_editable`（自动复制成可编辑主题并应用），壁纸 tab 所有改动（类型、URL、选择文件、移除、填充方式、压暗、不透明度、毛玻璃）先调用它，并显示提示行。
- **记事本补全**：工具栏补齐复制到 ComfyUI、快捷片段（4 条）、时间戳、清理格式、清空内容（确认弹窗）、导出 / 导入 `.txt`、字号 -/+（12–32，等宽字体）、保存（已存）、全屏模式；右上角「N 字符 | M 单词」；附件图改多选。
- **提示词编辑器分页下拉**：每页条数下拉 90→116，完整显示「12 / 页」。
- **静默真实提交测试扩展**：`real_submit.rs` 新增 9 个 `#[ignore]` 测试（文字水印、手写水印、图生图、CL 单图、CL 批量、WD 批量、手机同步、记事本 CRUD、本地壁纸）；本地服务数据根改 `.scratch/real-submit-root`，测试不再写真实 `data/`；全套 17/17 通过。
- **截图钩子**：`XYZ_SHOTS_TOAST=1` 推两条 toast 用于通知 UI 截图验证。

### 用户反馈 UI 修复 + 自动水印（S3.11）

- **滑块样式**：`slider_f32` / `slider_compact` 改实心 accent 圆点（半径 7.5 / 7.0）+ 6px 圆角轨道（对齐 TS 原生 range `accent-color`），去掉白底橙环。
- **造型台树标题 / 字段名截断**：`wardrobe/tree.rs` 的 `section_row` / `field_row` 标题宽度按实际固定宽度计算（不再硬编码 -300 / -230），「⑦ 姿势…」等标题完整显示。
- **标签块溢出 + Anima 放大设置错位**：根因是 egui `Ui::columns` 在列内容溢出时扩大父游标宽度，导致后续 `available_width()` 巨大、`hires_refine_grid` 的 3 列网格错位；`prompt_tag_blocks` 改用 `row_w = ui.available_width()` + `LayoutJob` 换行（最多 8 行、溢出 '…'、word 13px + " weight" bold 12 accent），chip 高度 `(galley.y + 10).max(28)`、`total_w` 钳制到 `row_w`，两处问题同时解决。
- **记事本工具栏**：左组 `horizontal_wrapped`（复制到 ComfyUI / 快捷片段 / 时间戳 / 清理格式 / 清空内容 / 导出 / 导入）+ 右组（zoom 盒 / 保存 / 全屏）整体右对齐，左组换行时右组落到下一行右对齐。
- **NoobAI 页**：10 处左栏 ScrollArea 加 14px 左右内边距（对齐 `.nl-list` padding 14px，卡片不贴右栏边框）；`fold_header` 改用 `cx.icon` ChevronDown/ChevronRight 替换 tofu 字符「▾」「▸」。
- **文字水印功能（完整实现）**：
  - `xyz-core::watermark`：`WatermarkParams`（camelCase）、`WATERMARK_POSITIONS`、`TILE_POSITION`、`normalize_watermark_params`、`normalize_watermark_auto`、`compute_watermark_anchor`、`position_label`、`parse_hex_color`、`format_hex_color`（5 单测）。
  - `xyz-core::workflow::WatermarkBakeConfig` 扩展 `font_size/color/opacity/position/margin/rotation/render_width/render_height`（serde default）；`insert_watermark_node` 在 default/multi/highres/anima 4 个 builder 调用（`wm_load` / `wm_mix`）。
  - `xyz-app::watermark`：resvg 栅格化文字 → 紧凑 alpha 掩码缓存（64 条上限）→ `composite_mask`（九宫格锚点 + 旋转双线性采样；tile 平铺按 TS 公式奇偶行错位）→ `render_watermark_layers`（彩图黑底彩字 / mask 黑底白字）→ `encode_png` → `apply_watermark_to_rgba` / `apply_watermark_to_color_image` → `bake_layers` 上传 `xyz_watermark.png` + `xyz_watermark_mask.png`（4 单测）。
  - `state.rs`：`KEY_WATERMARK_PARAMS`、`WatermarkBakeState`、`WatermarkModalState`、`AppEvent::{WatermarkBaked, WatermarkSource, WatermarkPreview}`；`tick_watermark_bake`（auto 且文字非空 → 0.6s 防抖 → 需 Online → 后台烘焙 → 写 default/multi/highres `draw_text.watermark`；关闭/失败写 disabled + toast「自动水印烙入失败」）；`watermark_overlay_active` / `watermark_overlay_key` / `ensure_watermarked_image`（前端叠加回退）；`tick_watermark_modal`（0.12s 防抖预览）。
  - `screens/watermark_modal.rs`：左预览（`PREVIEW_MAX=560`）+ 右 300px 滚动参数栏（文字、字号 6..300、颜色 + hex、不透明度 1..100、九宫格 + 平铺整图、边距 0..300、旋转 -90..90 + 归零、checkbox「生成时烙进图片（工作流合成）」、说明、下载 PNG + 关闭）；`download_watermarked` 合成 → PNG → rfd 保存 `{stem}-水印.png`。
  - `screens/lightbox.rs`：对齐 TS `ImageLightbox`（黑 200 遮罩、96vw×92vh 面板圆角 12、14px 内边距、20px 棋盘格 accent_soft、fit 95%×zoom + offset、右上浮动工具栏 ZoomIn/ZoomOut/RefreshCw | Stamp(仅 `/comfy/api/view`)/Copy/Download | X、滚轮缩放、放大后拖拽平移、键盘 +/=/-/_/0/Esc、点击面板外关闭、`download_image` rfd 保存）。
  - `app.rs`：`modals()` 水印弹窗优先、否则灯箱；输出面板图片在 `watermark_overlay_active()` 时用 overlay key 纹理；输出面板「自动水印」勾选且文字为空时 toast 提示。
  - 差异：灯箱「复制」按钮复制图片地址文本（TS 复制图片到剪贴板，未引入 arboard 依赖）；水印弹窗预览用 resvg 后台渲染（120ms 防抖）而非 canvas rAF。
- **静默真实提交测试**：新增 `real_submit_auto_watermark`（开启 auto + 「测试水印」72px 红 100% 右下 → 等 baked → 断言 default/multi/highres 配置 + 工作流含 `wm_load`/`wm_mix` + 两张上传图不同 → 真实提交 → 关闭 auto 后写回 disabled 且工作流无 `wm_load`）；`Harness::new` 重置 watermark 状态、`active_tab = TabId::Default` 并设 `connection.status = Online`；全套 18/18 通过（294.17s）。
- **截图钩子**：`XYZ_SHOTS_MODAL=watermark`（种子参数「千 玖」72px 白 80% 右下 + 打开弹窗）、`XYZ_SHOTS_MODAL=lightbox`；`advance_capture` 在水印弹窗打开时等待预览就绪。
- **顶栏纯图标按钮居中**：`action_group` / `icon_button` 无文字标签时图标按按钮中心绘制（此前一律 `left + 20`，通知 / 设置 / 翻译 / 外部工具图标偏右 3 / 2 逻辑 px）。

### 生成页签提示词折叠 / 展开 + 翻译为英文（S3.12）

- **提示词折叠**：对齐 TS `TextAreaField`——每个提示词字段标签行右侧加「折叠 / 展开」按钮（持久化到 `comfyui_prompt_collapsed:{scope}:{label}`，与 TS / Go 同 key），反向提示词默认折叠、其余默认展开；折叠时只显示单行虚线预览（内容 trim + 空白折叠 + 前 120 字符 + `…`，空显示「（空）」），点击预览即可展开；折叠时同步隐藏下方标签块与 lint 徽标。
- **翻译为英文**：提示词标签行右侧加「翻译为英文」按钮（Globe2 图标，翻译中显示「翻译中...」），复用既有翻译链路（本地词典 → MyMemory / 百度 / 阿里云），结果回填对应字段并落盘。
- **覆盖字段**：默认生图 / 多人（反向提示词、全局 prompt、角色 prompt）/ 高修 / Anima 的正反向提示词，高修与 Anima 的 5 个细节器「独立正向提示词」，多人工作台「角色 prompt」。
- **单测**：`prompt_field_keys_match_ts_collapse_keys`、`collapsed_preview_collapses_whitespace_and_truncates`、`apply_ui_state_reads_prompt_collapsed_and_translation_writeback`；差异见 `docs/PORT_DIFF_AND_TODO.md` P2-170。
- **侧边栏贴边修复**：导航滚动区改为撑满侧栏宽度 + `content_margin(12, 12)`，浮动滚动条落在右侧边距里、导航高亮左右各留 12px（不再贴着滚动条 / 右边缘）；折叠态图标栏图标居中（对齐 TS `.sidebar-nav { padding: 12px }`、`.app-sidebar.is-collapsed .nav-item { justify-content: center }`）。
- **侧边栏收起 / 展开动画**：对齐 TS `.app-sidebar { transition: width 0.3s cubic-bezier(0.4, 0, 0.2, 1) }`——新增 `SidebarAnim` 宽度过渡与 `cubic_bezier_ease`，每帧推进并请求重绘，中途反向从当前宽度续接，启动首帧不播动画；折叠态底部「主题 / 收起」图标居中。

### 已知近似项

见 `docs/PORT_DIFF_AND_TODO.md`（P2-1..P2-172）：视觉/交互近似（如原生端不播放视频、无拖放上传、部分弹窗形态差异、系统通知改为应用内 toast 等），功能与数据契约保持一致。
