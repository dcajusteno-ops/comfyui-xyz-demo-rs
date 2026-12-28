# 全量功能测试报告（2026-12-28）

- 被测版本：`ComfyUI-XYZ-Web.exe`（105.3 MB，commit `7895718`，S3.8）
- 环境：Windows 11，150% DPI，1607×944 逻辑窗口；真实 ComfyUI 0.50.0（`127.0.0.1:8188`）；项目根真实 `data/`
- 结论：**通过**（自动化 584 + 54 全绿；16 页签 / 13 弹窗 / 12 扩展钩子截图全部产出且日志无 `error-boundary` / panic；实机交互 20 项全部符合预期）

## 1. 自动化测试

| 套件 | 结果 |
|---|---|
| `cargo test --workspace --offline` | 584 passed / 0 failed / 3 ignored（xyz-core 161、xyz-app 236、xyz-server 30、xyz-ui 29、xyz-media 16、xyz-platform 14、xyz-core 集成 11+9+8+6+6+5+4+1+1+1+1+1 等） |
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

## 4. 内存（release exe，本机实测）

| 场景 | WS | Private |
|---|---|---|
| 空数据目录启动（单文件 exe） | 15.0 MB | 81.2 MB |
| 真实 `data/` 启动（含 9.3 MB 壁纸） | 24.2 MB | 151.8 MB |
| 访问全部 16 页签并加载缓存后 | 292–311 MB | 292–311 MB |

- 真实数据启动比空数据多约 70 MB：壁纸解码 + 模糊纹理（9.3 MB 原图 → 4K 纹理 + 模糊副本）。
- 访问全部页签后常驻缓存：纹理 49 MB（全局 128 MB 预算内）、提示词词库 24k 条、Anima 词库 50k 条、NoobAI 数据、输出图 / 生成图纹理。
- 对比 Go + WebView2 基线（进程树 400–600 MB）仍显著更低。

## 5. 未覆盖 / 已知限制

- 百度 / 阿里云翻译真实密钥未验证（源项目无密钥）；MyMemory 当日配额耗尽——翻译工具仅验证 UI 与错误路径。
- 微软拼音候选窗组合输入未自动化验证（仅验证 Unicode 文本注入）。
- 造型台一键生图 / 连抽、数据集试跑、XYZ 顺序执行、多人 / 高修 / 三视图真实提交未在本轮重复执行（工作流构造由单测覆盖；默认生图、Anima、NoobAI 三条真实链路已实测）。
- 灯箱「图片管理」会打开系统浏览器（测试中触发一次，行为正常）。
- 本轮真实 ComfyUI 输出（可自行删除）：
  - `output/默认生图/2026-12-28/ComfyUI_00001_.png`
  - `output/NoobAI/2026-12-28/ComfyUI_00001_.png`
  - `output/Anima/`（此前 Anima 400 修复验证时生成）
