# Release Notes — v1.0.0-rs（Rust 原生重构版）

- 发布日期：2026-12-28
- 基线：`comfyui-xyz-demo` v0.9.1（commit `e12d358`）
- 产物：`ComfyUI-XYZ-Web.exe`（单文件，约 104 MB，GUI 子系统无控制台黑窗）

## 这次发布是什么

把 Go + WebView2 + React 19 的桌面应用按 B 方案重写为**纯 Rust 原生桌面应用**：

- **UI**：egui + glow/OpenGL 原生渲染（关闭系统字体回退、字体 mmap、图标图集、纹理 LRU），**不再启动 WebView2 进程**。
- **后端**：Rust（axum + tokio）重写全部本地路由、反代、NoobAI 服务、手机联动、图片管理器；端口与 HTTP 契约不变。
- **数据**：`data/` 全部文件格式与 Go 版一致（`ui-state.json`、`prompts_state.json`、`notes.json`、`launcher-tools.json`、`wildcards/`、`theme/`、`window-state.json`、`noobai-*.json` 等），未知字段保留，可交替读写。
- **功能**：15 个页签（三视图已按用户要求移除）+ 主题面板 + 提示词编辑器/侧栏/翻译 + 通配符助手 + 启动器/通知/欢迎/错误边界；外置图片管理页（9124–9133）与手机页（`#/mobile-tag`）保留为服务端网页。

## 如何运行

```powershell
# 1) 构建（需要 Rust 工具链；assets\dist 已随仓库提供）
powershell -ExecutionPolicy Bypass -File scripts\build-exe.ps1 -SkipDistSync

# 2) 启动（双击 run-exe.bat 或直接运行 exe）
.\ComfyUI-XYZ-Web.exe
# 浏览器模式（React 前端，由 Rust 服务端提供）
.\ComfyUI-XYZ-Web.exe --web
```

桌面模式固定使用 9123 端口（被占则 9124…+20 顺延）；`--web` 默认 9999（`PORT` 可改）。

## 验收摘要

- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全绿。
- 造型台同 seed 201/201 对拍全等；NoobAI 177/177、路由/媒体/手机/静态/数据集等对拍全过；Go 测试 125 条逐条映射。
- 16 页签截图对照基线（`docs/baseline/`），差异记录在 `docs/PORT_DIFF_AND_TODO.md`。
- 54/54 Playwright E2E 对 Rust exe 全绿（`scripts/run-e2e-rust.ps1`）；Rust ↔ Go 双向读写 `data/` 回滚演练通过。
- 内存（release exe 实测）：空载 20.7 MB WS / 70.6 MB Private；造型台 29.1 / 160.5 MB；Anima 词库 28.8 / 154.5 MB；LoRA 管理 22.5 / 157.9 MB；16 页签 Private 75.8–174.4 MB。

## UI 审计与修复（S3.7）

按 ui-ux-pro-max 技能对照 TS 基线逐页审计 16 页签 + 12 个弹窗并修复：面板头尾固定（底栏主按钮不再被滚动区裁掉）、堆叠布局卡片高度、侧栏/顶栏细节、分段与多选控件对齐 TS、多人/高修/Anima 预设条、图片识别固定底栏、记事本空态、转盘标签径向排布与 halo、生成页签底栏 flex:1 与文字特效渐变按钮、基础表单对齐 `BaseControls`、数据集工具栏换行、Anima 词库视图条与卡片、XYZ/工作台头部响应式、LoRA 管理 ≤1120 单列折叠、弹窗高度按窗口钳制。差异记录见 `docs/PORT_DIFF_AND_TODO.md` P2-122..P2-135。

## 用户反馈修复 + NoobAI 原生页面（S3.8）

