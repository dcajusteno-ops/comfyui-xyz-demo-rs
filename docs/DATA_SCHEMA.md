# 数据文件 Schema 与兼容契约

> 2026-12-26 · 来源：`data/` 实际文件、`internal/api/*.go`、`internal/noobai/{state,generation}.go`、`src/lib/{uiStateStore,theme,wardrobe/persist}.ts`
> 配套：[ROUTE_CONTRACT.md](./ROUTE_CONTRACT.md) · [ARCHITECTURE_DECISIONS.md](./ARCHITECTURE_DECISIONS.md)
> 原则：**Rust 版直接复用 `data/` 下全部文件，字段名/类型/语义与 Go 版一致；未知字段原样保留；写盘用原子写 + 备份 + 写队列；Go 旧版与 Rust 新版可交替读写同一份数据。**

---

## 1. 目录总览

```text
data/
├─ ui-state.json            前端持久化状态（服务端版 localStorage）
├─ prompts_state.json       提示词编辑器状态（我的词条/收藏/最近/模板）
├─ notes.json               记事本
├─ launcher-tools.json      外部工具启动器清单（JSON 数组）
├─ wildcards/               通配符词库（styles/lighting/camera/quality.txt）
├─ wildcards_state.json     通配符词库 revision
├─ theme/wallpapers/        壁纸（内容 SHA256 命名）
├─ icons/                   启动器提取的图标缓存（<md5>.png）
├─ backups/                 写前备份（同文件 5 分钟一次、保留 30 份）
├─ window-state.json        窗口尺寸记忆
├─ moss_layout_presets.json MOSS 画框布局内置构图模板（运行时可编辑，S3.46）
├─ noobai-state.json        NoobAI 用户状态（按需生成）
├─ noobai-settings.json     NoobAI 面板设置（按需生成）
├─ noobai-generation.json   NoobAI 生图设置（按需生成）
└─ .trash-images/           dev 图片管理器回收站（TS 版；Go 版走 Windows 回收站）
```

> 所有 JSON 写盘格式：两空格缩进、不转义 HTML、无尾随换行；写前备份到 `backups/`（同文件 5 分钟内只留一次、保留 30 份）；按文件串行写队列。

---

## 2. `data/ui-state.json`

```json
{
  "revision": 123,
  "data": {
    "comfyui_active_tab": "default",
    "comfyui_default_params": { "...": "..." },
    "comfyui_xyz_theme_library": { "version": 2, "activeThemeId": "...", "themes": [], "captionMode": "wallpaper", "windowChrome": {} }
  }
}
```

- 顶层：`revision`（int，每次写 +1）、`data`（对象）。
- `PUT /api/ui-state`：`{entries:{key: value | null}}`，`null` 删除该 key；key 非空且 ≤120 字符；逐 key 合并；2 MB 上限。
- `DELETE /api/ui-state`：清空 `data`，revision +1。
- 窗口外观（`POST /xyz/window/appearance`）也写这个文件的 `comfyui_xyz_window_appearance` 键，与 ui-state 共用同一写队列。
- `DSH_E2E=1`：全内存态，不读写文件。

### 2.1 已使用的 key（来自源码 grep + 实际数据）

