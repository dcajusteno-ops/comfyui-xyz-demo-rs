# 多人工作流 v2 使用规则（速查手册）

> 适用版本：`S3.74`（MOSS 式分层工作台 + 零串味两阶段 SDXL/NoobAI 分区引擎）。
> 不用构图模板、从零手写时，按本规则填入对应输入框即可稳定出图。

---

## 一、五个输入框各自填什么

| 输入框 | **只填这些** | **不要填这些** | 英文示例 |
|---|---|---|---|
| **画风与触发词**<br>（切模板不覆盖） | 质量词、画师串、LoRA 触发词、整体光影质感 | 人物特征、具体动作、场景道具 | `masterpiece, best quality, artist:ze_style, crisp lighting` |
| **共享场景与互动**<br>（人数 / 共同动作 / 景别） | 总人数、**两人共同做的事**、镜头景别、机位角度 | 单个角色的发色/衣服/发饰 | `2girls, yuri, sitting in cafe, face-to-face, upper body` |
| **背景环境**<br>（互补填充，不压角色） | 地点、时间、天气、光源、背景虚化 | 任何人物外貌、服装、人数词 | `cozy cafe interior, sunlit window, warm golden bokeh, wooden wall` |
| **角色特征**<br>（外貌 / 服装） | **仅当前角色**的 `1girl`/`1boy`、发色、发型、瞳色、服装、配饰 | 另一角色的特征、环境、多余人数词 | `1girl, crimson red hair, long wavy hair, amber eyes, white ruffled blouse, black ribbon` |
| **角色行为**<br>（朝向 / 姿态 / 表情） | **仅当前角色**的朝向、手部动作、身体倾斜、表情、眼神 | 发色/衣服、背景描述 | `facing right, smiling, leaning forward, holding teacup` |

> **一句话口诀**：
> **画风放前缀，人数互动放场景，纯环境放背景，长什么样放特征，正在干嘛放行为。**

---

## 二、四条防翻车铁律

1. **私有特征绝对不要写进共享框**
   只要发色、衣服、发饰写进了「共享场景」或「背景环境」，后段精修时就会同时作用在所有人身上，必然串味。
2. **互动场景一定要写“朝向词”**
   - 左侧角色行为填 `facing right`（面向右）
   - 右侧角色行为填 `facing left`（面向左）
   - 合影看镜头时，两边行为都填 `looking at viewer`
3. **人数词只在「共享场景」写总数**
   - 「共享场景」写 `2girls` / `1girl, 1boy` / `3girls`（引擎烘焙进单角色分区时会自动剥离这些总数词，防生出多余人物）。
   - 每个角色自己的「特征」框里只写 `1girl` 或 `1boy`。
4. **画框默认轻微重叠、贴画布外边**
   - 保持开启「自动全出血吸附」，引擎会自动吸附外边缘并把**外侧羽化归零**，消除木头画框/暗边。
   - 双人并排默认左右各占 `0..0.52` 和 `0.48..1.0`（直接点画布下方「均分2」即可）。

---

## 三、参数怎么调（极简速查）

| 参数 | 推荐默认值 | 什么时候改 |
|---|---|---|
| **画幅比例** | 双人 `4:3` / `16:9` | 三人 `16:9` · 四人 `21:9` · 单人 `2:3` |
| **分区锁位比例** `region_end` | **`0.65`** | 双角色 LoRA 推荐 **`0.65`**（更不串味）；光影割裂/接缝硬 → 调低到 **`0.50–0.55`** |
| **全局桥接强度** `bridge_strength` | **`0.00`**（实测最听话） | **亲吻/拥抱也优先保持 `0.00`**；仅当两人完全不互动且肢体难连时试 `0.10–0.15` |
| **分角色独立 LoRA 精修** | 关（常规约 `20–29s`） | **挂了 2 个及以上角色 LoRA 互串/变双胞胎时打开**（约 `38–45s`：Pass 1 仅挂画风构图 → Pass 2 各角色框单独挂专属 LoRA，Pass 1 自动排除角色 LoRA） |
| **内侧羽化** `feather` | **`48 px`** | 常规站/坐 `40–48` · 贴身拥抱/亲吻 `52–64` |
| **图层权重** `weight` | **`1.00`** | 某个角色总是画小/被忽略 → 把它调到 **`1.10–1.20`** |
| **LoRA 强度** | **`0.30–0.60`** | 画风 LoRA 超过 `0.85` 易过曝、崩脸 |

> 建议每次修改完复杂提示词后，点击底部 **「编译预览」**，看一眼每个分区实际下发的文本，确认没有混进对方的特征词。

---

