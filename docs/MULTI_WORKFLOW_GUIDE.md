# 多人工作流 v2 使用规则（速查手册）

> 适用版本：`S3.87`（MOSS 式分层工作台 + 单步 Pass 1 分区负向隔离 SDXL/NoobAI 分区引擎 + 135 套按体位自适应分区的 NSFW 构图模板）。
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
| **全局桥接强度** `bridge_strength` | **`0.00`**（实测最听话） | **亲吻/拥抱优先保持 `0.00`**；紧抱导致手臂/手掌被中线吞掉时，试 **`0.10–0.15`** |
| **分角色独立 LoRA 精修** | **关（默认推荐）** | **实测关闭此项、保持双角色 LoRA `0.65` 在 Pass 1 配合分区负向隔离（~31 s），还原度远高于两步精修且快一倍**；两步精修仅作实验开关（Pass 1 剔除角色 LoRA 易退化为通用脸且耗时翻倍 ~65 s） |
| **内侧羽化** `feather` | **`48 px`** | 常规站/坐 `40–48` · 贴身拥抱/亲吻 `52–64` |
| **图层权重** `weight` | **`1.00`** | 某个角色总是画小/被忽略 → 把它调到 **`1.10–1.20`** |
| **LoRA 强度** | 画风 **`0.30–0.45`** · 角色 **`0.65`** | 双角色叠加时字符 LoRA ≥ `0.80` 易互相抢脸/串耳；画风 LoRA 缺席会发平线粗 |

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
| **拥抱时手臂/手掌消失** | 仅在共享场景写 `hugging` 不够：在两边角色的「行为」框**显式写明手放哪**（如 `arms around partner's waist, hand on back` / `hand on shoulder`），并在负向加 `missing arms, missing hands`；仍偏紧时将 `bridge_strength` 调至 **`0.10–0.15`** |

---

## 六、跨作品 SDXL LoRA 批量实测总结（2027-01-02）

> 测试范围：从本地 SDXL LoRA 库（924 个）按 `.metadata.json` 真实触发词跨作品抽取 4 组反差女角色（8 名角色）+ 随机场景 + 随机互动（`catTowerNoobaiXL_chenkinnoobV12` + `zhe_style 0.35` + 双角色 LoRA 各 `0.65` + `24` 步 + `1152×864` + **S3.84 单步 Pass 1 分区负向隔离**）。实测图像与脚本留存于 `.scratch/batch_sdxl/` 与 `.scratch/solo_ref/`。

### 6.1 实测表现

- **刻晴 × 流萤**（阳光咖啡馆 · 对坐牵手，`39.2 s`）：高度还原（紫发锥髻/菱形发夹 vs 灰发青金发带/发光绿羽/黄领巾），十指相扣双手完整，零串味。
- **星见雅 × 守岸人**（雨夜霓虹街 · 共伞步行，`39.7 s`）：高度还原（高耸黑狐耳/半编发/绿外套 vs 白蓝双色头纱/蓝蝶/声痕礼服），零狐耳/头纱串味。
- **花火 × 知更鸟**（星空天台 · 贴脸拥抱，`40.6 s` → 补手部动作复测 `37.1–40.5 s`）：角色高度还原（狐面红和服 vs 光环羽翼礼服），零串味；**初测暴露无手问题，补齐显式手臂/手部描述后双手恢复完整**。
- **椿 × 中野二乃**（夕阳樱花 · 额头相抵 / 牵手，`40.9 s` / `48.8 s`）：**失败案例（已复测确认根因）**，初测把二乃画成黑发少年，复测变成单人二乃牵画外木门。

### 6.2 暴露的 5 类典型问题与避坑规则

| # | 问题现象 | 实测根因 | 可执行对策 |
|---|---|---|---|
| **1** | **紧抱/互动时手臂与手掌消失**（如花火×知更鸟初测、星见雅×守岸人右手偏弱） | `action` 只写了表情/朝向、未描述手臂位置；叠加胸口紧贴中线重叠带、`bridge = 0.0` 时手臂被接缝吞掉 | ① 双方 `action` **显式写明手放哪**（如 `arms around partner's waist, hand on back`、`hand on shoulder`）；② 负向补充 `missing arms, missing hands`；③ 紧抱互动可把 `bridge_strength` 调至 **`0.10–0.15`**（实测 `0.15` 手臂最自然且不串服饰） |
| **2** | **强 CP / 男主互动偏置导致女角色变男主**（椿 × 二乃初测） | `椿` LoRA 训练集存在大量“黑发男主（漂泊者）+ 椿”额头相抵构图；叠加给二乃写了 `black cloak` 与 `close up`，强行激活了男主偏置 | ① 避免给另一角色叠加强男主关联服装词（如 `black cloak`、`hood`）；② 强 CP 偏置 LoRA 避开极近特写 `close up`；③ 明确写 `1girl` 与高辨识度发色/发饰 |
| **3** | **单人 POV 偏置导致另一角色被挤出画外**（椿 × 二乃复测） | 去掉 `black cloak` 后，同种子下 `two side up` + 牵手词触发了二乃 LoRA 的“单人牵镜头外手”构图偏置，左侧角色被吞成木门 | 遇此类 LoRA 可略微提高 `region_end` 至 **`0.68–0.70`**、提高缺失角色权重至 **`1.10–1.20`**，或直接更换种子 |
| **4** | **局部瞳色随环境光轻微偏移**（刻晴金褐、星见雅金黄、知更鸟夜空下偏蓝） | 强暖光（夕阳/咖啡馆）或冷夜空光影在后段 `0.65–1.0` 全局融合阶段染色了虹膜 | 如对瞳色极其敏感，可将 `region_end` 略升至 **`0.68`**，或给瞳色加轻权重如 `(purple eyes:1.15)`（注意不要超过 `1.2` 以免发假） |
| **5** | **两步精修反而降低角色还原度**（`Queen × XingMeng` 对比单人基准验证） | Pass 1 剔除角色 LoRA 后底模先画出通用萌妹脸，Pass 2 人脸小框 `denoise=0.50` 改不回姬发、腮红线、心形铃铛等特征，且耗时翻倍（`~65 s`） | **默认保持关闭两步精修**，使用 **单步 + Pass 1 分区负向隔离 + 双角色 LoRA `0.65`**（`~31–41 s`）；并确认画风 LoRA（如 `zhe_style 0.35–0.40`）与画师词处于启用状态 |