| key | 内容 | 写入方 |
|---|---|---|
| `comfyui_active_tab` | 当前页签 id | `AppContext.tsx` |
| `comfyui_options` | `/object_info` 解析后的选项（checkpoints/samplers/…） | `useParams.ts` |
| `comfyui_default_params` | 默认生图参数 | `useParams.ts` |
| `comfyui_multi_params` | 多人工作流参数（含 characters/canvas） | `useParams.ts` |
| `comfyui_highres_params` | 高清修复参数 | `useParams.ts` |
| `comfyui_anima_params` | Anima 生图参数 | `useParams.ts` |
| `comfyui_anima_composer` | Anima 词库拼接台状态 | `useAnimaComposer.ts` |
| `comfyui_workbench` | Anima 工作台状态 | `useAnimaComposer.ts` |
| `comfyui_wardrobe_state` | 造型台状态（appearanceFollow/applyMode/baseProb/breastSize/disabledSections/drySkin/duoRoleFill/extraBody…） | `lib/wardrobe/persist.ts` |
| `comfyui_wardrobe_favorites` | 造型台收藏 | 同上 |
| `comfyui_wardrobe_presets` | 造型台预设 | 同上 |
| `comfyui_wardrobe_outfits` | 造型台服装 | 同上 |
| `comfyui_wardrobe_generation` | 造型台生图设置 | `lib/wardrobe/generation.ts` |
| `comfyui_wd14_params` | WD14 单图参数 | `useTagging.ts` |
| `comfyui_wd14_tab` | WD14 子标签 | 同上 |
| `comfyui_wd_tags` | WD 结果文本 | 同上 |
| `comfyui_cl_single_params` | CL 单图参数 | 同上 |
| `comfyui_cl_batch_params` | CL 批量参数 | 同上 |
| `comfyui_wd_batch_params` | WD 批量参数 | 同上 |
| `comfyui_xyz_target` | XYZ 目标模板 | `useXyz.ts` |
| `comfyui_xyz_axes` | XYZ 轴配置 | 同上 |
| `comfyui_xyz_wheel` | 幸运大转盘状态（扇区/结果/历史/锁定） | `LuckyWheelPanel.tsx` |
| `comfyui_xyz_theme_library` | 主题库（version/activeThemeId/themes/captionMode/windowChrome） | `lib/theme.ts` |
| `comfyui_xyz_window_appearance` | 窗口外观（dark/captionColor/textColor/borderColor） | `window.go` / 前端 |
| `comfyui_xyz_welcome_seen` | 欢迎弹窗已读 | `WelcomeModal.tsx` |
| `comfyui_sidebar_groups` | 侧栏折叠的组 id 列表 | `AppSidebar.tsx` |
| `comfyui_lora_sidebar_collapsed` | LoRA 文件夹树折叠路径 | `FolderSidebar.tsx` |
| `comfyui_presets` | 参数预设 `{presets:[...]}` | `usePresets.ts` |
| `comfyui_dataset_run` | 数据集运行状态（断点/队列） | `useDatasetRun.ts` |
| `comfyui_notifier` | 完成提醒设置 | `useNotifier.ts` |
| `comfyui_translation_settings` | 翻译设置 | `PromptEditorDialog.tsx` 等 |
| `comfyui_mobile_gen_params` | 手机生图表单 | `MobileGenPanel.tsx` |
| `comfyui_moss_params` | Moss 生图参数（`MossGenerationParams`：基础参数 + `modelStack`（unetName/weightDtype/clipName/clipType/clipDevice/vaeName）+ `skipLayer`（enabled/doubleLayers/singleLayers/startPercent/endPercent）+ 可选 `promptBlocks` / `tipo` / `editorial`） | `screens/moss.rs`（Rust 新增） |

> 另有 `comfyui_xyz_theme_cache`（仅 localStorage，供 `index.html` 首帧预绘制，不写服务端）与旧键 `comfyui_xyz_theme`（一次性迁移到主题库）。Rust 版需保留同样的迁移/缓存语义。

### 2.2 Rust 新增的可选参数键（向后兼容）

