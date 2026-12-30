//! 数据集工作台领域模型（S2.19，对齐 `lib/dataset/*` + `types.ts` 的 `DatasetConfig`/`DatasetRunState`）。
//!
//! 与三视图同构：不拥有 TemplateKind、不新造工作流，只把「角色固定词 + 本张变化词」
//! 拼好后交给既有 builder（Anima 走 `build_anima_prompt`，SDXL 走默认或高修链路）。

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::anima::{AnimaGenerationParams, AnimaStageToggles};
use crate::anima_library::{shuffle_in_place, Rng};
use crate::resolution::{ResolutionParams, RATIO_SQUARE};
use crate::sheet::{
    dedupe_key, is_weighted_tag, sheet_anima_stages, sheet_default_negative, sheet_default_style,
    sheet_sdxl_fix_enabled, split_prompt_tags,
};
use crate::workflow::{
    build_anima_prompt, build_default_prompt, build_highres_prompt, AnimaCaps,
    BaseGenerationParams, ComfyPrompt, HighresParams, Img2ImgParams, LoraSelection, WfMeta, WfNode,
};

pub const MIN_DATASET_COUNT: i64 = 4;
pub const MAX_DATASET_COUNT: i64 = 300;
pub const DATASET_PLAN_SEED_DEFAULT: i64 = 20260101;
const MAX_SEED: f64 = 9007199254740991.0;