### 6.3 推荐默认起手配置

- **模式**：单步 + Pass 1 分区负向隔离（关闭两步精修）
- **LoRA**：画风 `0.35–0.40`（必填，否则裸底模线条粗平）+ 双角色各 **`0.65`**
- **调度**：`region_end = 0.65`（瞳色/身份易漂移时 `0.68`），`bridge_strength = 0.00`（紧抱吞手时 `0.10–0.15`），`auto_full_bleed = 开`
- **采样**：`steps = 24–26`、`cfg = 5.5`、`euler_ancestral`、`simple`、`1152×864`
- **负向必带**：`extra person, 3girls, split screen, comic panel, frame, border, missing arms, missing hands, black bars, letterbox`

---

## 七、NSFW 构图模板（复制自 MOSS，S3.86 引入 / S3.87 优化）

- **入口**：构图模板栏的 `NSFW·男女 66` 与 `NSFW·女女 69` 两个分类页签（共 135 套，均为成年虚构角色；JSON 标签沿用 MOSS 的 `（NSFW）` 后缀，与 MOSS 原预设各自独立，不读取 `moss_layout_presets.json`）。
- **模板栏布局（S3.87）**：标题与右侧按钮（`一键填充` / `使用规则` / `刷新`）独占一行，分类页签换到第二行并自动换行，`NSFW·女女` 不再被右侧按钮遮挡；模板按钮区改为最高 `140 px` 的纵向滚动区，避免 66/69 个按钮把工作台顶下去；按钮显示名去掉末尾 `（NSFW）` 以缩短宽度，完整名称、分类与成年人确认提示保留在悬停提示里。
- **按体位自适应分区（S3.87）**：上下叠放体位（传教士、骑乘/背面骑乘、口交、69、胸交、指交/舔阴、骑脸、抱立、俯卧压身、床上缠绵等）使用上下整宽行 `0..0.52` / `0.48..1.0`；并排体位（后入跪姿/站立后入/扶桌/抵墙/镜子前/洗手台/侧卧/素股/互相自慰等）使用左右整高列 `0..0.52` / `0.48..1.0`（优先按 MOSS 人物框描述的上/下/左/右/前方关键词，其次按几何关系），羽化 `52`。引擎已识别上下整宽行，不会误报 `CrushedCharBox`，一键修复也不会把 52% 行高展开成全高。
- **标签补强（S3.87）**：插入体位补 `sex, moaning, open mouth`，传教士补 `legs up`，男女插入补 `penis, pussy`，女女插入/假阳具补 `pussy, dildo`；口交/胸交/足交/素股/自慰/颜射等按需补 `penis` / `pussy` / `dildo`；男性插入时 `shirtless` 改 `nude`（衣着场景改 `pants down`/`towel slipping`/`swim trunks down`）并加 `penis`；`arms around partner's shoulders` 改为 `gripping sheets`，避免把两人的脸拉向彼此。
- **角色名**：`NSFW·男女` 按 `1boy`/`1girl` 固定命名 `男性角色` / `女性角色`；`NSFW·女女` 为 `女性角色 A` / `女性角色 B`。
- **负向**：`NSFW·男女` 模板自动去掉 `1boy`/`male` 禁用词；`NSFW·女女` 模板保留 `1boy, male` 并加 `3girls`，套用后无需再手动改。
- **实机验证（S3.87）**：用 Rust 编译的真实多分区图提交本机 ComfyUI（`catTowerNoobaiXL_chenkinnoobV12` + `SDXL/cs/zhe_style 0.35`，`1152×864`，24 步，seed `20270102`），5 套代表模板 `23.09–23.46 s` 全部出图且动作明确：`男女传教士`（上下行，明确插入）、`女女假阳具传教士`（上下行，假阳具可见）、`男女扶桌后入`（左右列，后入明确）、`女女假阳具后入`（左右列，假阳具后入明确）、`男女骑乘位`（上下行，骑乘插入明确）；均 2 人、无边框分镜、无多余人物。
- **用法**：点选模板后按常规流程绑定双角色 LoRA（各 `0.65`）即可；如想微调构图，可在画布上拖动分区框，或参考 §三 调参表。