- `comfyui_default_params` / `comfyui_highres_params` / `comfyui_multi_params` / `comfyui_anima_params` / `comfyui_moss_params` 内的以下可选键（缺省不写、旧数据可读）：
  - `resolution`（S3.24）：`{aspectRatio, megapixels, multiple}` —— ComfyUI `ResolutionSelector` 参数；`aspectRatio` 为 8 档字符串之一（`1:1 (Square)` / `2:3 (Portrait Photo)` / `3:2 (Photo)` / `3:4 (Portrait Standard)` / `4:3 (Standard)` / `9:16 (Portrait Widescreen)` / `16:9 (Widescreen)` / `21:9 (Ultrawide)`），`megapixels` 0.10–16.00（步进 0.01），`multiple` 8–128（步进 4，默认 16）。`width`/`height` 仍保留并同步为派生结果（旧数据读入时按最近组合迁移，如 832×1216→2:3/0.95/16→816×1216）；`comfyui_multi_params` 的 `canvasWidth`/`canvasHeight` 同步派生值。
  - `dataset`（`comfyui_dataset_params`）的 `anima.resolution` / `sdxl.resolution`、造型台（`comfyui_wardrobe_generation`）的 `params.resolution`、NoobAI（`data/noobai-generation.json`）顶层 `resolution` 与 XYZ 轴（`resolutionAspect`/`resolutionMegapixels` 生成时写入目标 `resolution` 并同步 `width`/`height`）在 S3.25 同样接入该结构：旧数据无 `resolution` 时按旧 `width`/`height` 用 `from_legacy_size` 迁移（dataset/wardrobe 读入即迁移并同步宽高；造型台最长边钳制 4096；NoobAI 8 倍数半上取整、边长 256–2048，默认 `816×1216` + `2:3 / 0.95 / 16`；XYZ 旧 `width`/`height` 轴清空 `resolution` 回退字面量）。兼容性：旧 Go 客户端忽略 `resolution` 字段，再次保存时会丢失该字段并按 `width`/`height` 重新迁移，不损坏数据。
  - `promptBlocks`：`{enabled, prompt, requirement, quality, loraTriggers, artists}`（正向提示词 5 分块；`positivePrompt` 仍是唯一出图依据，分块编辑后由 Rust 按「画师串 → LoRA 触发词 → 提示词 → 要求词 → 质量词」以 `, ` 拼接写回 `positivePrompt`）。
  - `tipo`：`{enabled, tipoModel, format, nlPrompt, banTags, temperature, topP, minP, topK, tagLength, nlLength, seed, randomizeSeed, device, output, sizeMode, width, height}`（TIPO 节点参数，每个工作流各自保存；「复制设置到其他工作流」写入其余三个生成页签）。
  - `editorial`（S3.26，`comfyui_moss_params`）：`MossEditorialParams`（camelCase）`{enabled, character, motif, costume, item, overridePrompt, characterPool, characterWork, scenePool, loraOutfitTriggers, outputMode, layoutData, artStyle, triggerInput, poseId, poseMode, poseAlignBox, poseStrength, poseEndPercent}` —— 默认 `enabled=false`、`character="miku"`、`motif="moss_cyborg_neon_eye"`、`costume="自动（跟随母题）"`、`outputMode="MOSS画框JSON"`、`artStyle="跟随母题（默认）"`、`poseMode="精准深度"`、`poseStrength=0.85`、`poseEndPercent=0.65`、`poseAlignBox=false`、随机池 `"关闭"`。`layoutData` 保存 `/mossed/layout` 的画框布局 JSON（`MossLayout`：`motif_id`/`motif_zh`/`char_key`/`aspect`/`canvas`/`meta`/`palette`/`summary`/`items`；`items` 每项 `{id, label, caption, bbox:[y1,x1,y2,x2], text?}`，`label` 为 `character`/`object`/`text`，`text` 仅文字框且空串不写；写回时附 `_ctx_key`（`motif|char|aspect|costume|item|lora|pose_id|pose_mode|art_style`）与 `_ctx {motif, char, costume, item, lora}`，上下文变化时应用自动清空旧画框并重新融合）。数据来自本机 Comfyui-MOSS-Editorial 插件 `/mossed/*` 接口（收藏/随机池/角色服装锁定/画幅覆盖由插件 `user_*.json` 管理，应用仅通过 `/mossed/favs|pick|charoutfit|motif/aspect` 读写），Rust 不复制插件代码、词库、深度图或缩略图（插件作者：灵冻不冻、辞雪沐春、Gia；许可 PolyForm Strict 1.0.0，禁止商业使用、二次包装与再分发）；未安装插件时 `enabled=false` 保持原 MOSS 工作流。