- **图片圆角**：新增 `rounded_image`（mesh 每角半径），Anima 词库画廊 / 造型台角色卡 / LoRA 卡片 / 数据集 / 记事本 / 主题壁纸 / 文字特效 / 输出预览等 12 处封面统一圆角；Anima 词库画廊同行卡片等高。
- **文本框样式**：工作台画师搜索框与词库搜索框去掉双边框；数据集轴词池、三视图只读预览 / 禁用图片名、造型台禁用 id 改为标准输入框样式。
- **Anima 生图 400 修复**：模型名按 basename 回退匹配并归一化（旧数据 `silvermoonmixAnima_v2329BTurbo.safetensors` → ComfyUI 选项 `anima\silvermoonmixAnima_v2329BTurbo.safetensors`）；真实 ComfyUI 0.50.0 实测 1024×1536 / 8 步生成成功。
- **LoRA 卡片式选择器**：对齐 TS `LoraChips`（预览圆角、复选、移除、强度滑杆 -2..2 同步 clip、数值框、拖拽重排、点击预览打开详情、NSFW 遮罩、空态）；「添加 LoRA」改为简易 LoRA 管理器弹窗（对齐 TS `LoraManagerPanel isSimple`：完整浏览器 + 卡片「添加到 X」按钮）；覆盖默认 / 多人 / 高修 / Anima / 三视图 / 数据集 / 造型台。
- **通知自动关闭**：toast 到期自动消失（此前不会）。
- **NoobAI 原生完整页面**：原「打开浏览器」占位页替换为原生移植的完整 NoobAI 页面（顶栏 / 角色 / 画师 / 场景服装 / 细节 / 拼装 / 右栏结果台 / 生成台 / 字典抽屉 / 生图设置 / LoRA 选择器 / 灯箱），数据走 NoobAI 服务 `/api/*`，与网页版共用 `data/noobai-*.json`。
- **窗口居中**：启动时按主屏工作区居中窗口（对齐 Go 版），不再被 Windows 级联推到屏幕下方。
- **卡片悬停按钮稳定**：LoRA 卡片「添加到 X」与造型台角色卡收藏 / 服装按钮不再闪烁，点击可靠命中。

## 输出面板修复 + 静默真实提交测试（S3.9）

- **输出面板图片溢出修复**：结果标题省略号截断（长标题不再撑宽滚动区内容），图片宽度钳制到面板正文宽度、高度按 TS `max-height: 440px; object-fit: contain` 居中、6px 圆角；修复图片溢出面板右侧被窗口裁切的问题（用户反馈「图片输出的位置有 bug」；截图中的白边经测量在 PNG 文件本身，来自模型生成）。
- **造型台生图默认参数继承 Anima**：首次使用继承当前 Anima 模型栈 / 采样 / 阶段（对齐 TS `defaultWardrobeGeneration(animaParams)`），修复首次一键生图 400。
- **三视图默认参数继承**：首次使用继承 Anima / 默认生图 / 高清修复参数（对齐 TS `makeSheetParams`），修复模型栈与 checkpoint 为空导致 400。
- **静默真实提交测试（不拉起 GUI）**：`cargo test -p xyz-app --offline real_submit -- --ignored --nocapture --test-threads=1` 覆盖造型台一键生图 / 连抽、数据集试跑、XYZ 顺序执行、多人 / 高修 / 三视图、WD1.4、LoRA 一键拉取示例图，9/9 通过（235.5s，真实 ComfyUI 0.50.0）。

## 用户 12 项反馈修复 + 静默测试扩展（S3.10）