/* ------------------------------------------------------------------ *
 * 轴与词池
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DatasetAxisKey {
    Pose,
    Expression,
    Camera,
    Shot,
    Scene,
    Lighting,
    Outfit,
    Extra,
}

pub const DATASET_AXIS_ORDER: [DatasetAxisKey; 8] = [
    DatasetAxisKey::Pose,
    DatasetAxisKey::Expression,
    DatasetAxisKey::Camera,
    DatasetAxisKey::Shot,
    DatasetAxisKey::Scene,
    DatasetAxisKey::Lighting,
    DatasetAxisKey::Outfit,
    DatasetAxisKey::Extra,
];

impl DatasetAxisKey {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pose => "pose",
            Self::Expression => "expression",
            Self::Camera => "camera",
            Self::Shot => "shot",
            Self::Scene => "scene",
            Self::Lighting => "lighting",
            Self::Outfit => "outfit",
            Self::Extra => "extra",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        DATASET_AXIS_ORDER
            .into_iter()
            .find(|axis| axis.as_str() == value)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pose => "姿势",
            Self::Expression => "表情",
            Self::Camera => "机位",
            Self::Shot => "景别",
            Self::Scene => "场景",
            Self::Lighting => "光线",
            Self::Outfit => "服装",
            Self::Extra => "附加",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::Pose => "站/坐/行/卧等身体姿态；同一轴内互斥，不会同时出现",
            Self::Expression => "训练集需要覆盖喜怒哀乐与无表情，否则 LoRA 只会画一种脸",
            Self::Camera => "正面/侧面/背面/俯视/仰视；与景别正交，可同时启用",
            Self::Shot => "全身/半身/特写。与姿势里的全身类词冲突时会自动换词",
            Self::Scene => "背景与环境。建议保留，纯白背景过多的数据集泛化很差",
            Self::Lighting => "柔光/逆光/黄金时刻等；与场景冲突时手动改池即可",
            Self::Outfit => "注意：角色 LoRA 数据集里服装变化过多会削弱角色特征，建议 2–4 套",
            Self::Extra => "看镜头/动态/景深等修饰词，可按需关闭",
        }
    }

    pub fn default_per_item(self) -> i64 {
        1
    }

    pub fn max_per_item(self) -> i64 {
        match self {
            Self::Pose | Self::Expression | Self::Outfit | Self::Extra => 2,
            Self::Camera | Self::Shot | Self::Scene | Self::Lighting => 1,
        }
    }

    pub fn can_disable(self) -> bool {
        true
    }
}

/// 明确互斥的词对（只在**跨轴**生效；同轴本来就取不到两个值）。
pub const AXIS_CONFLICTS: &[(&str, &str)] = &[
    ("full body", "portrait"),
    ("full body", "upper body"),
    ("full body", "close-up"),
    ("full body", "feet out of frame"),
    ("full body", "lower body"),
    ("close-up", "wide shot"),
    ("portrait", "wide shot"),
    ("from above", "from below"),
    ("indoors", "outdoors"),
    ("indoors", "beach"),
    ("white background", "outdoors"),
    ("white background", "night sky"),
    ("looking at viewer", "looking away"),
];

/// caption 里绝不能出现的词：画风 / 画质 / 水印类。
pub const DATASET_FORBIDDEN_IN_CAPTION: &[&str] = &[
    "masterpiece",
    "best quality",
    "highres",
    "absurdres",
    "newest",
    "anime coloring",
    "very aesthetic",
    "worst quality",
    "low quality",
    "lowres",
    "signature",
    "watermark",
    "text",
    "logo",
    "blurry",
    "jpeg artifacts",
];

/// 数据集页的 Anima 阶段档：只做基础采样 + CFGZeroStar + 保存。
pub fn dataset_anima_stages() -> AnimaStageToggles {
    let mut stages = sheet_anima_stages();
    stages.img2img = false;
    stages.cfg_zero_star = true;
    stages.save_image = true;
    stages
}

pub fn dataset_default_negative(mode: &str) -> &'static str {
    sheet_default_negative(mode)
}

pub fn dataset_default_style(mode: &str) -> &'static str {
    sheet_default_style(mode)
}

pub const DATASET_DEFAULT_WIDTH: i64 = 1024;
pub const DATASET_DEFAULT_HEIGHT: i64 = 1024;

/* ------------------------------------------------------------------ *
 * 配置与运行记录
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetAxisConfig {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub pool: Vec<String>,
    #[serde(default = "default_per_item")]
    pub per_item: i64,
}

fn default_true() -> bool {
    true
}

fn default_per_item() -> i64 {
    1
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetReference {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub image_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetCaption {
    #[serde(default = "default_true")]
    pub include_trigger: bool,
    #[serde(default)]
    pub include_character: bool,
    #[serde(default = "default_true")]
    pub save_txt: bool,
    #[serde(default = "default_save_txt_mode")]
    pub save_txt_mode: String,
}

fn default_save_txt_mode() -> String {
    "caption".to_owned()
}

impl Default for DatasetCaption {
    fn default() -> Self {
        Self {
            include_trigger: true,
            include_character: false,
            save_txt: true,
            save_txt_mode: default_save_txt_mode(),
        }
    }
}

fn default_mode() -> String {
    "anima".to_owned()
}

fn default_subject() -> String {
    "1girl".to_owned()
}

fn default_target_count() -> i64 {
    100
}

fn default_plan_seed() -> i64 {
    DATASET_PLAN_SEED_DEFAULT
}

fn default_seed_base() -> i64 {
    1000
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetConfig {
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default = "default_subject")]
    pub subject: String,
    #[serde(default)]
    pub character_prompt: String,
    #[serde(default)]
    pub trigger: String,
    #[serde(default)]
    pub style: BTreeMap<String, String>,
    #[serde(default)]
    pub reference: DatasetReference,
    #[serde(default)]
    pub axes: BTreeMap<String, DatasetAxisConfig>,
    #[serde(default = "default_target_count")]
    pub target_count: i64,
    #[serde(default = "default_plan_seed")]
    pub plan_seed: i64,
    #[serde(default = "default_seed_base")]
    pub seed_base: i64,
    #[serde(default)]
    pub filename_root: String,
    #[serde(default)]
    pub caption: DatasetCaption,
    #[serde(default)]
    pub anima: AnimaGenerationParams,
    #[serde(default)]
    pub sdxl: HighresParams,
}

impl DatasetConfig {
    pub fn axis(&self, axis: DatasetAxisKey) -> Option<&DatasetAxisConfig> {
        self.axes.get(axis.as_str())
    }

    pub fn style_for_mode(&self) -> &str {
        self.style.get(&self.mode).map(String::as_str).unwrap_or("")
    }

    pub fn loras(&self) -> &[LoraSelection] {
        if self.mode == "sdxl" {
            &self.sdxl.base.loras
        } else {
            &self.anima.base.loras
        }
    }

    pub fn loras_mut(&mut self) -> &mut Vec<LoraSelection> {
        if self.mode == "sdxl" {
            &mut self.sdxl.base.loras
        } else {
            &mut self.anima.base.loras
        }
    }
}

pub fn default_axis_configs() -> BTreeMap<String, DatasetAxisConfig> {
    let mut axes = BTreeMap::new();
    for axis in DATASET_AXIS_ORDER {
        axes.insert(
            axis.as_str().to_owned(),
            DatasetAxisConfig {
                enabled: true,
                pool: default_pool(axis).iter().map(|s| (*s).to_owned()).collect(),
                per_item: axis.default_per_item(),
            },
        );
    }
    axes
}

/// 对齐 `makeDatasetParams`：模型栈 / 采样参数从现有模板继承，提示词、LoRA、
/// 尺寸与阶段重置为本页专属值（1024×1024、只开 CFGZeroStar + 保存）。
pub fn default_dataset_params(
    anima: &AnimaGenerationParams,
    sdxl_base: &BaseGenerationParams,
    sdxl_fix: &HighresParams,
) -> DatasetConfig {
    let mut style = BTreeMap::new();
    style.insert(
        "anima".to_owned(),
        dataset_default_style("anima").to_owned(),
    );
    style.insert("sdxl".to_owned(), dataset_default_style("sdxl").to_owned());

    let mut anima_params = anima.clone();
    anima_params.base.checkpoint.clear();
    anima_params.base.positive_prompt.clear();
    anima_params.base.negative_prompt = dataset_default_negative("anima").to_owned();
    anima_params.base.width = DATASET_DEFAULT_WIDTH;
    anima_params.base.height = DATASET_DEFAULT_HEIGHT;
    anima_params.base.resolution = Some(ResolutionParams::new(RATIO_SQUARE, 1.0, 16));
    anima_params.base.sync_resolution_size();
    anima_params.base.batch_size = 1;
    anima_params.base.filename_prefix = "Datasets/dataset".to_owned();
    anima_params.base.loras.clear();
    anima_params.base.draw_text = None;
    anima_params.base.prompt_blocks = None;
    anima_params.base.tipo = None;
    anima_params.stages = dataset_anima_stages();
    anima_params.img2img.image_name.clear();

    let mut sdxl = sdxl_fix.clone();
    sdxl.base.checkpoint = sdxl_base.checkpoint.clone();
    sdxl.base.positive_prompt.clear();
    sdxl.base.negative_prompt = dataset_default_negative("sdxl").to_owned();
    sdxl.base.width = DATASET_DEFAULT_WIDTH;
    sdxl.base.height = DATASET_DEFAULT_HEIGHT;
    sdxl.base.resolution = Some(ResolutionParams::new(RATIO_SQUARE, 1.0, 16));
    sdxl.base.sync_resolution_size();
    sdxl.base.batch_size = 1;
    sdxl.base.seed = sdxl_base.seed;
    sdxl.base.randomize_seed = sdxl_base.randomize_seed;
    sdxl.highres_seed = sdxl_base.seed;
    sdxl.randomize_highres_seed = false;
    sdxl.base.steps = sdxl_base.steps;
    sdxl.base.cfg = sdxl_base.cfg;
    sdxl.base.sampler_name = sdxl_base.sampler_name.clone();
    sdxl.base.scheduler = sdxl_base.scheduler.clone();
    sdxl.base.denoise = sdxl_base.denoise;
    sdxl.base.filename_prefix = "Datasets/dataset".to_owned();
    sdxl.base.loras.clear();
    sdxl.base.draw_text = None;
    sdxl.base.prompt_blocks = None;
    sdxl.base.tipo = None;
    sdxl.base.img2img = Some(Img2ImgParams::default());
    sdxl.enable_upscale = false;
    sdxl.enable_segs_detailer = false;
    sdxl.enable_hand_detailer = false;
    sdxl.enable_face_detailer = false;
    sdxl.enable_eyes_detailer = false;
    sdxl.enable_nsfw_detailer = false;

    DatasetConfig {
        mode: default_mode(),
        subject: default_subject(),
        character_prompt: String::new(),
        trigger: String::new(),
        style,
        reference: DatasetReference::default(),
        axes: default_axis_configs(),
        target_count: default_target_count(),
        plan_seed: default_plan_seed(),
        seed_base: default_seed_base(),
        filename_root: "Datasets/dataset".to_owned(),
        caption: DatasetCaption::default(),
        anima: anima_params,
        sdxl,
    }
}

impl Default for DatasetConfig {
    fn default() -> Self {
        default_dataset_params(
            &AnimaGenerationParams::default(),
            &BaseGenerationParams::default(),
            &HighresParams::default(),
        )
    }
}

fn deep_merge(base: &Value, patch: &Value) -> Value {
    match (base, patch) {
        (Value::Object(base_map), Value::Object(patch_map)) => {
            let mut out = base_map.clone();
            for (key, value) in patch_map {
                let merged = match out.get(key) {
                    Some(existing) => deep_merge(existing, value),
                    None => value.clone(),
                };
                out.insert(key.clone(), merged);
            }
            Value::Object(out)
        }
        _ => patch.clone(),
    }
}

fn value_i64(value: Option<&Value>) -> Option<i64> {
    let value = value?;
    if let Some(number) = value.as_i64() {
        return Some(number);
    }
    if let Some(number) = value.as_f64() {
        if number.is_finite() {
            return Some(number.trunc() as i64);
        }
    }
    if let Some(text) = value.as_str() {
        if let Ok(number) = text.trim().parse::<f64>() {
            if number.is_finite() {
                return Some(number.trunc() as i64);
            }
        }
    }
    None
}

fn clamp_int(value: Option<&Value>, min: i64, max: i64, fallback: i64) -> i64 {
    match value_i64(value) {
        Some(number) => number.clamp(min, max),
        None => fallback,
    }
}

/// 持久化脏数据兜底（对齐 `normalizeDatasetParams`）：先按默认值深合并，再逐字段重建。
pub fn normalize_dataset_params(value: &Value, defaults: &DatasetConfig) -> DatasetConfig {
    let base = serde_json::to_value(defaults).unwrap_or(Value::Null);
    let merged = deep_merge(&base, value);
    let mut config: DatasetConfig =
        serde_json::from_value(merged.clone()).unwrap_or_else(|_| defaults.clone());
    let source = merged.as_object();

    config.mode = if config.mode == "sdxl" {
        "sdxl".to_owned()
    } else {
        "anima".to_owned()
    };
    if !["1girl", "1boy", "1other", ""].contains(&config.subject.as_str()) {
        config.subject = "1girl".to_owned();
    }
    config.character_prompt = config.character_prompt.trim_end_matches('\0').to_owned();
    config.trigger = config.trigger.trim_end_matches('\0').to_owned();
    for mode in ["anima", "sdxl"] {
        config
            .style
            .entry(mode.to_owned())
            .or_insert_with(|| dataset_default_style(mode).to_owned());
    }
    config.filename_root = config
        .filename_root
        .trim_end_matches(['\\', '/'])
        .to_owned();

    let raw_axes = source
        .and_then(|obj| obj.get("axes"))
        .and_then(Value::as_object);
    let mut axes = BTreeMap::new();
    for axis in DATASET_AXIS_ORDER {
        let raw = raw_axes.and_then(|obj| obj.get(axis.as_str()));
        let raw_pool: Option<Vec<String>> = raw
            .and_then(|value| value.get("pool"))
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .map(|item| match item {
                        Value::String(text) => text.clone(),
                        Value::Null => String::new(),
                        other => other.to_string(),
                    })
                    .filter(|tag| !tag.trim().is_empty())
                    .collect()
            });
        let pool = match raw_pool {
            None => default_pool(axis).iter().map(|s| (*s).to_owned()).collect(),
            Some(raw_pool) => {
                let legacy = normalize_pool(
                    &legacy_pool(axis)
                        .iter()
                        .map(|s| (*s).to_owned())
                        .collect::<Vec<_>>(),
                );
                let normalized = normalize_pool(&raw_pool);
                let untouched = raw_pool.len() == legacy.len()
                    && normalized.join("\u{1}") == legacy.join("\u{1}");
                if untouched {
                    default_pool(axis).iter().map(|s| (*s).to_owned()).collect()
                } else {
                    raw_pool
                }
            }
        };
        let enabled = raw
            .and_then(|value| value.get("enabled"))
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let per_item = clamp_int(
            raw.and_then(|value| value.get("perItem")),
            0,
            axis.max_per_item(),
            axis.default_per_item(),
        );
        axes.insert(
            axis.as_str().to_owned(),
            DatasetAxisConfig {
                enabled,
                pool,
                per_item,
            },
        );
    }
    config.axes = axes;
    config.target_count = clamp_int(
        source.and_then(|obj| obj.get("targetCount")),
        MIN_DATASET_COUNT,
        MAX_DATASET_COUNT,
        100,
    );
    config.plan_seed = clamp_int(
        source.and_then(|obj| obj.get("planSeed")),
        0,
        0x7fff_ffff,
        DATASET_PLAN_SEED_DEFAULT,
    );
    config.seed_base = clamp_int(
        source.and_then(|obj| obj.get("seedBase")),
        0,
        0x7fff_ffff,
        1000,
    );
    let caption = source.and_then(|obj| obj.get("caption"));
    config.caption = DatasetCaption {
        include_trigger: caption
            .and_then(|c| c.get("includeTrigger"))
            .and_then(Value::as_bool)
            .unwrap_or(true),
        include_character: caption
            .and_then(|c| c.get("includeCharacter"))
            .and_then(Value::as_bool)
            .unwrap_or(false),
        save_txt: caption
            .and_then(|c| c.get("saveTxt"))
            .and_then(Value::as_bool)
            .unwrap_or(true),
        save_txt_mode: if caption
            .and_then(|c| c.get("saveTxtMode"))
            .and_then(Value::as_str)
            == Some("prompt")
        {
            "prompt".to_owned()
        } else {
            "caption".to_owned()
        },
    };
    let has_raw_resolution = |mode: &str| -> bool {
        let Some(section) = value.get(mode) else {
            return false;
        };
        section.get("resolution").is_some_and(Value::is_object)
            || section
                .get("base")
                .and_then(|base| base.get("resolution"))
                .is_some_and(Value::is_object)
    };
    if !has_raw_resolution("anima") {
        config.anima.base.resolution = None;
    }
    if !has_raw_resolution("sdxl") {
        config.sdxl.base.resolution = None;
    }
    config.anima.base.ensure_resolution();
    config.sdxl.base.ensure_resolution();
    config
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DatasetItemStatus {
    Queued,
    Running,
    Success,
    Failed,
    Cancelled,
    Interrupted,
}

impl DatasetItemStatus {
    pub const ALL: [DatasetItemStatus; 6] = [
        Self::Queued,
        Self::Running,
        Self::Success,
        Self::Failed,
        Self::Cancelled,
        Self::Interrupted,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running => "running",
            Self::Success => "success",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Interrupted => "interrupted",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == value)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Queued => "待生成",
            Self::Running => "生成中",
            Self::Success => "已完成",
            Self::Failed => "失败",
            Self::Cancelled => "已取消",
            Self::Interrupted => "待补跑",
        }
    }

    pub fn is_pending(self) -> bool {
        matches!(self, Self::Queued | Self::Interrupted | Self::Cancelled)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DatasetFile {
    #[serde(default)]
    pub filename: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subfolder: Option<String>,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetItem {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub index: i64,
    #[serde(default)]
    pub seed: f64,
    #[serde(default)]
    pub tags: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub caption: String,
    #[serde(default)]
    pub fingerprint: String,
    #[serde(default = "default_item_status")]
    pub status: DatasetItemStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt_id: Option<String>,
    #[serde(default)]
    pub files: Vec<DatasetFile>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn default_item_status() -> DatasetItemStatus {
    DatasetItemStatus::Queued
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatasetRunState {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub plan_seed: i64,
    #[serde(default)]
    pub created_at: f64,
    #[serde(default)]
    pub signature: String,
    #[serde(default)]
    pub items: Vec<DatasetItem>,
}

fn default_version() -> u32 {
    1
}

impl Default for DatasetRunState {
    fn default() -> Self {
        Self {
            version: 1,
            mode: default_mode(),
            plan_seed: 0,
            created_at: 0.0,
            signature: String::new(),
            items: Vec::new(),
        }
    }
}

/// 对齐 `normalizeDatasetRun`：旧存档没有 signature → 空串；running → interrupted。
pub fn normalize_dataset_run(value: &Value) -> DatasetRunState {
    let Some(source) = value.as_object() else {
        return DatasetRunState::default();
    };
    let items = source
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let items = items
        .iter()
        .enumerate()
        .map(|(index, raw)| {
            let item = raw.as_object();
            let status = item
                .and_then(|obj| obj.get("status"))
                .and_then(Value::as_str)
                .and_then(DatasetItemStatus::parse)
                .map(|status| {
                    if status == DatasetItemStatus::Running {
                        DatasetItemStatus::Interrupted
                    } else {
                        status
                    }
                })
                .unwrap_or(DatasetItemStatus::Queued);
            let text = |key: &str| -> String {
                item.and_then(|obj| obj.get(key))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned()
            };
            let optional = |key: &str| -> Option<String> {
                item.and_then(|obj| obj.get(key))
                    .and_then(Value::as_str)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned)
            };
            let tags = item
                .and_then(|obj| obj.get("tags"))
                .and_then(Value::as_object)
                .map(|map| {
                    let mut out = BTreeMap::new();
                    for (axis, list) in map {
                        let Some(list) = list.as_array() else {
                            continue;
                        };
                        let tokens: Vec<String> = list
                            .iter()
                            .map(|token| match token {
                                Value::String(text) => text.clone(),
                                Value::Null => String::new(),
                                other => other.to_string(),
                            })
                            .filter(|token| !token.is_empty())
                            .collect();
                        if !tokens.is_empty() {
                            out.insert(axis.clone(), tokens);
                        }
                    }
                    out
                })
                .unwrap_or_default();
            let files = item
                .and_then(|obj| obj.get("files"))
                .and_then(Value::as_array)
                .map(|files| {
                    files
                        .iter()
                        .filter_map(|file| {
                            let obj = file.as_object()?;
                            let filename = obj
                                .get("filename")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_owned();
                            if filename.is_empty() {
                                return None;
                            }
                            Some(DatasetFile {
                                filename,
                                subfolder: obj
                                    .get("subfolder")
                                    .and_then(Value::as_str)
                                    .filter(|text| !text.is_empty())
                                    .map(str::to_owned),
                                kind: obj
                                    .get("type")
                                    .and_then(Value::as_str)
                                    .filter(|text| !text.is_empty())
                                    .map(str::to_owned),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            DatasetItem {
                id: item
                    .and_then(|obj| obj.get("id"))
                    .and_then(Value::as_str)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("ds-{}", index + 1)),
                index: value_i64(item.and_then(|obj| obj.get("index")))
                    .filter(|number| *number != 0)
                    .unwrap_or((index + 1) as i64),
                seed: item
                    .and_then(|obj| obj.get("seed"))
                    .and_then(Value::as_f64)
                    .filter(|number| *number != 0.0)
                    .unwrap_or(0.0),
                tags,
                prompt: text("prompt"),
                caption: text("caption"),
                fingerprint: text("fingerprint"),
                status,
                prompt_id: optional("promptId"),
                files,
                error: optional("error"),
            }
        })
        .collect();
    DatasetRunState {
        version: 1,
        mode: if source.get("mode").and_then(Value::as_str) == Some("sdxl") {
            "sdxl".to_owned()
        } else {
            "anima".to_owned()
        },
        plan_seed: value_i64(source.get("planSeed")).unwrap_or(0),
        created_at: source
            .get("createdAt")
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
        signature: source
            .get("signature")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        items,
    }
}

/* ------------------------------------------------------------------ *
 * 提示词拼装与 caption
 * ------------------------------------------------------------------ */