- 提示词折叠 key：`comfyui_prompt_collapsed:{scope}:{label}`，`scope` 扩展 `moss`（`moss:提示词` / `moss:要求词` / `moss:质量词` / `moss:LoRA 触发词` / `moss:画师串` / `moss:反向提示词`），默认/高修/Anima 的 5 个分块沿用同一规则（`default:提示词`、`highres:画师串`、`anima:质量词` 等），布尔值，反向默认折叠、其余默认展开。
- 预设：`comfyui_presets` 内可含 `target: "moss"` 的 Moss 预设（快照为 `MossGenerationParams` JSON）。
- `dataset` / `sheet` / `wardrobe` 参数保存时清空 `tipo` 与 `promptBlocks`（这些工作流不接 TIPO / 分块）。

---

## 3. `data/prompts_state.json`

```json
{
  "revision": 12,
  "favorites": ["custom-..."],
  "recents": ["custom-..."],
  "customEntries": [
    { "id": "custom-...", "source": "我的词库", "category": "…", "subcategory": "", "scope": "default", "text_en": "…", "text_zh": "…" }
  ],
  "templates": []
}
```

- `GET /api/prompts` 缺文件时返回 `{revision:0, favorites:[], recents:[], customEntries:[], templates:[]}`。
- `POST /api/prompts`：`baseRevision` 可选；只接受 `favorites/recents/customEntries/templates` 四个数组字段（非数组忽略）；revision +1；冲突 409 `Prompts state was modified in another window` + `revision` + `data`。
- 实际数据：`customEntries` 7,002 条、`favorites` 5、`recents` 78（2026-12-26 快照）。

---

## 4. `data/notes.json`

```json
{
  "revision": 93,
  "notes": [
    { "id": "fbwvowu554t", "title": "…", "content": "…", "updatedAt": 1790316104294, "tags": ["…"], "images": ["data:image/jpeg;base64,…"] }
  ]
}
```

- `NoteItem`：`id`、`title`、`content`、`updatedAt`（ms）、可选 `tags?: string[]`、`images?: string[]`（压缩后的 data URL，最长边 400px JPEG，上限 6 张）。
- `POST /api/notes`：`{notes:[...], baseRevision?}`；`notes` 非数组 → 400 `payload.notes must be an array`；冲突 409 `Notes were modified in another window` + `revision` + `data`；revision +1。

---

## 5. `data/launcher-tools.json`

- **顶层是 JSON 数组**（不是对象）：
```json
[
  { "id": "uuid", "name": "图片查看器", "path": "F:\\demo\\…\\desktop-app.exe", "icon": "data:image/png;base64,…", "args": "" }
]
```
- 字段：`id`（uuid v4）、`name`、`path`（本地路径或 `http(s)://` 网址）、`icon`（data URL 或内置图标名）、`args`（空白切分）。
- 启动：`.bat/.cmd/.html/.htm/.url` 走 `cmd.exe /c start "" target args...`；其余直接 `Command::new(target).args(args)`；工作目录为目标父目录；仅 spawn。
- 图标提取：PowerShell `System.Drawing` 提取 `.exe` 关联图标到 `data/icons/<md5(path)>.png` 并返回 data URL。

---

## 6. `data/wildcards/` 与 `wildcards_state.json`