## 四、三套直接能抄的骨架

### 骨架 A：双人日常互动（最稳入门）

- **画幅**：`4:3`（或 `16:9`）
- **调度**：`region_end = 0.65`、`bridge_strength = 0.00`、`auto_full_bleed = 开`
- **共享场景**：`2girls, sitting at wooden table, warm sunset light, upper body`
- **背景环境**：`cozy cafe interior, sunlit window, golden bokeh, soft curtains`
- **左侧角色（均分2）**
  - 特征：`1girl, black hair, long straight hair, red eyes, white shirt, black skirt`
  - 行为：`facing right, gentle smile, resting chin on hand`
- **右侧角色（均分2）**
  - 特征：`1girl, blonde hair, short bob, blue eyes, navy cardigan, yellow ribbon`
  - 行为：`facing left, shy blush, holding coffee cup`

### 骨架 B：强互动（亲吻 / 拥抱 / 额头相抵）

- **画幅**：`4:3` 或 `1:1`
- **调度**：`region_end = 0.65`、`bridge_strength = 0.00`（S3.74 实测双角色 LoRA 下比 `0.20` 更纯净且依然贴合亲吻）、内侧羽化 `56 px`
- **共享场景**：`2girls, yuri, kissing, face-to-face, embracing, cowboy shot, wooden desk`
- **背景环境**：`indoor room, wooden wall, window, natural lighting, shallow depth of field`
- **左侧角色**
  - 特征：`1girl, black hair, long straight hair, white blouse`
  - 行为：`facing right, eyes closed, gentle smile, kissing`
- **右侧角色**
  - 特征：`1girl, silver hair, wavy hair, blue hair ribbon, navy sailor uniform`
  - 行为：`facing left, eyes closed, blushing, kissing, hugging waist`

### 骨架 C：双人 + 前景道具（利用 `object` 层）

- **画幅**：`16:9`
- **左侧角色**（bbox 抬高留底部：`[0.0, 0.0, 0.85, 0.48]`）
  - 特征：`1girl, pink hair, twintails, white lace dress`
  - 行为：`holding teacup, cheerful smile`
- **右侧角色**（`[0.0, 0.52, 0.85, 1.0]`）
  - 特征：`1girl, silver hair, long hair, sky blue sundress`
  - 行为：`serene smile, sitting gracefully`
- **道具层**（`+ 道具`，`[0.64, 0.28, 1.0, 0.72]`，权重 `0.90`）
  - 描述：`tiered cake stand with macarons and strawberries, porcelain teapot, lace tablecloth`

---

## 五、常见问题急救表

| 看到的翻车现象 | 第一时间改这里 |
|---|---|
| **A 的衣服/发色/兽耳/瞳色跑到 B 身上** | 第一时间把 **`bridge_strength` 归零 (`0.00`)**、**`region_end` 升至 `0.65`**；检查「共享场景/背景」是否误写了某人的特征（双角色 LoRA 下不要用 `0.20` 桥接） |
| **两人上下堆叠、姿势扭曲** | 立即从 `9:16` 竖屏改用 **`4:3` 或 `16:9`**；确保两人分别写了 `facing right` / `facing left` |
| **动作或表情完全不听话** | 检查是否同时写了冲突词（如 `expressionless`+`smile`、`eyes closed`+`looking at partner`、`upper body`+`sitting on desk`），以及把自然语言短语（如 `Kiss your partner`）换成 Danbooru 标签（`kissing`, `hugging waist`, `breast grab`） |
| **两人各看各的、像贴纸拼在一起** | 左角色行为加 `facing right`，右角色行为加 `facing left`；或将 **`bridge_strength` 调到 `0.15–0.25`**、羽化升至 `56 px` |
| **多出第 3 个人 / 少了一个人** | 检查角色框里有没有误写 `2girls` / `3girls`；少人时把画幅拉宽（`4:3`→`16:9`）并把缺失角色的 **`weight` 调到 `1.15`** |
| **四周出现画框 / 中间有竖线接缝** | 确保勾选「自动全出血吸附」，负面词保留 `split screen, comic panel, border, frame`，并检查相邻角色框是否有 3–6% 的重叠 |
| **画面过曝、发灰、线条糊** | 检查 LoRA 强度（画风类降到 `0.30–0.50`），不要在「画风与触发词」和「背景」里重复堆雾化词 |
| **男女图生不出男生** | 展开「反向提示词」，删掉里面残留的 `1boy`、`male`、`boy` |
| **从零写完全没思路** | 先点顶部任意一个最接近构图的模板 → 再只替换角色的「特征」和「行为」→ 最后按需微调背景 |