#[derive(Debug, Clone, PartialEq)]
pub struct DatasetComposeResult {
    pub text: String,
    pub tags: Vec<String>,
    pub variable_tags: Vec<String>,
    pub dropped_tags: Vec<String>,
}

pub fn dataset_trigger_tags(config: &DatasetConfig) -> Vec<String> {
    split_prompt_tags(&config.trigger)
}

pub fn dataset_has_lora(config: &DatasetConfig) -> bool {
    config
        .loras()
        .iter()
        .any(|lora| lora.active && !lora.name.is_empty())
}

fn push_unique(target: &mut Vec<String>, seen: &mut HashSet<String>, raw: &str) -> bool {
    let tag = raw.trim();
    if tag.is_empty() {
        return false;
    }
    if is_weighted_tag(tag) {
        target.push(tag.to_owned());
        return true;
    }
    let key = dedupe_key(tag);
    if key.is_empty() || !seen.insert(key) {
        return false;
    }
    target.push(tag.to_owned());
    true
}

pub fn compose_dataset_prompt(
    config: &DatasetConfig,
    axis_tags: &BTreeMap<String, Vec<String>>,
) -> DatasetComposeResult {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    if !config.subject.is_empty() {
        push_unique(&mut out, &mut seen, &config.subject);
    }
    if dataset_has_lora(config) {
        for word in dataset_trigger_tags(config) {
            push_unique(&mut out, &mut seen, &word);
        }
    }
    for tag in split_prompt_tags(&config.character_prompt) {
        push_unique(&mut out, &mut seen, &tag);
    }
    for tag in split_prompt_tags(config.style_for_mode()) {
        push_unique(&mut out, &mut seen, &tag);
    }

    let mut variable_tags: Vec<String> = Vec::new();
    let mut dropped_tags: Vec<String> = Vec::new();
    for axis in DATASET_AXIS_ORDER {
        let Some(tags) = axis_tags.get(axis.as_str()) else {
            continue;
        };
        for tag in tags {
            let before = out.len();
            push_unique(&mut out, &mut seen, tag);
            if out.len() == before {
                let trimmed = tag.trim();
                if !trimmed.is_empty() && !is_weighted_tag(trimmed) {
                    dropped_tags.push(trimmed.to_owned());
                }
                continue;
            }
            variable_tags.push(tag.trim().to_owned());
        }
    }

    DatasetComposeResult {
        text: out.join(", "),
        tags: out,
        variable_tags,
        dropped_tags,
    }
}

pub fn is_forbidden_in_caption(tag: &str) -> bool {
    let key = dedupe_key(tag);
    DATASET_FORBIDDEN_IN_CAPTION
        .iter()
        .any(|item| dedupe_key(item) == key)
}

#[derive(Debug, Clone, Default)]
pub struct CaptionOptions {
    pub include_trigger: Option<bool>,
    pub include_character: Option<bool>,
    pub trigger_enabled: Option<bool>,
}

pub fn build_caption(
    config: &DatasetConfig,
    variable_tags: &[String],
    options: &CaptionOptions,
) -> String {
    let include_trigger = options
        .include_trigger
        .unwrap_or(config.caption.include_trigger);
    let include_character = options
        .include_character
        .unwrap_or(config.caption.include_character);
    let trigger_enabled = options.trigger_enabled.unwrap_or(true);

    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |raw: &str| {
        let tag = raw.trim();
        if tag.is_empty() {
            return;
        }
        if is_forbidden_in_caption(tag) {
            return;
        }
        if is_weighted_tag(tag) {
            out.push(tag.to_owned());
            return;
        }
        let key = dedupe_key(tag);
        if key.is_empty() || !seen.insert(key) {
            return;
        }
        out.push(tag.to_owned());
    };

    if include_trigger && trigger_enabled {
        for word in dataset_trigger_tags(config) {
            push(&word);
        }
    }
    if include_character {
        for tag in split_prompt_tags(&config.character_prompt) {
            push(&tag);
        }
    }
    for tag in variable_tags {
        push(tag);
    }

    out.join(", ")
}

/* ------------------------------------------------------------------ *
 * 计划生成
 * ------------------------------------------------------------------ */

/// 词池归一：去空白、按逗号/换行切分、按与提示词一致的口径去重。
pub fn normalize_pool(pool: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for raw in pool {
        for tag in split_prompt_tags(raw) {
            let key = dedupe_key(&tag);
            if key.is_empty() || !seen.insert(key) {
                continue;
            }
            out.push(tag);
        }
    }
    out
}

fn conflicts_with(chosen: &[String], candidate: &str) -> bool {
    let key = dedupe_key(candidate);
    for tag in chosen {
        let other = dedupe_key(tag);
        for (a, b) in AXIS_CONFLICTS {
            let a = dedupe_key(a);
            let b = dedupe_key(b);
            if (a == key && b == other) || (b == key && a == other) {
                return true;
            }
        }
    }
    false
}

struct AxisDeck {
    axis: DatasetAxisKey,
    pool: Vec<String>,
    cursor: usize,
    plan_seed: i64,
    axis_index: i64,
    cache: HashMap<i64, Vec<String>>,
    cache_order: Vec<i64>,
}

impl AxisDeck {
    fn new(axis: DatasetAxisKey, pool: Vec<String>, plan_seed: i64, axis_index: i64) -> Self {
        Self {
            axis,
            pool,
            cursor: 0,
            plan_seed,
            axis_index,
            cache: HashMap::new(),
            cache_order: Vec::new(),
        }
    }

    fn order_of(&mut self, block: i64) -> Vec<String> {
        if let Some(cached) = self.cache.get(&block) {
            return cached.clone();
        }
        let mut rng = Rng::new(self.plan_seed + self.axis_index * 7919 + block * 104729);
        let mut order = self.pool.clone();
        shuffle_in_place(&mut rng, &mut order);
        self.cache.insert(block, order.clone());
        self.cache_order.push(block);
        if self.cache_order.len() > 3 {
            let oldest = self.cache_order.remove(0);
            self.cache.remove(&oldest);
        }
        order
    }
}

fn draw_from_deck(
    deck: &mut AxisDeck,
    count: i64,
    chosen: &[String],
    blocked: &HashSet<String>,
) -> Vec<String> {
    if deck.pool.is_empty() || count <= 0 {
        return Vec::new();
    }
    let len = deck.pool.len() as i64;
    let mut picked: Vec<String> = Vec::new();
    let mut attempts = 0i64;
    let max_attempts = len * 2;
    while (picked.len() as i64) < count && attempts < max_attempts {
        let block = deck.cursor as i64 / len;
        let order = deck.order_of(block);
        let pos = (deck.cursor as i64 % len) as usize;
        deck.cursor += 1;
        attempts += 1;
        let Some(candidate) = order.get(pos) else {
            continue;
        };
        let candidate = candidate.clone();
        let key = dedupe_key(&candidate);
        if blocked.contains(&key) {
            continue;
        }
        if picked.iter().any(|tag| dedupe_key(tag) == key) {
            continue;
        }
        let mut combined: Vec<String> = chosen.to_vec();
        combined.extend(picked.iter().cloned());
        if conflicts_with(&combined, &candidate) {
            continue;
        }
        picked.push(candidate);
    }
    picked
}

/// 换一批：重新规划必须同时换「发牌种子」和「每张图的 seed」。
pub fn reseed_dataset_config(
    config: &DatasetConfig,
    plan_seed: i64,
    seed_base: i64,
) -> DatasetConfig {
    let mut next = config.clone();
    next.plan_seed = plan_seed;
    next.seed_base = seed_base;
    next
}