- 词库文件：`styles.txt`、`lighting.txt`、`camera.txt`、`quality.txt`（顺序固定）。
- `wildcards_state.json`：`{ "revision": 2, "files": { "styles": 2 } }`（每个词库独立 revision）。
- exe 布局首次运行：若 `public/wildcards` 不存在，把内嵌 `wildcards/*.txt` 播种到 `data/wildcards/`（已存在不覆盖）。
- `POST /xyz/wildcards`：`{name, content, baseRevision?}`；未知词库 400 `未知词库「name」`；缺 content 400 `缺少 content 字段`；冲突 409 `词库已在其它窗口被修改，请刷新后重试` + `revision`。
- `/wildcards/<name>.txt`：优先 `data/wildcards`（dev 为 `public/wildcards`），缺失回退内嵌。

---

## 7. `data/theme/wallpapers/`

- 文件名：`<sha256>.<ext>`（ext ∈ png/jpg/jpeg/webp/gif/avif，由 MIME 白名单推导，不信任客户端文件名）。
- 上传：multipart，字段 `image` 或首个 `image/*` 段；1 B–20 MB；重复内容同 ref 幂等。
- 服务：`GET/HEAD` 支持 Range；`Cache-Control: private, max-age=31536000, immutable`；`DELETE` 删除。
- ui-state 只存引用（`wallpaper.url` 等），不塞 base64。

---

## 8. `data/window-state.json`

```json
{ "width": 2582, "height": 1550 }
```

- 每 2 秒采样窗口矩形，变化即原子写；最小化（坐标 -32000）跳过；加载时按主屏 95%/92% 钳制，最小 1100×700。

---

## 8.1 `data/moss_layout_presets.json`

MOSS 画框布局编辑器的「构图模板」数据文件（S3.46 数据化，S3.47 扩充，可运行时编辑，无需重新编译）。

```json
{
  "version": 1,
  "presets": [
    {
      "label": "男女传教士（NSFW）",
      "nsfw": true,
      "category": "男女",
      "suggested_aspect": "4:3",
      "summary": "单张完整的……插画，非分镜、非多宫格、非拼图。……",
      "bg_caption": "背景物体框描述（铺满画布）",
      "chars": [
        { "caption": "人物框描述（{CHAR_A} 自动替换为已选角色）", "bbox": [0.02, 0.16, 0.82, 0.86] }
      ]
    }
  ]
}
```

- 字段：`label` 模板名（显示在按钮上）；`nsfw` 是否为成人向模板；`category` 可选分类名（缺省时按 `label` 前缀与 `nsfw` 自动归类：`单人` / `双人` / `三人+` / `男女` / `女女` / `男男` / `成人向`）；`suggested_aspect` 推荐画幅（`1:1` / `4:3` / `3:4` / `16:9`）；`summary` 全局 summary；`bg_caption` 背景框描述；`chars[]` 人物框列表（`caption` 支持 `{CHAR_A}`/`{CHAR_B}`/`{CHAR_C}` 占位符，`bbox` 为归一化 `[y1, x1, y2, x2]`，左上原点）。
- 当前内置 142 套：7 套普通（单人/双人/三人+）+ 135 套 NSFW（男女 66 套、女女 69 套，含假阳具/双头假阳具/跳蛋按摩棒等玩具、角色扮演、多场所与高潮/射精系列）。
- 加载：桌面端按 `data/moss_layout_presets.json` 的 `mtime + 文件大小` 缓存，文件新增/修改后重新打开画框布局面板即生效；文件缺失或解析失败时回退到编译期内置默认（`include_str!` 同一份文件）。
- 约束：`label` 非空、`chars` 非空才会显示；`nsfw=true` 的模板请确保 `caption`/`summary` 明确标注成年角色。

---

## 8.2 `data/multi_layout_presets.json`

多人工作流 v2 的「构图模板」数据文件（S3.59 引入，S3.68 重写为 v2 schema，S3.86 加入从 MOSS 复制的 135 套 NSFW 模板，S3.87 优化适配质量与模板栏 UI；运行时可编辑并热重载）。