- **三视图功能移除**：按用户要求删除三视图页签（16→15 页签），清理相关状态、事件、标签块目标、LoRA 目标与测试；`xyz-core::sheet` 保留供数据集复用。
- **造型台权重 UI**：权重滑杆改紧凑样式（84px，无内嵌数值框）+ 右对齐数值 + 自绘锁按钮，移除重复的 `1.0` 标签。
- **图生图开关**：改单按钮 toggle（激活 accent 实底白字，点击取反）+ TS 同款「图生图参数」子面板，默认生图 / 多人 / 高修共用；修复多人 / 高修 / Anima 选参考图写错页签。
- **手绘水印**：修复勾选 / 清除不落盘、上传后缩略图不刷新；重画时回显上一次手写层作为底层并叠加新笔迹，清空同时清底层。
- **文字水印**：字体为空自动回退 `options.fonts[0]`（修复 ComfyUI 400 `value_not_in_list`）；文字特效预览画布按 TS `DrawTextCanvas` 重写（工具栏 + 棋盘格 + 洋红准星）。
- **通知 UI**：toast 改显式左到右布局（图标在左、关闭在右、标题 16 / 消息 13、类型描边、圆角 12），通知记录条目改 toast 卡片。
- **本地壁纸**：内置 / 预置主题上修改壁纸自动复制为可编辑主题并应用，修复「主题→壁纸→本地上传」无反应。
- **记事本**：补齐快捷片段、时间戳、清理格式、清空确认、导出 / 导入、字号、全屏、字符 / 单词计数、多选附件。
- **提示词编辑器**：分页下拉加宽到 116，完整显示「12 / 页」。
- **静默真实提交测试**：新增 9 个 `#[ignore]` 测试（文字水印、手写水印、图生图、CL 单图、CL 批量、WD 批量、手机同步、记事本 CRUD、本地壁纸），全套 17/17 通过（真实 ComfyUI 0.50.0）；测试数据根隔离到 `.scratch/real-submit-root`，不写真实 `data/`。

## 用户反馈 UI 修复 + 自动水印（S3.11）

- **滑块**：改实心 accent 圆点 + 6px 圆角轨道（对齐 TS 原生 range），不再像 toggle 开关。
- **造型台**：树标题 / 字段名宽度按实际固定宽度计算，「⑦ 姿势…」等标题完整显示。
- **标签块溢出 + Anima 放大设置错位**：根因 `Ui::columns` 列内容溢出扩大父游标宽度；标签块改用 `LayoutJob` 在列内换行（最多 8 行、溢出 '…'），两处问题同时解决。
- **记事本工具栏**：左组按钮换行、右组（zoom / 保存 / 全屏）整体右对齐。
- **NoobAI 页**：左栏 14px 内边距（卡片不贴右栏边框）、折叠箭头改图标（不再 tofu）。
- **文字水印（完整实现）**：自动水印烘焙（0.6s 防抖上传 `xyz_watermark.png` / `xyz_watermark_mask.png`，写 default/multi/highres `drawText.watermark`，工作流链尾 `wm_load`/`wm_mix` 合成；失败/关闭回退前端叠加 + toast）、灯箱（缩放/平移/水印入口/复制地址/下载/键盘）、水印弹窗（预览 + 文字/字号/颜色/不透明度/九宫格/平铺/边距/旋转/自动开关/下载 PNG）；输出面板勾选「自动水印」但文字为空时 toast 提示。
- **顶栏图标对齐**：`action_group` / `icon_button` 纯图标按钮图标居中（通知、设置、翻译、外部工具不再偏右）。
- **测试**：`real_submit_auto_watermark` 真实提交通过（`output/默认生图/2026-12-28/ComfyUI_00014_.png` / `ComfyUI_00015_.png`、`2026-12-29/ComfyUI_00001_.png`）；静默真实提交 18/18 通过（294.17s；首跑 `real_submit_lora_pull_all` 因真实 ui-state 页签=loras 被 `LoraExampleInfo` 覆盖，修复 `Harness::new` 重置 `active_tab` 后全套复跑 968/968）、54/54 E2E、fmt/clippy/test 全绿。

## 提示词折叠 / 展开 + 翻译为英文（S3.12）