/// 生成数据集计划（纯函数，确定性）：相同 `planSeed` + 相同配置 → 逐字段一致。
pub fn build_dataset_plan(config: &DatasetConfig, count: Option<i64>) -> Vec<DatasetItem> {
    let raw_count = count.unwrap_or(config.target_count);
    let raw_count = if raw_count == 0 { 100 } else { raw_count };
    let target = raw_count.clamp(MIN_DATASET_COUNT, MAX_DATASET_COUNT);

    let fixed_text = [
        config.subject.clone(),
        config.character_prompt.clone(),
        config.style_for_mode().to_owned(),
        config.trigger.clone(),
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(", ");
    let blocked: HashSet<String> = split_prompt_tags(&fixed_text)
        .iter()
        .map(|tag| dedupe_key(tag))
        .collect();

    let plan_seed = config.plan_seed;
    let mut decks: Vec<(i64, AxisDeck)> = Vec::new();
    for (axis_index, axis) in DATASET_AXIS_ORDER.into_iter().enumerate() {
        let axis_config = config.axis(axis);
        let enabled = axis_config
            .map(|cfg| cfg.enabled && !cfg.pool.is_empty())
            .unwrap_or(false);
        let per_item = axis_config
            .map(|cfg| cfg.per_item.clamp(0, axis.max_per_item()))
            .unwrap_or(0);
        let pool = if enabled {
            normalize_pool(&axis_config.map(|cfg| cfg.pool.clone()).unwrap_or_default())
        } else {
            Vec::new()
        };
        decks.push((
            per_item,
            AxisDeck::new(axis, pool, plan_seed, axis_index as i64),
        ));
    }

    let mut items: Vec<DatasetItem> = Vec::new();
    let mut used_fingerprints: HashSet<String> = HashSet::new();

    for index in 0..target {
        let mut item: Option<DatasetItem> = None;
        for _attempt in 0..6 {
            if item.is_some() {
                break;
            }
            let mut tags: BTreeMap<String, Vec<String>> = BTreeMap::new();
            let mut chosen: Vec<String> = Vec::new();
            for (per_item, deck) in decks.iter_mut() {
                let picked = draw_from_deck(deck, *per_item, &chosen, &blocked);
                if !picked.is_empty() {
                    tags.insert(deck.axis.as_str().to_owned(), picked.clone());
                    chosen.extend(picked);
                }
            }
            let composed = compose_dataset_prompt(config, &tags);
            let mut keys: Vec<String> = composed
                .variable_tags
                .iter()
                .map(|tag| dedupe_key(tag))
                .collect();
            keys.sort();
            let fingerprint = keys.join("|");
            if !fingerprint.is_empty() && used_fingerprints.contains(&fingerprint) {
                continue;
            }
            used_fingerprints.insert(fingerprint.clone());
            let ordinal = index + 1;
            item = Some(DatasetItem {
                id: format!("ds-{}-{}", plan_seed, ordinal),
                index: ordinal,
                seed: dataset_item_seed(config.seed_base, ordinal),
                tags,
                prompt: composed.text,
                caption: build_caption(config, &composed.variable_tags, &CaptionOptions::default()),
                fingerprint,
                status: DatasetItemStatus::Queued,
                prompt_id: None,
                files: Vec::new(),
                error: None,
            });
        }
        let item = item.unwrap_or_else(|| {
            let composed = compose_dataset_prompt(config, &BTreeMap::new());
            let ordinal = index + 1;
            let mut keys: Vec<String> = composed
                .variable_tags
                .iter()
                .map(|tag| dedupe_key(tag))
                .collect();
            keys.sort();
            DatasetItem {
                id: format!("ds-{}-{}", plan_seed, ordinal),
                index: ordinal,
                seed: dataset_item_seed(config.seed_base, ordinal),
                tags: BTreeMap::new(),
                prompt: composed.text.clone(),
                caption: build_caption(config, &composed.variable_tags, &CaptionOptions::default()),
                fingerprint: keys.join("|"),
                status: DatasetItemStatus::Queued,
                prompt_id: None,
                files: Vec::new(),
                error: None,
            }
        });
        items.push(item);
    }

    items
}

fn dataset_item_seed(seed_base: i64, ordinal: i64) -> f64 {
    ((seed_base as f64 + ordinal as f64 * 1000003.0).abs()) % MAX_SEED
}

/* ------------------------------------------------------------------ *
 * 工作流组装
 * ------------------------------------------------------------------ */

pub fn dataset_has_reference(config: &DatasetConfig) -> bool {
    config.reference.enabled && !config.reference.image_name.is_empty()
}

/// ComfyUI 的落盘子目录：`<root>/<三位序号>`。
pub fn dataset_item_prefix(config: &DatasetConfig, item: &DatasetItem) -> String {
    let root = config.filename_root.trim().trim_end_matches(['\\', '/']);
    let padded = format!("{:03}", item.index);
    if root.is_empty() {
        padded
    } else {
        format!("{root}/{padded}")
    }
}

/// 五项强制覆盖：randomizeSeed=false / batchSize=1 / saveImage=true / drawText=undefined / 独立 filenamePrefix。
pub fn to_dataset_anima_params(
    config: &DatasetConfig,
    item: &DatasetItem,
) -> AnimaGenerationParams {
    let mut params = config.anima.clone();
    let has_reference = dataset_has_reference(config);
    params.base.checkpoint.clear();
    params.base.positive_prompt = item.prompt.clone();
    params.base.seed = item.seed;
    params.base.randomize_seed = false;
    params.base.batch_size = 1;
    params.base.filename_prefix = dataset_item_prefix(config, item);
    params.stages.img2img = has_reference;
    params.stages.save_image = true;
    params.img2img.image_name = if has_reference {
        config.reference.image_name.clone()
    } else {
        String::new()
    };
    params.base.draw_text = None;
    params.base.prompt_blocks = None;
    params.base.tipo = None;
    params
}

pub fn to_dataset_sdxl_params(config: &DatasetConfig, item: &DatasetItem) -> HighresParams {
    let mut params = config.sdxl.clone();
    let has_reference = dataset_has_reference(config);
    let fit = params
        .base
        .img2img
        .as_ref()
        .map(|img2img| img2img.fit.clone())
        .unwrap_or_else(|| "stretch".to_owned());
    let upscale_method = params
        .base
        .img2img
        .as_ref()
        .map(|img2img| img2img.upscale_method.clone())
        .unwrap_or_else(|| "lanczos".to_owned());
    params.base.positive_prompt = item.prompt.clone();
    params.base.seed = item.seed;
    params.base.randomize_seed = false;
    params.highres_seed = item.seed;
    params.randomize_highres_seed = false;
    params.base.batch_size = 1;
    params.base.filename_prefix = dataset_item_prefix(config, item);
    params.base.img2img = Some(Img2ImgParams {
        enabled: has_reference,
        image_name: if has_reference {
            config.reference.image_name.clone()
        } else {
            String::new()
        },
        fit,
        upscale_method,
        keep_proportion: None,
        crop_position: None,
        mask_name: Some(String::new()),
    });
    params.base.draw_text = None;
    params.base.prompt_blocks = None;
    params.base.tipo = None;
    params
}

pub fn build_dataset_prompt(
    config: &DatasetConfig,
    item: &DatasetItem,
    anima_caps: AnimaCaps,
) -> ComfyPrompt {
    let wildcards = BTreeMap::new();
    if config.mode == "anima" {
        return build_anima_prompt(
            &to_dataset_anima_params(config, item),
            &wildcards,
            anima_caps,
        );
    }
    let sdxl = to_dataset_sdxl_params(config, item);
    if sheet_sdxl_fix_enabled(&sdxl) {
        build_highres_prompt(&sdxl, &wildcards)
    } else {
        build_default_prompt(&sdxl.base, &wildcards)
    }
}

/* ------------------------------------------------------------------ *
 * caption 清单 / manifest / 同名 .txt 节点
 * ------------------------------------------------------------------ */

fn strip_image_extension(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut index = bytes.len();
    while index > 0 && bytes[index - 1] != b'.' {
        index -= 1;
    }
    if index == 0 {
        return name.to_owned();
    }
    let ext_len = bytes.len() - index;
    if (1..=8).contains(&ext_len) && bytes[index..].iter().all(|b| b.is_ascii_alphanumeric()) {
        name[..index - 1].to_owned()
    } else {
        name.to_owned()
    }
}

/// 去掉扩展名的相对路径（`Datasets/x/001_00001_.png` → `Datasets/x/001_00001_`）。
pub fn dataset_file_stem(file: &DatasetFile) -> String {
    let path = match &file.subfolder {
        Some(subfolder) if !subfolder.is_empty() => format!("{subfolder}/{}", file.filename),
        _ => file.filename.clone(),
    };
    strip_image_extension(&path)
}

/// caption 清单：一行一条，`文件路径<TAB>caption`。
pub fn build_captions_text(items: &[DatasetItem]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for item in items {
        if item.status != DatasetItemStatus::Success || item.files.is_empty() {
            continue;
        }
        for file in &item.files {
            lines.push(format!("{}\t{}", dataset_file_stem(file), item.caption));
        }
    }
    lines.join("\n")
}

pub fn active_dataset_loras(config: &DatasetConfig) -> Vec<LoraSelection> {
    config
        .loras()
        .iter()
        .filter(|lora| lora.active && !lora.name.trim().is_empty())
        .cloned()
        .collect()
}

pub fn build_manifest(config: &DatasetConfig, run: &DatasetRunState, exported_at: &str) -> Value {
    let items = &run.items;
    let success = items
        .iter()
        .filter(|item| item.status == DatasetItemStatus::Success)
        .count();
    let failed = items
        .iter()
        .filter(|item| item.status == DatasetItemStatus::Failed)
        .count();
    let (model, width, height, steps, cfg, sampler, scheduler, denoise, negative) =
        if config.mode == "anima" {
            (
                config.anima.model_stack.unet_name.clone(),
                config.anima.base.width,
                config.anima.base.height,
                config.anima.base.steps,
                config.anima.base.cfg,
                config.anima.base.sampler_name.clone(),
                config.anima.base.scheduler.clone(),
                config.anima.base.denoise,
                config.anima.base.negative_prompt.clone(),
            )
        } else {
            (
                config.sdxl.base.checkpoint.clone(),
                config.sdxl.base.width,
                config.sdxl.base.height,
                config.sdxl.base.steps,
                config.sdxl.base.cfg,
                config.sdxl.base.sampler_name.clone(),
                config.sdxl.base.scheduler.clone(),
                config.sdxl.base.denoise,
                config.sdxl.base.negative_prompt.clone(),
            )
        };
    let loras: Vec<Value> = active_dataset_loras(config)
        .iter()
        .map(|lora| {
            json!({
                "name": lora.name,
                "displayName": lora.display_name,
                "strength": lora.strength,
                "clipStrength": lora.clip_strength,
                "sha256": lora.sha256,
            })
        })
        .collect();
    let manifest_items: Vec<Value> = items
        .iter()
        .map(|item| {
            json!({
                "index": item.index,
                "seed": item.seed,
                "status": item.status.as_str(),
                "tags": item.tags,
                "prompt": item.prompt,
                "caption": item.caption,
                "files": item.files,
                "error": item.error,
            })
        })
        .collect();
    json!({
        "version": 1,
        "exportedAt": exported_at,
        "mode": config.mode,
        "planSeed": run.plan_seed,
        "character": {
            "subject": config.subject,
            "prompt": config.character_prompt,
            "trigger": config.trigger,
            "style": config.style_for_mode(),
            "reference": if config.reference.enabled { config.reference.image_name.clone() } else { String::new() },
        },
        "settings": {
            "model": model,
            "width": width,
            "height": height,
            "steps": steps,
            "cfg": cfg,
            "sampler": sampler,
            "scheduler": scheduler,
            "denoise": denoise,
            "negativePrompt": negative,
            "caption": config.caption,
            "loras": loras,
        },
        "counts": {
            "total": items.len(),
            "success": success,
            "failed": failed,
            "pending": items.len() - success - failed,
        },
        "items": manifest_items,
    })
}

/// .txt 的内容：默认训练用 caption，可切成完整正向提示词。
pub fn dataset_caption_text(config: &DatasetConfig, item: &DatasetItem) -> String {
    if config.caption.save_txt_mode == "prompt" {
        item.prompt.clone()
    } else {
        item.caption.clone()
    }
}

/// 图片文件名去掉扩展名：`001_00001_.png` → `001_00001_`。
pub fn dataset_caption_stem(file: &DatasetFile) -> String {
    strip_image_extension(&file.filename)
}

/// 「出图的同时写同名 .txt」：出图后单独提交一个极小的工作流（`> Save Text`）。
pub fn build_dataset_caption_prompt(
    config: &DatasetConfig,
    item: &DatasetItem,
    file: &DatasetFile,
) -> Option<ComfyPrompt> {
    if !config.caption.save_txt {
        return None;
    }
    let stem = dataset_caption_stem(file);
    if stem.is_empty() {
        return None;
    }
    let text = dataset_caption_text(config, item);
    if text.trim().is_empty() {
        return None;
    }
    let mut prompt: ComfyPrompt = BTreeMap::new();
    let mut text_inputs = Map::new();
    text_inputs.insert("text".to_owned(), json!(text));
    prompt.insert(
        "900_caption_text".to_owned(),
        WfNode {
            class_type: "> Text".to_owned(),
            inputs: text_inputs,
            meta: Some(WfMeta {
                title: "Caption".to_owned(),
            }),
        },
    );
    let mut name_inputs = Map::new();
    name_inputs.insert("text".to_owned(), json!(stem));
    prompt.insert(
        "901_caption_filename".to_owned(),
        WfNode {
            class_type: "> Text".to_owned(),
            inputs: name_inputs,
            meta: Some(WfMeta {
                title: "Caption File Name".to_owned(),
            }),
        },
    );
    let mut save_inputs = Map::new();
    save_inputs.insert("text".to_owned(), json!(["900_caption_text", 0]));
    save_inputs.insert(
        "filename_opt".to_owned(),
        json!(["901_caption_filename", 0]),
    );
    save_inputs.insert("filename_prefix".to_owned(), json!("caption"));
    save_inputs.insert(
        "folder".to_owned(),
        json!(file.subfolder.clone().unwrap_or_default()),
    );
    prompt.insert(
        "902_caption_save".to_owned(),
        WfNode {
            class_type: "> Save Text".to_owned(),
            inputs: save_inputs,
            meta: Some(WfMeta {
                title: "Save Caption".to_owned(),
            }),
        },
    );
    Some(prompt)
}

/* ------------------------------------------------------------------ *
 * 计划签名
 * ------------------------------------------------------------------ */

fn fnv1a(text: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for unit in text.encode_utf16() {
        hash ^= unit as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

/// 计划签名：判断「已排好的计划」是否还匹配当前配置。
pub fn build_dataset_signature(config: &DatasetConfig) -> String {
    let axis_part = DATASET_AXIS_ORDER
        .iter()
        .map(|axis| {
            let axis_config = config.axis(*axis);
            let enabled = axis_config.map(|cfg| cfg.enabled).unwrap_or(false);
            let per_item = axis_config.map(|cfg| cfg.per_item).unwrap_or(0);
            let pool = axis_config
                .map(|cfg| cfg.pool.join("\u{1}"))
                .unwrap_or_default();
            [
                axis.as_str().to_owned(),
                if enabled { "1" } else { "0" }.to_owned(),
                per_item.to_string(),
                pool,
            ]
            .join("\u{2}")
        })
        .collect::<Vec<_>>()
        .join("\u{2}");

    let lora_part = active_dataset_loras(config)
        .iter()
        .map(|lora| {
            format!(
                "{}:{}:{}",
                lora.name.replace('\\', "/"),
                lora.strength,
                lora.clip_strength
            )
        })
        .collect::<Vec<_>>()
        .join("\u{1}");

    let raw = [
        config.mode.clone(),
        config.subject.clone(),
        config.character_prompt.clone(),
        config.trigger.clone(),
        config.style_for_mode().to_owned(),
        if config.reference.enabled {
            format!("1:{}", config.reference.image_name)
        } else {
            "0".to_owned()
        },
        if config.caption.include_trigger {
            "1"
        } else {
            "0"
        }
        .to_owned(),
        if config.caption.include_character {
            "1"
        } else {
            "0"
        }
        .to_owned(),
        config.target_count.to_string(),
        config.seed_base.to_string(),
        config.filename_root.clone(),
        format!("l:{lora_part}"),
        format!("a:{axis_part}"),
    ]
    .join("\u{4}");

    fnv1a(&raw)
}

/* ------------------------------------------------------------------ *
 * 内置词池（由 `lib/dataset/pools.ts` 生成）
 * ------------------------------------------------------------------ */

pub fn default_pool(axis: DatasetAxisKey) -> &'static [&'static str] {
    match axis {
        DatasetAxisKey::Pose => DEFAULT_POOL_POSE,
        DatasetAxisKey::Expression => DEFAULT_POOL_EXPRESSION,
        DatasetAxisKey::Camera => DEFAULT_POOL_CAMERA,
        DatasetAxisKey::Shot => DEFAULT_POOL_SHOT,
        DatasetAxisKey::Scene => DEFAULT_POOL_SCENE,
        DatasetAxisKey::Lighting => DEFAULT_POOL_LIGHTING,
        DatasetAxisKey::Outfit => DEFAULT_POOL_OUTFIT,
        DatasetAxisKey::Extra => DEFAULT_POOL_EXTRA,
    }
}

const DEFAULT_POOL_POSE: &[&str] = &[
    "standing",
    "sitting",
    "walking",
    "running",
    "kneeling",
    "lying",
    "squatting",
    "jumping",
    "leaning forward",
    "leaning back",
    "arms up",
    "arms behind back",
    "hands on hips",
    "crossed arms",
    "hand on own cheek",
    "stretching",
    "dancing",
    "looking back",
    "crouching",
    "sitting on chair",
    "holding cup",
    "holding book",
    "waving",
    "pointing",
    "hand up",
    "holding umbrella",
    "hands together",
    "legs crossed",
    "on one knee",
    "contrapposto",
    "hands in pockets",
    "hands behind head",
    "hand on own chest",
    "fingers to mouth",
    "finger to lips",
    "covering mouth",
    "covering face",
    "adjusting hair",
    "touching face",
    "shrugging",
    "saluting",
    "bowing",
    "leaning on table",
    "sitting on floor",
    "sitting cross-legged",
    "lying on back",
    "lying on stomach",
    "lying on side",
    "crawling",
    "climbing",
    "spinning",
    "tiptoeing",
    "floating",
    "swimming",
    "drinking",
    "eating",
    "reading",
    "writing",
    "typing",
    "cooking",
    "holding phone",
    "holding flowers",
    "holding bag",
    "holding staff",
    "holding microphone",
    "playing instrument",
    "petting animal",
    "hugging",
    "carrying",
    "reaching out",
    "open hand",
    "fist",
    "thumbs up",
    "peace sign",
    "heart hands",
    "clapping",
    "stretching arms",
    "bending over",
    "arching back",
    "posing",
    "sitting on bed",
    "hand on own arm",
    "arms at sides",
];

const DEFAULT_POOL_EXPRESSION: &[&str] = &[
    "smile",
    "grin",
    "open mouth",
    "closed mouth",
    "blush",
    "light smile",
    "serious",
    "angry",
    "sad",
    "surprised",
    "winking",
    "half-closed eyes",
    "parted lips",
    "expressionless",
    "pout",
    "tearful",
    "embarrassed",
    "laughing",
    "frown",
    "raised eyebrows",
    "smirk",
    "sleepy",
    "tongue out",
    "confused",
    "determined",
    "smug",
    "nervous",
    "scared",
    "crying",
    "screaming",
    "sighing",
    "yawning",
    "giggling",
    "gentle smile",
    "sad smile",
    "forced smile",
    "wry smile",
    "toothy grin",
    "closed eyes",
    "one eye closed",
    "wide-eyed",
    "staring",
    "glaring",
    "annoyed",
    "irritated",
    "furious",
    "depressed",
    "lonely",
    "relieved",
    "thoughtful",
    "curious",
    "excited",
    "shy",
    "flustered",
    "calm",
    "bored",
    "v-shaped eyebrows",
    "furrowed brow",
    "sweatdrop",
    "nose blush",
];

const DEFAULT_POOL_CAMERA: &[&str] = &[
    "from front",
    "from side",
    "from behind",
    "from above",
    "from below",
    "dutch angle",
    "three-quarter view",
    "profile",
    "foreshortening",
    "rotated",
    "from outside",
    "from inside",
    "pov",
    "over-the-shoulder",
    "fisheye",
    "upside-down",
];

const DEFAULT_POOL_SHOT: &[&str] = &[
    "portrait",
    "upper body",
    "cowboy shot",
    "full body",
    "wide shot",
    "close-up",
    "medium shot",
    "feet out of frame",
    "lower body",
    "head out of frame",
];

const DEFAULT_POOL_SCENE: &[&str] = &[
    "simple background",
    "white background",
    "grey background",
    "black background",
    "gradient background",
    "transparent background",
    "indoors",
    "outdoors",
    "bedroom",
    "classroom",
    "cafe",
    "city street",
    "rooftop",
    "forest",
    "beach",
    "park",
    "shrine",
    "library",
    "kitchen",
    "bathroom",
    "night sky",
    "starry sky",
    "window",
    "curtain",
    "bed",
    "sofa",
    "autumn leaves",
    "cherry blossoms",
    "snow",
    "rain",
    "sunset",
    "ocean",
    "cloudy sky",
    "living room",
    "dining room",
    "office",
    "hallway",
    "staircase",
    "balcony",
    "garden",
    "school hallway",
    "school rooftop",
    "gym",
    "swimming pool",
    "locker room",
    "train interior",
    "bus interior",
    "car interior",
    "airplane cabin",
    "subway",
    "alley",
    "market",
    "festival",
    "amusement park",
    "ferris wheel",
    "aquarium",
    "museum",
    "church",
    "castle",
    "ruins",
    "cave",
    "desert",
    "mountain",
    "field",
    "meadow",
    "river",
    "lake",
    "waterfall",
    "cliff",
    "island",
    "harbor",
    "bridge",
    "pier",
    "lighthouse",
    "bamboo forest",
    "sunflower field",
    "rice field",
    "vineyard",
    "greenhouse",
    "flower field",
    "snowfield",
    "volcano",
    "swamp",
    "jungle",
    "cemetery",
    "temple",
    "pagoda",
    "dojo",
    "arena",
    "stadium",
    "concert stage",
    "backstage",
    "bar",
    "restaurant",
    "bookstore",
    "art gallery",
    "workshop",
    "laboratory",
    "hospital",
    "hotel room",
    "hotel lobby",
    "elevator",
    "parking lot",
    "gas station",
    "convenience store",
    "supermarket",
    "shopping mall",
    "arcade",
    "cinema",
    "theater",
    "courtyard",
    "veranda",
    "attic",
    "basement",
    "cabin",
    "cottage",
    "barn",
    "stable",
    "orchard",
    "terrace",
    "crosswalk",
    "pedestrian bridge",
    "tunnel",
    "underpass",
    "construction site",
    "abandoned building",
    "warehouse",
    "factory",
    "power plant",
    "observatory",
    "planetarium",
    "fire escape",
    "boat",
    "train station",
    "airport",
    "school gate",
    "club room",
    "music room",
];

const DEFAULT_POOL_LIGHTING: &[&str] = &[
    "soft lighting",
    "cinematic lighting",
    "backlighting",
    "rim light",
    "golden hour",
    "neon lights",
    "studio lighting",
    "dappled sunlight",
    "dramatic lighting",
    "morning light",
    "warm lighting",
    "cool lighting",
    "volumetric lighting",
    "god rays",
    "overcast",
    "spotlight",
    "blue hour",
    "dusk",
    "twilight",
    "harsh lighting",
    "flat lighting",
    "natural lighting",
    "artificial lighting",
    "candlelight",
    "firelight",
    "moonlight",
    "sunlight",
    "lens flare",
    "light rays",
    "chiaroscuro",
    "silhouette",
    "high key",
    "low key",
    "ambient light",
    "fluorescent light",
    "colored lighting",
    "split lighting",
    "top lighting",
    "underlighting",
    "side lighting",
    "reflected light",
    "glowing",
    "deep shadow",
    "light particles",
    "soft shadow",
    "hard shadow",
    "shimmering",
];

const DEFAULT_POOL_OUTFIT: &[&str] = &[
    "school uniform",
    "sailor uniform",
    "hoodie",
    "t-shirt",
    "dress",
    "jacket",
    "coat",
    "sweater",
    "skirt",
    "shorts",
    "jeans",
    "kimono",
    "yukata",
    "suit",
    "maid outfit",
    "sportswear",
    "scarf",
    "cardigan",
    "blouse",
    "tank top",
    "apron",
    "casual clothes",
    "traditional clothes",
    "jacket on shoulders",
    "shirt",
    "polo shirt",
    "sweater vest",
    "turtleneck",
    "vest",
    "long coat",
    "trench coat",
    "duffle coat",
    "parka",
    "windbreaker",
    "denim jacket",
    "leather jacket",
    "bomber jacket",
    "blazer",
    "dress shirt",
    "bow tie",
    "necktie",
    "ribbon",
    "choker",
    "gloves",
    "mittens",
    "thighhighs",
    "kneehighs",
    "socks",
    "boots",
    "sneakers",
    "sandals",
    "high heels",
    "loafers",
    "hat",
    "cap",
    "beret",
    "straw hat",
    "beanie",
    "headband",
    "hair ribbon",
    "hair bow",
    "backpack",
    "satchel",
    "handbag",
    "belt",
    "suspenders",
    "overalls",
    "jumpsuit",
    "sundress",
    "cocktail dress",
    "evening gown",
    "cheongsam",
    "hanfu",
    "poncho",
    "cape",
    "cloak",
    "armor",
    "track jacket",
    "gym uniform",
];

const DEFAULT_POOL_EXTRA: &[&str] = &[
    "looking at viewer",
    "looking away",
    "looking to the side",
    "looking up",
    "looking down",
    "eye contact",
    "solo",
    "dynamic pose",
    "dynamic angle",
    "motion blur",
    "depth of field",
    "bokeh",
    "blurry background",
    "detailed background",
    "wind",
    "floating hair",
    "hair blowing",
    "sparkle",
    "film grain",
    "vignetting",
    "chromatic aberration",
    "soft focus",
    "sharp focus",
    "monochrome",
    "greyscale",
    "high contrast",
    "low contrast",
    "shadow",
    "cast shadow",
    "reflection",
    "petals",
    "falling petals",
    "bubbles",
    "feathers",
    "confetti",
    "smoke",
    "mist",
    "fog",
    "dust",
    "tilted head",
    "head tilt",
    "vivid colors",
    "muted colors",
];

pub fn legacy_pool(axis: DatasetAxisKey) -> &'static [&'static str] {
    match axis {
        DatasetAxisKey::Pose => LEGACY_POOL_POSE,
        DatasetAxisKey::Expression => LEGACY_POOL_EXPRESSION,
        DatasetAxisKey::Camera => LEGACY_POOL_CAMERA,
        DatasetAxisKey::Shot => LEGACY_POOL_SHOT,
        DatasetAxisKey::Scene => LEGACY_POOL_SCENE,
        DatasetAxisKey::Lighting => LEGACY_POOL_LIGHTING,
        DatasetAxisKey::Outfit => LEGACY_POOL_OUTFIT,
        DatasetAxisKey::Extra => LEGACY_POOL_EXTRA,
    }
}

const LEGACY_POOL_POSE: &[&str] = &[
    "standing",
    "sitting",
    "walking",
    "running",
    "kneeling",
    "lying",
    "squatting",
    "jumping",
    "leaning forward",
    "leaning back",
    "arms up",
    "arms behind back",
    "hands on hips",
    "crossed arms",
    "hand on own cheek",
    "stretching",
    "dancing",
    "looking back",
    "crouching",
    "sitting on chair",
    "holding cup",
    "holding book",
    "waving",
    "pointing",
    "hand up",
    "holding umbrella",
    "hands together",
    "legs crossed",
    "on one knee",
    "contrapposto",
];

const LEGACY_POOL_EXPRESSION: &[&str] = &[
    "smile",
    "grin",
    "open mouth",
    "closed mouth",
    "blush",
    "light smile",
    "serious",
    "angry",
    "sad",
    "surprised",
    "winking",
    "half-closed eyes",
    "parted lips",
    "expressionless",
    "pout",
    "tearful",
    "embarrassed",
    "laughing",
    "frown",
    "raised eyebrows",
    "smirk",
    "sleepy",
    "tongue out",
    "confused",
    "determined",
];

const LEGACY_POOL_CAMERA: &[&str] = &[
    "from front",
    "from side",
    "from behind",
    "from above",
    "from below",
    "dutch angle",
    "three-quarter view",
    "profile",
    "foreshortening",
    "rotated",
    "from outside",
    "from inside",
];

const LEGACY_POOL_SHOT: &[&str] = &[
    "portrait",
    "upper body",
    "cowboy shot",
    "full body",
    "wide shot",
    "close-up",
    "medium shot",
    "feet out of frame",
    "lower body",
];

const LEGACY_POOL_SCENE: &[&str] = &[
    "simple background",
    "white background",
    "grey background",
    "gradient background",
    "indoors",
    "outdoors",
    "bedroom",
    "classroom",
    "cafe",
    "city street",
    "rooftop",
    "forest",
    "beach",
    "park",
    "shrine",
    "library",
    "kitchen",
    "night sky",
    "starry sky",
    "window",
    "curtain",
    "bed",
    "sofa",
    "autumn leaves",
    "cherry blossoms",
    "snow",
    "rain",
    "sunset",
    "ocean",
    "cloudy sky",
];

const LEGACY_POOL_LIGHTING: &[&str] = &[
    "soft lighting",
    "cinematic lighting",
    "backlighting",
    "rim light",
    "golden hour",
    "neon lights",
    "studio lighting",
    "dappled sunlight",
    "dramatic lighting",
    "morning light",
    "warm lighting",
    "cool lighting",
    "volumetric lighting",
    "god rays",
    "overcast",
    "spotlight",
];

const LEGACY_POOL_OUTFIT: &[&str] = &[
    "school uniform",
    "sailor uniform",
    "hoodie",
    "t-shirt",
    "dress",
    "jacket",
    "coat",
    "sweater",
    "skirt",
    "shorts",
    "jeans",
    "kimono",
    "yukata",
    "suit",
    "maid outfit",
    "sportswear",
    "scarf",
    "cardigan",
    "blouse",
    "tank top",
    "apron",
    "casual clothes",
    "traditional clothes",
    "jacket on shoulders",
];

const LEGACY_POOL_EXTRA: &[&str] = &[
    "looking at viewer",
    "looking away",
    "solo",
    "dynamic pose",
    "motion blur",
    "depth of field",
    "bokeh",
    "wind",
    "floating hair",
    "sparkle",
    "lens flare",
    "film grain",
    "monochrome",
    "high contrast",
    "back-to-back",
    "shadow",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> DatasetConfig {
        DatasetConfig::default()
    }

    #[test]
    fn default_params_match_source() {
        let cfg = config();
        assert_eq!(cfg.mode, "anima");
        assert_eq!(cfg.subject, "1girl");
        assert_eq!(cfg.target_count, 100);
        assert_eq!(cfg.plan_seed, 20260101);
        assert_eq!(cfg.seed_base, 1000);
        assert_eq!(cfg.filename_root, "Datasets/dataset");
        assert_eq!(cfg.axes.len(), 8);
        let total: usize = DATASET_AXIS_ORDER
            .iter()
            .map(|axis| cfg.axis(*axis).unwrap().pool.len())
            .sum();
        assert_eq!(total, 476);
        assert_eq!(cfg.axis(DatasetAxisKey::Pose).unwrap().pool.len(), 83);
        assert_eq!(cfg.axis(DatasetAxisKey::Scene).unwrap().pool.len(), 138);
        assert!(cfg.caption.include_trigger);
        assert!(!cfg.caption.include_character);
        assert!(cfg.caption.save_txt);
        assert_eq!(cfg.caption.save_txt_mode, "caption");
        assert_eq!(cfg.anima.base.width, 1024);
        assert_eq!(cfg.anima.base.height, 1024);
        let anima_res = cfg.anima.base.resolution.as_ref().unwrap();
        assert_eq!(anima_res.aspect_ratio, RATIO_SQUARE);
        assert_eq!(anima_res.megapixels, 1.0);
        assert_eq!(anima_res.multiple, 16);
        assert_eq!(cfg.anima.base.filename_prefix, "Datasets/dataset");
        assert_eq!(
            cfg.anima.base.negative_prompt,
            dataset_default_negative("anima")
        );
        assert!(!cfg.anima.stages.img2img);
        assert!(cfg.anima.stages.cfg_zero_star);
        assert!(cfg.anima.stages.save_image);
        assert!(!cfg.anima.stages.refine_pass);
        assert!(cfg.anima.base.loras.is_empty());
        assert_eq!(cfg.sdxl.base.width, 1024);
        assert_eq!(cfg.sdxl.base.height, 1024);
        let sdxl_res = cfg.sdxl.base.resolution.as_ref().unwrap();
        assert_eq!(sdxl_res.aspect_ratio, RATIO_SQUARE);
        assert_eq!(sdxl_res.megapixels, 1.0);
        assert_eq!(
            cfg.sdxl.base.negative_prompt,
            dataset_default_negative("sdxl")
        );
        assert_eq!(cfg.sdxl.highres_seed, cfg.sdxl.base.seed);
        assert!(!cfg.sdxl.randomize_highres_seed);
        assert!(!cfg.sdxl.enable_upscale);
        assert!(!cfg.sdxl.enable_face_detailer);
        assert_eq!(cfg.style["anima"], dataset_default_style("anima"));
    }

    #[test]
    fn normalize_migrates_legacy_pool_and_keeps_custom() {
        let defaults = config();
        let legacy_pose: Vec<String> = legacy_pool(DatasetAxisKey::Pose)
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let stored = json!({
            "mode": "bogus",
            "subject": "nope",
            "targetCount": 999,
            "planSeed": -5,
            "seedBase": 99999999999_i64,
            "filenameRoot": "Datasets/x///",
            "caption": {"includeTrigger": false, "includeCharacter": true, "saveTxt": false, "saveTxtMode": "prompt"},
            "axes": {
                "pose": {"enabled": true, "pool": legacy_pose, "perItem": 99},
                "expression": {"enabled": false, "pool": ["smile", "smile", "grin", " "], "perItem": 0}
            }
        });
        let cfg = normalize_dataset_params(&stored, &defaults);
        assert_eq!(cfg.mode, "anima");
        assert_eq!(cfg.subject, "1girl");
        assert_eq!(cfg.target_count, 300);
        assert_eq!(cfg.plan_seed, 0);
        assert_eq!(cfg.seed_base, 0x7fff_ffff);
        assert_eq!(cfg.filename_root, "Datasets/x");
        assert!(!cfg.caption.include_trigger);
        assert!(cfg.caption.include_character);
        assert!(!cfg.caption.save_txt);
        assert_eq!(cfg.caption.save_txt_mode, "prompt");
        // 旧内置池逐字相同 → 迁移到新池
        assert_eq!(cfg.axis(DatasetAxisKey::Pose).unwrap().pool.len(), 83);
        assert_eq!(cfg.axis(DatasetAxisKey::Pose).unwrap().per_item, 2);
        // 用户改过的池保留
        let expression = cfg.axis(DatasetAxisKey::Expression).unwrap();
        assert!(!expression.enabled);
        assert_eq!(expression.pool, vec!["smile", "smile", "grin"]);
        assert_eq!(expression.per_item, 0);
        // 未提供的轴用默认
        assert_eq!(cfg.axis(DatasetAxisKey::Scene).unwrap().pool.len(), 138);
    }

    #[test]
    fn normalize_migrates_legacy_size_to_resolution() {
        let defaults = config();
        let stored = json!({
            "anima": {"width": 832, "height": 1216},
            "sdxl": {"width": 1024, "height": 1536}
        });
        let cfg = normalize_dataset_params(&stored, &defaults);
        let anima_res = cfg.anima.base.resolution.as_ref().unwrap();
        assert_eq!(anima_res.aspect_ratio, crate::resolution::RATIO_PHOTO_V);
        assert_eq!(
            (cfg.anima.base.width, cfg.anima.base.height),
            anima_res.size()
        );
        assert_eq!((cfg.anima.base.width, cfg.anima.base.height), (816, 1216));
        let sdxl_res = cfg.sdxl.base.resolution.as_ref().unwrap();
        assert_eq!(sdxl_res.aspect_ratio, crate::resolution::RATIO_PHOTO_V);
        assert_eq!((cfg.sdxl.base.width, cfg.sdxl.base.height), sdxl_res.size());
        assert_eq!((cfg.sdxl.base.width, cfg.sdxl.base.height), (1024, 1536));

        let stored_with_res = json!({
            "anima": {
                "width": 1, "height": 1,
                "resolution": {"aspectRatio": "3:4", "megapixels": 0.5, "multiple": 16}
            }
        });
        let cfg = normalize_dataset_params(&stored_with_res, &defaults);
        let anima_res = cfg.anima.base.resolution.as_ref().unwrap();
        assert_eq!(anima_res.aspect_ratio, crate::resolution::RATIO_STANDARD_V);
        assert_eq!(anima_res.megapixels, 0.5);
        assert_eq!((cfg.anima.base.width, cfg.anima.base.height), (624, 832));
    }

    #[test]
    fn normalize_pool_splits_and_dedupes() {
        let pool: Vec<String> = ["smile, grin", "Smile", "blue_hair\nblue hair", "  "]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(normalize_pool(&pool), vec!["smile", "grin", "blue_hair"]);
    }

    #[test]
    fn compose_orders_and_dedupes_tags() {
        let mut cfg = config();
        cfg.subject = "1girl".to_owned();
        cfg.trigger = "mychar".to_owned();
        cfg.character_prompt = "blue hair, aqua eyes".to_owned();
        cfg.style
            .insert("anima".to_owned(), "masterpiece, best quality".to_owned());
        let mut axis_tags = BTreeMap::new();
        axis_tags.insert(
            "pose".to_owned(),
            vec!["standing".to_owned(), "blue_hair".to_owned()],
        );
        axis_tags.insert("extra".to_owned(), vec!["(smile:1.2)".to_owned()]);
        // 没有 LoRA → 触发词不进提示词
        let composed = compose_dataset_prompt(&cfg, &axis_tags);
        assert_eq!(
            composed.text,
            "1girl, blue hair, aqua eyes, masterpiece, best quality, standing, (smile:1.2)"
        );
        assert_eq!(composed.variable_tags, vec!["standing", "(smile:1.2)"]);
        assert_eq!(composed.dropped_tags, vec!["blue_hair"]);

        cfg.anima.base.loras.push(LoraSelection {
            name: "mychar.safetensors".to_owned(),
            display_name: None,
            strength: 1.0,
            clip_strength: 1.0,
            active: true,
            file_path: None,
            sha256: None,
            preview_url: None,
            patch_name: None,
            trigger_words: Vec::new(),
        });
        let composed = compose_dataset_prompt(&cfg, &axis_tags);
        assert!(composed.text.starts_with("1girl, mychar, blue hair"));
    }

    #[test]
    fn caption_excludes_forbidden_and_respects_flags() {
        let mut cfg = config();
        cfg.trigger = "mychar".to_owned();
        cfg.character_prompt = "blue hair, masterpiece".to_owned();
        let vars: Vec<String> = ["standing", "watermark", "smile"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        assert_eq!(
            build_caption(&cfg, &vars, &CaptionOptions::default()),
            "mychar, standing, smile"
        );
        let options = CaptionOptions {
            include_trigger: Some(false),
            include_character: Some(true),
            trigger_enabled: None,
        };
        assert_eq!(
            build_caption(&cfg, &vars, &options),
            "blue hair, standing, smile"
        );
        let options = CaptionOptions {
            include_trigger: Some(true),
            include_character: None,
            trigger_enabled: Some(false),
        };
        assert_eq!(build_caption(&cfg, &vars, &options), "standing, smile");
    }

    #[test]
    fn plan_is_deterministic_and_unique() {
        let mut cfg = config();
        cfg.target_count = 12;
        let first = build_dataset_plan(&cfg, None);
        let second = build_dataset_plan(&cfg, None);
        assert_eq!(first, second);
        assert_eq!(first.len(), 12);
        assert_eq!(first[0].id, "ds-20260101-1");
        assert_eq!(first[0].index, 1);
        assert_eq!(first[0].seed, 1001003.0);
        assert_eq!(first[0].status, DatasetItemStatus::Queued);
        let fingerprints: HashSet<&str> = first.iter().map(|i| i.fingerprint.as_str()).collect();
        assert_eq!(fingerprints.len(), 12);
        for item in &first {
            assert!(item.prompt.starts_with("1girl, "));
            assert!(!item.caption.is_empty());
            assert!(!item.caption.contains("1girl"));
            assert!(!item.tags.is_empty());
            assert!(item.tags.len() <= 8);
        }
        // 轴冲突：full body 与 portrait 不会同时出现
        for item in &first {
            let all: Vec<&String> = item.tags.values().flatten().collect();
            let has_full = all.iter().any(|t| t.as_str() == "full body");
            let has_portrait = all.iter().any(|t| t.as_str() == "portrait");
            assert!(!(has_full && has_portrait));
        }
        // 数量夹取
        assert_eq!(build_dataset_plan(&cfg, Some(1)).len(), 4);
        assert_eq!(build_dataset_plan(&cfg, Some(999)).len(), 300);
    }

    #[test]
    fn plan_skips_tags_blocked_by_fixed_prompt() {
        let mut cfg = config();
        cfg.character_prompt = "standing, smile".to_owned();
        cfg.target_count = 4;
        let items = build_dataset_plan(&cfg, None);
        for item in &items {
            let all: Vec<&String> = item.tags.values().flatten().collect();
            assert!(!all.iter().any(|t| t.as_str() == "standing"));
            assert!(!all.iter().any(|t| t.as_str() == "smile"));
        }
    }

    #[test]
    fn signature_changes_with_config() {
        let cfg = config();
        let base = build_dataset_signature(&cfg);
        assert_eq!(base.len(), 8);
        assert_eq!(base, "c0562b3e");
        assert_eq!(base, build_dataset_signature(&cfg));
        let mut other = cfg.clone();
        other.trigger = "mychar".to_owned();
        assert_ne!(base, build_dataset_signature(&other));
        let mut other = cfg.clone();
        other
            .axes
            .get_mut("pose")
            .unwrap()
            .pool
            .push("extra pose".to_owned());
        assert_ne!(base, build_dataset_signature(&other));
        let mut other = cfg.clone();
        other.anima.base.loras.push(LoraSelection {
            name: "a\\b.safetensors".to_owned(),
            display_name: None,
            strength: 0.8,
            clip_strength: 0.5,
            active: true,
            file_path: None,
            sha256: None,
            preview_url: None,
            patch_name: None,
            trigger_words: Vec::new(),
        });
        assert_ne!(base, build_dataset_signature(&other));
        // 采样参数不影响签名
        let mut other = cfg.clone();
        other.anima.base.steps = 30;
        assert_eq!(base, build_dataset_signature(&other));
    }

    #[test]
    fn item_prefix_and_captions_text() {
        let mut cfg = config();
        cfg.filename_root = "Datasets/hero/".to_owned();
        let item = DatasetItem {
            id: "ds-1-1".to_owned(),
            index: 7,
            seed: 1.0,
            tags: BTreeMap::new(),
            prompt: "p".to_owned(),
            caption: "c".to_owned(),
            fingerprint: String::new(),
            status: DatasetItemStatus::Success,
            prompt_id: None,
            files: vec![
                DatasetFile {
                    filename: "007_00001_.png".to_owned(),
                    subfolder: Some("Datasets/hero".to_owned()),
                    kind: Some("output".to_owned()),
                },
                DatasetFile {
                    filename: "007_00002_.png".to_owned(),
                    subfolder: None,
                    kind: None,
                },
            ],
            error: None,
        };
        assert_eq!(dataset_item_prefix(&cfg, &item), "Datasets/hero/007");
        let text = build_captions_text(std::slice::from_ref(&item));
        assert_eq!(text, "Datasets/hero/007_00001_\tc\n007_00002_\tc");
        let failed = DatasetItem {
            status: DatasetItemStatus::Failed,
            ..item.clone()
        };
        assert_eq!(build_captions_text(&[failed]), "");
    }

    #[test]
    fn manifest_has_counts_and_settings() {
        let mut cfg = config();
        cfg.target_count = 4;
        let items = build_dataset_plan(&cfg, None);
        let mut run = DatasetRunState {
            version: 1,
            mode: "anima".to_owned(),
            plan_seed: cfg.plan_seed,
            created_at: 1.0,
            signature: build_dataset_signature(&cfg),
            items,
        };
        run.items[0].status = DatasetItemStatus::Success;
        run.items[1].status = DatasetItemStatus::Failed;
        let manifest = build_manifest(&cfg, &run, "2026-12-27T00:00:00Z");
        assert_eq!(manifest["version"], 1);
        assert_eq!(manifest["mode"], "anima");
        assert_eq!(manifest["planSeed"], 20260101);
        assert_eq!(manifest["counts"]["total"], 4);
        assert_eq!(manifest["counts"]["success"], 1);
        assert_eq!(manifest["counts"]["failed"], 1);
        assert_eq!(manifest["counts"]["pending"], 2);
        assert_eq!(manifest["settings"]["width"], 1024);
        assert_eq!(manifest["settings"]["caption"]["saveTxt"], true);
        assert_eq!(manifest["items"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn caption_prompt_nodes_match_source() {
        let cfg = config();
        let item = DatasetItem {
            id: "ds-1-1".to_owned(),
            index: 1,
            seed: 1.0,
            tags: BTreeMap::new(),
            prompt: "full prompt".to_owned(),
            caption: "caption text".to_owned(),
            fingerprint: String::new(),
            status: DatasetItemStatus::Success,
            prompt_id: None,
            files: Vec::new(),
            error: None,
        };
        let file = DatasetFile {
            filename: "001_00001_.png".to_owned(),
            subfolder: Some("Datasets/x".to_owned()),
            kind: Some("output".to_owned()),
        };
        let prompt = build_dataset_caption_prompt(&cfg, &item, &file).unwrap();
        assert_eq!(prompt.len(), 3);
        assert_eq!(prompt["900_caption_text"].class_type, "> Text");
        assert_eq!(prompt["900_caption_text"].inputs["text"], "caption text");
        assert_eq!(prompt["901_caption_filename"].inputs["text"], "001_00001_");
        let save = &prompt["902_caption_save"];
        assert_eq!(save.class_type, "> Save Text");
        assert_eq!(save.inputs["text"], json!(["900_caption_text", 0]));
        assert_eq!(
            save.inputs["filename_opt"],
            json!(["901_caption_filename", 0])
        );
        assert_eq!(save.inputs["folder"], "Datasets/x");
        let mut prompt_mode = cfg.clone();
        prompt_mode.caption.save_txt_mode = "prompt".to_owned();
        let prompt = build_dataset_caption_prompt(&prompt_mode, &item, &file).unwrap();
        assert_eq!(prompt["900_caption_text"].inputs["text"], "full prompt");
        let mut off = cfg.clone();
        off.caption.save_txt = false;
        assert!(build_dataset_caption_prompt(&off, &item, &file).is_none());
    }

    #[test]
    fn dataset_params_override_seed_batch_and_prefix() {
        let mut cfg = config();
        cfg.reference.enabled = true;
        cfg.reference.image_name = "ref.png".to_owned();
        let item = DatasetItem {
            id: "ds-1-3".to_owned(),
            index: 3,
            seed: 42.0,
            tags: BTreeMap::new(),
            prompt: "1girl, standing".to_owned(),
            caption: "1girl".to_owned(),
            fingerprint: String::new(),
            status: DatasetItemStatus::Queued,
            prompt_id: None,
            files: Vec::new(),
            error: None,
        };
        let anima = to_dataset_anima_params(&cfg, &item);
        assert_eq!(anima.base.positive_prompt, "1girl, standing");
        assert_eq!(anima.base.seed, 42.0);
        assert!(!anima.base.randomize_seed);
        assert_eq!(anima.base.batch_size, 1);
        assert_eq!(anima.base.filename_prefix, "Datasets/dataset/003");
        assert!(anima.stages.img2img);
        assert!(anima.stages.save_image);
        assert_eq!(anima.img2img.image_name, "ref.png");
        assert!(anima.base.draw_text.is_none());

        let sdxl = to_dataset_sdxl_params(&cfg, &item);
        assert_eq!(sdxl.base.seed, 42.0);
        assert_eq!(sdxl.highres_seed, 42.0);
        assert!(!sdxl.base.randomize_seed);
        assert!(!sdxl.randomize_highres_seed);
        let img2img = sdxl.base.img2img.as_ref().unwrap();
        assert!(img2img.enabled);
        assert_eq!(img2img.image_name, "ref.png");
        assert_eq!(img2img.fit, "stretch");
        assert_eq!(img2img.upscale_method, "lanczos");
        assert_eq!(img2img.mask_name.as_deref(), Some(""));
    }

    #[test]
    fn build_prompt_dispatches_by_mode_and_fix_flags() {
        let mut cfg = config();
        cfg.anima.model_stack.unet_name = "anima.safetensors".to_owned();
        let item = DatasetItem {
            id: "ds-1-1".to_owned(),
            index: 1,
            seed: 7.0,
            tags: BTreeMap::new(),
            prompt: "1girl, standing".to_owned(),
            caption: "1girl".to_owned(),
            fingerprint: String::new(),
            status: DatasetItemStatus::Queued,
            prompt_id: None,
            files: Vec::new(),
            error: None,
        };
        let prompt = build_dataset_prompt(&cfg, &item, AnimaCaps::default());
        assert!(prompt.values().any(|node| node.class_type == "SaveImage"));
        assert!(prompt.values().any(|node| node.class_type == "UNETLoader"));
        let serialized = serde_json::to_string(&prompt).unwrap();
        assert!(serialized.contains("1girl, standing"));
        assert!(serialized.contains("Datasets/dataset/001"));

        cfg.mode = "sdxl".to_owned();
        cfg.sdxl.base.checkpoint = "sdxl.safetensors".to_owned();
        let prompt = build_dataset_prompt(&cfg, &item, AnimaCaps::default());
        assert!(prompt
            .values()
            .any(|node| node.class_type == "CheckpointLoaderSimple"));
        assert!(!prompt
            .values()
            .any(|node| node.class_type == "LatentUpscaleBy"));
        cfg.sdxl.enable_upscale = true;
        let prompt = build_dataset_prompt(&cfg, &item, AnimaCaps::default());
        assert!(prompt
            .values()
            .any(|node| node.class_type == "LatentUpscaleBy"));
    }

    #[test]
    fn plan_matches_typescript_reference() {
        // 由源项目 `buildDatasetPlan({...makeDatasetParams(), targetCount: 12})` 生成
        let mut cfg = config();
        cfg.target_count = 12;
        assert_eq!(build_dataset_signature(&cfg), "af106850");
        let items = build_dataset_plan(&cfg, None);
        assert_eq!(items.len(), 12);
        let first = &items[0];
        assert_eq!(first.id, "ds-20260101-1");
        assert_eq!(first.seed, 1001003.0);
        assert_eq!(first.tags.get("pose").unwrap(), &vec!["sitting".to_owned()]);
        assert_eq!(
            first.tags.get("expression").unwrap(),
            &vec!["tongue out".to_owned()]
        );
        assert_eq!(
            first.tags.get("camera").unwrap(),
            &vec!["upside-down".to_owned()]
        );
        assert_eq!(
            first.tags.get("shot").unwrap(),
            &vec!["upper body".to_owned()]
        );
        assert_eq!(first.tags.get("scene").unwrap(), &vec!["snow".to_owned()]);
        assert_eq!(
            first.tags.get("lighting").unwrap(),
            &vec!["god rays".to_owned()]
        );
        assert_eq!(
            first.tags.get("outfit").unwrap(),
            &vec!["handbag".to_owned()]
        );
        assert_eq!(first.tags.get("extra").unwrap(), &vec!["bokeh".to_owned()]);
        assert_eq!(
            first.prompt,
            "1girl, (masterpiece, best quality, highres, absurdres, newest), anime coloring, sitting, tongue out, upside-down, upper body, snow, god rays, handbag, bokeh"
        );
        assert_eq!(
            first.caption,
            "sitting, tongue out, upside-down, upper body, snow, god rays, handbag, bokeh"
        );
        assert_eq!(
            first.fingerprint,
            "bokeh|god rays|handbag|sitting|snow|tongue out|upper body|upside-down"
        );
        let last = &items[11];
        assert_eq!(last.id, "ds-20260101-12");
        assert_eq!(last.seed, 12001036.0);
        assert_eq!(
            last.tags.get("pose").unwrap(),
            &vec!["holding flowers".to_owned()]
        );
        assert_eq!(
            last.tags.get("scene").unwrap(),
            &vec!["airplane cabin".to_owned()]
        );
        assert_eq!(
            last.fingerprint,
            "airplane cabin|closed mouth|coat|falling petals|flat lighting|holding flowers|medium shot|three-quarter view"
        );
    }

    #[test]
    fn normalize_run_marks_running_as_interrupted() {
        let run = normalize_dataset_run(&json!({
            "version": 1,
            "mode": "sdxl",
            "planSeed": 5,
            "createdAt": 123.0,
            "items": [
                {"id": "a", "index": 1, "seed": 9, "status": "running", "prompt": "p", "caption": "c", "files": [{"filename": "a.png", "subfolder": "s", "type": "output"}, {"filename": ""}]},
                {"status": "bogus"},
                {"id": "c", "status": "success", "promptId": "pid", "error": "boom"}
            ]
        }));
        assert_eq!(run.mode, "sdxl");
        assert_eq!(run.plan_seed, 5);
        assert_eq!(run.signature, "");
        assert_eq!(run.items.len(), 3);
        assert_eq!(run.items[0].status, DatasetItemStatus::Interrupted);
        assert_eq!(run.items[0].files.len(), 1);
        assert_eq!(run.items[0].files[0].kind.as_deref(), Some("output"));
        assert_eq!(run.items[1].id, "ds-2");
        assert_eq!(run.items[1].index, 2);
        assert_eq!(run.items[1].status, DatasetItemStatus::Queued);
        assert_eq!(run.items[2].prompt_id.as_deref(), Some("pid"));
        assert_eq!(run.items[2].error.as_deref(), Some("boom"));
        assert!(normalize_dataset_run(&Value::Null).items.is_empty());
    }

    #[test]
    fn dataset_params_clear_prompt_blocks_and_tipo() {
        use crate::prompt_blocks::PromptBlocks;
        use crate::tipo::TipoParams;

        let block_base = || BaseGenerationParams {
            prompt_blocks: Some(PromptBlocks::from_prompt("1girl")),
            tipo: Some(TipoParams::default()),
            ..Default::default()
        };
        let anima = AnimaGenerationParams {
            base: block_base(),
            ..Default::default()
        };
        let base = block_base();
        let sdxl_fix = HighresParams {
            base: block_base(),
            ..Default::default()
        };

        let config = default_dataset_params(&anima, &base, &sdxl_fix);
        assert!(config.anima.base.prompt_blocks.is_none());
        assert!(config.anima.base.tipo.is_none());
        assert!(config.sdxl.base.prompt_blocks.is_none());
        assert!(config.sdxl.base.tipo.is_none());

        let item = DatasetItem {
            id: "a".to_owned(),
            index: 1,
            seed: 7.0,
            status: DatasetItemStatus::Queued,
            prompt: "dataset prompt".to_owned(),
            caption: String::new(),
            fingerprint: String::new(),
            tags: BTreeMap::new(),
            files: Vec::new(),
            prompt_id: None,
            error: None,
        };
        let mut dirty = config.clone();
        dirty.anima.base.prompt_blocks = Some(PromptBlocks::from_prompt("stale"));
        dirty.anima.base.tipo = Some(TipoParams::default());
        dirty.sdxl.base.prompt_blocks = Some(PromptBlocks::from_prompt("stale"));
        dirty.sdxl.base.tipo = Some(TipoParams::default());
        let anima_params = to_dataset_anima_params(&dirty, &item);
        assert_eq!(anima_params.base.positive_prompt, "dataset prompt");
        assert!(anima_params.base.prompt_blocks.is_none());
        assert!(anima_params.base.tipo.is_none());
        let sdxl_params = to_dataset_sdxl_params(&dirty, &item);
        assert_eq!(sdxl_params.base.positive_prompt, "dataset prompt");
        assert!(sdxl_params.base.prompt_blocks.is_none());
        assert!(sdxl_params.base.tipo.is_none());
    }
}