```json
{
  "version": 2,
  "presets": [
    {
      "label": "男女传教士（NSFW）",
      "category": "NSFW·男女",
      "suggested_aspect": "4:3",
      "summary": "1girl, 1boy, hetero, couple, missionary, vaginal, on bed, ..., cowboy shot, sex, moaning, open mouth, legs up, penis, pussy",
      "background": "bedroom, large bed, messy white sheets, ..., soft bokeh",
      "negative_prompt": "worst quality, ..., extra person, 2girls, ..., 2boys",
      "items": [
        {
          "kind": "character",
          "name": "男性角色",
          "prompt": "1boy, short messy hair, nude, muscular, penis",
          "action": "on top, missionary, leaning forward, hands on bed, looking at partner, dominant",
          "bbox": [0.0, 0.0, 0.52, 1.0],
          "weight": 1.0,
          "feather": 52
        },
        {
          "kind": "character",
          "name": "女性角色",
          "prompt": "1girl, long hair, hair spread on pillow, nude",
          "action": "lying on back, spread legs, gripping sheets, head back, blush, parted lips, looking at partner, legs up",
          "bbox": [0.48, 0.0, 1.0, 1.0],
          "weight": 1.0,
          "feather": 52
        }
      ]
    }
  ]
}
```

- 字段：`label` 模板名；`category` 分类（缺省时按角色数自动归为 `单人` / `双人` / `多人`）；`suggested_aspect` 推荐画幅（套用时自动同步画布比例）；`summary` 共享场景/互动英文 Danbooru 标签（全局生效，分区下发时自动剥离人数词）；`background` 背景环境标签；`negative_prompt` 负向词（非空时覆盖当前负向）；`items[]` 图层（`kind` 为 `character` / `object` / `background`，`prompt` 外貌服饰、`action` 姿态表情，`bbox` 为归一化 `[y1, x1, y2, x2]`，`weight` 0–2，`feather` 0–128 像素）。
- 当前内置 153 套：18 套常规（`女女` 6 / `双人` 3 / `男女` 3 / `多人+` 3 / `单人` 2 / `氛围道具` 1）+ 135 套从 `data/moss_layout_presets.json` **复制适配**的 NSFW 模板（`NSFW·男女` 66 套 / `NSFW·女女` 69 套；标签沿用 MOSS 的 `（NSFW）` 后缀，文案与画框为独立副本，不读取 MOSS 文件）。
- NSFW 适配规则（S3.86 引入，S3.87 优化）：
  - MOSS 中文描述改写为多人工作流可用的英文 Danbooru 标签（`summary` / `background` / 角色 `prompt` / `action`），角色 `prompt` 不保留 `{CHAR_A}`/`{CHAR_B}` 占位符；`NSFW·男女` 负向不含 `1boy`/`male`，`NSFW·女女` 负向保留 `1boy, male` 并补 `3girls`。
  - **按体位方向自适应分区**：上下叠放体位（传教士、骑乘/背面骑乘、口交、69、胸交、指交/舔阴、骑脸、抱立、俯卧压身、床上缠绵等）使用上下整宽行 `[0,0,0.52,1]` / `[0.48,0,1,1]`；并排体位（后入跪姿/站立后入/扶桌/抵墙/镜子前/洗手台/侧卧/素股/互相自慰等）使用左右整高列 `[0,0,1,0.52]` / `[0,0.48,1,1]`（按 MOSS 人物框描述的上/下/左/右/前方关键词优先，其次几何关系），`feather=52`；引擎 `is_stacked_char_row` 识别上下整宽行，lint 不误报 `CrushedCharBox`，`lift_chars_above_bottom_props` 不把 52% 行高展开为全高。
  - **显式行为/性征标签补强**：插入体位补 `sex, moaning, open mouth`，传教士补 `legs up`，男女插入补 `penis, pussy`，女女插入/假阳具补 `pussy, dildo`；非插入性行为按需补 `penis` / `pussy` / `dildo`（口交/胸交/足交/素股/自慰/颜射等）；男性插入时 `shirtless` 改 `nude`（衣着场景改 `pants down`/`towel slipping`/`swim trunks down`）并加 `penis`；把会把脸拉近的 `arms around partner's shoulders` 改为 `gripping sheets`。
  - **角色名按性别/分类固定**：`NSFW·男女` 按 `1boy`/`1girl` 命名 `男性角色` / `女性角色`（修正 19/39/62 号 MOSS 预设原框 C0 为女性导致的错位）；`NSFW·女女` 为 `女性角色 A` / `女性角色 B`。