- 生成页签（默认 / 多人 / 高修 / Anima，含细节器「独立正向提示词」与多人「角色 prompt」「全局 prompt」）的提示词标签行右侧新增「折叠 / 展开」与「翻译为英文」按钮，对齐原项目 `TextAreaField`。
- 反向提示词默认折叠为单行虚线预览（点击展开），折叠状态按 `comfyui_prompt_collapsed:{scope}:{label}` 持久化，与 Go / React 版共享；折叠时下方标签块与 lint 徽标一并收起。
- 「翻译为英文」复用本地词典 + MyMemory / 百度 / 阿里云翻译链路，结果回填并落盘。
- **侧边栏贴边修复**：导航滚动区撑满侧栏 + 内容 12px 内边距，浮动滚动条落在右侧边距里、高亮左右各留 12px；折叠态图标栏图标居中。
- **侧边栏收起 / 展开动画**：0.3s `cubic-bezier(0.4, 0, 0.2, 1)` 宽度过渡（与原项目 CSS transition 一致），中途反向从当前宽度续接。


## Moss 生图 + 提示词分块 + TIPO 参数面板（S3.13）

- **Moss 生图页签**：新增第 16 个页签「Moss 生图」（生成组 Anima 之后，数字快捷键 1–8 不变），复刻 `moss-image.json`：UNET / CLIP（`moss_image`）/ VAE 模型栈、LoRA、正向提示词分块、TIPO 提示词优化、SkipLayerGuidanceDiTSimple、6 步 KSampler、SaveImage；默认 1024×1360，可选 ShowText|pysssss 输出优化后提示词预览；预设条、缺节点警告、Ctrl+Enter / Ctrl+S、LoRA 管理 `moss` 目标；参数存 `comfyui_moss_params`。
- **正向提示词 5 分块**：提示词 / 要求词 / 质量词 / LoRA 触发词 / 画师串，默认生图 / 高清修复 / Anima 生图 / Moss 生图可开关；合成预览（画师串 → LoRA 触发词 → 提示词 → 要求词 → 质量词，`, ` 拼接）；外部改动时提示同步 / 覆盖；转盘、词库、工作台、造型台、翻译、LoRA 触发词、送到高修均已接入。
- **TIPO 中文参数面板**：每个字段带中文标签 + 中文说明 + tooltip；15 项参数、6 个输出口中文标签、设备 / 长度中文下拉、跟随出图尺寸或自定义宽高、恢复默认、复制设置到其他工作流；默认生图 / 高修 / Anima / Moss 均可开启，各页签独立保存 `tipo`。
- **验证**：真实 ComfyUI 提交 `real_submit_moss`（1024×1360 + ShowText 文本）、`real_submit_default_tipo`（832×1216）通过；fmt / clippy / test 全绿（xyz-app 181 passed / 20 ignored）；截图对照（`.scratch/moss-shots`）并修复分块 / TIPO 在高修、Anima、默认生图的宽度与列布局；release exe 重建（105.7 MB）；E2E 54/54 全绿；Moss 页签内存实测（Moss 页签 22.8 MB WS / 79.0 MB Private（带分块 + TIPO 数据 16.2 / 77.1；对照默认生图 26.7 / 77.5））。
- 差异见 `docs/PORT_DIFF_AND_TODO.md` P2-173..P2-176。

## ResolutionSelector 统一生图宽高（S3.24）

- 默认生图 / 高清修复 / 多人工作流 / Anima 生图 / Moss 生图改用「宽高比 + 百万像素 + 倍数」三字段，由 ComfyUI `ResolutionSelector` 节点派生宽高；各比例选项旁直接显示对应宽×高，提示行与悬停尺寸表可查看全部 8 档比例尺寸。
- 旧宽高数据自动迁移到最近组合（如 832×1216→816×1216、1024×1344→1024×1360），参数保留 `width`/`height` 兼容旧接口与预设；多人画布尺寸随 ResolutionSelector 自动派生。
- 真实 ComfyUI 验证默认 / 高修 / 多人 / Anima 文生图与图生图 / Moss 六种出图尺寸全部等于派生值；截图对照 1600×1000 与 1100×700 深/浅色。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-188。

## ResolutionSelector 覆盖数据集 / 造型台 / NoobAI / XYZ（S3.25）