- 加载：`load_multi_layout_presets` 优先读 `data/multi_layout_presets.json`，文件缺失或解析失败回退编译期内置默认（`include_str!` 同一份文件）；桌面端按 `mtime + 文件大小` 热重载。

---

## 9. NoobAI 持久化（`data/noobai-*.json`）

### 9.1 `noobai-state.json`（`internal/noobai/state.go`）

```json
{
  "active_outfit": "",
  "overrides": { "top": "", "bottom": "" },
  "char_favorites": [], "artist_favorites": [], "outfit_favorites": [], "scene_favorites": [],
  "recent_chars": [], "recent_artists": [], "recent_outfits": [], "recent_scenes": [],
  "ui": {}
}
```

### 9.2 `noobai-settings.json`

字段（snake_case）：`nsfw_level`、`seed`、`tag_cap`、`base_prob`、`quality_profile`、`extra_body`、`outfit_style`、`appearance_follow`、`role_pick`、`scene_pick`、`pick_pool_mode`、`pick_pool_ids`、`appearance_mode`、`negative_profile`、`negative_extra`、`rating_tag`、`outfit_prob`、`avoid_repeat`、`artist_pick`、`artist_style`、`selected_artists`、`force_artist`、`artist_scope`、`selected_roles`、`weights_json`、`lock_fields`、`disabled_sections`。

### 9.3 `noobai-generation.json`

字段：`checkpoint`、`width`、`height`、`resolution`（可选 `{aspectRatio, megapixels, multiple}`，S3.25）、`steps`、`cfg`、`sampler`、`scheduler`、`seed`、`hires_enabled`、`hires_scale`、`hires_steps`、`hires_denoise`、`hires_sampler`、`negative_extra`、`repeat`、`loras: [{...}]`。

> 默认值（S3.25 起）：`width=816`、`height=1216`、`resolution={"aspectRatio":"2:3 (Portrait Photo)","megapixels":0.95,"multiple":16}`；旧文件无 `resolution` 时按 `width`/`height` 迁移（256–2048 夹取、8 倍数吸附）。

> 生图任务 `genJob` 是内存态（`id/status/message/total/done/index/prompt/negative/seed/images/error/prompt_id/progress_*`），不落盘；输出目录 `output/NoobAI/<日期>`。

---

## 10. 兼容性检查清单（Rust 实现时逐条验证）

- [ ] `ui-state.json`：GET/PUT/DELETE 语义、revision 递增、null 删除、key ≤120、2 MB 上限、备份 30/5min、`DSH_E2E=1` 内存态。
- [ ] `prompts_state.json`：四数组字段、revision、409 冲突结构。
- [ ] `notes.json`：`notes` 数组、`baseRevision`、409 冲突结构、`tags`/`images` 透传。
- [ ] `launcher-tools.json`：顶层数组、uuid、图标 data URL、启动语义。
- [ ] `wildcards`：播种、revision、409 文案、`/wildcards/<name>.txt` 优先级。
- [ ] `theme/wallpapers`：SHA256 命名、MIME 白名单、Range、immutable。
- [ ] `window-state.json`：尺寸记忆/钳制/最小化跳过。
- [ ] `noobai-*.json`：字段名/默认值/未知字段保留。
- [ ] Go 版与 Rust 版交替读写同一份 `data/`，字段/文件字节级对比通过（除时间戳/备份）。