- 数据集 / 造型台 / NoobAI / XYZ 也改用「宽高比 + 百万像素 + 倍数」由 ComfyUI `ResolutionSelector` 派生尺寸；旧 `width`/`height` 数据读入自动迁移（如 832×1216→816×1216），参数保留 `width`/`height` 兼容旧接口；NoobAI 默认 816×1216（2:3 / 0.95 MP / 16）。
- 数据集表单、造型台弹窗、NoobAI 生图设置弹窗均改用共享分辨率控件；造型台画幅快捷改为 5 档比例；窄列显示精简标签；修复造型台弹窗窄屏裁切。
- XYZ 新增「宽高比 / 百万像素」尺寸轴（写 `resolution` 并同步宽高），旧宽度/高度轴仍可用；多人画布随分辨率同步并钳制最长边 2048。
- ComfyUI 缺 `ResolutionSelector` 节点时主应用全部生成入口（含 NoobAI 服务）自动回退旧宽高路径；真实 ComfyUI 验证数据集 / 造型台 / XYZ / NoobAI 全部通过，截图对照 1600×1000 与 1100×700 深/浅色。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-189。

## MOSS 场景换装核心 + 动作控制 + 文字特效（S3.26）

- Moss 生图页签新增「MOSS 场景换装」入口卡片与「动作控制（MOSSImageControl）」卡片：可启用/刷新插件数据、选择角色 / 母题 / 服装 / 单品 / 覆盖提示词 / 画面风格 / 输出模式 / 触发词，打开场景换装面板实时预览提示词并保存生成；可选姿势（搜索 / 系列筛选 / 缩略图分页）、三档姿势模式、对齐人物框、姿势强度与结束步占比、合成深度预览。
- 复用本机 `Comfyui-MOSS-Editorial` 插件 `/mossed/*` 接口，不复制插件代码、词库与素材；未安装插件时提示并保持原 MOSS 工作流。插件作者：灵冻不冻、辞雪沐春、Gia；许可 PolyForm Strict 1.0.0。
- 工作流接入 `MOSSEditorialBuilder`（跳过 TIPO / 分块）与 `MOSSImageControl`（仅精准深度 / 宽松深度且选了姿势时），出图链尾接文字特效 / 手写 / 水印层；选择深度模式时自动经 LoRA Manager 查找并加载 `moss_image_color_depth_control` 深度 LoRA。
- 文字特效页脚新增「Moss 渐变」按钮，把当前文字特效参数送入 Moss 生成（自动水印同样生效）。
- 真实 ComfyUI 0.50.0 静默提交 4 用例全部通过（无姿势 / 仅转画框 / 精准深度 + 自动深度 LoRA / 文字特效 + 自动水印，输出 448×592）；截图对照 1600×1000 与 1100×700 深/浅色。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-190。

## MOSS 完整五页面板 + 可视化画框编辑（S3.27）

- MOSS 场景换装面板扩展为「① 角色 / ② 服装 / ③ 场景 / ④ 画框布局 / ⑤ 姿势参考」五页 + 右侧常驻预览栏：角色作品列表 / 搜索 / 分页 / 收藏 / 锁定徽标 / 角色随机池；8 套版型 + 角色官方服装锁定 + 320 套服装库筛选 + LORA 服装触发词；场景筛选 / 搜索 / 画幅徽标循环 / 收藏 / 勾选随机池 / 点选规则；姿势筛选 / 分页 / 模式与强度 / 上次姿势记忆 / 合成深度预览。
- 画框布局页支持可视化 bbox 拖拽移动、拉角缩放、新增 / 删除人物 / 物体 / 文字框、编辑画面文字 / 中文描述 / 坐标 / 全局 summary，并写回带 `_ctx` / `_ctx_key` 的自定义画框；上下文变化自动重新融合。
- 右侧预览栏提供官方服装锁定、当前版型 / 单品、母题或姿势摘要、场景母题↔深度图切换、随机、复制提示词、触发词 / 覆盖提示词、实时提示词预览（词数 / 段数 / 问题）与立即生成。
- 真实 ComfyUI 0.50.0 静默提交 5 用例全部通过（含自定义画框 `MOSS 自定义标题`，输出 `moss-image_00069_.png`~`00073_.png` 均 448×592）；截图对照五页签 × 1600×1000 / 1100×700 深/浅色；E2E 54/54。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-191。

## 白昼模式 + 壁纸文字对比度修复（S3.23）

- 修复白昼模式开启壁纸后侧栏 / 顶栏 / 表单文字看不清：浅色壁纸模式表面不透明度下限提高到 80%、玻璃面板与面板同底，正文 / 次要文字改为更深的高对比色（`#1c1917` / `#44403c`），任意壁纸下文字对比度 ≥ 4.5:1。
- 深色壁纸模式遇到偏亮壁纸时自动叠加压暗柔化层（按壁纸亮度分位与实际表面透明度计算，已达标时不叠加）；DWM 标题栏取色复用同一合成结果。
- 壁纸面板的「面板不透明度」在浅色基底按 80% 可读下限显示与调节，并补充说明。
- 验证：截图对照用户壁纸与亮壁纸的浅 / 深色共 6 张（`.scratch/moss-shots/light-wallpaper*`、`theme-wallpaper-contrast`）；fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-187。

## 主题面板响应式布局 + 配色列宽修复（S3.22）

- 修复配色行溢出把 1080 弹窗撑到约 1225 的问题：配色列按精确宽度计算，双列填满弹窗、右侧不再有空白死区，标题栏 / 页脚 / 内容对齐。
- 窄窗口自适应：弹窗宽度随视口收缩（`min(1080, 视口宽 - 32)`），窄屏时主题库移到上方、配色单列，壁纸 / 基础页固定宽度控件与页脚自动收缩 / 换行，文字不再被裁切。
- 主题库加宽到 280、行高 48、次要文字 11px；截断的名称 / 元信息 / 输入值悬停显示完整文本。
- 验证：截图对照 1600×1000、1100×700、800×1000、361×1160 与壁纸 / 基础页；fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-186。

## 主题面板布局优化（S3.21）

- 主题弹窗加宽到 1080、内容高度上限提到 700，配色页在 1600×1000 下完整显示；配色行距 / 行高 / 标签宽度收紧对齐。
- 修复切换页签或重新打开面板时滚动位置串用导致顶部被裁切的问题（打开 / 切页签自动回到顶部）。
- 验证：截图对照；fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-185。

## 响应速度优化（S3.20）

- Civitai 示例图改请求 `width=2048` 变体（30 MB 原图降到 1.75 MB），下载与解码快一个数量级；纹理限尺寸移到后台线程，最长边上限 2048。
- LoRA 详情预加载下一张示例图、占位显示「加载中… / 加载失败」，示例列表与 metadata 缓存复用，减少每帧克隆与构建。
- 验证：fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-184。

## LoRA 详情示例图闪烁修复（S3.19）

- 修复 LoRA 详情里示例图一闪一闪：示例图只加载进入视口的项，超大图（如 4577×5460）在进入纹理缓存前等比缩到最长边 2560，纹理占用从 120.4MB 降到 48.6MB，不再触发 LRU 抖动。
- 验证：单测 + 截图对照；fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-183。

## 壁纸面板布局 + 毛玻璃修复（S3.18）

- 修复壁纸设置里「面板不透明度 72%」文字与滑块重叠；弹窗加高后壁纸页全部控件（含「主面板毛玻璃」勾选框）完整显示。
- 修复勾选「主面板毛玻璃（backdrop blur）」不生效：切换毛玻璃会重新生成模糊壁纸纹理，取消后恢复清晰。
- 验证：单测 + 截图对照（`.scratch/moss-shots/theme-wp-blur-on|off`）；fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-182。

## 本地壁纸上传修复（S3.17）

- 修复「主题 → 壁纸 → 本地图片」上传超过 2MB 失败（报 `request or response body error`）：壁纸路由不再受 axum 默认 2MB body 限制，按业务上限 20MB 校验。
- 文件选择器移除不支持的 `bmp`；新增 3MB / 5.76MB 壁纸上传回归测试（含真实 HTTP + reqwest 路径）。
- 验证：fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-181。

## TIPO 与分块联动 + nl_prompt 上移（S3.16）

- 打开「TIPO 提示词优化」自动开启「分块输入」：5 个分块（画师串 → LoRA 触发词 → 提示词 → 要求词 → 质量词）拼接为 TIPO 的 tags，旧数据加载时自动迁移；关闭期间外部改过正向提示词会同步合并而非覆盖。
- TIPO 面板的「自然语言提示（nl_prompt）」字段移到「TIPO 模型」下方，展开即见，并注明与正向提示词（tags）分开写。
- 验证：单测 + 截图对照；fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-180。

## LoRA 权重框修复 + 隐藏滚动条 + 交付流程（S3.15）

- **LoRA 权重数值框**：修复 `DragValue` 默认按钮尺寸与自带背景撑出卡片、盖住边框的问题，数值框（1.00 / 0.75）完整落在卡片内。
- **隐藏滚动条**：全局隐藏滚动条（不绘制、不占宽度），保留滚轮 / 触屏拖拽滚动。
- **交付流程**：`AGENTS.md` 明确「每次完成重构后生成 exe 到项目根目录 + commit + push 到 GitHub」，交接文档同步。
- 验证：截图对照；fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-178/P2-179。

## 断开连接遮罩 UI 修复（S3.14）

- **问题**：连接断开时遮罩只在半透明黑底上直接画文字和图标，没有卡片背景，文字透出下方表单、对比度低，图标压住表单内容。
- **修复**：对齐原项目 `.connection-overlay` / `.overlay-content`——`rgba(7, 10, 16, 0.85)` 全屏遮罩拦截底层交互；居中 500px 深色卡片（`#101722`、描边、圆角 16、40px 内边距、阴影）；48px 强调色图标 + 24px 白色标题 + 14px 副标题 + 左对齐 3 条说明（API 地址强调色加粗）；42px 高居中按钮行（重新连接 / 外部工具 / 修改 API 地址）；错误详情深色圆角框 + 红色等宽文案；卡片在模态弹窗之下，离线时「外部工具」弹窗仍可用。
- **验证**：截图对照 1600×1000 与 1100×700 深 / 浅色 6 张（`.scratch/moss-shots/offline`）；fmt / clippy / test 全绿；release exe 重建 105.7 MB；E2E 54/54 全绿。差异见 `docs/PORT_DIFF_AND_TODO.md` P2-177。

Go 版 exe 与 `data/` 原样保留在源项目 `F:\demo\comfyui-xyz-demo\`：

1. 关闭 Rust 版（`ComfyUI-XYZ-Web.exe`）；
2. 运行 `F:\demo\comfyui-xyz-demo\ComfyUI-XYZ-Web.exe`（或把 `run-exe.bat` 指回它）；
3. `data/` 无需迁移——两版字段兼容。

## 已知差异

见 `docs/PORT_DIFF_AND_TODO.md`（P2-1..P2-187）。均为视觉/交互近似（原生控件替代 Web 控件、无拖放上传、不内嵌视频/iframe、系统通知改为应用内 toast 等），不影响功能与数据契约。

> 2026-12-28 补丁（S3.4 + S3.5 + S3.6）：补齐任务队列面板、文字特效页签「多人/高清/Anima」按钮、转盘四目标应用、默认生图「送到高修」、Anima 注入文字特效、Ctrl+Enter/Ctrl+S 全局快捷键，以及全部生成页签的标签块与 lint 徽标（P2-101）；实机验证真实 ComfyUI 生成/中断/数据集队列与中文输入；修复 150% DPI 窗口尺寸换算与堆叠布局输出面板裁切。
